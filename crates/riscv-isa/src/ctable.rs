//! Each row is an encoding of one base [`Op`] whose slots pin the fields the compressed form does
//! not encode, so decoding expands to an ordinary [`crate::Inst`]. Row order within one base op
//! is LLVM's compression priority.

use crate::error::RegField::{Rd, Rs1, Rs2};
use crate::error::RegRequirement::{NonZero, NotZeroOrSp};
use crate::extension::Extension;
use crate::layout::{self, Encoding, Slot, prime, reg, reg_req};
use crate::operand::OperandKind;
use crate::table::Op;
use crate::xlen::XlenReq;

/// One row of the compressed table.
#[derive(Debug)]
pub struct CompressedDef {
    pub cop: CompressedOp,
    pub mnemonic: &'static str,
    /// Every extension required, `C` first.
    pub extensions: &'static [Extension],
    pub xlen: XlenReq,
    /// The base instruction this form expands to.
    pub op: Op,
    /// Operands of the explicit `c.*` syntax, in assembly order.
    pub syntax: &'static [OperandKind],
    pub(crate) template: u16,
    pub(crate) slots: &'static [Slot],
}

impl CompressedDef {
    pub(crate) fn encoding(&self) -> Encoding {
        Encoding {
            template: u32::from(self.template),
            slots: self.slots,
            width: 16,
        }
    }
}

macro_rules! compressed {
    ($( $cop:ident $mn:literal [$($ext:ident),*] $xlen:ident $op:ident $template:literal [$($slot:expr),*] ; [$($kind:ident),*] )*) => {
        /// An explicit compressed instruction form.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum CompressedOp { $($cop),* }

        pub(crate) static CTABLE: &[CompressedDef] = &[$(
            CompressedDef {
                cop: CompressedOp::$cop,
                mnemonic: $mn,
                extensions: &[Extension::C $(, Extension::$ext)*],
                xlen: XlenReq::$xlen,
                op: Op::$op,
                syntax: &[$(OperandKind::$kind),*],
                template: $template,
                slots: &[$($slot),*],
            },
        )*];
    };
}

const fn imm(spec: &'static layout::ImmSpec) -> Slot {
    Slot::Imm(spec)
}

const SP: u8 = 2;

