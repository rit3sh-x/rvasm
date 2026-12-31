use std::fmt;
use std::str::FromStr;

use crate::error::{ParseOperandError, RegField};
use crate::reg::{FReg, Reg};

/// One operand position in an instruction's assembly syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperandKind {
    /// Integer destination register, `rd`.
    Rd,
    /// Integer source register, `rs1`.
    Rs1,
    /// Integer source register, `rs2`.
    Rs2,
    /// FP destination register, `rd`.
    FRd,
    /// FP source register, `rs1`.
    FRs1,
    /// FP source register, `rs2`.
    FRs2,
    /// FP source register, `rs3`.
    FRs3,
    /// Signed 12-bit immediate, `imm`.
    Imm12,
    /// Shift amount, `imm`: 0..=31 on RV32, 0..=63 on RV64.
    Shamt,
    /// Shift amount for `*W` shifts, `imm`: 0..=31.
    ShamtW,
    /// 20-bit upper immediate field, `imm`, written unsigned (`0..=1048575`).
    UImm20,
    /// Conditional-branch byte offset from this instruction's pc, `imm`.
    BranchOffset,
    /// `jal` byte offset from this instruction's pc, `imm`.
    JumpOffset,
    /// `offset(rs1)`: fills `imm` and `rs1`.
    MemOffset,
    /// `(rs1)` for AMO/LR/SC: fills `rs1`.
    MemNoOffset,
    /// CSR name or number, `csr`.
    Csr,
    /// 5-bit unsigned CSR immediate, `imm`.
    Zimm5,
    /// Fence predecessor set, `imm[7:4]`.
    FencePred,
    /// Fence successor set, `imm[3:0]`.
    FenceSucc,
    /// Optional rounding mode, `rm`; defaults to `dyn` and is always printed.
    OptionalRoundingMode,
    /// Optional rounding mode, `rm`; defaults to `rne` and is printed only when not `rne`.
    OptionalRoundingModeRne,
    /// Immediate of an explicit `c.*` instruction, `imm`; range depends on the form.
    CImm,
    /// `c.beqz`/`c.bnez` byte offset from this instruction's pc, `imm`.
    CBranchOffset,
    /// `c.j`/`c.jal` byte offset from this instruction's pc, `imm`.
    CJumpOffset,
}

impl OperandKind {
    pub const fn is_optional(self) -> bool {
        matches!(
            self,
            OperandKind::OptionalRoundingMode | OperandKind::OptionalRoundingModeRne
        )
    }

    pub const fn is_pc_relative(self) -> bool {
        matches!(
            self,
            OperandKind::BranchOffset
                | OperandKind::JumpOffset
                | OperandKind::CBranchOffset
                | OperandKind::CJumpOffset
        )
    }

    /// The register slot this operand fills, if any.
    pub const fn reg_field(self) -> Option<RegField> {
        use OperandKind::*;
        match self {
            Rd | FRd => Some(RegField::Rd),
            Rs1 | FRs1 | MemOffset | MemNoOffset => Some(RegField::Rs1),
            Rs2 | FRs2 => Some(RegField::Rs2),
            FRs3 => Some(RegField::Rs3),
            _ => None,
        }
    }

    pub(crate) const fn description(self) -> &'static str {
        use OperandKind::*;
        match self {
            Rd | Rs1 | Rs2 => "an integer register",
            FRd | FRs1 | FRs2 | FRs3 => "a floating-point register",
            Imm12 | Shamt | ShamtW | UImm20 | Zimm5 | CImm => "an immediate",
            BranchOffset | JumpOffset | CBranchOffset | CJumpOffset => "a branch target",
            MemOffset => "a memory operand `offset(reg)`",
            MemNoOffset => "a memory operand `(reg)`",
            Csr => "a CSR",
            FencePred | FenceSucc => "a fence set",
            OptionalRoundingMode | OptionalRoundingModeRne => "a rounding mode",
        }
    }
}

impl fmt::Display for OperandKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// A parsed operand handed to [`crate::MnemonicMatch::build`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operand {
    Reg(Reg),
    FReg(FReg),
    Imm(i64),
    Mem { offset: i64, base: Reg },
    Csr(u16),
    Fence(FenceSet),
    RoundingMode(RoundingMode),
}

