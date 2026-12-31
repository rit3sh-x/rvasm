use std::fmt;

use crate::csr;
use crate::ctable::CompressedOp;
use crate::inst::{Decoded, Inst};
use crate::operand::{FenceSet, OperandKind, RoundingMode};
use crate::reg::{FReg, Reg};
use crate::xlen::Xlen;

/// LLVM-style disassembly of an [`Inst`], from [`Inst::display`].
#[derive(Debug, Clone, Copy)]
pub struct InstDisplay<'a> {
    inst: &'a Inst,
    xlen: Xlen,
    compressed: Option<CompressedOp>,
}

impl Inst {
    /// Canonical text with ABI register names and no aliases, e.g. `addi a0, a0, 1`.
    /// `xlen` decides which CSRs print by name.
    pub fn display(&self, xlen: Xlen) -> InstDisplay<'_> {
        InstDisplay {
            inst: self,
            xlen,
            compressed: None,
        }
    }

    /// The text of this instruction written as the compressed form `cop`, e.g. `c.addi a0, 1`.
    pub fn display_compressed(&self, cop: CompressedOp, xlen: Xlen) -> InstDisplay<'_> {
        InstDisplay {
            inst: self,
            xlen,
            compressed: Some(cop),
        }
    }
}

impl fmt::Display for InstDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inst = self.inst;
        let syntax = match self.compressed {
            Some(cop) => {
                f.write_str(cop.mnemonic())?;
                cop.syntax()
            }
            None => {
                f.write_str(&inst.mnemonic())?;
                inst.op.syntax()
            }
        };
        let mut first = true;
        for kind in syntax {
            if *kind == OperandKind::OptionalRoundingModeRne && inst.rm == RoundingMode::Rne {
                continue;
            }
            f.write_str(if first { " " } else { ", " })?;
            first = false;
            write_operand(f, *kind, inst, self.xlen)?;
        }
        Ok(())
    }
}

fn x(index: u8) -> impl fmt::Display {
    Reg::new(index).map_or_else(|| format!("x{index}"), |r| r.abi_name().to_owned())
}

fn fr(index: u8) -> impl fmt::Display {
    FReg::new(index).map_or_else(|| format!("f{index}"), |r| r.abi_name().to_owned())
}

fn write_operand(
    f: &mut fmt::Formatter<'_>,
    kind: OperandKind,
    inst: &Inst,
    xlen: Xlen,
) -> fmt::Result {
    use OperandKind::*;
    let fence = |bits: i64| FenceSet::new((bits & 0xf) as u8).unwrap_or(FenceSet::IORW);
    match kind {
        Rd => write!(f, "{}", x(inst.rd)),
        Rs1 => write!(f, "{}", x(inst.rs1)),
        Rs2 => write!(f, "{}", x(inst.rs2)),
        FRd => write!(f, "{}", fr(inst.rd)),
        FRs1 => write!(f, "{}", fr(inst.rs1)),
        FRs2 => write!(f, "{}", fr(inst.rs2)),
        FRs3 => write!(f, "{}", fr(inst.rs3)),
        Imm12 | Shamt | ShamtW | UImm20 | BranchOffset | JumpOffset | Zimm5 | CImm
        | CBranchOffset | CJumpOffset => {
            write!(f, "{}", inst.imm)
        }
        MemOffset => write!(f, "{}({})", inst.imm, x(inst.rs1)),
        MemNoOffset => write!(f, "({})", x(inst.rs1)),
        Csr => match csr::name_for(inst.csr, xlen) {
            Some(name) => f.write_str(name),
            None => write!(f, "{}", inst.csr),
        },
        FencePred => write!(f, "{}", fence(inst.imm >> 4)),
        FenceSucc => write!(f, "{}", fence(inst.imm)),
        OptionalRoundingMode | OptionalRoundingModeRne => write!(f, "{}", inst.rm),
    }
}

impl fmt::Display for Decoded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let display = match self.compressed {
            Some(cop) => self.inst.display_compressed(cop, self.xlen),
            None => self.inst.display(self.xlen),
        };
        display.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use crate::{IsaConfig, decode};

    #[test]
    fn prints_llvm_style() {
        let cfg = IsaConfig::RV64GC;
        let cases: &[(u32, &str)] = &[
            (0x0015_0513, "addi a0, a0, 1"),
            (0x0081_2503, "lw a0, 8(sp)"),
            (0x00b5_0663, "beq a0, a1, 12"),
            (0x3005_9573, "csrrw a0, mstatus, a1"),
            (0x7ff5_9573, "csrrw a0, 2047, a1"),
            (0x06b6_252f, "amoadd.w.aqrl a0, a1, (a2)"),
            (0x0ff0_000f, "fence iorw, iorw"),
            (0x00c5_f553, "fadd.s fa0, fa1, fa2, dyn"),
            (0xd205_0553, "fcvt.d.w fa0, a0"),
            (0xd205_1553, "fcvt.d.w fa0, a0, rtz"),
            (0xffff_f537, "lui a0, 1048575"),
            (0x0505, "c.addi a0, 1"),
            (0x4522, "c.lwsp a0, 8(sp)"),
            (0x0048, "c.addi4spn a0, sp, 4"),
            (0x0001, "c.nop"),
            (0x8502, "c.jr a0"),
        ];
        for (bits, text) in cases {
            let decoded = decode(*bits, &cfg).unwrap_or_else(|e| panic!("{bits:#x}: {e}"));
            assert_eq!(decoded.to_string(), *text);
        }
    }
}
