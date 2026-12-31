use std::collections::HashMap;
use std::sync::OnceLock;

use crate::ctable::{CTABLE, CompressedOp};
use crate::error::OperandError;
use crate::inst::Inst;
use crate::layout::Slot;
use crate::operand::{Operand, OperandKind};
use crate::table::{Op, TABLE};

/// What a mnemonic names: a 32-bit op or an explicit compressed form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Form {
    Base(Op),
    Compressed(CompressedOp),
}

/// A resolved mnemonic, including AMO ordering suffixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MnemonicMatch {
    pub form: Form,
    pub aq: bool,
    pub rl: bool,
}

fn index() -> &'static HashMap<&'static str, Form> {
    static INDEX: OnceLock<HashMap<&'static str, Form>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let base = TABLE.iter().map(|d| (d.mnemonic, Form::Base(d.op)));
        let compressed = CTABLE.iter().map(|d| (d.mnemonic, Form::Compressed(d.cop)));
        base.chain(compressed).collect()
    })
}

/// Resolves a mnemonic, case-insensitively. `lr`/`sc`/`amo*` accept `.aq`, `.rl` and `.aqrl`.
pub fn lookup(mnemonic: &str) -> Option<MnemonicMatch> {
    let lower = mnemonic.to_ascii_lowercase();
    if let Some(&form) = index().get(lower.as_str()) {
        return Some(MnemonicMatch {
            form,
            aq: false,
            rl: false,
        });
    }
    [
        (".aqrl", true, true),
        (".aq", true, false),
        (".rl", false, true),
    ]
    .into_iter()
    .find_map(|(suffix, aq, rl)| {
        let base = lower.strip_suffix(suffix)?;
        match index().get(base)? {
            &Form::Base(op) if op.def().has_ordering() => Some(MnemonicMatch {
                form: Form::Base(op),
                aq,
                rl,
            }),
            _ => None,
        }
    })
}

impl MnemonicMatch {
    /// The table mnemonic, without any ordering suffix.
    pub fn mnemonic(&self) -> &'static str {
        match self.form {
            Form::Base(op) => op.mnemonic(),
            Form::Compressed(cop) => cop.mnemonic(),
        }
    }

    /// The operands expected, in order. Optional operands are trailing.
    pub fn syntax(&self) -> &'static [OperandKind] {
        match self.form {
            Form::Base(op) => op.syntax(),
            Form::Compressed(cop) => cop.syntax(),
        }
    }

    /// The 32-bit op the instruction is (or expands to).
    pub fn op(&self) -> Op {
        match self.form {
            Form::Base(op) => op,
            Form::Compressed(cop) => cop.expands_to(),
        }
    }

    /// Builds the [`Inst`] from operands matching [`MnemonicMatch::syntax`].
    pub fn build(&self, operands: &[Operand]) -> Result<Inst, OperandError> {
        let mnemonic = self.mnemonic();
        let syntax = self.syntax();
        let required = syntax.iter().filter(|k| !k.is_optional()).count();
        if operands.len() < required || operands.len() > syntax.len() {
            let expected = if required == syntax.len() {
                required.to_string()
            } else {
                format!("{required} or {}", syntax.len())
            };
            return Err(OperandError::Count {
                mnemonic,
                expected,
                found: operands.len(),
            });
        }

        let mut inst = Inst {
            aq: self.aq,
            rl: self.rl,
            ..Inst::new(self.op())
        };
        for (position, (kind, operand)) in syntax.iter().zip(operands).enumerate() {
            fill(&mut inst, *kind, operand).map_err(|()| OperandError::Kind {
                mnemonic,
                position: position + 1,
                expected: *kind,
                found: operand.description(),
            })?;
            if let (OperandKind::MemNoOffset, Operand::Mem { offset, .. }) = (kind, operand)
                && *offset != 0
            {
                return Err(OperandError::UnexpectedOffset {
                    mnemonic,
                    offset: *offset,
                });
            }
        }

        if let Form::Compressed(cop) = self.form {
            for slot in cop.def().slots {
                match *slot {
                    Slot::Tie(field) => *inst.reg_mut(field) = inst.rd,
                    Slot::Fixed(field, value)
                        if !syntax.iter().any(|k| k.reg_field() == Some(field)) =>
                    {
                        *inst.reg_mut(field) = value;
                    }
                    _ => {}
                }
            }
        }
        Ok(inst)
    }
}

