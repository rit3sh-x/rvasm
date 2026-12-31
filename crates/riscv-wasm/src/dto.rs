//! The JS-facing shapes and the conversions that produce them.

use riscv_asm::{Program, SourceMap, Span};
use riscv_isa::{Extension, FReg, IsaConfig, OperandKind, Reg, Xlen, csr};
use serde::{Deserialize, Serialize};
use tsify::Tsify;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "lowercase")]
#[tsify(missing_as_null)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct TargetInfo {
    pub id: String,
    pub label: String,
    #[tsify(type = "32 | 64")]
    pub xlen: u32,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct SourceRange {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct DiagnosticLabel {
    pub message: String,
    pub range: SourceRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub range: SourceRange,
    pub labels: Vec<DiagnosticLabel>,
    pub help: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "lowercase")]
#[tsify(missing_as_null)]
pub enum SectionKind {
    Text,
    Data,
    Bss,
    Tdata,
    Tbss,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct SectionInfo {
    pub name: String,
    pub kind: SectionKind,
    pub address: f64,
    pub size: f64,
    #[serde(with = "serde_bytes")]
    #[tsify(type = "Uint8Array")]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "lowercase")]
#[tsify(missing_as_null)]
pub enum Binding {
    Local,
    Global,
    Weak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "lowercase")]
#[tsify(missing_as_null)]
pub enum Visibility {
    Default,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "lowercase")]
#[tsify(missing_as_null)]
pub enum SymbolKind {
    Label,
    Constant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct SymbolInfo {
    pub name: String,
    pub value: String,
    pub section: Option<String>,
    pub binding: Binding,
    pub visibility: Visibility,
    pub kind: SymbolKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "lowercase")]
#[tsify(missing_as_null)]
pub enum LineKind {
    Instruction,
    Data,
    Padding,
}

#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct ListingLine {
    pub address: f64,
    pub section: String,
    pub size: f64,
    pub hex: String,
    pub disasm: String,
    pub line: u32,
    pub source: String,
    pub pseudo: bool,
    pub kind: LineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct AssembleStats {
    pub instructions: u64,
    pub compressed: u64,
    pub text_bytes: u64,
    pub data_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct AssembleResult {
    pub ok: bool,
    pub target: String,
    pub diagnostics: Vec<Diagnostic>,
    pub sections: Vec<SectionInfo>,
    pub symbols: Vec<SymbolInfo>,
    pub listing: Vec<ListingLine>,
    pub entry: f64,
    pub stats: AssembleStats,
}

/// Thrown by `Simulator.create` when the source does not assemble.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct CreateError {
    pub diagnostics: Vec<Diagnostic>,
}

/// Thrown by `buildElf` when no executable can be written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct BuildError {
    pub message: String,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "UPPERCASE")]
#[tsify(missing_as_null)]
pub enum StageName {
    If,
    Id,
    Ex,
    Mem,
    Wb,
}

