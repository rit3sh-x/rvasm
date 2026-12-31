//! Fixup resolution and output: section bytes, listing, symbols, stats.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use riscv_isa::{EncodeError, Inst, IsaConfig, Op, decode, encode, encode_compressed};

use super::Assembler;
use super::directive::{b_immediate, j_immediate};
use super::eval::{self, Env};
use super::inst::imm_error;
use super::item::{
    AlignFill, BranchItem, InstItem, Item, ItemKind, LongBranch, RawItem, Reloc, Stage, Width,
};
use super::layout::Placement;
use super::symbol::{self, SymDef, SymbolTable};
use crate::diagnostic::{Diagnostic, Diagnostics, ErrorKind};
use crate::program::{LineKind, ListingLine, Program, Section, Stats, Symbol, SymbolKind};
use crate::source::SourceMap;
use crate::span::Span;
use crate::syntax::ast::MAX_EXPR_DEPTH;

/// Final symbol values: every label has an address once layout is done.
/// Evaluating a `.set` value nests inside the evaluation that reached its
/// symbol, so the summed depth of the values being evaluated is bounded by
/// [`MAX_EXPR_DEPTH`], as one expression's depth is. That bound also caps
/// `evaluating`, the chain of `.set` symbols being evaluated, so a symbol
/// already in it is a genuine cycle.
struct Final<'a> {
    symbols: &'a SymbolTable,
    layout: &'a Placement,
    evaluating: RefCell<Vec<&'a str>>,
    nesting: Cell<usize>,
}

impl Env for Final<'_> {
    fn symbol(&self, name: &str, span: Span) -> Result<i64, Diagnostic> {
        let undefined = || {
            Diagnostic::error(span, symbol::undefined_message(name))
                .with_kind(ErrorKind::UndefinedSymbol)
        };
        let Some(entry) = self.symbols.get(name) else {
            return Err(undefined());
        };
        match &entry.def {
            None => Err(undefined()),
            Some(SymDef::Label { section, index }) => {
                Ok(self.layout.label_address(*section, *index) as i64)
            }
            Some(SymDef::Const(value)) => Ok(*value),
            Some(SymDef::Value(expr)) => {
                if self.evaluating.borrow().iter().any(|n| *n == entry.name) {
                    return Err(Diagnostic::error(
                        span,
                        format!("the definition of `{name}` refers to itself"),
                    )
                    .with_kind(ErrorKind::InvalidExpression));
                }
                let outer = self.nesting.get();
                let nesting = outer + expr.depth();
                if nesting > MAX_EXPR_DEPTH {
                    return Err(Diagnostic::error(
                        span,
                        format!(
                            "the definition of `{name}` is nested too deeply through other symbols (limit {MAX_EXPR_DEPTH})"
                        ),
                    )
                    .with_kind(ErrorKind::InvalidExpression));
                }
                self.evaluating.borrow_mut().push(&entry.name);
                self.nesting.set(nesting);
                let value = eval::eval(expr, self);
                self.nesting.set(outer);
                let _ = self.evaluating.borrow_mut().pop();
                value
            }
        }
    }
}

struct Output<'a> {
    env: Final<'a>,
    target: IsaConfig,
    map: SourceMap,
    diags: Diagnostics,
    /// `auipc` address to the pc-relative value its `%pcrel_hi` encodes, or
    /// `None` when that failed and was already reported.
    pcrel_hi: HashMap<u64, Option<i64>>,
    listing: Vec<ListingLine>,
    /// Name of the output section being emitted, for listing rows.
    section: String,
}