fn fill(inst: &mut Inst, kind: OperandKind, operand: &Operand) -> Result<(), ()> {
    use OperandKind::*;
    match (kind, *operand) {
        (Rd | Rs1 | Rs2, Operand::Reg(reg)) => set_reg(inst, kind, reg.index()),
        (FRd | FRs1 | FRs2 | FRs3, Operand::FReg(reg)) => set_reg(inst, kind, reg.index()),
        (
            Imm12 | Shamt | ShamtW | UImm20 | BranchOffset | JumpOffset | Zimm5 | CImm
            | CBranchOffset | CJumpOffset,
            Operand::Imm(value),
        ) => inst.imm = value,
        (MemOffset | MemNoOffset, Operand::Mem { offset, base }) => {
            inst.rs1 = base.index();
            inst.imm = if kind == MemOffset { offset } else { 0 };
        }
        (Csr, Operand::Csr(addr)) => inst.csr = addr,
        (Csr, Operand::Imm(value)) => inst.csr = u16::try_from(value).map_err(|_| ())?,
        (FencePred, Operand::Fence(set)) => inst.imm |= i64::from(set.bits()) << 4,
        (FenceSucc, Operand::Fence(set)) => inst.imm |= i64::from(set.bits()),
        (OptionalRoundingMode | OptionalRoundingModeRne, Operand::RoundingMode(rm)) => inst.rm = rm,
        _ => return Err(()),
    }
    Ok(())
}

