use std::fmt;

/// Base integer register width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Xlen {
    Rv32,
    Rv64,
}

impl Xlen {
    pub const fn bits(self) -> u32 {
        match self {
            Xlen::Rv32 => 32,
            Xlen::Rv64 => 64,
        }
    }

    /// Width in bits of a full-XLEN shift amount.
    pub const fn shamt_bits(self) -> u32 {
        match self {
            Xlen::Rv32 => 5,
            Xlen::Rv64 => 6,
        }
    }
}

impl fmt::Display for Xlen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RV{}", self.bits())
    }
}

/// Which base widths an instruction exists on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum XlenReq {
    Any,
    Rv32Only,
    Rv64Only,
}

impl XlenReq {
    pub const fn allows(self, xlen: Xlen) -> bool {
        matches!(
            (self, xlen),
            (XlenReq::Any, _) | (XlenReq::Rv32Only, Xlen::Rv32) | (XlenReq::Rv64Only, Xlen::Rv64)
        )
    }

    pub const fn required(self) -> Option<Xlen> {
        match self {
            XlenReq::Any => None,
            XlenReq::Rv32Only => Some(Xlen::Rv32),
            XlenReq::Rv64Only => Some(Xlen::Rv64),
        }
    }
}
