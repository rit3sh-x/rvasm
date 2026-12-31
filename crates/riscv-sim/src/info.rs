//! Timing-relevant facts about an instruction, derived from the `riscv-isa` table rows rather
//! than from per-instruction cases.

use std::fmt;

use riscv_isa::{FReg, Format, Inst, Op, OperandKind, Reg};

/// A register an instruction reads or writes. Display gives the ABI name (`a0`, `fa0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RegId {
    X(u8),
    F(u8),
}

impl fmt::Display for RegId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match *self {
            RegId::X(i) => Reg::new(i & 31).map(Reg::abi_name),
            RegId::F(i) => FReg::new(i & 31).map(FReg::abi_name),
        };
        match name {
            Some(name) => f.write_str(name),
            None => write!(f, "{self:?}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstClass {
    Alu,
    Load,
    Store,
    /// `lr`, `sc` and `amo*`: like loads, their result is ready after MEM.
    Atomic,
    Branch,
    Jump,
    /// `ecall`, `ebreak`, CSR access, fences.
    System,
}

impl InstClass {
    pub(crate) fn of(op: Op) -> InstClass {
        match op.def().format {
            Format::I {
                opcode: 0x03 | 0x07,
                ..
            } => InstClass::Load,
            Format::I { opcode: 0x67, .. } | Format::J { .. } => InstClass::Jump,
            Format::S { .. } => InstClass::Store,
            Format::B { .. } => InstClass::Branch,
            Format::Amo { .. } | Format::Lr { .. } => InstClass::Atomic,
            Format::Csr { .. } | Format::CsrImm { .. } | Format::Fence | Format::Fixed(_) => {
                InstClass::System
            }
            _ => InstClass::Alu,
        }
    }

    /// The result is produced in MEM, not EX.
    pub(crate) fn result_after_mem(self) -> bool {
        matches!(self, InstClass::Load | InstClass::Atomic)
    }

    pub(crate) fn is_control(self) -> bool {
        matches!(self, InstClass::Branch | InstClass::Jump)
    }
}

/// Registers an instruction reads and writes. `x0` never appears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstInfo {
    pub class: InstClass,
    pub reads: Vec<RegId>,
    pub write: Option<RegId>,
    /// For stores, the register holding the data (needed in MEM, not EX).
    pub store_data: Option<RegId>,
}

const SYSCALL_READS: [u8; 4] = [17, 10, 11, 12];

impl InstInfo {
    pub(crate) fn of(inst: &Inst) -> InstInfo {
        let class = InstClass::of(inst.op);
        let mut reads = Vec::new();
        let mut write = None;
        let mut store_data = None;
        for kind in inst.op.syntax() {
            match kind {
                OperandKind::Rd => write = Some(RegId::X(inst.rd)),
                OperandKind::FRd => write = Some(RegId::F(inst.rd)),
                OperandKind::Rs1 | OperandKind::MemOffset | OperandKind::MemNoOffset => {
                    reads.push(RegId::X(inst.rs1));
                }
                OperandKind::Rs2 => reads.push(RegId::X(inst.rs2)),
                OperandKind::FRs1 => reads.push(RegId::F(inst.rs1)),
                OperandKind::FRs2 => reads.push(RegId::F(inst.rs2)),
                OperandKind::FRs3 => reads.push(RegId::F(inst.rs3)),
                _ => {}
            }
            if class == InstClass::Store {
                store_data = match kind {
                    OperandKind::Rs2 => Some(RegId::X(inst.rs2)),
                    OperandKind::FRs2 => Some(RegId::F(inst.rs2)),
                    _ => store_data,
                };
            }
        }
        if inst.op == Op::Ecall {
            reads.extend(SYSCALL_READS.map(RegId::X));
            write = Some(RegId::X(10));
        }
        reads.retain(|r| *r != RegId::X(0));
        reads.dedup();
        InstInfo {
            class,
            reads,
            write: write.filter(|w| *w != RegId::X(0)),
            store_data,
        }
    }
}

#[cfg(test)]
mod tests {
    use riscv_isa::{Inst, Op};

    use super::*;

    #[test]
    fn derives_reads_writes_and_class() {
        let lw = Inst {
            rd: 10,
            rs1: 2,
            imm: 8,
            ..Inst::new(Op::Lw)
        };
        let info = InstInfo::of(&lw);
        assert_eq!(info.class, InstClass::Load);
        assert_eq!(info.reads, [RegId::X(2)]);
        assert_eq!(info.write, Some(RegId::X(10)));

        let sw = Inst {
            rs1: 2,
            rs2: 10,
            ..Inst::new(Op::Sw)
        };
        let info = InstInfo::of(&sw);
        assert_eq!(info.class, InstClass::Store);
        assert_eq!(info.store_data, Some(RegId::X(10)));
        assert_eq!(info.write, None);

        let fsd = Inst {
            rs1: 2,
            rs2: 3,
            ..Inst::new(Op::Fsd)
        };
        assert_eq!(InstInfo::of(&fsd).store_data, Some(RegId::F(3)));

        let jal = Inst {
            rd: 0,
            imm: 8,
            ..Inst::new(Op::Jal)
        };
        assert_eq!(InstInfo::of(&jal).class, InstClass::Jump);
        assert_eq!(InstInfo::of(&jal).write, None);
        assert_eq!(InstClass::of(Op::Jalr), InstClass::Jump);
        assert_eq!(InstClass::of(Op::Flw), InstClass::Load);
        assert_eq!(InstClass::of(Op::AmoaddW), InstClass::Atomic);
        assert_eq!(InstClass::of(Op::Ecall), InstClass::System);
        assert_eq!(InstClass::of(Op::FaddD), InstClass::Alu);
    }
}