pub(super) fn emit(asm: Assembler<'_>, layout: Placement) -> Program {
    let Assembler {
        source,
        target,
        sections,
        symbols,
        attributes,
        diags,
        ..
    } = asm;
    let mut out = Output {
        env: Final {
            symbols: &symbols,
            layout: &layout,
            evaluating: RefCell::new(Vec::new()),
            nesting: Cell::new(0),
        },
        target,
        map: SourceMap::new("", source),
        diags,
        pcrel_hi: HashMap::new(),
        listing: Vec::new(),
        section: String::new(),
    };
    for (index, section) in sections.iter().enumerate() {
        for (item, offset) in section.items.iter().zip(&layout.offsets[index]) {
            if let ItemKind::Inst(InstItem {
                fixup: Some(fixup), ..
            }) = &item.kind
                && fixup.reloc.is_pcrel_hi()
            {
                let pc = layout.base[index] + offset;
                let value = match eval::eval(&fixup.expr, &out.env) {
                    Ok(target) => Some(target.wrapping_sub(pc as i64)),
                    Err(diagnostic) => {
                        out.diags.push(diagnostic);
                        None
                    }
                };
                let _ = out.pcrel_hi.insert(pc, value);
            }
        }
    }

    let mut program_sections = Vec::new();
    for output in layout.outputs.iter().filter(|o| o.alloc) {
        let mut bytes = Vec::new();
        out.section.clone_from(&output.name);
        for &input in &output.inputs {
            let section = &sections[input];
            let base = layout.base[input];
            let start = (base - output.address) as usize;
            if !output.nobits {
                bytes.resize(start, 0);
            }
            for (item, offset) in section.items.iter().zip(&layout.offsets[input]) {
                let address = base + offset;
                let size = item.size(*offset);
                let chunk = out.item(item, address, *offset, size, output.nobits);
                if !output.nobits {
                    bytes.extend_from_slice(&chunk);
                }
            }
        }
        if output.size == 0 {
            continue;
        }
        program_sections.push(Section {
            name: output.name.clone(),
            kind: output.kind,
            address: output.address,
            size: output.size,
            bytes: if output.nobits { Vec::new() } else { bytes },
            nobits: output.nobits,
            executable: output.exec,
            writable: output.write,
            align: output.align,
        });
    }

    let symbols_out = out.symbols();
    let entry = symbols
        .get("_start")
        .and_then(|s| match s.def {
            Some(SymDef::Label { section, index }) => Some(layout.label_address(section, index)),
            _ => None,
        })
        .unwrap_or_else(|| layout.outputs.first().map_or(0, |o| o.address));
    let mut stats = Stats::default();
    for line in &out.listing {
        if line.kind == LineKind::Instruction {
            stats.instructions += 1;
            stats.compressed += u64::from(line.size == 2);
        }
    }
    for section in &program_sections {
        if section.executable {
            stats.text_bytes += section.size;
        } else {
            stats.data_bytes += section.size;
        }
    }
    Program {
        target,
        sections: program_sections,
        symbols: symbols_out,
        listing: out.listing,
        entry,
        stats,
        attributes,
        diagnostics: out.diags,
    }
}

fn word_hex(bits: u32, size: u64) -> String {
    if size == 2 {
        format!("{:04x}", bits & 0xffff)
    } else {
        format!("{bits:08x}")
    }
}

fn data_hex(bytes: &[u8]) -> String {
    let shown: Vec<String> = bytes.iter().take(16).map(|b| format!("{b:02x}")).collect();
    let mut hex = shown.join(" ");
    if bytes.len() > 16 {
        hex.push_str(" ...");
    }
    hex
}

fn le(bits: u32, size: u64) -> Vec<u8> {
    bits.to_le_bytes()[..size as usize].to_vec()
}

/// LLVM's `RISCVAsmBackend::writeNopData`.
fn nops(count: u64, compressed: bool) -> Vec<(u32, u64, &'static str)> {
    let mut out = Vec::new();
    let mut count = count;
    if count % 2 == 1 {
        out.push((0, 1, ""));
        count -= 1;
    }
    if count % 4 == 2 {
        out.push(if compressed {
            (0x0001, 2, "c.nop")
        } else {
            (0, 2, "")
        });
        count -= 2;
    }
    while count >= 4 {
        out.push((0x0000_0013, 4, "addi zero, zero, 0"));
        count -= 4;
    }
    out
}

