//! Field placement shared by every 32-bit and 16-bit encoding.
//!
//! An encoding is a template word plus a list of [`Slot`]s that say where each [`Inst`] field
//! lives. Encode, decode and the decode mask all derive from that list.

use crate::error::{EncodeError, ImmRange, RegField, RegRequirement};
use crate::inst::Inst;
use crate::operand::RoundingMode;
use crate::table::Op;
use crate::xlen::Xlen;

/// `imm[hi:lo]` lives at instruction bits `[at + hi - lo : at]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seg {
    pub at: u8,
    pub hi: u8,
    pub lo: u8,
}

const fn seg(at: u8, hi: u8, lo: u8) -> Seg {
    Seg { at, hi, lo }
}

#[derive(Debug)]
pub(crate) struct ImmSpec {
    pub segs: &'static [Seg],
    pub signed: bool,
    /// log2 of the required alignment.
    pub align: u8,
    pub nonzero: bool,
    /// Top bit is capped at `xlen.shamt_bits() - 1`.
    pub xlen_shamt: bool,
    /// The value is a 20-bit `lui` field whose sign-extended form is what gets encoded (`c.lui`).
    pub lui: bool,
}

const fn spec(segs: &'static [Seg], signed: bool, align: u8) -> ImmSpec {
    ImmSpec {
        segs,
        signed,
        align,
        nonzero: false,
        xlen_shamt: false,
        lui: false,
    }
}

const fn nonzero(mut s: ImmSpec) -> ImmSpec {
    s.nonzero = true;
    s
}

pub(crate) static I_IMM: ImmSpec = spec(&[seg(20, 11, 0)], true, 0);
pub(crate) static S_IMM: ImmSpec = spec(&[seg(25, 11, 5), seg(7, 4, 0)], true, 0);
pub(crate) static B_IMM: ImmSpec = spec(
    &[
        seg(31, 12, 12),
        seg(25, 10, 5),
        seg(8, 4, 1),
        seg(7, 11, 11),
    ],
    true,
    1,
);
pub(crate) static U_IMM: ImmSpec = spec(&[seg(12, 19, 0)], false, 0);
pub(crate) static J_IMM: ImmSpec = spec(
    &[
        seg(31, 20, 20),
        seg(21, 10, 1),
        seg(20, 11, 11),
        seg(12, 19, 12),
    ],
    true,
    1,
);
pub(crate) static SHAMT: ImmSpec = ImmSpec {
    xlen_shamt: true,
    ..spec(&[seg(20, 5, 0)], false, 0)
};
pub(crate) static SHAMT_W: ImmSpec = spec(&[seg(20, 4, 0)], false, 0);
pub(crate) static ZIMM: ImmSpec = spec(&[seg(15, 4, 0)], false, 0);
pub(crate) static FENCE: ImmSpec = spec(&[seg(20, 7, 0)], false, 0);

pub(crate) static C_SIMM6: ImmSpec = spec(&[seg(12, 5, 5), seg(2, 4, 0)], true, 0);
pub(crate) static C_NZSIMM6: ImmSpec = nonzero(spec(&[seg(12, 5, 5), seg(2, 4, 0)], true, 0));
pub(crate) static C_SHAMT: ImmSpec = ImmSpec {
    xlen_shamt: true,
    ..nonzero(spec(&[seg(12, 5, 5), seg(2, 4, 0)], false, 0))
};
pub(crate) static C_LUI: ImmSpec = ImmSpec {
    lui: true,
    ..nonzero(spec(&[seg(12, 5, 5), seg(2, 4, 0)], true, 0))
};
pub(crate) static C_ADDI16SP: ImmSpec = nonzero(spec(
    &[
        seg(12, 9, 9),
        seg(6, 4, 4),
        seg(5, 6, 6),
        seg(3, 8, 7),
        seg(2, 5, 5),
    ],
    true,
    4,
));
pub(crate) static C_ADDI4SPN: ImmSpec = nonzero(spec(
    &[seg(11, 5, 4), seg(7, 9, 6), seg(6, 2, 2), seg(5, 3, 3)],
    false,
    2,
));
pub(crate) static C_LW: ImmSpec = spec(&[seg(10, 5, 3), seg(6, 2, 2), seg(5, 6, 6)], false, 2);
pub(crate) static C_LD: ImmSpec = spec(&[seg(10, 5, 3), seg(5, 7, 6)], false, 3);
pub(crate) static C_LWSP: ImmSpec = spec(&[seg(12, 5, 5), seg(4, 4, 2), seg(2, 7, 6)], false, 2);
pub(crate) static C_LDSP: ImmSpec = spec(&[seg(12, 5, 5), seg(5, 4, 3), seg(2, 8, 6)], false, 3);
pub(crate) static C_SWSP: ImmSpec = spec(&[seg(9, 5, 2), seg(7, 7, 6)], false, 2);
pub(crate) static C_SDSP: ImmSpec = spec(&[seg(10, 5, 3), seg(7, 8, 6)], false, 3);
pub(crate) static C_B: ImmSpec = spec(
    &[
        seg(12, 8, 8),
        seg(10, 4, 3),
        seg(5, 7, 6),
        seg(3, 2, 1),
        seg(2, 5, 5),
    ],
    true,
    1,
);
pub(crate) static C_J: ImmSpec = spec(
    &[
        seg(12, 11, 11),
        seg(11, 4, 4),
        seg(9, 9, 8),
        seg(8, 10, 10),
        seg(7, 6, 6),
        seg(6, 7, 7),
        seg(3, 3, 1),
        seg(2, 5, 5),
    ],
    true,
    1,
);