impl Operand {
    pub(crate) const fn description(&self) -> &'static str {
        match self {
            Operand::Reg(_) => "an integer register",
            Operand::FReg(_) => "a floating-point register",
            Operand::Imm(_) => "an immediate",
            Operand::Mem { .. } => "a memory operand",
            Operand::Csr(_) => "a CSR",
            Operand::Fence(_) => "a fence set",
            Operand::RoundingMode(_) => "a rounding mode",
        }
    }
}

/// FP rounding mode (the `rm` field).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RoundingMode {
    Rne = 0,
    Rtz = 1,
    Rdn = 2,
    Rup = 3,
    Rmm = 4,
    #[default]
    Dyn = 7,
}

impl RoundingMode {
    pub const ALL: [RoundingMode; 6] = [
        RoundingMode::Rne,
        RoundingMode::Rtz,
        RoundingMode::Rdn,
        RoundingMode::Rup,
        RoundingMode::Rmm,
        RoundingMode::Dyn,
    ];

    /// Decodes the 3-bit field; `5` and `6` are reserved.
    pub const fn from_bits(bits: u32) -> Option<RoundingMode> {
        match bits {
            0 => Some(RoundingMode::Rne),
            1 => Some(RoundingMode::Rtz),
            2 => Some(RoundingMode::Rdn),
            3 => Some(RoundingMode::Rup),
            4 => Some(RoundingMode::Rmm),
            7 => Some(RoundingMode::Dyn),
            _ => None,
        }
    }

    pub const fn bits(self) -> u32 {
        self as u32
    }

    pub const fn name(self) -> &'static str {
        match self {
            RoundingMode::Rne => "rne",
            RoundingMode::Rtz => "rtz",
            RoundingMode::Rdn => "rdn",
            RoundingMode::Rup => "rup",
            RoundingMode::Rmm => "rmm",
            RoundingMode::Dyn => "dyn",
        }
    }
}

impl FromStr for RoundingMode {
    type Err = ParseOperandError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        RoundingMode::ALL
            .into_iter()
            .find(|rm| rm.name() == s)
            .ok_or_else(|| ParseOperandError::RoundingMode(s.to_owned()))
    }
}

impl fmt::Display for RoundingMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A fence ordering set: a subset of `i`, `o`, `r`, `w` (bits 3..0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FenceSet(u8);

impl FenceSet {
    pub const I: u8 = 0b1000;
    pub const O: u8 = 0b0100;
    pub const R: u8 = 0b0010;
    pub const W: u8 = 0b0001;
    pub const IORW: FenceSet = FenceSet(0b1111);
    pub const RW: FenceSet = FenceSet(0b0011);

    pub const fn new(bits: u8) -> Option<FenceSet> {
        if bits < 16 {
            Some(FenceSet(bits))
        } else {
            None
        }
    }

    pub const fn bits(self) -> u8 {
        self.0
    }
}

const FENCE_LETTERS: [(char, u8); 4] = [
    ('i', FenceSet::I),
    ('o', FenceSet::O),
    ('r', FenceSet::R),
    ('w', FenceSet::W),
];

impl FromStr for FenceSet {
    type Err = ParseOperandError;

    /// Accepts `0` or the letters `iorw` in that order, each at most once (`rw`, `io`, `iorw`).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "0" {
            return Ok(FenceSet(0));
        }
        let mut bits = 0;
        let mut letters = FENCE_LETTERS.iter();
        for ch in s.chars() {
            match letters.find(|(c, _)| *c == ch) {
                Some((_, bit)) => bits |= bit,
                None => return Err(ParseOperandError::Fence(s.to_owned())),
            }
        }
        if bits == 0 {
            return Err(ParseOperandError::Fence(s.to_owned()));
        }
        Ok(FenceSet(bits))
    }
}

impl fmt::Display for FenceSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            return f.write_str("0");
        }
        for (ch, bit) in FENCE_LETTERS {
            if self.0 & bit != 0 {
                write!(f, "{ch}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_sets_round_trip() {
        for bits in 0..16 {
            let set = FenceSet(bits);
            assert_eq!(set.to_string().parse::<FenceSet>(), Ok(set));
        }
        for bad in ["", "wr", "iiorw", "x", "rw0"] {
            assert!(bad.parse::<FenceSet>().is_err(), "{bad}");
        }
    }

    #[test]
    fn rounding_modes_round_trip() {
        for rm in RoundingMode::ALL {
            assert_eq!(rm.name().parse::<RoundingMode>(), Ok(rm));
            assert_eq!(RoundingMode::from_bits(rm.bits()), Some(rm));
        }
        assert_eq!(RoundingMode::from_bits(5), None);
    }
}