impl Output<'_> {
    fn row(
        &mut self,
        item: &Item,
        address: u64,
        size: u64,
        hex: String,
        disasm: String,
        kind: LineKind,
    ) {
        let position = self.map.position(item.origin.span.start);
        let source = self.map.line_text(position.line).trim().to_owned();
        self.listing.push(ListingLine {
            address,
            section: self.section.clone(),
            size,
            hex,
            disasm,
            line: position.line as u32,
            source,
            pseudo: item.origin.pseudo,
            kind,
        });
    }

    fn instruction(
        &mut self,
        item: &Item,
        address: u64,
        bits: u32,
        size: u64,
        disasm: String,
    ) -> Vec<u8> {
        self.row(
            item,
            address,
            size,
            word_hex(bits, size),
            disasm,
            LineKind::Instruction,
        );
        le(bits, size)
    }

    fn item(&mut self, item: &Item, address: u64, offset: u64, size: u64, nobits: bool) -> Vec<u8> {
        match &item.kind {
            ItemKind::Inst(inst) => self.inst(item, inst, address),
            ItemKind::Branch(branch) => self.branch(item, branch, address),
            ItemKind::Raw(raw) => self.raw(item, raw, address),
            ItemKind::Data(data) => {
                let mut bytes = data.bytes.clone();
                for fixup in &data.fixups {
                    let Ok(value) =
                        eval::eval(&fixup.expr, &self.env).map_err(|d| self.diags.push(d))
                    else {
                        continue;
                    };
                    let width = usize::from(fixup.width);
                    let bits = (width * 8) as u32;
                    let fits =
                        width == 8 || (value >= -(1i64 << (bits - 1)) && value < (1i64 << bits));
                    if !fits {
                        self.diags.push(
                            Diagnostic::error(
                                fixup.span,
                                format!("value {value:#x} does not fit in {width} bytes"),
                            )
                            .with_kind(ErrorKind::ImmediateOutOfRange),
                        );
                    }
                    bytes[fixup.offset..fixup.offset + width]
                        .copy_from_slice(&value.to_le_bytes()[..width]);
                }
                self.row(
                    item,
                    address,
                    size,
                    data_hex(&bytes),
                    String::new(),
                    LineKind::Data,
                );
                bytes
            }
            ItemKind::Zeros(len) => {
                let hex = if nobits {
                    String::new()
                } else {
                    data_hex(&vec![0; (*len).min(17) as usize])
                };
                self.row(item, address, *len, hex, String::new(), LineKind::Data);
                if nobits {
                    Vec::new()
                } else {
                    vec![0; *len as usize]
                }
            }
            ItemKind::Align(align) => match align.fill {
                AlignFill::Nops { compressed } if !nobits => {
                    let mut bytes = Vec::with_capacity(size as usize);
                    let mut at = address;
                    for (bits, len, text) in nops(size, compressed) {
                        let disasm = text.to_owned();
                        let hex = if text.is_empty() {
                            data_hex(&le(bits, len))
                        } else {
                            word_hex(bits, len)
                        };
                        self.row(item, at, len, hex, disasm, LineKind::Padding);
                        bytes.extend(le(bits, len));
                        at += len;
                    }
                    bytes
                }
                AlignFill::Value { value, size: unit } if !nobits => {
                    if !size.is_multiple_of(u64::from(unit)) {
                        self.diags.push(
                            Diagnostic::error(
                                item.origin.span,
                                format!("alignment needs {size} bytes of padding, which is not a multiple of the {unit}-byte fill value"),
                            )
                            .with_kind(ErrorKind::InvalidDirective),
                        );
                    }
                    let pattern = value.to_le_bytes();
                    let bytes: Vec<u8> = (0..size as usize)
                        .map(|i| pattern[i % usize::from(unit)])
                        .collect();
                    if size > 0 {
                        self.row(
                            item,
                            address,
                            size,
                            data_hex(&bytes),
                            String::new(),
                            LineKind::Padding,
                        );
                    }
                    bytes
                }
                _ => Vec::new(),
            },
            ItemKind::Org(org) => {
                if offset > org.target {
                    self.diags.push(
                        Diagnostic::error(
                            org.span,
                            "`.org` would move the location counter backwards",
                        )
                        .with_kind(ErrorKind::InvalidDirective),
                    );
                }
                let bytes = vec![org.fill; size as usize];
                if size > 0 && !nobits {
                    self.row(
                        item,
                        address,
                        size,
                        data_hex(&bytes),
                        String::new(),
                        LineKind::Padding,
                    );
                }
                if nobits { Vec::new() } else { bytes }
            }
        }
    }

    fn resolve(&mut self, item: &InstItem, address: u64) -> Option<i64> {
        let fixup = item.fixup.as_ref()?;
        let hi20 = |v: i64| ((v.wrapping_add(0x800)) >> 12) & 0xfffff;
        let lo12 = |v: i64| (v << 52) >> 52;
        let value = match fixup.reloc {
            Reloc::PcrelHi20 => {
                return self
                    .pcrel_hi
                    .get(&address)
                    .copied()
                    .flatten()
                    .map(hi20)
                    .or(Some(0));
            }
            Reloc::PcrelLo12I | Reloc::PcrelLo12S => {
                let label = eval::eval(&fixup.expr, &self.env)
                    .map_err(|d| self.diags.push(d))
                    .ok()?;
                return match self.pcrel_hi.get(&(label as u64)) {
                    Some(Some(value)) => Some(lo12(*value)),
                    Some(None) => Some(0),
                    None => {
                        self.diags.push(
                            Diagnostic::error(fixup.span, "`%pcrel_lo` must name a label on an instruction with `%pcrel_hi`")
                                .with_kind(ErrorKind::InvalidRelocation)
                                .with_help("write `1: auipc a0, %pcrel_hi(sym)` and then `addi a0, a0, %pcrel_lo(1b)`"),
                        );
                        Some(0)
                    }
                };
            }
            _ => eval::eval(&fixup.expr, &self.env)
                .map_err(|d| self.diags.push(d))
                .ok()?,
        };
        Some(match fixup.reloc {
            Reloc::Hi20 => hi20(value),
            Reloc::Lo12I | Reloc::Lo12S => lo12(value),
            _ => value,
        })
    }

    fn inst(&mut self, item: &Item, inst_item: &InstItem, address: u64) -> Vec<u8> {
        let mut inst = inst_item.inst;
        let size = inst_item.width.size();
        if inst_item.fixup.is_some() {
            match self.resolve(inst_item, address) {
                Some(value) => inst.imm = value,
                None => return vec![0; size as usize],
            }
        }
        let xlen = inst_item.cfg.xlen;
        let encoded = match inst_item.width {
            Width::Full => {
                encode(&inst, &inst_item.cfg).map(|bits| (bits, inst.display(xlen).to_string()))
            }
            Width::Compressed(cop) => encode_compressed(cop, &inst, &inst_item.cfg).map(|bits| {
                (
                    u32::from(bits),
                    inst.display_compressed(cop, xlen).to_string(),
                )
            }),
        };
        match encoded {
            Ok((bits, disasm)) => self.instruction(item, address, bits, size, disasm),
            Err(error) => {
                let span = inst_item
                    .fixup
                    .as_ref()
                    .map_or(inst_item.mnemonic, |f| f.span);
                self.diags.push(match error {
                    EncodeError::ImmOutOfRange {
                        value,
                        range,
                        mnemonic,
                    } => imm_error(span, value, &range, mnemonic),
                    other => Diagnostic::error(span, other.to_string())
                        .with_kind(ErrorKind::InvalidOperand),
                });
                vec![0; size as usize]
            }
        }
    }

    fn branch(&mut self, item: &Item, branch: &BranchItem, address: u64) -> Vec<u8> {
        let size = branch.size() as usize;
        let Ok(target) = eval::eval(&branch.target, &self.env).map_err(|d| self.diags.push(d))
        else {
            return vec![0; size];
        };
        let cfg = branch.cfg;
        let xlen = cfg.xlen;
        let offset = target.wrapping_sub(address as i64);
        let report = |this: &mut Self, error: EncodeError| {
            let diagnostic = match error {
                EncodeError::ImmOutOfRange {
                    value,
                    range,
                    mnemonic,
                } => {
                    let d = imm_error(branch.span, value, &range, mnemonic);
                    if d.kind == Some(ErrorKind::ImmediateOutOfRange) {
                        Diagnostic::error(
                            branch.span,
                            format!("target is out of range for `{mnemonic}`: offset {value}"),
                        )
                        .with_kind(ErrorKind::BranchOutOfRange)
                        .with_help(format!("{range}; use `call`/`tail`, or `jalr` through a register, to reach further"))
                    } else {
                        d
                    }
                }
                other => Diagnostic::error(branch.span, other.to_string())
                    .with_kind(ErrorKind::InvalidOperand),
            };
            this.diags.push(diagnostic);
        };
        match branch.stage {
            Stage::Short => {
                let cop = branch.short.unwrap_or(riscv_isa::CompressedOp::CJ);
                let inst = Inst {
                    imm: offset,
                    ..branch.inst
                };
                match encode_compressed(cop, &inst, &cfg) {
                    Ok(bits) => {
                        let disasm = inst.display_compressed(cop, xlen).to_string();
                        self.instruction(item, address, u32::from(bits), 2, disasm)
                    }
                    Err(error) => {
                        report(self, error);
                        vec![0; 2]
                    }
                }
            }
            Stage::Full => {
                let inst = Inst {
                    imm: offset,
                    ..branch.inst
                };
                match encode(&inst, &cfg) {
                    Ok(bits) => {
                        let disasm = inst.display(xlen).to_string();
                        self.instruction(item, address, bits, 4, disasm)
                    }
                    Err(error) => {
                        report(self, error);
                        vec![0; 4]
                    }
                }
            }
            Stage::Long => {
                let long = branch.long_branch();
                let (first, disasm) = match long {
                    LongBranch::Compressed { cop, inst } => (
                        encode_compressed(cop, &inst, &cfg).map(u32::from),
                        inst.display_compressed(cop, xlen).to_string(),
                    ),
                    LongBranch::Full(inst) => (encode(&inst, &cfg), inst.display(xlen).to_string()),
                };
                let first_size = long.size();
                let jal_address = address + first_size;
                let jal = Inst {
                    imm: target.wrapping_sub(jal_address as i64),
                    ..Inst::new(Op::Jal)
                };
                match (first, encode(&jal, &cfg)) {
                    (Ok(first), Ok(second)) => {
                        let mut bytes = self.instruction(item, address, first, first_size, disasm);
                        let jal_text = jal.display(xlen).to_string();
                        bytes.extend(self.instruction(item, jal_address, second, 4, jal_text));
                        bytes
                    }
                    (Err(error), _) | (_, Err(error)) => {
                        report(self, error);
                        vec![0; size]
                    }
                }
            }
        }
    }

    fn raw(&mut self, item: &Item, raw: &RawItem, address: u64) -> Vec<u8> {
        let mut bits = raw.bits;
        if let Some(fixup) = &raw.fixup {
            let Ok(target) = eval::eval(&fixup.expr, &self.env).map_err(|d| self.diags.push(d))
            else {
                return vec![0; raw.size as usize];
            };
            let offset = target.wrapping_sub(address as i64);
            let (min, max) = if fixup.jump {
                (-(1 << 20), (1 << 20) - 2)
            } else {
                (-4096, 4094)
            };
            if !(min..=max).contains(&offset) || offset % 2 != 0 {
                self.diags.push(
                    Diagnostic::error(
                        fixup.span,
                        format!("`.insn` target offset {offset} is out of range"),
                    )
                    .with_kind(ErrorKind::BranchOutOfRange)
                    .with_help(format!("expected a multiple of 2 in [{min}, {max}]")),
                );
            }
            bits |= if fixup.jump {
                j_immediate(offset)
            } else {
                b_immediate(offset)
            };
        }
        let disasm = if raw.text.is_empty() {
            decode(bits, &self.target)
                .map(|d| d.to_string())
                .unwrap_or_else(|_| format!(".insn {:#x}", bits))
        } else {
            raw.text.clone()
        };
        self.instruction(item, address, bits, raw.size, disasm)
    }

    fn symbols(&mut self) -> Vec<Symbol> {
        let layout = self.env.layout;
        let mut out = Vec::new();
        for entry in &self.env.symbols.entries {
            if entry.synthetic {
                continue;
            }
            let Some(def) = &entry.def else {
                continue;
            };
            let (value, section, kind) = match def {
                SymDef::Label { section, index } => (
                    layout.label_address(*section, *index),
                    Some(layout.outputs[layout.output_of[*section]].name.clone()),
                    SymbolKind::Label,
                ),
                SymDef::Const(value) => (*value as u64, None, SymbolKind::Constant),
                SymDef::Value(expr) => match eval::eval(expr, &self.env) {
                    Ok(value) => (value as u64, None, SymbolKind::Constant),
                    Err(_) => continue,
                },
            };
            out.push(Symbol {
                name: entry.name.clone(),
                value,
                section,
                binding: entry.binding,
                visibility: entry.visibility,
                kind,
            });
        }
        out
    }
}
