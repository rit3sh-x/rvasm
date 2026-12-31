use crate::config::IsaConfig;
use crate::ctable::CompressedOp;
use crate::error::EncodeError;
use crate::extension::Extension;
use crate::inst::Inst;
use crate::xlen::XlenReq;

/// Encodes `inst` as a 32-bit word.
pub fn encode(inst: &Inst, cfg: &IsaConfig) -> Result<u32, EncodeError> {
    let def = inst.op.def();
    check_available(def.mnemonic, &[def.extension], def.xlen, cfg)?;
    def.format_for(cfg.xlen)
        .encoding()
        .encode(def.mnemonic, inst, cfg.xlen)
}

/// Encodes `inst` as the explicit compressed form `cop`.
pub fn encode_compressed(
    cop: CompressedOp,
    inst: &Inst,
    cfg: &IsaConfig,
) -> Result<u16, EncodeError> {
    let def = cop.def();
    if inst.op != def.op {
        return Err(EncodeError::OpMismatch {
            compressed: def.mnemonic,
            expected: def.op.mnemonic(),
            found: inst.op.mnemonic(),
        });
    }
    check_available(def.mnemonic, def.extensions, def.xlen, cfg)?;
    let word = def.encoding().encode(def.mnemonic, inst, cfg.xlen)?;
    Ok(word as u16)
}

fn check_available(
    mnemonic: &'static str,
    extensions: &[Extension],
    xlen: XlenReq,
    cfg: &IsaConfig,
) -> Result<(), EncodeError> {
    if let Some(&extension) = extensions.iter().find(|e| !cfg.supports(**e)) {
        return Err(EncodeError::UnsupportedExtension {
            mnemonic,
            extension,
        });
    }
    match xlen.required() {
        Some(required) if required != cfg.xlen => {
            Err(EncodeError::WrongXlen { mnemonic, required })
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{ImmRange, RegField, RegRequirement};
    use crate::table::Op;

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
    fn encodes_each_format() {
        let cfg: IsaConfig = "rv64gcb".parse().expect("valid");
        let cases: &[(Inst, u32)] = &[
            (inst(Op::Addi, 10, 10, 0, 1), 0x0015_0513),
            (inst(Op::Add, 10, 11, 12, 0), 0x00c5_8533),
            (inst(Op::Lw, 10, 2, 0, -8), 0xff81_2503),
            (inst(Op::Sw, 0, 2, 10, 8), 0x00a1_2423),
            (inst(Op::Beq, 0, 10, 11, -12), 0xfeb5_0ae3),
            (inst(Op::Jal, 1, 0, 0, 2048), 0x0010_00ef),
            (inst(Op::Lui, 10, 0, 0, 0xfffff), 0xffff_f537),
            (inst(Op::Slli, 10, 10, 0, 63), 0x03f5_1513),
            (inst(Op::Fence, 0, 0, 0, 0xff), 0x0ff0_000f),
            (
                Inst {
                    csr: 0x300,
                    ..inst(Op::Csrrw, 10, 11, 0, 0)
                },
                0x3005_9573,
            ),
            (
                Inst {
                    aq: true,
                    rl: true,
                    ..inst(Op::AmoaddW, 10, 12, 11, 0)
                },
                0x06b6_252f,
            ),
            (inst(Op::ZextH, 10, 11, 0, 0), 0x0805_c53b),
            (inst(Op::Rev8, 10, 11, 0, 0), 0x6b85_d513),
            (Inst::new(Op::Mret), 0x3020_0073),
        ];
        for (inst, word) in cases {
            assert_eq!(encode(inst, &cfg), Ok(*word), "{inst:?}");
        }
    }

    #[test]
    fn rejects_out_of_range_immediates() {
        let cfg = IsaConfig::RV32I;
        let err = encode(&inst(Op::Addi, 1, 1, 0, 2048), &cfg);
        assert_eq!(
            err,
            Err(EncodeError::ImmOutOfRange {
                mnemonic: "addi",
                value: 2048,
                range: ImmRange::Interval {
                    min: -2048,
                    max: 2047,
                    align: 1,
                    nonzero: false
                },
            })
        );
        assert!(matches!(
            encode(&inst(Op::Beq, 0, 1, 2, 3), &cfg),
            Err(EncodeError::ImmOutOfRange { .. })
        ));
        assert!(matches!(
            encode(&inst(Op::Slli, 1, 1, 0, 32), &cfg),
            Err(EncodeError::ImmOutOfRange { .. })
        ));
    }

    #[test]
    fn rejects_unavailable_instructions() {
        assert_eq!(
            encode(&inst(Op::Mul, 1, 1, 1, 0), &IsaConfig::RV32I),
            Err(EncodeError::UnsupportedExtension {
                mnemonic: "mul",
                extension: Extension::M
            })
        );
        assert_eq!(
            encode(&inst(Op::Ld, 1, 1, 0, 0), &IsaConfig::RV32IM),
            Err(EncodeError::WrongXlen {
                mnemonic: "ld",
                required: crate::Xlen::Rv64
            })
        );
        assert_eq!(
            encode(&inst(Op::Add, 1, 1, 1, 5), &IsaConfig::RV32I),
            Err(EncodeError::UnusedField {
                mnemonic: "add",
                field: "imm"
            })
        );
    }

    #[test]
    fn encodes_explicit_compressed_forms() {
        let cfg = IsaConfig::RV64GC;
        assert_eq!(
            encode_compressed(CompressedOp::CAddi, &inst(Op::Addi, 10, 10, 0, 1), &cfg),
            Ok(0x0505)
        );
        assert_eq!(
            encode_compressed(CompressedOp::CAddi16sp, &inst(Op::Addi, 2, 2, 0, 16), &cfg),
            Ok(0x6141)
        );
        assert_eq!(
            encode_compressed(CompressedOp::CLw, &inst(Op::Lw, 10, 2, 0, 8), &cfg),
            Err(EncodeError::RegisterConstraint {
                mnemonic: "c.lw",
                field: RegField::Rs1,
                requirement: RegRequirement::Prime
            })
        );
        assert!(matches!(
            encode_compressed(CompressedOp::CJal, &inst(Op::Jal, 1, 0, 0, 8), &cfg),
            Err(EncodeError::WrongXlen { .. })
        ));
    }
}
