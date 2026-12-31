use riscv_isa::{CompressedOp, Format, Inst, IsaConfig, Op};

use crate::program::SectionKind;
use crate::span::Span;
use crate::syntax::ast::Expr;

/// Where an item came from, for the listing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Origin {
    pub span: Span,
    pub pseudo: bool,
}

#[derive(Debug)]
pub(crate) struct Item {
    pub kind: ItemKind,
    pub origin: Origin,
}

#[derive(Debug)]
pub(crate) enum ItemKind {
    Inst(InstItem),
    Branch(BranchItem),
    Raw(RawItem),
    Data(DataItem),
    Zeros(u64),
    Align(AlignItem),
    Org(OrgItem),
}

/// An instruction whose size is fixed when it is parsed.
#[derive(Debug)]
pub(crate) struct InstItem {
    /// For a compressed width, the canonical expansion of that form.
    pub inst: Inst,
    pub width: Width,
    pub fixup: Option<Fixup>,
    pub cfg: IsaConfig,
    pub mnemonic: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Width {
    Full,
    Compressed(CompressedOp),
}

impl Width {
    pub const fn size(self) -> u64 {
        match self {
            Width::Full => 4,
            Width::Compressed(_) => 2,
        }
    }
}

/// How a deferred instruction operand turns into its field value. Names follow
/// the RISC-V ELF relocation each one stands for; `Imm` is a plain value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reloc {
    Imm,
    Hi20,
    Lo12I,
    Lo12S,
    PcrelHi20,
    PcrelLo12I,
    PcrelLo12S,
}

impl Reloc {
    pub const fn is_pcrel_hi(self) -> bool {
        matches!(self, Reloc::PcrelHi20)
    }
}

#[derive(Debug)]
pub(crate) struct Fixup {
    pub expr: Expr,
    pub reloc: Reloc,
    pub span: Span,
}

/// A branch or jump to a label, relaxed after layout.
#[derive(Debug)]
pub(crate) struct BranchItem {
    /// The 32-bit form: a B-type branch or `jal`. `imm` is filled in at output.
    pub inst: Inst,
    pub short: Option<CompressedOp>,
    pub stage: Stage,
    pub target: Expr,
    pub span: Span,
    pub cfg: IsaConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Stage {
    Short,
    Full,
    Long,
}

impl BranchItem {
    pub fn is_jump(&self) -> bool {
        self.inst.op == Op::Jal
    }

    pub fn max_stage(&self) -> Stage {
        if self.is_jump() {
            Stage::Full
        } else {
            Stage::Long
        }
    }

    pub fn size(&self) -> u64 {
        match self.stage {
            Stage::Short => 2,
            Stage::Full => 4,
            Stage::Long => 4 + self.long_branch().size(),
        }
    }

    /// Whether `offset` (from this item) is out of reach at the current stage.
    pub fn out_of_range(&self, offset: i64) -> bool {
        match (self.stage, self.is_jump()) {
            (Stage::Short, false) => !(-256..=254).contains(&offset),
            (Stage::Short, true) => !(-2048..=2046).contains(&offset),
            (Stage::Full, false) => !(-4096..=4095).contains(&offset),
            _ => false,
        }
    }

    /// The inverted branch emitted before the `jal` of a long branch, as LLVM's
    /// `expandLongCondBr` picks it.
    pub fn long_branch(&self) -> LongBranch {
        let Inst { rs1, rs2, op, .. } = self.inst;
        let prime = |r: u8| (8..=15).contains(&r);
        let eq_test = matches!(op, Op::Beq | Op::Bne);
        let rvc = self.cfg.supports(riscv_isa::Extension::C);
        let compressed_reg = match (eq_test && rvc, rs1, rs2) {
            (true, r, 0) if prime(r) => Some(r),
            (true, 0, r) if prime(r) => Some(r),
            _ => None,
        };
        let inverted = invert(op);
        match compressed_reg {
            Some(reg) => LongBranch::Compressed {
                cop: if op == Op::Bne {
                    CompressedOp::CBeqz
                } else {
                    CompressedOp::CBnez
                },
                inst: Inst {
                    rs1: reg,
                    rs2: 0,
                    imm: 6,
                    ..Inst::new(inverted)
                },
            },
            None => LongBranch::Full(Inst {
                rs1,
                rs2,
                imm: 8,
                ..Inst::new(inverted)
            }),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum LongBranch {
    Compressed { cop: CompressedOp, inst: Inst },
    Full(Inst),
}

impl LongBranch {
    pub fn size(self) -> u64 {
        match self {
            LongBranch::Compressed { .. } => 2,
            LongBranch::Full(_) => 4,
        }
    }
}

fn invert(op: Op) -> Op {
    match op {
        Op::Beq => Op::Bne,
        Op::Bne => Op::Beq,
        Op::Blt => Op::Bge,
        Op::Bge => Op::Blt,
        Op::Bltu => Op::Bgeu,
        Op::Bgeu => Op::Bltu,
        other => other,
    }
}

pub(crate) fn is_branch(op: Op) -> bool {
    matches!(op.def().format, Format::B { .. })
}

/// Bits emitted verbatim: `unimp`, HINT encodings and `.insn`.
#[derive(Debug)]
pub(crate) struct RawItem {
    pub bits: u32,
    pub size: u64,
    pub text: String,
    pub fixup: Option<RawFixup>,
}

/// A pc-relative `.insn b` / `.insn j` target.
#[derive(Debug)]
pub(crate) struct RawFixup {
    pub expr: Expr,
    pub span: Span,
    pub jump: bool,
}

#[derive(Debug, Default)]
pub(crate) struct DataItem {
    pub bytes: Vec<u8>,
    pub fixups: Vec<DataFixup>,
}

#[derive(Debug)]
pub(crate) struct DataFixup {
    pub offset: usize,
    pub width: u8,
    pub expr: Expr,
    pub span: Span,
}

#[derive(Debug)]
pub(crate) struct AlignItem {
    pub align: u64,
    pub fill: AlignFill,
    pub max_skip: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum AlignFill {
    /// Code alignment: LLVM's `writeNopData`.
    Nops {
        compressed: bool,
    },
    Value {
        value: u64,
        size: u8,
    },
}

impl AlignItem {
    pub fn padding(&self, offset: u64) -> u64 {
        let pad = offset.next_multiple_of(self.align) - offset;
        match self.max_skip {
            Some(max) if pad > max => 0,
            _ => pad,
        }
    }
}

#[derive(Debug)]
pub(crate) struct OrgItem {
    pub target: u64,
    pub fill: u8,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Flags {
    pub alloc: bool,
    pub write: bool,
    pub exec: bool,
    pub tls: bool,
    pub nobits: bool,
}

#[derive(Debug)]
pub(crate) struct InputSection {
    pub name: String,
    pub kind: SectionKind,
    pub flags: Flags,
    pub items: Vec<Item>,
    pub align: u64,
}

impl Item {
    pub fn size(&self, offset: u64) -> u64 {
        match &self.kind {
            ItemKind::Inst(inst) => inst.width.size(),
            ItemKind::Branch(branch) => branch.size(),
            ItemKind::Raw(raw) => raw.size,
            ItemKind::Data(data) => data.bytes.len() as u64,
            ItemKind::Zeros(len) => *len,
            ItemKind::Align(align) => align.padding(offset),
            ItemKind::Org(org) => org.target.saturating_sub(offset),
        }
    }
}
