use crate::config::IsaConfig;
use crate::ctable::{CTABLE, CompressedOp};
use crate::encode::encode_compressed;
use crate::extension::Extension;
use crate::inst::Inst;
use crate::table::Op;

/// The 16-bit encoding LLVM would emit for `inst`, or `None` when no compressed form applies.
pub fn compress(inst: &Inst, cfg: &IsaConfig) -> Option<u16> {
    compress_form(inst, cfg).map(|form| form.bits)
}

/// A successful compression: the bits, the form, and the `Inst` that decoding them yields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compressed {
    pub bits: u16,
    pub cop: CompressedOp,
    pub expanded: Inst,
}

/// Like [`compress`], also returning the chosen form and its canonical expansion.
pub fn compress_form(inst: &Inst, cfg: &IsaConfig) -> Option<Compressed> {
    if !cfg.supports(Extension::C) {
        return None;
    }
    candidates(inst)
        .into_iter()
        .flatten()
        .find_map(|candidate| {
            CTABLE
                .iter()
                .filter(|def| def.op == candidate.op)
                .find_map(|def| {
                    encode_compressed(def.cop, &candidate, cfg)
                        .ok()
                        .map(|bits| Compressed {
                            bits,
                            cop: def.cop,
                            expanded: candidate,
                        })
                })
        })
}

fn candidates(inst: &Inst) -> [Option<Inst>; 5] {
    let commutative = matches!(inst.op, Op::Add | Op::And | Op::Or | Op::Xor | Op::Addw);
    [
        Some(*inst),
        (commutative && inst.rs2 == inst.rd).then_some(Inst {
            rs1: inst.rs2,
            rs2: inst.rs1,
            ..*inst
        }),
        (inst.op == Op::Add && inst.rs2 == 0).then_some(Inst {
            rs1: 0,
            rs2: inst.rs1,
            ..*inst
        }),
        (inst.op == Op::Addi && inst.imm == 0).then_some(Inst {
            rd: inst.rd,
            rs2: inst.rs1,
            ..Inst::new(Op::Add)
        }),
        match inst.op {
            Op::Addiw if inst.rs1 == 0 => Some(Inst {
                op: Op::Addi,
                ..*inst
            }),
            Op::Beq | Op::Bne if inst.rs1 == 0 => Some(Inst {
                rs1: inst.rs2,
                rs2: 0,
                ..*inst
            }),
            _ => None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(op: Op, rd: u8, rs1: u8, rs2: u8, imm: i64) -> Inst {
        Inst {
            rd,
            rs1,
            rs2,
            imm,
            ..Inst::new(op)
        }
    }

    #[test]
    fn follows_llvm_choices() {
        let rv64 = IsaConfig::RV64GC;
        let rv32: IsaConfig = "rv32imafdc".parse().expect("valid");
        let cases: &[(Inst, &IsaConfig, Option<u16>)] = &[
            (inst(Op::Addi, 2, 2, 0, 16), &rv64, Some(0x0141)),
            (inst(Op::Addi, 2, 2, 0, 32), &rv64, Some(0x6105)),
            (inst(Op::Addi, 10, 10, 0, 0), &rv64, Some(0x852a)),
            (inst(Op::Addi, 10, 0, 0, 5), &rv64, Some(0x4515)),
            (inst(Op::Addiw, 10, 0, 0, 5), &rv64, Some(0x4515)),
            (inst(Op::Addiw, 10, 10, 0, 0), &rv64, Some(0x2501)),
            (inst(Op::Add, 10, 11, 10, 0), &rv64, Some(0x952e)),
            (inst(Op::Add, 10, 11, 0, 0), &rv64, Some(0x852e)),
            (inst(Op::And, 8, 9, 8, 0), &rv64, Some(0x8c65)),
            (inst(Op::Beq, 0, 0, 8, 8), &rv64, Some(0xc401)),
            (inst(Op::Jal, 0, 0, 0, 8), &rv64, Some(0xa021)),
            (inst(Op::Jal, 1, 0, 0, 8), &rv64, None),
            (inst(Op::Jal, 1, 0, 0, 8), &rv32, Some(0x2021)),
            (inst(Op::Lui, 10, 0, 0, 0xfffff), &rv64, Some(0x757d)),
            (inst(Op::Lui, 2, 0, 0, 1), &rv64, None),
            (inst(Op::Flw, 10, 2, 0, 8), &rv32, Some(0x6522)),
            (inst(Op::Ebreak, 0, 0, 0, 0), &rv64, Some(0x9002)),
            (inst(Op::Addi, 10, 10, 0, 1), &IsaConfig::RV64IM, None),
        ];
        for (inst, cfg, bits) in cases {
            assert_eq!(compress(inst, cfg), *bits, "{inst:?} on {cfg}");
        }
    }
}
