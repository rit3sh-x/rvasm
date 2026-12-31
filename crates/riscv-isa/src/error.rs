use std::fmt;

use thiserror::Error;

use crate::extension::Extension;
use crate::operand::OperandKind;
use crate::xlen::Xlen;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseIsaError {
    #[error("ISA string `{0}` must start with rv32 or rv64 followed by i or g")]
    MissingBase(String),
    #[error("unsupported base `{0}`: expected i or g")]
    UnsupportedBase(String),
    #[error("unknown or unsupported extension `{0}`")]
    UnknownExtension(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown register `{0}`")]
pub struct ParseRegError(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseOperandError {
    #[error("unknown rounding mode `{0}`: expected rne, rtz, rdn, rup, rmm or dyn")]
    RoundingMode(String),
    #[error("invalid fence set `{0}`: expected 0 or a subset of `iorw` in that order")]
    Fence(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegField {
    Rd,
    Rs1,
    Rs2,
    Rs3,
}

impl fmt::Display for RegField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            RegField::Rd => "rd",
            RegField::Rs1 => "rs1",
            RegField::Rs2 => "rs2",
            RegField::Rs3 => "rs3",
        })
    }
}

/// Restriction a compressed form puts on a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegRequirement {
    Prime,
    NonZero,
    NotZeroOrSp,
    Exactly(u8),
    SameAsRd,
}

impl fmt::Display for RegRequirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegRequirement::Prime => f.write_str("one of x8..x15 (s0, s1, a0..a5) or f8..f15"),
            RegRequirement::NonZero => f.write_str("a register other than x0"),
            RegRequirement::NotZeroOrSp => f.write_str("a register other than x0 and sp"),
            RegRequirement::Exactly(n) => write!(f, "register {n}"),
            RegRequirement::SameAsRd => f.write_str("the same register as rd"),
        }
    }
}

/// The values an immediate may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImmRange {
    Interval {
        min: i64,
        max: i64,
        align: u32,
        nonzero: bool,
    },
    CLui,
}

impl ImmRange {
    pub const fn contains(&self, value: i64) -> bool {
        match *self {
            ImmRange::Interval {
                min,
                max,
                align,
                nonzero,
            } => {
                value >= min
                    && value <= max
                    && value % align as i64 == 0
                    && !(nonzero && value == 0)
            }
            ImmRange::CLui => matches!(value, 1..=31 | 0xfffe0..=0xfffff),
        }
    }
}

impl fmt::Display for ImmRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            ImmRange::Interval {
                min,
                max,
                align,
                nonzero,
            } => {
                let what = match (nonzero, align > 1) {
                    (false, false) => "an integer".to_owned(),
                    (true, false) => "a non-zero integer".to_owned(),
                    (false, true) => format!("a multiple of {align}"),
                    (true, true) => format!("a non-zero multiple of {align}"),
                };
                write!(f, "expected {what} in [{min}, {max}]")
            }
            ImmRange::CLui => f.write_str("expected an integer in [1, 31] or [1048544, 1048575]"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EncodeError {
    #[error("`{mnemonic}` requires the {extension} extension")]
    UnsupportedExtension {
        mnemonic: &'static str,
        extension: Extension,
    },
    #[error("`{mnemonic}` is only available on {required}")]
    WrongXlen {
        mnemonic: &'static str,
        required: Xlen,
    },
    #[error("immediate {value} is out of range for `{mnemonic}`: {range}")]
    ImmOutOfRange {
        mnemonic: &'static str,
        value: i64,
        range: ImmRange,
    },
    #[error("CSR address {value} is out of range for `{mnemonic}`: expected [0, 4095]")]
    CsrOutOfRange { mnemonic: &'static str, value: u16 },
    #[error("{field} index {value} is not a register")]
    InvalidRegister { field: RegField, value: u8 },
    #[error("`{mnemonic}` requires {field} to be {requirement}")]
    RegisterConstraint {
        mnemonic: &'static str,
        field: RegField,
        requirement: RegRequirement,
    },
    #[error("`{mnemonic}` does not use the {field} field")]
    UnusedField {
        mnemonic: &'static str,
        field: &'static str,
    },
    #[error("`{compressed}` expands to `{expected}`, not `{found}`")]
    OpMismatch {
        compressed: &'static str,
        expected: &'static str,
        found: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DecodeError {
    #[error("illegal instruction {bits:#x}")]
    Illegal { bits: u32 },
    #[error("`{mnemonic}` requires the {extension} extension")]
    UnsupportedExtension {
        mnemonic: &'static str,
        extension: Extension,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OperandError {
    #[error("`{mnemonic}` expects {expected} operand{}, found {found}", if *expected == "1" { "" } else { "s" })]
    Count {
        mnemonic: &'static str,
        expected: String,
        found: usize,
    },
    #[error("operand {position} of `{mnemonic}` must be {expected}, found {found}")]
    Kind {
        mnemonic: &'static str,
        position: usize,
        expected: OperandKind,
        found: &'static str,
    },
    #[error("`{mnemonic}` takes `(reg)` with no offset, found offset {offset}")]
    UnexpectedOffset { mnemonic: &'static str, offset: i64 },
}