impl ImmSpec {
    fn top(&self, xlen: Xlen) -> u32 {
        let top = self.segs.iter().map(|s| s.hi as u32).max().unwrap_or(0);
        if self.xlen_shamt {
            top.min(xlen.shamt_bits() - 1)
        } else {
            top
        }
    }

    pub(crate) fn range(&self, xlen: Xlen) -> ImmRange {
        if self.lui {
            return ImmRange::CLui;
        }
        let top = self.top(xlen);
        let (min, max) = if self.signed {
            (-(1i64 << top), (1i64 << top) - 1)
        } else {
            (0, (1i64 << (top + 1)) - 1)
        };
        let align = 1u32 << self.align;
        let max = max - (max % align as i64);
        ImmRange::Interval {
            min,
            max,
            align,
            nonzero: self.nonzero,
        }
    }

    fn covered(&self) -> u32 {
        self.segs
            .iter()
            .fold(0, |m, s| m | (field_mask(s.hi - s.lo + 1) << s.at))
    }

    fn scatter(&self, value: i64) -> u32 {
        let value = if self.lui && value >= 0x80000 {
            value - 0x100000
        } else {
            value
        };
        self.segs.iter().fold(0, |w, s| {
            let width = s.hi - s.lo + 1;
            w | ((((value >> s.lo) as u32) & field_mask(width)) << s.at)
        })
    }

    fn gather(&self, word: u32) -> i64 {
        let raw = self.segs.iter().fold(0u64, |v, s| {
            let width = s.hi - s.lo + 1;
            v | ((((word >> s.at) & field_mask(width)) as u64) << s.lo)
        });
        let top = self.segs.iter().map(|s| s.hi as u32).max().unwrap_or(0);
        let value = if self.signed {
            let shift = 63 - top;
            ((raw << shift) as i64) >> shift
        } else {
            raw as i64
        };
        if self.lui { value & 0xfffff } else { value }
    }
}

const fn field_mask(width: u8) -> u32 {
    (1u32 << width) - 1
}

/// Where one [`Inst`] field lives in the encoding, or how it is pinned.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Slot {
    /// A 5-bit register field at `at`, or a 3-bit x8..x15 field when `prime`.
    Reg {
        field: RegField,
        at: u8,
        prime: bool,
        req: Option<RegRequirement>,
    },
    /// The field is not encoded and must hold this register.
    Fixed(RegField, u8),
    /// The field is not encoded and must equal `rd`.
    Tie(RegField),
    Imm(&'static ImmSpec),
    /// `rm` at bits 14:12.
    Rm,
    /// `aq` at bit 26, `rl` at bit 25.
    AqRl,
    /// `csr` at bits 31:20.
    Csr,
}

pub(crate) const fn reg(field: RegField, at: u8) -> Slot {
    Slot::Reg {
        field,
        at,
        prime: false,
        req: None,
    }
}

pub(crate) const fn reg_req(field: RegField, at: u8, req: RegRequirement) -> Slot {
    Slot::Reg {
        field,
        at,
        prime: false,
        req: Some(req),
    }
}

