use std::sync::OnceLock;

use crate::config::IsaConfig;
use crate::ctable::CTABLE;
use crate::error::DecodeError;
use crate::extension::Extension;
use crate::inst::Decoded;
use crate::layout::Encoding;
use crate::table::{Op, TABLE};
use crate::xlen::Xlen;

/// Decodes the instruction whose first bytes, read little-endian, are `bits`.
///
/// When `bits[1:0] != 0b11` the instruction is 16 bits and only the low half is read, otherwise
/// all 32 bits are.
pub fn decode(bits: u32, cfg: &IsaConfig) -> Result<Decoded, DecodeError> {
    if bits & 0b11 != 0b11 {
        decode16(bits & 0xffff, cfg)
    } else if bits & 0b11100 == 0b11100 {
        Err(DecodeError::Illegal { bits })
    } else {
        decode32(bits, cfg)
    }
}

type Bucket = Vec<(Encoding, Op)>;

fn buckets(xlen: Xlen) -> &'static [Bucket] {
    static RV32: OnceLock<Vec<Bucket>> = OnceLock::new();
    static RV64: OnceLock<Vec<Bucket>> = OnceLock::new();
    let cell = match xlen {
        Xlen::Rv32 => &RV32,
        Xlen::Rv64 => &RV64,
    };
    cell.get_or_init(|| {
        let mut buckets = vec![Vec::new(); 128];
        for def in TABLE.iter().filter(|d| d.xlen.allows(xlen)) {
            let encoding = def.format_for(xlen).encoding();
            buckets[(encoding.template & 0x7f) as usize].push((encoding, def.op));
        }
        buckets
    })
}

fn decode32(bits: u32, cfg: &IsaConfig) -> Result<Decoded, DecodeError> {
    let inst = buckets(cfg.xlen)[(bits & 0x7f) as usize]
        .iter()
        .find_map(|(encoding, op)| encoding.decode(*op, bits, cfg.xlen))
        .ok_or(DecodeError::Illegal { bits })?;
    let def = inst.op.def();
    require(def.mnemonic, &[def.extension], cfg)?;
    Ok(Decoded {
        inst,
        compressed: None,
        xlen: cfg.xlen,
    })
}

fn decode16(bits: u32, cfg: &IsaConfig) -> Result<Decoded, DecodeError> {
    let (def, inst) = CTABLE
        .iter()
        .filter(|def| def.xlen.allows(cfg.xlen))
        .find_map(|def| {
            def.encoding()
                .decode(def.op, bits, cfg.xlen)
                .map(|inst| (def, inst))
        })
        .ok_or(DecodeError::Illegal { bits })?;
    require(def.mnemonic, def.extensions, cfg)?;
    Ok(Decoded {
        inst,
        compressed: Some(def.cop),
        xlen: cfg.xlen,
    })
}

fn require(
    mnemonic: &'static str,
    extensions: &[Extension],
    cfg: &IsaConfig,
) -> Result<(), DecodeError> {
    match extensions.iter().find(|e| !cfg.supports(**e)) {
        Some(&extension) => Err(DecodeError::UnsupportedExtension {
            mnemonic,
            extension,
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctable::CompressedOp;
    use crate::inst::Inst;

    #[test]
    fn decodes_both_widths() {
        let cfg = IsaConfig::RV64GC;
        let addi = decode(0x0015_0513, &cfg).expect("addi");
        assert_eq!(
            addi.inst,
            Inst {
                rd: 10,
                rs1: 10,
                imm: 1,
                ..Inst::new(Op::Addi)
            }
        );
        assert_eq!(addi.size(), 4);

        let c_addi = decode(0xdead_0505, &cfg).expect("c.addi");
        assert_eq!(c_addi.inst, addi.inst);
        assert_eq!(c_addi.compressed, Some(CompressedOp::CAddi));
        assert_eq!(c_addi.size(), 2);

        let lwsp = decode(0x4522, &cfg).expect("c.lwsp");
        assert_eq!(
            lwsp.inst,
            Inst {
                rd: 10,
                rs1: 2,
                imm: 8,
                ..Inst::new(Op::Lw)
            }
        );
    }

    #[test]
    fn rejects_illegal_and_disabled() {
        let cases: &[(u32, IsaConfig)] = &[
            (0x0000, IsaConfig::RV64GC),
            (0xffff_ffff, IsaConfig::RV64GC),
            (0x0000_007f, IsaConfig::RV64GC),
            (0x0200_1013, IsaConfig::RV32I),
            (0x6101, IsaConfig::RV64GC),
        ];
        for (bits, cfg) in cases {
            assert_eq!(
                decode(*bits, cfg),
                Err(DecodeError::Illegal { bits: *bits }),
                "{bits:#x}"
            );
        }
        assert_eq!(
            decode(0x0505, &IsaConfig::RV64IM),
            Err(DecodeError::UnsupportedExtension {
                mnemonic: "c.addi",
                extension: Extension::C
            })
        );
        assert_eq!(
            decode(0x02b5_0533, &IsaConfig::RV32I),
            Err(DecodeError::UnsupportedExtension {
                mnemonic: "mul",
                extension: Extension::M
            })
        );
    }

    #[test]
    fn xlen_selects_rows() {
        assert_eq!(
            decode(0x2021, &"rv32ic".parse().expect("valid")).map(|d| d.compressed),
            Ok(Some(CompressedOp::CJal))
        );
        assert_eq!(
            decode(0x2501, &IsaConfig::RV64IMC).map(|d| d.compressed),
            Ok(Some(CompressedOp::CAddiw))
        );
        assert_eq!(
            decode(0x6b85_d513, &IsaConfig::RV32I),
            Err(DecodeError::Illegal { bits: 0x6b85_d513 })
        );
    }
}
