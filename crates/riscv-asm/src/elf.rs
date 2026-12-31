//! A static `ET_EXEC` ELF writer for a linked [`Program`].

use riscv_isa::{Extension, Xlen};
use thiserror::Error;

use crate::program::{Binding, Program, Section, Visibility};

const PAGE: u64 = 4096;

const EM_RISCV: u16 = 243;
const ET_EXEC: u16 = 2;
const PT_LOAD: u32 = 1;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_NOBITS: u32 = 8;
const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;
const SHN_ABS: u16 = 0xfff1;
const STB_LOCAL: u8 = 0;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
const STV_HIDDEN: u8 = 2;
const EF_RISCV_RVC: u32 = 0x1;
const EF_RISCV_FLOAT_ABI_SINGLE: u32 = 0x2;
const EF_RISCV_FLOAT_ABI_DOUBLE: u32 = 0x4;

/// Why [`Program::to_elf`] wrote nothing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ElfError {
    /// Items with errors are missing from the image, so it must not run.
    #[error("the program has assembly errors and cannot be written as an executable")]
    HasErrors,
    /// An RV32 section ends past `0xffff_ffff`, which ELF32 cannot address.
    #[error("section `{0}` does not fit the 32-bit address space")]
    AddressSpace(String),
}

/// `e_flags` as LLVM 18 derives them from the target features: RVC with C,
/// and the hard-float ABI of the widest float extension.
fn e_flags(program: &Program) -> u32 {
    let target = program.target;
    let rvc = if target.supports(Extension::C) {
        EF_RISCV_RVC
    } else {
        0
    };
    let abi = if target.supports(Extension::D) {
        EF_RISCV_FLOAT_ABI_DOUBLE
    } else if target.supports(Extension::F) {
        EF_RISCV_FLOAT_ABI_SINGLE
    } else {
        0
    };
    rvc | abi
}

/// A `PT_LOAD`: sections that share pages, in address order.
struct Segment<'p> {
    sections: Vec<&'p Section>,
    vaddr: u64,
    memsz: u64,
    filesz: u64,
    flags: u32,
    offset: u64,
}

/// Groups sections into segments so no page belongs to two segments: a
/// section starts a new segment only when it begins on a page after the last
/// page of the current one.
fn segments(sections: &[Section]) -> Vec<Segment<'_>> {
    let mut out: Vec<Segment<'_>> = Vec::new();
    for section in sections {
        let shares_page = out
            .last()
            .is_some_and(|seg| section.address / PAGE <= (seg.vaddr + seg.memsz - 1) / PAGE);
        if !shares_page {
            out.push(Segment {
                sections: Vec::new(),
                vaddr: section.address,
                memsz: 0,
                filesz: 0,
                flags: PF_R,
                offset: 0,
            });
        }
        let seg = out.last_mut().expect("a segment was just pushed");
        seg.sections.push(section);
        seg.memsz = seg.memsz.max(section.end() - seg.vaddr);
        if !section.nobits {
            seg.filesz = seg.filesz.max(section.end() - seg.vaddr);
        }
        if section.executable {
            seg.flags |= PF_X;
        }
        if section.writable {
            seg.flags |= PF_W;
        }
    }
    out
}

/// Little-endian output whose address-sized fields follow the ELF class.
struct Writer {
    bytes: Vec<u8>,
    wide: bool,
}

impl Writer {
    fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn u16(&mut self, value: u16) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// An `ElfN_Addr`, `ElfN_Off` or `ElfN_Xword`-sized field. Callers check
    /// that ELF32 values fit before writing.
    fn word(&mut self, value: u64) {
        if self.wide {
            self.bytes.extend_from_slice(&value.to_le_bytes());
        } else {
            self.u32(value as u32);
        }
    }

    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn pad_to(&mut self, offset: u64) {
        self.bytes.resize(offset as usize, 0);
    }

    fn align(&mut self, align: u64) {
        self.pad_to(self.len().next_multiple_of(align));
    }
}

struct StrTab {
    bytes: Vec<u8>,
}

impl StrTab {
    fn new() -> Self {
        StrTab { bytes: vec![0] }
    }

    fn add(&mut self, name: &str) -> u32 {
        let offset = self.bytes.len() as u32;
        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.push(0);
        offset
    }
}