pub(crate) const fn prime(field: RegField, at: u8) -> Slot {
    Slot::Reg {
        field,
        at,
        prime: true,
        req: None,
    }
}

/// A template word plus its slots.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Encoding {
    pub template: u32,
    pub slots: &'static [Slot],
    /// 16 for compressed encodings, 32 otherwise.
    pub width: u8,
}

impl Encoding {
    pub(crate) fn mask(&self) -> u32 {
        let covered = self.slots.iter().fold(0, |m, slot| {
            m | match *slot {
                Slot::Reg { at, prime, .. } => field_mask(if prime { 3 } else { 5 }) << at,
                Slot::Imm(spec) => spec.covered(),
                Slot::Rm => 0b111 << 12,
                Slot::AqRl => 0b11 << 25,
                Slot::Csr => 0xfff << 20,
                Slot::Fixed(..) | Slot::Tie(_) => 0,
            }
        });
        let all = if self.width == 16 { 0xffff } else { u32::MAX };
        all & !covered
    }

    fn uses(&self, field: RegField) -> bool {
        self.slots.iter().any(|slot| match *slot {
            Slot::Reg { field: f, .. } | Slot::Fixed(f, _) | Slot::Tie(f) => f == field,
            _ => false,
        })
    }

    fn has(&self, pred: impl Fn(&Slot) -> bool) -> bool {
        self.slots.iter().any(pred)
    }

    pub(crate) fn encode(
        &self,
        mnemonic: &'static str,
        inst: &Inst,
        xlen: Xlen,
    ) -> Result<u32, EncodeError> {
        self.check_unused(mnemonic, inst)?;
        let mut word = self.template;
        for slot in self.slots {
            word |= match *slot {
                Slot::Reg {
                    field,
                    at,
                    prime,
                    req,
                } => {
                    let value = inst.reg(field);
                    if value > 31 {
                        return Err(EncodeError::InvalidRegister { field, value });
                    }
                    let violation = |requirement| EncodeError::RegisterConstraint {
                        mnemonic,
                        field,
                        requirement,
                    };
                    if let Some(req) = req
                        && !satisfies(req, value)
                    {
                        return Err(violation(req));
                    }
                    if prime {
                        if !(8..16).contains(&value) {
                            return Err(violation(RegRequirement::Prime));
                        }
                        ((value - 8) as u32) << at
                    } else {
                        (value as u32) << at
                    }
                }
                Slot::Fixed(field, value) => {
                    if inst.reg(field) != value {
                        return Err(EncodeError::RegisterConstraint {
                            mnemonic,
                            field,
                            requirement: RegRequirement::Exactly(value),
                        });
                    }
                    0
                }
                Slot::Tie(field) => {
                    if inst.reg(field) != inst.rd {
                        return Err(EncodeError::RegisterConstraint {
                            mnemonic,
                            field,
                            requirement: RegRequirement::SameAsRd,
                        });
                    }
                    0
                }
                Slot::Imm(spec) => {
                    let range = spec.range(xlen);
                    if !range.contains(inst.imm) {
                        return Err(EncodeError::ImmOutOfRange {
                            mnemonic,
                            value: inst.imm,
                            range,
                        });
                    }
                    spec.scatter(inst.imm)
                }
                Slot::Rm => inst.rm.bits() << 12,
                Slot::AqRl => (u32::from(inst.aq) << 26) | (u32::from(inst.rl) << 25),
                Slot::Csr => {
                    if inst.csr > 0xfff {
                        return Err(EncodeError::CsrOutOfRange {
                            mnemonic,
                            value: inst.csr,
                        });
                    }
                    u32::from(inst.csr) << 20
                }
            };
        }
        Ok(word)
    }

    fn check_unused(&self, mnemonic: &'static str, inst: &Inst) -> Result<(), EncodeError> {
        let unused = |field| Err(EncodeError::UnusedField { mnemonic, field });
        for (field, name) in [
            (RegField::Rd, "rd"),
            (RegField::Rs1, "rs1"),
            (RegField::Rs2, "rs2"),
            (RegField::Rs3, "rs3"),
        ] {
            if inst.reg(field) != 0 && !self.uses(field) {
                return unused(name);
            }
        }
        if inst.imm != 0 && !self.has(|s| matches!(s, Slot::Imm(_))) {
            return unused("imm");
        }
        if inst.csr != 0 && !self.has(|s| matches!(s, Slot::Csr)) {
            return unused("csr");
        }
        if (inst.aq || inst.rl) && !self.has(|s| matches!(s, Slot::AqRl)) {
            return unused("aq/rl");
        }
        if inst.rm != RoundingMode::Dyn && !self.has(|s| matches!(s, Slot::Rm)) {
            return unused("rm");
        }
        Ok(())
    }

