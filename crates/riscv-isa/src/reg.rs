use std::fmt;
use std::str::FromStr;

use crate::error::ParseRegError;

const X_ABI: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];

const F_ABI: [&str; 32] = [
    "ft0", "ft1", "ft2", "ft3", "ft4", "ft5", "ft6", "ft7", "fs0", "fs1", "fa0", "fa1", "fa2",
    "fa3", "fa4", "fa5", "fa6", "fa7", "fs2", "fs3", "fs4", "fs5", "fs6", "fs7", "fs8", "fs9",
    "fs10", "fs11", "ft8", "ft9", "ft10", "ft11",
];

fn parse_numbered(s: &str, prefix: char) -> Option<u8> {
    let digits = s.strip_prefix(prefix)?;
    if digits.is_empty() || (digits.len() > 1 && digits.starts_with('0')) {
        return None;
    }
    digits.parse::<u8>().ok().filter(|n| *n < 32)
}

/// An integer register `x0..=x31`. Displays with its ABI name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Reg(u8);

impl Reg {
    pub const ZERO: Reg = Reg(0);
    pub const RA: Reg = Reg(1);
    pub const SP: Reg = Reg(2);
    pub const GP: Reg = Reg(3);
    pub const TP: Reg = Reg(4);

    pub const fn new(index: u8) -> Option<Reg> {
        if index < 32 { Some(Reg(index)) } else { None }
    }

    pub const fn index(self) -> u8 {
        self.0
    }

    pub const fn abi_name(self) -> &'static str {
        X_ABI[self.0 as usize]
    }
}

impl FromStr for Reg {
    type Err = ParseRegError;

    /// Accepts `x0`..`x31`, ABI names, and `fp`. Case-sensitive, like LLVM.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "fp" {
            return Ok(Reg(8));
        }
        parse_numbered(s, 'x')
            .or_else(|| X_ABI.iter().position(|n| *n == s).map(|i| i as u8))
            .map(Reg)
            .ok_or_else(|| ParseRegError(s.to_owned()))
    }
}

impl fmt::Display for Reg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.abi_name())
    }
}

/// A floating-point register `f0..=f31`. Displays with its ABI name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FReg(u8);

impl FReg {
    pub const fn new(index: u8) -> Option<FReg> {
        if index < 32 { Some(FReg(index)) } else { None }
    }

    pub const fn index(self) -> u8 {
        self.0
    }

    pub const fn abi_name(self) -> &'static str {
        F_ABI[self.0 as usize]
    }
}

impl FromStr for FReg {
    type Err = ParseRegError;

    /// Accepts `f0`..`f31` and ABI names (`ft0`, `fs0`, `fa0`, ...).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_numbered(s, 'f')
            .or_else(|| F_ABI.iter().position(|n| *n == s).map(|i| i as u8))
            .map(FReg)
            .ok_or_else(|| ParseRegError(s.to_owned()))
    }
}

impl fmt::Display for FReg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.abi_name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_integer_registers() {
        let cases = [
            ("x0", 0),
            ("zero", 0),
            ("x10", 10),
            ("a0", 10),
            ("fp", 8),
            ("s0", 8),
            ("t6", 31),
            ("x31", 31),
        ];
        for (text, index) in cases {
            assert_eq!(text.parse::<Reg>().map(Reg::index), Ok(index), "{text}");
        }
        for text in ["x32", "x01", "a8", "f0", "", "X1"] {
            assert!(text.parse::<Reg>().is_err(), "{text}");
        }
    }

    #[test]
    fn parses_float_registers() {
        let cases = [
            ("f0", 0),
            ("ft0", 0),
            ("fs0", 8),
            ("fa0", 10),
            ("ft11", 31),
            ("f31", 31),
        ];
        for (text, index) in cases {
            assert_eq!(text.parse::<FReg>().map(FReg::index), Ok(index), "{text}");
        }
        assert!("f32".parse::<FReg>().is_err());
        assert!("a0".parse::<FReg>().is_err());
    }

    #[test]
    fn displays_abi_names() {
        assert_eq!(Reg(2).to_string(), "sp");
        assert_eq!(FReg(10).to_string(), "fa0");
    }
}