struct SectionHeader {
    name: u32,
    kind: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entsize: u64,
}

impl Program {
    /// A static Linux executable. Assemble with [`crate::Layout::LINUX`]
    /// for a file Linux or qemu-user can run.
    pub fn to_elf(&self) -> Result<Vec<u8>, ElfError> {
        if !self.is_ok() {
            return Err(ElfError::HasErrors);
        }
        let wide = self.target.xlen == Xlen::Rv64;
        if !wide && let Some(s) = self.sections.iter().find(|s| s.end() > 1 << 32) {
            return Err(ElfError::AddressSpace(s.name.clone()));
        }
        let (ehsize, phentsize, shentsize, symentsize): (u16, u16, u16, u16) = if wide {
            (64, 56, 64, 24)
        } else {
            (52, 32, 40, 16)
        };
        let word_align: u64 = if wide { 8 } else { 4 };

        let mut segments = segments(&self.sections);
        let mut w = Writer {
            bytes: Vec::new(),
            wide,
        };
        let phoff = u64::from(ehsize);
        let mut cursor = phoff + u64::from(phentsize) * segments.len() as u64;
        for seg in &mut segments {
            cursor += (seg.vaddr % PAGE + PAGE - cursor % PAGE) % PAGE;
            seg.offset = cursor;
            cursor += seg.filesz;
        }

        let mut shstrtab = StrTab::new();
        let mut headers = vec![SectionHeader {
            name: 0,
            kind: 0,
            flags: 0,
            addr: 0,
            offset: 0,
            size: 0,
            link: 0,
            info: 0,
            align: 0,
            entsize: 0,
        }];
        for seg in &segments {
            for section in &seg.sections {
                let mut flags = SHF_ALLOC;
                if section.writable {
                    flags |= SHF_WRITE;
                }
                if section.executable {
                    flags |= SHF_EXECINSTR;
                }
                headers.push(SectionHeader {
                    name: shstrtab.add(&section.name),
                    kind: if section.nobits {
                        SHT_NOBITS
                    } else {
                        SHT_PROGBITS
                    },
                    flags,
                    addr: section.address,
                    offset: seg.offset + (section.address - seg.vaddr),
                    size: section.size,
                    link: 0,
                    info: 0,
                    align: section.align,
                    entsize: 0,
                });
            }
        }
        let in_header_order: Vec<&str> = segments
            .iter()
            .flat_map(|seg| seg.sections.iter().map(|s| s.name.as_str()))
            .collect();
        let section_index = |name: &str| {
            in_header_order
                .iter()
                .position(|n| *n == name)
                .map(|i| i as u16 + 1)
        };

        let mut strtab = StrTab::new();
        let mut symbols = Vec::with_capacity(self.symbols.len());
        let mut ordered: Vec<_> = self.symbols.iter().collect();
        ordered.sort_by_key(|s| s.binding != Binding::Local);
        let first_global = ordered
            .iter()
            .position(|s| s.binding != Binding::Local)
            .unwrap_or(ordered.len())
            + 1;
        for symbol in ordered {
            let bind = match symbol.binding {
                Binding::Local => STB_LOCAL,
                Binding::Global => STB_GLOBAL,
                Binding::Weak => STB_WEAK,
            };
            let other = match symbol.visibility {
                Visibility::Default => 0,
                Visibility::Hidden => STV_HIDDEN,
            };
            let shndx = symbol
                .section
                .as_deref()
                .and_then(section_index)
                .unwrap_or(SHN_ABS);
            let value = if wide {
                symbol.value
            } else {
                symbol.value & 0xffff_ffff
            };
            symbols.push((strtab.add(&symbol.name), bind << 4, other, shndx, value));
        }

        let symtab_index = headers.len() as u32;
        let names = [
            shstrtab.add(".symtab"),
            shstrtab.add(".strtab"),
            shstrtab.add(".shstrtab"),
        ];
        let shnum = headers.len() as u16 + 3;

        w.pad_to(phoff);
        for seg in &segments {
            w.u32(PT_LOAD);
            if wide {
                w.u32(seg.flags);
            }
            w.word(seg.offset);
            w.word(seg.vaddr);
            w.word(seg.vaddr);
            w.word(seg.filesz);
            w.word(seg.memsz);
            if !wide {
                w.u32(seg.flags);
            }
            w.word(PAGE);
        }
        for seg in &segments {
            w.pad_to(seg.offset + seg.filesz);
            for section in seg.sections.iter().filter(|s| !s.nobits) {
                let start = (seg.offset + section.address - seg.vaddr) as usize;
                w.bytes[start..start + section.bytes.len()].copy_from_slice(&section.bytes);
            }
        }

        w.align(word_align);
        let symtab_offset = w.len();
        w.bytes.resize(w.bytes.len() + usize::from(symentsize), 0);
        for (name, info, other, shndx, value) in &symbols {
            w.u32(*name);
            if wide {
                w.u8(*info);
                w.u8(*other);
                w.u16(*shndx);
                w.word(*value);
                w.word(0);
            } else {
                w.word(*value);
                w.word(0);
                w.u8(*info);
                w.u8(*other);
                w.u16(*shndx);
            }
        }
        let symtab_size = w.len() - symtab_offset;
        let strtab_offset = w.len();
        w.bytes.extend_from_slice(&strtab.bytes);
        let shstrtab_offset = w.len();
        w.bytes.extend_from_slice(&shstrtab.bytes);
        headers.extend([
            SectionHeader {
                name: names[0],
                kind: SHT_SYMTAB,
                flags: 0,
                addr: 0,
                offset: symtab_offset,
                size: symtab_size,
                link: symtab_index + 1,
                info: first_global as u32,
                align: word_align,
                entsize: u64::from(symentsize),
            },
            SectionHeader {
                name: names[1],
                kind: SHT_STRTAB,
                flags: 0,
                addr: 0,
                offset: strtab_offset,
                size: strtab.bytes.len() as u64,
                link: 0,
                info: 0,
                align: 1,
                entsize: 0,
            },
            SectionHeader {
                name: names[2],
                kind: SHT_STRTAB,
                flags: 0,
                addr: 0,
                offset: shstrtab_offset,
                size: shstrtab.bytes.len() as u64,
                link: 0,
                info: 0,
                align: 1,
                entsize: 0,
            },
        ]);

        w.align(word_align);
        let shoff = w.len();
        for h in &headers {
            w.u32(h.name);
            w.u32(h.kind);
            w.word(h.flags);
            w.word(h.addr);
            w.word(h.offset);
            w.word(h.size);
            w.u32(h.link);
            w.u32(h.info);
            w.word(h.align);
            w.word(h.entsize);
        }

        let mut header = Writer {
            bytes: Vec::with_capacity(usize::from(ehsize)),
            wide,
        };
        header.bytes.extend_from_slice(b"\x7fELF");
        header.u8(if wide { 2 } else { 1 });
        header.u8(1);
        header.u8(1);
        header.pad_to(16);
        header.u16(ET_EXEC);
        header.u16(EM_RISCV);
        header.u32(1);
        header.word(self.entry);
        header.word(phoff);
        header.word(shoff);
        header.u32(e_flags(self));
        header.u16(ehsize);
        header.u16(phentsize);
        header.u16(segments.len() as u16);
        header.u16(shentsize);
        header.u16(shnum);
        header.u16(shnum - 1);
        w.bytes[..usize::from(ehsize)].copy_from_slice(&header.bytes);
        Ok(w.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layout, assemble_with};

    fn elf(source: &str, target: &str) -> Vec<u8> {
        let target = target.parse().expect("target");
        let program = assemble_with(source, &target, Layout::LINUX);
        assert!(program.is_ok(), "{:?}", program.diagnostics);
        program.to_elf().expect("an error-free program")
    }

    fn u16_at(bytes: &[u8], at: usize) -> u16 {
        u16::from_le_bytes([bytes[at], bytes[at + 1]])
    }

    fn u32_at(bytes: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"))
    }

    fn u64_at(bytes: &[u8], at: usize) -> u64 {
        u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"))
    }

    const PROGRAM: &str = ".globl _start\n_start:\nnop\n.data\n.word 1\n.bss\n.zero 8\n";

    #[test]
    fn elf32_header() {
        let bytes = elf(PROGRAM, "rv32imc");
        assert_eq!(bytes[..7], *b"\x7fELF\x01\x01\x01");
        assert_eq!(u16_at(&bytes, 16), ET_EXEC);
        assert_eq!(u16_at(&bytes, 18), EM_RISCV);
        assert_eq!(u32_at(&bytes, 20), 1);
        assert_eq!(u32_at(&bytes, 24), 0x1_0000, "e_entry");
        assert_eq!(u32_at(&bytes, 28), 52, "e_phoff");
        assert_eq!(u32_at(&bytes, 36), EF_RISCV_RVC);
        assert_eq!(u16_at(&bytes, 40), 52, "e_ehsize");
        assert_eq!(u16_at(&bytes, 42), 32, "e_phentsize");
        assert_eq!(u16_at(&bytes, 44), 2, "e_phnum");
        assert_eq!(u16_at(&bytes, 46), 40, "e_shentsize");
        assert_eq!(u16_at(&bytes, 48), 7, "e_shnum: null, 3 sections, 3 tables");
        assert_eq!(u16_at(&bytes, 50), 6, "e_shstrndx");
    }

    #[test]
    fn elf64_header_and_segments() {
        let bytes = elf(PROGRAM, "rv64gc");
        assert_eq!(bytes[4], 2, "ELFCLASS64");
        assert_eq!(u64_at(&bytes, 24), 0x1_0000, "e_entry");
        assert_eq!(u64_at(&bytes, 32), 64, "e_phoff");
        assert_eq!(u32_at(&bytes, 48), EF_RISCV_RVC | EF_RISCV_FLOAT_ABI_DOUBLE);
        assert_eq!(u16_at(&bytes, 54), 56, "e_phentsize");
        let segment = |i: usize| {
            let at = 64 + i * 56;
            let field = |f: usize| u64_at(&bytes, at + f);
            (
                u32_at(&bytes, at),
                u32_at(&bytes, at + 4),
                field(8),
                field(16),
                field(32),
                field(40),
            )
        };
        let (kind, flags, offset, vaddr, filesz, memsz) = segment(0);
        assert_eq!(
            (kind, flags, vaddr, filesz, memsz),
            (PT_LOAD, PF_R | PF_X, 0x1_0000, 2, 2)
        );
        assert_eq!(offset % PAGE, vaddr % PAGE);
        let (kind, flags, offset, vaddr, filesz, memsz) = segment(1);
        assert_eq!(
            (kind, flags, vaddr, filesz, memsz),
            (PT_LOAD, PF_R | PF_W, 0x1000_0000, 4, 12)
        );
        assert_eq!(offset % PAGE, vaddr % PAGE);
        assert_eq!(bytes[offset as usize..][..4], 1u32.to_le_bytes());
    }

    #[test]
    fn float_abi_follows_the_widest_float_extension() {
        let cases = [
            ("rv32i", 0),
            ("rv32if", EF_RISCV_FLOAT_ABI_SINGLE),
            ("rv32ifd", EF_RISCV_FLOAT_ABI_DOUBLE),
            ("rv64ifc", EF_RISCV_RVC | EF_RISCV_FLOAT_ABI_SINGLE),
        ];
        for (target, want) in cases {
            let bytes = elf("nop\n", target);
            let at = if bytes[4] == 2 { 48 } else { 36 };
            assert_eq!(u32_at(&bytes, at), want, "{target}");
        }
    }

    #[test]
    fn a_read_only_data_page_is_its_own_read_only_segment() {
        let bytes = elf("nop\n.section .rodata\n.word 7\n", "rv32i");
        assert_eq!(u16_at(&bytes, 44), 2);
        assert_eq!(u32_at(&bytes, 52 + 32 + 24), PF_R);
    }

    #[test]
    fn rv32_sections_past_four_gib_are_refused() {
        let program = assemble_with(
            ".bss\n.rept 16\n.zero 0x10000000\n.endr\n",
            &"rv32i".parse().unwrap(),
            Layout::LINUX,
        );
        assert!(program.is_ok(), "{:?}", program.diagnostics);
        assert_eq!(
            program.to_elf(),
            Err(ElfError::AddressSpace(".bss".to_owned()))
        );
    }
}