fn set_reg(inst: &mut Inst, kind: OperandKind, index: u8) {
    if let Some(field) = kind.reg_field() {
        *inst.reg_mut(field) = index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operand::{FenceSet, RoundingMode};
    use crate::reg::{FReg, Reg};

    fn x(n: u8) -> Operand {
        Operand::Reg(Reg::new(n).expect("reg"))
    }

    #[test]
    fn resolves_mnemonics() {
        type Resolved = Option<(Form, bool, bool)>;
        let cases: &[(&str, Resolved)] = &[
            ("add", Some((Form::Base(Op::Add), false, false))),
            ("ADDI", Some((Form::Base(Op::Addi), false, false))),
            ("amoadd.w.aqrl", Some((Form::Base(Op::AmoaddW), true, true))),
            ("lr.d.aq", Some((Form::Base(Op::LrD), true, false))),
            ("sc.w.rl", Some((Form::Base(Op::ScW), false, true))),
            (
                "c.addi",
                Some((Form::Compressed(CompressedOp::CAddi), false, false)),
            ),
            ("add.aq", None),
            ("amoadd.w.rlaq", None),
            ("li", None),
        ];
        for (text, expected) in cases {
            let found = lookup(text).map(|m| (m.form, m.aq, m.rl));
            assert_eq!(found, *expected, "{text}");
        }
    }

    #[test]
    fn builds_instructions() {
        let build = |text: &str, operands: &[Operand]| lookup(text).expect(text).build(operands);
        let cases: &[(&str, &[Operand], Inst)] = &[
            (
                "addi",
                &[x(10), x(11), Operand::Imm(-1)],
                Inst {
                    rd: 10,
                    rs1: 11,
                    imm: -1,
                    ..Inst::new(Op::Addi)
                },
            ),
            (
                "sw",
                &[
                    x(10),
                    Operand::Mem {
                        offset: 8,
                        base: Reg::SP,
                    },
                ],
                Inst {
                    rs2: 10,
                    rs1: 2,
                    imm: 8,
                    ..Inst::new(Op::Sw)
                },
            ),
            (
                "amoswap.w.aq",
                &[
                    x(10),
                    x(11),
                    Operand::Mem {
                        offset: 0,
                        base: Reg::SP,
                    },
                ],
                Inst {
                    rd: 10,
                    rs2: 11,
                    rs1: 2,
                    aq: true,
                    ..Inst::new(Op::AmoswapW)
                },
            ),
            (
                "fence",
                &[Operand::Fence(FenceSet::RW), Operand::Fence(FenceSet::IORW)],
                Inst {
                    imm: 0x3f,
                    ..Inst::new(Op::Fence)
                },
            ),
            (
                "csrrs",
                &[x(10), Operand::Csr(0x300), x(0)],
                Inst {
                    rd: 10,
                    csr: 0x300,
                    ..Inst::new(Op::Csrrs)
                },
            ),
            (
                "fadd.d",
                &[
                    Operand::FReg(FReg::new(1).expect("f1")),
                    Operand::FReg(FReg::new(2).expect("f2")),
                    Operand::FReg(FReg::new(3).expect("f3")),
                    Operand::RoundingMode(RoundingMode::Rtz),
                ],
                Inst {
                    rd: 1,
                    rs1: 2,
                    rs2: 3,
                    rm: RoundingMode::Rtz,
                    ..Inst::new(Op::FaddD)
                },
            ),
            (
                "c.addi",
                &[x(10), Operand::Imm(3)],
                Inst {
                    rd: 10,
                    rs1: 10,
                    imm: 3,
                    ..Inst::new(Op::Addi)
                },
            ),
            (
                "c.li",
                &[x(10), Operand::Imm(3)],
                Inst {
                    rd: 10,
                    imm: 3,
                    ..Inst::new(Op::Addi)
                },
            ),
            (
                "c.jalr",
                &[x(5)],
                Inst {
                    rd: 1,
                    rs1: 5,
                    ..Inst::new(Op::Jalr)
                },
            ),
            (
                "c.mv",
                &[x(5), x(6)],
                Inst {
                    rd: 5,
                    rs2: 6,
                    ..Inst::new(Op::Add)
                },
            ),
            (
                "c.lwsp",
                &[
                    x(10),
                    Operand::Mem {
                        offset: 8,
                        base: Reg::SP,
                    },
                ],
                Inst {
                    rd: 10,
                    rs1: 2,
                    imm: 8,
                    ..Inst::new(Op::Lw)
                },
            ),
            (
                "c.addi16sp",
                &[x(2), Operand::Imm(32)],
                Inst {
                    rd: 2,
                    rs1: 2,
                    imm: 32,
                    ..Inst::new(Op::Addi)
                },
            ),
        ];
        for (text, operands, inst) in cases {
            assert_eq!(build(text, operands).as_ref(), Ok(inst), "{text}");
        }
    }

    #[test]
    fn rejects_bad_operands() {
        let build = |text: &str, operands: &[Operand]| lookup(text).expect(text).build(operands);
        assert!(matches!(
            build("add", &[x(1), x(2)]),
            Err(OperandError::Count { .. })
        ));
        assert!(matches!(
            build("add", &[x(1), x(2), Operand::Imm(3)]),
            Err(OperandError::Kind { position: 3, .. })
        ));
        assert!(matches!(
            build(
                "lr.w",
                &[
                    x(1),
                    Operand::Mem {
                        offset: 4,
                        base: Reg::SP
                    }
                ]
            ),
            Err(OperandError::UnexpectedOffset { offset: 4, .. })
        ));
        assert_eq!(
            build("add", &[x(1)]).map_err(|e| e.to_string()),
            Err("`add` expects 3 operands, found 1".to_owned())
        );
        assert_eq!(
            build("fadd.s", &[]).map_err(|e| e.to_string()),
            Err("`fadd.s` expects 3 or 4 operands, found 0".to_owned())
        );
    }
}