#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct StageSlot {
    pub stage: StageName,
    pub pc: Option<f64>,
    pub disasm: String,
    pub bubble: bool,
    pub stalled: bool,
    pub flushed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct ForwardPath {
    pub from: StageName,
    pub to: StageName,
    pub register: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[tsify(missing_as_null)]
pub enum BranchPrediction {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "static-not-taken")]
    StaticNotTaken,
    #[serde(rename = "1-bit")]
    OneBit,
    #[serde(rename = "2-bit")]
    TwoBit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct SimConfig {
    pub pipeline: bool,
    pub forwarding: bool,
    pub branch_prediction: BranchPrediction,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct SimStats {
    pub cycles: u64,
    pub instructions_retired: u64,
    pub cpi: f64,
    pub stalls: u64,
    pub data_hazards: u64,
    pub control_hazards: u64,
    pub flushes: u64,
    pub branches: u64,
    pub mispredictions: u64,
    pub prediction_accuracy: f64,
    pub loads: u64,
    pub stores: u64,
    pub alu: u64,
    pub control_flow: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct SimSnapshot {
    pub pc: f64,
    pub cycle: u64,
    pub halted: bool,
    pub exit_code: Option<f64>,
    /// `"exit"`, `"ebreak"`, `"end of text"` or `"fault: ..."`.
    pub halt_reason: Option<String>,
    /// 32 `0x`-prefixed values, XLEN/4 digits.
    pub registers: Vec<String>,
    /// 32 `0x`-prefixed values, FLEN/4 digits, when F is enabled.
    pub fregisters: Option<Vec<String>>,
    /// IF, ID, EX, MEM, WB.
    pub pipeline: Vec<StageSlot>,
    pub forwards: Vec<ForwardPath>,
    pub events: Vec<String>,
    pub stats: SimStats,
    pub console: String,
}

/// An instruction mnemonic the target accepts, with its operand syntax (`"rd, rs1, imm"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct MnemonicInfo {
    pub name: String,
    pub extension: String,
    pub operands: String,
}

/// What the editor needs to highlight and complete source for one target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Tsify)]
#[serde(rename_all = "camelCase")]
#[tsify(missing_as_null)]
pub struct Vocabulary {
    pub mnemonics: Vec<MnemonicInfo>,
    pub integer_registers: Vec<String>,
    pub float_registers: Vec<String>,
    pub register_names: Vec<String>,
    pub csrs: Vec<String>,
    pub pseudos: Vec<String>,
    pub directives: Vec<String>,
    pub option_args: Vec<String>,
    pub reloc_operators: Vec<String>,
}

pub(crate) fn target_info(id: &str, isa: &IsaConfig) -> TargetInfo {
    let mut parts = id.split('_');
    let base = parts.next().unwrap_or_default().to_ascii_uppercase();
    let label = std::iter::once(base)
        .chain(parts.map(capitalize))
        .collect::<Vec<_>>()
        .join("_");
    TargetInfo {
        id: id.to_owned(),
        label,
        xlen: isa.xlen.bits(),
        extensions: isa
            .extensions
            .iter()
            .map(|e| capitalize(e.name()))
            .collect(),
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

fn range(map: &SourceMap, span: Span) -> SourceRange {
    let r = map.range(span);
    SourceRange {
        line: r.start.line,
        column: r.start.column,
        end_line: r.end.line,
        end_column: r.end.column,
    }
}

pub(crate) fn diagnostic(map: &SourceMap, d: &riscv_asm::Diagnostic) -> Diagnostic {
    Diagnostic {
        severity: match d.severity {
            riscv_asm::Severity::Error => Severity::Error,
            riscv_asm::Severity::Warning => Severity::Warning,
            riscv_asm::Severity::Note => Severity::Note,
        },
        message: d.message.clone(),
        range: range(map, d.span),
        labels: d
            .labels
            .iter()
            .map(|l| DiagnosticLabel {
                message: l.message.clone(),
                range: range(map, l.span),
            })
            .collect(),
        help: d.help.clone(),
    }
}

pub(crate) fn diagnostics(source: &str, program: &Program) -> Vec<Diagnostic> {
    let map = SourceMap::new("", source);
    program
        .diagnostics
        .iter()
        .map(|d| diagnostic(&map, d))
        .collect()
}

fn xlen_hex(xlen: Xlen, value: u64) -> String {
    match xlen {
        Xlen::Rv32 => format!("{:#010x}", value as u32),
        Xlen::Rv64 => format!("{value:#018x}"),
    }
}

pub(crate) fn assemble_result(target: &str, source: &str, program: &Program) -> AssembleResult {
    let xlen = program.target.xlen;
    AssembleResult {
        ok: program.is_ok(),
        target: target.to_owned(),
        diagnostics: diagnostics(source, program),
        sections: program
            .sections
            .iter()
            .map(|s| SectionInfo {
                name: s.name.clone(),
                kind: match s.kind {
                    riscv_asm::SectionKind::Text => SectionKind::Text,
                    riscv_asm::SectionKind::Data => SectionKind::Data,
                    riscv_asm::SectionKind::Bss => SectionKind::Bss,
                    riscv_asm::SectionKind::TData => SectionKind::Tdata,
                    riscv_asm::SectionKind::TBss => SectionKind::Tbss,
                    riscv_asm::SectionKind::Other => SectionKind::Other,
                },
                address: s.address as f64,
                size: s.size as f64,
                bytes: s.bytes.clone(),
            })
            .collect(),
        symbols: program
            .symbols
            .iter()
            .map(|s| SymbolInfo {
                name: s.name.clone(),
                value: xlen_hex(xlen, s.value),
                section: s.section.clone(),
                binding: match s.binding {
                    riscv_asm::Binding::Local => Binding::Local,
                    riscv_asm::Binding::Global => Binding::Global,
                    riscv_asm::Binding::Weak => Binding::Weak,
                },
                visibility: match s.visibility {
                    riscv_asm::Visibility::Default => Visibility::Default,
                    riscv_asm::Visibility::Hidden => Visibility::Hidden,
                },
                kind: match s.kind {
                    riscv_asm::SymbolKind::Label => SymbolKind::Label,
                    riscv_asm::SymbolKind::Constant => SymbolKind::Constant,
                },
            })
            .collect(),
        listing: program
            .listing
            .iter()
            .map(|l| ListingLine {
                address: l.address as f64,
                section: l.section.clone(),
                size: l.size as f64,
                hex: l.hex.clone(),
                disasm: l.disasm.clone(),
                line: l.line,
                source: l.source.clone(),
                pseudo: l.pseudo,
                kind: match l.kind {
                    riscv_asm::LineKind::Instruction => LineKind::Instruction,
                    riscv_asm::LineKind::Data => LineKind::Data,
                    riscv_asm::LineKind::Padding => LineKind::Padding,
                },
            })
            .collect(),
        entry: program.entry as f64,
        stats: AssembleStats {
            instructions: program.stats.instructions,
            compressed: program.stats.compressed,
            text_bytes: program.stats.text_bytes,
            data_bytes: program.stats.data_bytes,
        },
    }
}

impl From<BranchPrediction> for riscv_sim::BranchPredictor {
    fn from(p: BranchPrediction) -> Self {
        match p {
            BranchPrediction::None => riscv_sim::BranchPredictor::None,
            BranchPrediction::StaticNotTaken => riscv_sim::BranchPredictor::StaticNotTaken,
            BranchPrediction::OneBit => riscv_sim::BranchPredictor::OneBit,
            BranchPrediction::TwoBit => riscv_sim::BranchPredictor::TwoBit,
        }
    }
}

impl From<SimConfig> for riscv_sim::SimConfig {
    fn from(c: SimConfig) -> Self {
        riscv_sim::SimConfig {
            pipeline: c.pipeline,
            forwarding: c.forwarding,
            branch_prediction: c.branch_prediction.into(),
        }
    }
}

fn stage(s: riscv_sim::StageName) -> StageName {
    match s {
        riscv_sim::StageName::If => StageName::If,
        riscv_sim::StageName::Id => StageName::Id,
        riscv_sim::StageName::Ex => StageName::Ex,
        riscv_sim::StageName::Mem => StageName::Mem,
        riscv_sim::StageName::Wb => StageName::Wb,
    }
}

pub(crate) fn snapshot(s: &riscv_sim::SimSnapshot) -> SimSnapshot {
    let st = &s.stats;
    SimSnapshot {
        pc: s.pc as f64,
        cycle: s.cycle,
        halted: s.halted,
        exit_code: s.exit_code.map(|c| c as f64),
        halt_reason: s.halt_reason.as_ref().map(ToString::to_string),
        registers: s.register_hex(),
        fregisters: s.fregister_hex(),
        pipeline: s
            .pipeline
            .iter()
            .map(|slot| StageSlot {
                stage: stage(slot.stage),
                pc: slot.pc.map(|pc| pc as f64),
                disasm: slot.disasm.clone(),
                bubble: slot.bubble,
                stalled: slot.stalled,
                flushed: slot.flushed,
            })
            .collect(),
        forwards: s
            .forwards
            .iter()
            .map(|f| ForwardPath {
                from: stage(f.from),
                to: stage(f.to),
                register: f.register.clone(),
            })
            .collect(),
        events: s.events.clone(),
        stats: SimStats {
            cycles: st.cycles,
            instructions_retired: st.instructions_retired,
            cpi: st.cpi,
            stalls: st.stalls,
            data_hazards: st.data_hazards,
            control_hazards: st.control_hazards,
            flushes: st.flushes,
            branches: st.branches,
            mispredictions: st.mispredictions,
            prediction_accuracy: st.prediction_accuracy,
            loads: st.loads,
            stores: st.stores,
            alu: st.alu,
            control_flow: st.control_flow,
        },
        console: s.console.clone(),
    }
}

fn operand_syntax(kind: OperandKind) -> &'static str {
    match kind {
        OperandKind::Rd | OperandKind::FRd => "rd",
        OperandKind::Rs1 | OperandKind::FRs1 => "rs1",
        OperandKind::Rs2 | OperandKind::FRs2 => "rs2",
        OperandKind::FRs3 => "rs3",
        OperandKind::Imm12
        | OperandKind::Shamt
        | OperandKind::ShamtW
        | OperandKind::UImm20
        | OperandKind::Zimm5
        | OperandKind::CImm => "imm",
        OperandKind::BranchOffset
        | OperandKind::JumpOffset
        | OperandKind::CBranchOffset
        | OperandKind::CJumpOffset => "label",
        OperandKind::MemOffset => "offset(rs1)",
        OperandKind::MemNoOffset => "(rs1)",
        OperandKind::Csr => "csr",
        OperandKind::FencePred => "pred",
        OperandKind::FenceSucc => "succ",
        OperandKind::OptionalRoundingMode | OperandKind::OptionalRoundingModeRne => "[rm]",
    }
}

fn operands(syntax: &[OperandKind]) -> String {
    syntax
        .iter()
        .map(|k| operand_syntax(*k))
        .collect::<Vec<_>>()
        .join(", ")
}

fn extension_label(ext: Extension) -> String {
    if ext.is_single_letter() {
        ext.name().to_ascii_uppercase()
    } else {
        capitalize(ext.name())
    }
}

pub(crate) fn vocabulary(isa: &IsaConfig) -> Vocabulary {
    let base = riscv_isa::table()
        .iter()
        .filter(|d| isa.supports(d.extension) && d.xlen.allows(isa.xlen))
        .map(|d| MnemonicInfo {
            name: d.mnemonic.to_owned(),
            extension: extension_label(d.extension),
            operands: operands(d.syntax),
        });
    let compressed = riscv_isa::compressed_table()
        .iter()
        .filter(|d| d.extensions.iter().all(|e| isa.supports(*e)) && d.xlen.allows(isa.xlen))
        .map(|d| MnemonicInfo {
            name: d.mnemonic.to_owned(),
            extension: extension_label(Extension::C),
            operands: operands(d.syntax),
        });
    let mut mnemonics: Vec<MnemonicInfo> = Vec::new();
    for m in base.chain(compressed) {
        if !mnemonics.iter().any(|seen| seen.name == m.name) {
            mnemonics.push(m);
        }
    }

    let regs = || (0..32u8).filter_map(Reg::new);
    let fregs = || (0..32u8).filter_map(FReg::new);
    let integer_registers: Vec<String> = regs().map(|r| r.abi_name().to_owned()).collect();
    let float_registers: Vec<String> = fregs().map(|r| r.abi_name().to_owned()).collect();
    let mut register_names: Vec<String> = regs()
        .map(|r| format!("x{}", r.index()))
        .chain(integer_registers.iter().cloned())
        .chain(["fp".to_owned()])
        .chain(fregs().map(|r| format!("f{}", r.index())))
        .chain(float_registers.iter().cloned())
        .collect();
    register_names.retain(|name| name.parse::<Reg>().is_ok() || name.parse::<FReg>().is_ok());

    let words = |list: Vec<&str>| list.into_iter().map(str::to_owned).collect();
    let syntax = riscv_asm::syntax_vocabulary(isa);
    Vocabulary {
        mnemonics,
        integer_registers,
        float_registers,
        register_names,
        csrs: (0..=0xfffu16)
            .filter_map(|addr| csr::name_for(addr, isa.xlen))
            .map(str::to_owned)
            .collect(),
        pseudos: words(syntax.pseudos),
        directives: words(syntax.directives),
        option_args: words(syntax.option_args),
        reloc_operators: syntax
            .reloc_operators
            .iter()
            .map(|name| format!("%{name}"))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assembled(source: &str, isa: IsaConfig) -> AssembleResult {
        assemble_result("t", source, &riscv_asm::assemble(source, &isa))
    }

    #[test]
    fn diagnostic_ranges_are_one_based_utf16() {
        let source = "# é😀\n  addx a0, a1, a2\n";
        let r = assembled(source, IsaConfig::RV32I);
        assert!(!r.ok);
        let d = &r.diagnostics[0];
        assert_eq!(d.severity, Severity::Error);
        assert_eq!((d.range.line, d.range.column), (2, 3));
        assert_eq!((d.range.end_line, d.range.end_column), (2, 7));

        let r = assembled(
            "x: .word 1\n/* 😀 */ beq a0, a1, nowhere\n",
            IsaConfig::RV32I,
        );
        let d = &r.diagnostics[0];
        assert_eq!((d.range.line, d.range.column), (2, 22));
    }

    #[test]
    fn symbol_and_register_values_use_xlen_width() {
        let source = ".equ neg, -1\n_start: li a0, -1\n ebreak\n";
        let r32 = assembled(source, IsaConfig::RV32I);
        let r64 = assembled(source, IsaConfig::RV64I);
        let value = |r: &AssembleResult, name: &str| {
            r.symbols
                .iter()
                .find(|s| s.name == name)
                .map(|s| s.value.clone())
        };
        assert_eq!(value(&r32, "neg").as_deref(), Some("0xffffffff"));
        assert_eq!(value(&r64, "neg").as_deref(), Some("0xffffffffffffffff"));
        assert_eq!(value(&r32, "_start").as_deref(), Some("0x00000000"));
        assert_eq!(value(&r64, "_start").as_deref(), Some("0x0000000000000000"));
        let constant = r32.symbols.iter().find(|s| s.name == "neg");
        assert_eq!(
            constant.map(|s| (s.kind, s.section.clone())),
            Some((SymbolKind::Constant, None))
        );

        let program = riscv_asm::assemble(source, &IsaConfig::RV64I);
        let image = riscv_sim::LoadImage::from_program(&program).expect("assembles");
        let mut sim = riscv_sim::Simulator::new(image, riscv_sim::SimConfig::default());
        let _ = sim.run(100);
        let snap = snapshot(&sim.snapshot());
        assert_eq!(snap.registers[10], "0xffffffffffffffff");
        assert_eq!(snap.registers[0], "0x0000000000000000");
        assert_eq!(snap.halt_reason.as_deref(), Some("ebreak"));
        assert_eq!(snap.exit_code, None);
        assert!(snap.fregisters.is_none());
    }

    #[test]
    fn sections_and_listing_follow_the_program() {
        let r = assembled(
            "_start: addi a0, a0, 1\n beq a0, a1, _start\n.data\nmsg: .byte 1, 2\n.bss\nbuf: .zero 8\n",
            IsaConfig::RV32I,
        );
        assert!(r.ok);
        let kinds: Vec<_> = r
            .sections
            .iter()
            .map(|s| (s.name.as_str(), s.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                (".text", SectionKind::Text),
                (".data", SectionKind::Data),
                (".bss", SectionKind::Bss)
            ]
        );
        assert_eq!(r.sections[1].address, f64::from(0x1000_0000u32));
        assert_eq!(r.sections[1].bytes, [1, 2]);
        assert!(r.sections[2].bytes.is_empty());
        assert_eq!(r.sections[2].size, 8.0);
        assert_eq!(r.listing[0].hex, "00150513");
        assert_eq!(r.listing[1].line, 2);
        assert_eq!(r.listing[1].source, "beq a0, a1, _start");
        assert_eq!(r.stats.instructions, 2);
        assert_eq!(r.listing[0].kind, LineKind::Instruction);
        assert_eq!(r.listing[2].kind, LineKind::Data);

        let padded = assembled("nop\n.balign 16\nnop\n", IsaConfig::RV32I);
        let kinds: Vec<_> = padded.listing.iter().map(|l| l.kind).collect();
        assert_eq!(kinds[0], LineKind::Instruction);
        assert!(
            kinds[1..kinds.len() - 1]
                .iter()
                .all(|k| *k == LineKind::Padding)
        );
        assert_eq!(kinds.last(), Some(&LineKind::Instruction));
    }

    #[test]
    fn snapshot_reports_exit_and_pipeline_order() {
        let program = riscv_asm::assemble("li a0, 7\nli a7, 93\necall\n", &IsaConfig::RV32I);
        let image = riscv_sim::LoadImage::from_program(&program).expect("assembles");
        let config = SimConfig {
            pipeline: true,
            forwarding: false,
            branch_prediction: BranchPrediction::TwoBit,
        };
        let mut sim = riscv_sim::Simulator::new(image, config.into());
        sim.step();
        let first = snapshot(&sim.snapshot());
        let stages: Vec<_> = first.pipeline.iter().map(|s| s.stage).collect();
        assert_eq!(
            stages,
            [
                StageName::If,
                StageName::Id,
                StageName::Ex,
                StageName::Mem,
                StageName::Wb
            ]
        );
        assert_eq!(first.pipeline[0].pc, Some(0.0));
        assert_eq!(first.pipeline[4].pc, None);
        let _ = sim.run(100);
        let last = snapshot(&sim.snapshot());
        assert!(last.halted);
        assert_eq!(last.exit_code, Some(7.0));
        assert_eq!(last.halt_reason.as_deref(), Some("exit"));
        assert_eq!(last.registers[10], "0x00000007");
    }

    #[test]
    fn targets_and_vocabulary() {
        let info = target_info("rv32imc_zbb", &"rv32imc_zbb".parse().expect("valid"));
        assert_eq!(info.label, "RV32IMC_Zbb");
        assert_eq!(info.xlen, 32);
        assert_eq!(info.extensions, ["I", "M", "C", "Zbb"]);

        let rv32 = vocabulary(&IsaConfig::RV32I);
        let rv64 = vocabulary(&IsaConfig::RV64GC);
        let has = |v: &Vocabulary, m: &str| v.mnemonics.iter().any(|x| x.name == m);
        assert!(
            has(&rv32, "addi") && !has(&rv32, "mul") && !has(&rv32, "ld") && !has(&rv32, "c.addi")
        );
        assert!(
            has(&rv64, "ld")
                && has(&rv64, "fadd.d")
                && has(&rv64, "c.addi")
                && !has(&rv64, "c.jal")
        );
        let addi = rv32
            .mnemonics
            .iter()
            .find(|m| m.name == "addi")
            .expect("addi");
        assert_eq!(
            (addi.extension.as_str(), addi.operands.as_str()),
            ("I", "rd, rs1, imm")
        );
        assert_eq!(rv32.integer_registers[10], "a0");
        assert_eq!(rv32.float_registers[10], "fa0");
        for name in ["x0", "zero", "fp", "s0", "f31", "ft11"] {
            assert!(rv32.register_names.iter().any(|n| n == name), "{name}");
        }
        assert!(rv32.csrs.iter().any(|c| c == "cycleh"));
        assert!(!rv64.csrs.iter().any(|c| c == "cycleh"));
        let listed = |list: &[String], word: &str| list.iter().any(|w| w == word);
        assert!(!listed(&rv32.pseudos, "sext.w") && listed(&rv64.pseudos, "sext.w"));
        assert!(listed(&rv32.directives, ".word") && listed(&rv32.option_args, "rvc"));
        assert_eq!(
            rv32.reloc_operators,
            ["%hi", "%lo", "%pcrel_hi", "%pcrel_lo"]
        );
    }
}
