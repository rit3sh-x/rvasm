use std::fmt::Write as _;

use crate::program::{LineKind, Program};

/// A contiguous memory image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub base: u64,
    pub bytes: Vec<u8>,
}

impl Program {
    /// The fixture golden format (`fixtures/README.md`) without its two `#`
    /// header lines: `.text` as `ADDR: WORD` lines, then a block per data-side
    /// section.
    pub fn to_hex(&self) -> String {
        let mut out = String::new();
        if let Some(text) = self.section(".text") {
            let mut offset = 0;
            let bytes = &text.bytes;
            while offset < bytes.len() {
                let address = text.address + offset as u64;
                let byte = |i: usize| bytes.get(offset + i).copied().unwrap_or(0);
                if byte(0) & 3 != 3 {
                    let _ = writeln!(out, "{address:08x}: {:02x}{:02x}", byte(1), byte(0));
                    offset += 2;
                } else {
                    let _ = writeln!(
                        out,
                        "{address:08x}: {:02x}{:02x}{:02x}{:02x}",
                        byte(3),
                        byte(2),
                        byte(1),
                        byte(0)
                    );
                    offset += 4;
                }
            }
        }
        for section in self.sections.iter().filter(|s| !s.executable) {
            if section.nobits {
                let _ = writeln!(out, "[{} size={}]", section.name, section.size);
                continue;
            }
            let _ = writeln!(out, "[{}]", section.name);
            for (row, chunk) in section.bytes.chunks(16).enumerate() {
                let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
                let _ = writeln!(
                    out,
                    "{:08x}: {}",
                    section.address + row as u64 * 16,
                    hex.join(" ")
                );
            }
        }
        out
    }

    /// A human-readable listing: address, encoding, disassembly and source.
    pub fn to_listing(&self) -> String {
        let mut out = String::new();
        let mut section = "";
        for line in &self.listing {
            if line.section != section {
                section = &line.section;
                let _ = writeln!(out, "{section}:");
            }
            let marker = if line.pseudo { '*' } else { ' ' };
            let source = if line.kind == LineKind::Padding {
                ""
            } else {
                &line.source
            };
            let _ = writeln!(
                out,
                "  {:08x}  {:<23} {:<28} {marker} {:>4} | {source}",
                line.address, line.hex, line.disasm, line.line
            );
        }
        out
    }

    /// The legacy `.mc` format: one `0xADDR 0xWORD , disassembly # source`
    /// line per instruction, an end-of-text marker, then one
    /// `0xADDR 0xBB` line per data byte.
    pub fn to_mc(&self) -> String {
        let mut out = String::new();
        let mut text_end = None;
        for line in &self.listing {
            let executable = self.section(&line.section).is_some_and(|s| s.executable);
            if !executable || line.kind == LineKind::Data {
                continue;
            }
            let width = if line.size == 2 { 4 } else { 8 };
            let word = u32::from_str_radix(&line.hex, 16).unwrap_or(0);
            let _ = writeln!(
                out,
                "0x{:08x} 0x{word:0width$x} , {} # {}",
                line.address, line.disasm, line.source
            );
            text_end = Some(line.address + line.size);
        }
        if let Some(end) = text_end {
            let _ = writeln!(out, "0x{end:08x} 0x00000000 , <END_OF_TEXT>");
        }
        let data: Vec<_> = self
            .sections
            .iter()
            .filter(|s| !s.executable && !s.nobits)
            .collect();
        if !data.is_empty() {
            out.push_str("\n# ---------------- DATA SEGMENT ---------------- #\n");
        }
        for section in data {
            for (i, byte) in section.bytes.iter().enumerate() {
                let _ = writeln!(out, "0x{:08x} 0x{byte:02x}", section.address + i as u64);
            }
        }
        out
    }

    /// Every section with contents copied into one buffer starting at the
    /// lowest such address, gaps zero-filled, like `llvm-objcopy -O binary`.
    pub fn flat_image(&self) -> Image {
        let loaded: Vec<_> = self.sections.iter().filter(|s| !s.nobits).collect();
        let base = loaded.iter().map(|s| s.address).min().unwrap_or(0);
        let end = loaded.iter().map(|s| s.end()).max().unwrap_or(base);
        let mut bytes = vec![0; (end - base) as usize];
        for section in loaded {
            let start = (section.address - base) as usize;
            bytes[start..start + section.bytes.len()].copy_from_slice(&section.bytes);
        }
        Image { base, bytes }
    }
}