compressed! {
    CAddi4spn "c.addi4spn" [] Any Addi 0x0000 [prime(Rd, 2), Slot::Fixed(Rs1, SP), imm(&layout::C_ADDI4SPN)]; [Rd, Rs1, CImm]
    CFld "c.fld" [D] Any Fld 0x2000 [prime(Rd, 2), prime(Rs1, 7), imm(&layout::C_LD)]; [FRd, MemOffset]
    CLw "c.lw" [] Any Lw 0x4000 [prime(Rd, 2), prime(Rs1, 7), imm(&layout::C_LW)]; [Rd, MemOffset]
    CFlw "c.flw" [F] Rv32Only Flw 0x6000 [prime(Rd, 2), prime(Rs1, 7), imm(&layout::C_LW)]; [FRd, MemOffset]
    CLd "c.ld" [] Rv64Only Ld 0x6000 [prime(Rd, 2), prime(Rs1, 7), imm(&layout::C_LD)]; [Rd, MemOffset]
    CFsd "c.fsd" [D] Any Fsd 0xa000 [prime(Rs2, 2), prime(Rs1, 7), imm(&layout::C_LD)]; [FRs2, MemOffset]
    CSw "c.sw" [] Any Sw 0xc000 [prime(Rs2, 2), prime(Rs1, 7), imm(&layout::C_LW)]; [Rs2, MemOffset]
    CFsw "c.fsw" [F] Rv32Only Fsw 0xe000 [prime(Rs2, 2), prime(Rs1, 7), imm(&layout::C_LW)]; [FRs2, MemOffset]
    CSd "c.sd" [] Rv64Only Sd 0xe000 [prime(Rs2, 2), prime(Rs1, 7), imm(&layout::C_LD)]; [Rs2, MemOffset]

    CNop "c.nop" [] Any Addi 0x0001 []; []
    CAddi "c.addi" [] Any Addi 0x0001 [reg_req(Rd, 7, NonZero), Slot::Tie(Rs1), imm(&layout::C_NZSIMM6)]; [Rd, CImm]
    CJal "c.jal" [] Rv32Only Jal 0x2001 [Slot::Fixed(Rd, 1), imm(&layout::C_J)]; [CJumpOffset]
    CAddiw "c.addiw" [] Rv64Only Addiw 0x2001 [reg_req(Rd, 7, NonZero), Slot::Tie(Rs1), imm(&layout::C_SIMM6)]; [Rd, CImm]
    CLi "c.li" [] Any Addi 0x4001 [reg_req(Rd, 7, NonZero), Slot::Fixed(Rs1, 0), imm(&layout::C_SIMM6)]; [Rd, CImm]
    CAddi16sp "c.addi16sp" [] Any Addi 0x6101 [Slot::Fixed(Rd, SP), Slot::Fixed(Rs1, SP), imm(&layout::C_ADDI16SP)]; [Rd, CImm]
    CLui "c.lui" [] Any Lui 0x6001 [reg_req(Rd, 7, NotZeroOrSp), imm(&layout::C_LUI)]; [Rd, UImm20]
    CSrli "c.srli" [] Any Srli 0x8001 [prime(Rd, 7), Slot::Tie(Rs1), imm(&layout::C_SHAMT)]; [Rd, Shamt]
    CSrai "c.srai" [] Any Srai 0x8401 [prime(Rd, 7), Slot::Tie(Rs1), imm(&layout::C_SHAMT)]; [Rd, Shamt]
    CAndi "c.andi" [] Any Andi 0x8801 [prime(Rd, 7), Slot::Tie(Rs1), imm(&layout::C_SIMM6)]; [Rd, CImm]
    CSub "c.sub" [] Any Sub 0x8c01 [prime(Rd, 7), Slot::Tie(Rs1), prime(Rs2, 2)]; [Rd, Rs2]
    CXor "c.xor" [] Any Xor 0x8c21 [prime(Rd, 7), Slot::Tie(Rs1), prime(Rs2, 2)]; [Rd, Rs2]
    COr "c.or" [] Any Or 0x8c41 [prime(Rd, 7), Slot::Tie(Rs1), prime(Rs2, 2)]; [Rd, Rs2]
    CAnd "c.and" [] Any And 0x8c61 [prime(Rd, 7), Slot::Tie(Rs1), prime(Rs2, 2)]; [Rd, Rs2]
    CSubw "c.subw" [] Rv64Only Subw 0x9c01 [prime(Rd, 7), Slot::Tie(Rs1), prime(Rs2, 2)]; [Rd, Rs2]
    CAddw "c.addw" [] Rv64Only Addw 0x9c21 [prime(Rd, 7), Slot::Tie(Rs1), prime(Rs2, 2)]; [Rd, Rs2]
    CJ "c.j" [] Any Jal 0xa001 [Slot::Fixed(Rd, 0), imm(&layout::C_J)]; [CJumpOffset]
    CBeqz "c.beqz" [] Any Beq 0xc001 [prime(Rs1, 7), Slot::Fixed(Rs2, 0), imm(&layout::C_B)]; [Rs1, CBranchOffset]
    CBnez "c.bnez" [] Any Bne 0xe001 [prime(Rs1, 7), Slot::Fixed(Rs2, 0), imm(&layout::C_B)]; [Rs1, CBranchOffset]

    CSlli "c.slli" [] Any Slli 0x0002 [reg_req(Rd, 7, NonZero), Slot::Tie(Rs1), imm(&layout::C_SHAMT)]; [Rd, Shamt]
    CFldsp "c.fldsp" [D] Any Fld 0x2002 [reg(Rd, 7), Slot::Fixed(Rs1, SP), imm(&layout::C_LDSP)]; [FRd, MemOffset]
    CLwsp "c.lwsp" [] Any Lw 0x4002 [reg_req(Rd, 7, NonZero), Slot::Fixed(Rs1, SP), imm(&layout::C_LWSP)]; [Rd, MemOffset]
    CFlwsp "c.flwsp" [F] Rv32Only Flw 0x6002 [reg(Rd, 7), Slot::Fixed(Rs1, SP), imm(&layout::C_LWSP)]; [FRd, MemOffset]
    CLdsp "c.ldsp" [] Rv64Only Ld 0x6002 [reg_req(Rd, 7, NonZero), Slot::Fixed(Rs1, SP), imm(&layout::C_LDSP)]; [Rd, MemOffset]
    CJr "c.jr" [] Any Jalr 0x8002 [reg_req(Rs1, 7, NonZero), Slot::Fixed(Rd, 0)]; [Rs1]
    CMv "c.mv" [] Any Add 0x8002 [reg_req(Rd, 7, NonZero), Slot::Fixed(Rs1, 0), reg_req(Rs2, 2, NonZero)]; [Rd, Rs2]
    CEbreak "c.ebreak" [] Any Ebreak 0x9002 []; []
    CJalr "c.jalr" [] Any Jalr 0x9002 [reg_req(Rs1, 7, NonZero), Slot::Fixed(Rd, 1)]; [Rs1]
    CAdd "c.add" [] Any Add 0x9002 [reg_req(Rd, 7, NonZero), Slot::Tie(Rs1), reg_req(Rs2, 2, NonZero)]; [Rd, Rs2]
    CFsdsp "c.fsdsp" [D] Any Fsd 0xa002 [reg(Rs2, 2), Slot::Fixed(Rs1, SP), imm(&layout::C_SDSP)]; [FRs2, MemOffset]
    CSwsp "c.swsp" [] Any Sw 0xc002 [reg(Rs2, 2), Slot::Fixed(Rs1, SP), imm(&layout::C_SWSP)]; [Rs2, MemOffset]
    CFswsp "c.fswsp" [F] Rv32Only Fsw 0xe002 [reg(Rs2, 2), Slot::Fixed(Rs1, SP), imm(&layout::C_SWSP)]; [FRs2, MemOffset]
    CSdsp "c.sdsp" [] Rv64Only Sd 0xe002 [reg(Rs2, 2), Slot::Fixed(Rs1, SP), imm(&layout::C_SDSP)]; [Rs2, MemOffset]
}