    /// Decodes `word` as `op`, or `None` when the fixed bits or any field constraint do not match.
    pub(crate) fn decode(&self, op: Op, word: u32, xlen: Xlen) -> Option<Inst> {
        if word & self.mask() != self.template {
            return None;
        }
        let mut inst = Inst::new(op);
        for slot in self.slots {
            match *slot {
                Slot::Reg {
                    field,
                    at,
                    prime,
                    req,
                } => {
                    let value = if prime {
                        ((word >> at) & 0b111) as u8 + 8
                    } else {
                        ((word >> at) & 0b11111) as u8
                    };
                    if req.is_some_and(|req| !satisfies(req, value)) {
                        return None;
                    }
                    *inst.reg_mut(field) = value;
                }
                Slot::Fixed(field, value) => *inst.reg_mut(field) = value,
                Slot::Tie(_) => {}
                Slot::Imm(spec) => {
                    inst.imm = spec.gather(word);
                    if !spec.range(xlen).contains(inst.imm) {
                        return None;
                    }
                }
                Slot::Rm => inst.rm = RoundingMode::from_bits((word >> 12) & 0b111)?,
                Slot::AqRl => {
                    inst.aq = word & (1 << 26) != 0;
                    inst.rl = word & (1 << 25) != 0;
                }
                Slot::Csr => inst.csr = (word >> 20) as u16,
            }
        }
        for slot in self.slots {
            if let Slot::Tie(field) = *slot {
                *inst.reg_mut(field) = inst.rd;
            }
        }
        Some(inst)
    }
}

const fn satisfies(req: RegRequirement, value: u8) -> bool {
    match req {
        RegRequirement::Prime => value >= 8 && value < 16,
        RegRequirement::NonZero => value != 0,
        RegRequirement::NotZeroOrSp => value != 0 && value != 2,
        RegRequirement::Exactly(n) => value == n,
        RegRequirement::SameAsRd => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immediates_scatter_and_gather() {
        let cases: &[(&ImmSpec, i64, u32)] = &[
            (&I_IMM, -1, 0xfff0_0000),
            (&S_IMM, -8, 0xfe00_0c00),
            (&B_IMM, -12, 0xfe00_0a80),
            (&J_IMM, 2048, 0x0010_0000),
            (&U_IMM, 0xfffff, 0xffff_f000),
            (&C_J, -2048, 0x1000),
            (&C_LUI, 0xfffff, 0x107c),
        ];
        for (spec, value, word) in cases {
            assert_eq!(spec.scatter(*value), *word, "scatter {value}");
            assert_eq!(spec.gather(*word), *value, "gather {word:#x}");
        }
    }

    #[test]
    fn ranges_follow_width_and_alignment() {
        let interval = |min, max, align, nonzero| ImmRange::Interval {
            min,
            max,
            align,
            nonzero,
        };
        let cases: &[(&ImmSpec, Xlen, ImmRange)] = &[
            (&I_IMM, Xlen::Rv32, interval(-2048, 2047, 1, false)),
            (&B_IMM, Xlen::Rv32, interval(-4096, 4094, 2, false)),
            (&J_IMM, Xlen::Rv64, interval(-1048576, 1048574, 2, false)),
            (&SHAMT, Xlen::Rv32, interval(0, 31, 1, false)),
            (&SHAMT, Xlen::Rv64, interval(0, 63, 1, false)),
            (&C_ADDI16SP, Xlen::Rv32, interval(-512, 496, 16, true)),
            (&C_ADDI4SPN, Xlen::Rv32, interval(0, 1020, 4, true)),
            (&C_SHAMT, Xlen::Rv32, interval(0, 31, 1, true)),
        ];
        for (spec, xlen, range) in cases {
            assert_eq!(spec.range(*xlen), *range);
        }
    }
}