impl CompressedOp {
    pub fn def(self) -> &'static CompressedDef {
        &CTABLE[self as usize]
    }

    pub fn mnemonic(self) -> &'static str {
        self.def().mnemonic
    }

    pub fn syntax(self) -> &'static [OperandKind] {
        self.def().syntax
    }

    pub fn expands_to(self) -> Op {
        self.def().op
    }

    pub fn all() -> impl Iterator<Item = CompressedOp> {
        CTABLE.iter().map(|def| def.cop)
    }
}

pub fn compressed_table() -> &'static [CompressedDef] {
    CTABLE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xlen::Xlen;

    #[test]
    fn rows_are_indexed_by_cop() {
        for (index, def) in CTABLE.iter().enumerate() {
            assert_eq!(def.cop as usize, index, "{}", def.mnemonic);
        }
    }

    #[test]
    fn every_halfword_decodes_to_at_most_one_form() {
        for xlen in [Xlen::Rv32, Xlen::Rv64] {
            for half in 0..=u16::MAX {
                if half & 0b11 == 0b11 {
                    continue;
                }
                let matches: Vec<_> = CTABLE
                    .iter()
                    .filter(|d| d.xlen.allows(xlen))
                    .filter(|d| d.encoding().decode(d.op, u32::from(half), xlen).is_some())
                    .map(|d| d.mnemonic)
                    .collect();
                assert!(matches.len() <= 1, "{half:#06x} on {xlen}: {matches:?}");
            }
        }
    }
}
