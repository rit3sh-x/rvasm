//! The 32-bit instruction table. `Op`, mnemonic lookup, operand syntax, encode, decode and
//! disassembly all derive from the rows of [`instructions!`].

use crate::error::RegField::{Rd, Rs1, Rs2, Rs3};
use crate::extension::Extension;
use crate::layout::{self, Encoding, Slot, reg};
use crate::operand::OperandKind;
use crate::xlen::{Xlen, XlenReq};

/// A 32-bit instruction format and its fixed fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `rd, rs1, rs2`.
    R { opcode: u8, funct3: u8, funct7: u8 },
    /// `rd, rs1, rs2` with `rm` in funct3.
    RRm { opcode: u8, funct7: u8 },
    /// `rd, rs1` with a fixed rs2 field.
    R2 {
        opcode: u8,
        funct3: u8,
        funct7: u8,
        rs2: u8,
    },
    /// `rd, rs1` with a fixed rs2 field and `rm` in funct3.
    R2Rm { opcode: u8, funct7: u8, rs2: u8 },
    /// `rd, rs1, rs2, rs3` with `fmt` in bits 26:25 and `rm` in funct3.
    R4 { opcode: u8, fmt: u8 },
    /// `rd, rs1, imm[11:0]`.
    I { opcode: u8, funct3: u8 },
    /// `rd, rs1, shamt` with an XLEN-wide shamt; `funct7` occupies bits 31:25 (bit 25 is shamt[5] on RV64).
    Shift { opcode: u8, funct3: u8, funct7: u8 },
    /// `rd, rs1, shamt[4:0]`.
    ShiftW { opcode: u8, funct3: u8, funct7: u8 },
    /// `rs2, imm(rs1)`.
    S { opcode: u8, funct3: u8 },
    /// `rs1, rs2, offset`.
    B { funct3: u8 },
    /// `rd, imm[31:12]`.
    U { opcode: u8 },
    /// `rd, offset`.
    J { opcode: u8 },
    /// AMO with `aq`/`rl`: `rd, rs2, (rs1)`.
    Amo { funct3: u8, funct5: u8 },
    /// `lr`: `rd, (rs1)` with rs2 = 0.
    Lr { funct3: u8 },
    /// `rd, csr, rs1`.
    Csr { funct3: u8 },
    /// `rd, csr, zimm` with zimm in the rs1 field.
    CsrImm { funct3: u8 },
    /// `fence pred, succ` with fm = 0, rs1 = rd = 0.
    Fence,
    /// No operands: the whole word is fixed.
    Fixed(u32),
}

const OPCODE_SYSTEM: u32 = 0x73;
const OPCODE_AMO: u32 = 0x2f;
const OPCODE_BRANCH: u32 = 0x63;
const OPCODE_MISC_MEM: u32 = 0x0f;

static R_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), reg(Rs2, 20)];
static R_RM_SLOTS: [Slot; 4] = [reg(Rd, 7), reg(Rs1, 15), reg(Rs2, 20), Slot::Rm];
static R2_SLOTS: [Slot; 2] = [reg(Rd, 7), reg(Rs1, 15)];
static R2_RM_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), Slot::Rm];
static R4_SLOTS: [Slot; 5] = [
    reg(Rd, 7),
    reg(Rs1, 15),
    reg(Rs2, 20),
    reg(Rs3, 27),
    Slot::Rm,
];
static I_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), Slot::Imm(&layout::I_IMM)];
static SHIFT_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), Slot::Imm(&layout::SHAMT)];
static SHIFT_W_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), Slot::Imm(&layout::SHAMT_W)];
static S_SLOTS: [Slot; 3] = [reg(Rs1, 15), reg(Rs2, 20), Slot::Imm(&layout::S_IMM)];
static B_SLOTS: [Slot; 3] = [reg(Rs1, 15), reg(Rs2, 20), Slot::Imm(&layout::B_IMM)];
static U_SLOTS: [Slot; 2] = [reg(Rd, 7), Slot::Imm(&layout::U_IMM)];
static J_SLOTS: [Slot; 2] = [reg(Rd, 7), Slot::Imm(&layout::J_IMM)];
static AMO_SLOTS: [Slot; 4] = [reg(Rd, 7), reg(Rs1, 15), reg(Rs2, 20), Slot::AqRl];
static LR_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), Slot::AqRl];
static CSR_SLOTS: [Slot; 3] = [reg(Rd, 7), reg(Rs1, 15), Slot::Csr];
static CSR_IMM_SLOTS: [Slot; 3] = [reg(Rd, 7), Slot::Imm(&layout::ZIMM), Slot::Csr];
static FENCE_SLOTS: [Slot; 1] = [Slot::Imm(&layout::FENCE)];

impl Format {
    pub(crate) fn encoding(self) -> Encoding {
        let base = |opcode: u8, funct3: u8| u32::from(opcode) | (u32::from(funct3) << 12);
        let (template, slots): (u32, &'static [Slot]) = match self {
            Format::R {
                opcode,
                funct3,
                funct7,
            } => (base(opcode, funct3) | (u32::from(funct7) << 25), &R_SLOTS),
            Format::RRm { opcode, funct7 } => {
                (base(opcode, 0) | (u32::from(funct7) << 25), &R_RM_SLOTS)
            }
            Format::R2 {
                opcode,
                funct3,
                funct7,
                rs2,
            } => (
                base(opcode, funct3) | (u32::from(funct7) << 25) | (u32::from(rs2) << 20),
                &R2_SLOTS,
            ),
            Format::R2Rm {
                opcode,
                funct7,
                rs2,
            } => (
                base(opcode, 0) | (u32::from(funct7) << 25) | (u32::from(rs2) << 20),
                &R2_RM_SLOTS,
            ),
            Format::R4 { opcode, fmt } => (base(opcode, 0) | (u32::from(fmt) << 25), &R4_SLOTS),
            Format::I { opcode, funct3 } => (base(opcode, funct3), &I_SLOTS),
            Format::Shift {
                opcode,
                funct3,
                funct7,
            } => (
                base(opcode, funct3) | (u32::from(funct7) << 25),
                &SHIFT_SLOTS,
            ),
            Format::ShiftW {
                opcode,
                funct3,
                funct7,
            } => (
                base(opcode, funct3) | (u32::from(funct7) << 25),
                &SHIFT_W_SLOTS,
            ),
            Format::S { opcode, funct3 } => (base(opcode, funct3), &S_SLOTS),
            Format::B { funct3 } => (OPCODE_BRANCH | (u32::from(funct3) << 12), &B_SLOTS),
            Format::U { opcode } => (u32::from(opcode), &U_SLOTS),
            Format::J { opcode } => (u32::from(opcode), &J_SLOTS),
            Format::Amo { funct3, funct5 } => (
                OPCODE_AMO | (u32::from(funct3) << 12) | (u32::from(funct5) << 27),
                &AMO_SLOTS,
            ),
            Format::Lr { funct3 } => (
                OPCODE_AMO | (u32::from(funct3) << 12) | (0b00010 << 27),
                &LR_SLOTS,
            ),
            Format::Csr { funct3 } => (OPCODE_SYSTEM | (u32::from(funct3) << 12), &CSR_SLOTS),
            Format::CsrImm { funct3 } => {
                (OPCODE_SYSTEM | (u32::from(funct3) << 12), &CSR_IMM_SLOTS)
            }
            Format::Fence => (OPCODE_MISC_MEM, &FENCE_SLOTS),
            Format::Fixed(word) => (word, &[]),
        };
        Encoding {
            template,
            slots,
            width: 32,
        }
    }
}

/// One row of the instruction table.
#[derive(Debug)]
pub struct InstDef {
    pub op: Op,
    pub mnemonic: &'static str,
    pub extension: Extension,
    pub xlen: XlenReq,
    pub format: Format,
    /// Replaces `format` on RV64 (`rev8`, `zext.h`).
    pub format_rv64: Option<Format>,
    /// Operands in assembly order.
    pub syntax: &'static [OperandKind],
}

impl InstDef {
    pub fn format_for(&self, xlen: Xlen) -> Format {
        match (xlen, self.format_rv64) {
            (Xlen::Rv64, Some(format)) => format,
            _ => self.format,
        }
    }

    /// True for `lr`/`sc`/`amo*`, whose mnemonics take `.aq`, `.rl` and `.aqrl` suffixes.
    pub fn has_ordering(&self) -> bool {
        matches!(self.format, Format::Amo { .. } | Format::Lr { .. })
    }
}

macro_rules! instructions {
    ($( $op:ident $mn:literal $ext:ident $xlen:ident $fmt:expr $(, rv64: $fmt64:expr)? ; [$($kind:ident),*] )*) => {
        /// A 32-bit instruction: one variant per table row.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Op { $($op),* }

        pub(crate) static TABLE: &[InstDef] = &[$(
            InstDef {
                op: Op::$op,
                mnemonic: $mn,
                extension: Extension::$ext,
                xlen: XlenReq::$xlen,
                format: $fmt,
                format_rv64: instructions!(@opt $($fmt64)?),
                syntax: &[$(OperandKind::$kind),*],
            },
        )*];
    };
    (@opt) => { None };
    (@opt $e:expr) => { Some($e) };
}

const LOAD: u8 = 0x03;
const LOAD_FP: u8 = 0x07;
const OP_IMM: u8 = 0x13;
const OP_IMM_32: u8 = 0x1b;
const STORE: u8 = 0x23;
const STORE_FP: u8 = 0x27;
const OP: u8 = 0x33;
const OP_32: u8 = 0x3b;
const OP_FP: u8 = 0x53;

const fn r(opcode: u8, funct3: u8, funct7: u8) -> Format {
    Format::R {
        opcode,
        funct3,
        funct7,
    }
}
const fn rrm(funct7: u8) -> Format {
    Format::RRm {
        opcode: OP_FP,
        funct7,
    }
}
const fn r2(opcode: u8, funct3: u8, funct7: u8, rs2: u8) -> Format {
    Format::R2 {
        opcode,
        funct3,
        funct7,
        rs2,
    }
}
const fn r2rm(funct7: u8, rs2: u8) -> Format {
    Format::R2Rm {
        opcode: OP_FP,
        funct7,
        rs2,
    }
}
const fn r4(opcode: u8, fmt: u8) -> Format {
    Format::R4 { opcode, fmt }
}
const fn i(opcode: u8, funct3: u8) -> Format {
    Format::I { opcode, funct3 }
}
const fn sh(opcode: u8, funct3: u8, funct7: u8) -> Format {
    Format::Shift {
        opcode,
        funct3,
        funct7,
    }
}
const fn shw(funct3: u8, funct7: u8) -> Format {
    Format::ShiftW {
        opcode: OP_IMM_32,
        funct3,
        funct7,
    }
}
const fn s(opcode: u8, funct3: u8) -> Format {
    Format::S { opcode, funct3 }
}
const fn b(funct3: u8) -> Format {
    Format::B { funct3 }
}
const fn amo(funct3: u8, funct5: u8) -> Format {
    Format::Amo { funct3, funct5 }
}
const fn fp(funct3: u8, funct7: u8) -> Format {
    r(OP_FP, funct3, funct7)
}

instructions! {
    Lui "lui" I Any Format::U { opcode: 0x37 }; [Rd, UImm20]
    Auipc "auipc" I Any Format::U { opcode: 0x17 }; [Rd, UImm20]
    Jal "jal" I Any Format::J { opcode: 0x6f }; [Rd, JumpOffset]
    Jalr "jalr" I Any i(0x67, 0); [Rd, MemOffset]
    Beq "beq" I Any b(0); [Rs1, Rs2, BranchOffset]
    Bne "bne" I Any b(1); [Rs1, Rs2, BranchOffset]
    Blt "blt" I Any b(4); [Rs1, Rs2, BranchOffset]
    Bge "bge" I Any b(5); [Rs1, Rs2, BranchOffset]
    Bltu "bltu" I Any b(6); [Rs1, Rs2, BranchOffset]
    Bgeu "bgeu" I Any b(7); [Rs1, Rs2, BranchOffset]
    Lb "lb" I Any i(LOAD, 0); [Rd, MemOffset]
    Lh "lh" I Any i(LOAD, 1); [Rd, MemOffset]
    Lw "lw" I Any i(LOAD, 2); [Rd, MemOffset]
    Lbu "lbu" I Any i(LOAD, 4); [Rd, MemOffset]
    Lhu "lhu" I Any i(LOAD, 5); [Rd, MemOffset]
    Sb "sb" I Any s(STORE, 0); [Rs2, MemOffset]
    Sh "sh" I Any s(STORE, 1); [Rs2, MemOffset]
    Sw "sw" I Any s(STORE, 2); [Rs2, MemOffset]
    Addi "addi" I Any i(OP_IMM, 0); [Rd, Rs1, Imm12]
    Slti "slti" I Any i(OP_IMM, 2); [Rd, Rs1, Imm12]
    Sltiu "sltiu" I Any i(OP_IMM, 3); [Rd, Rs1, Imm12]
    Xori "xori" I Any i(OP_IMM, 4); [Rd, Rs1, Imm12]
    Ori "ori" I Any i(OP_IMM, 6); [Rd, Rs1, Imm12]
    Andi "andi" I Any i(OP_IMM, 7); [Rd, Rs1, Imm12]
    Slli "slli" I Any sh(OP_IMM, 1, 0x00); [Rd, Rs1, Shamt]
    Srli "srli" I Any sh(OP_IMM, 5, 0x00); [Rd, Rs1, Shamt]
    Srai "srai" I Any sh(OP_IMM, 5, 0x20); [Rd, Rs1, Shamt]
    Add "add" I Any r(OP, 0, 0x00); [Rd, Rs1, Rs2]
    Sub "sub" I Any r(OP, 0, 0x20); [Rd, Rs1, Rs2]
    Sll "sll" I Any r(OP, 1, 0x00); [Rd, Rs1, Rs2]
    Slt "slt" I Any r(OP, 2, 0x00); [Rd, Rs1, Rs2]
    Sltu "sltu" I Any r(OP, 3, 0x00); [Rd, Rs1, Rs2]
    Xor "xor" I Any r(OP, 4, 0x00); [Rd, Rs1, Rs2]
    Srl "srl" I Any r(OP, 5, 0x00); [Rd, Rs1, Rs2]
    Sra "sra" I Any r(OP, 5, 0x20); [Rd, Rs1, Rs2]
    Or "or" I Any r(OP, 6, 0x00); [Rd, Rs1, Rs2]
    And "and" I Any r(OP, 7, 0x00); [Rd, Rs1, Rs2]
    Fence "fence" I Any Format::Fence; [FencePred, FenceSucc]
    FenceTso "fence.tso" I Any Format::Fixed(0x8330_000f); []
    Ecall "ecall" I Any Format::Fixed(0x0000_0073); []
    Ebreak "ebreak" I Any Format::Fixed(0x0010_0073); []
    Sret "sret" I Any Format::Fixed(0x1020_0073); []
    Mret "mret" I Any Format::Fixed(0x3020_0073); []
    Wfi "wfi" I Any Format::Fixed(0x1050_0073); []

    Lwu "lwu" I Rv64Only i(LOAD, 6); [Rd, MemOffset]
    Ld "ld" I Rv64Only i(LOAD, 3); [Rd, MemOffset]
    Sd "sd" I Rv64Only s(STORE, 3); [Rs2, MemOffset]
    Addiw "addiw" I Rv64Only i(OP_IMM_32, 0); [Rd, Rs1, Imm12]
    Slliw "slliw" I Rv64Only shw(1, 0x00); [Rd, Rs1, ShamtW]
    Srliw "srliw" I Rv64Only shw(5, 0x00); [Rd, Rs1, ShamtW]
    Sraiw "sraiw" I Rv64Only shw(5, 0x20); [Rd, Rs1, ShamtW]
    Addw "addw" I Rv64Only r(OP_32, 0, 0x00); [Rd, Rs1, Rs2]
    Subw "subw" I Rv64Only r(OP_32, 0, 0x20); [Rd, Rs1, Rs2]
    Sllw "sllw" I Rv64Only r(OP_32, 1, 0x00); [Rd, Rs1, Rs2]
    Srlw "srlw" I Rv64Only r(OP_32, 5, 0x00); [Rd, Rs1, Rs2]
    Sraw "sraw" I Rv64Only r(OP_32, 5, 0x20); [Rd, Rs1, Rs2]

    FenceI "fence.i" Zifencei Any Format::Fixed(0x0000_100f); []

    Csrrw "csrrw" Zicsr Any Format::Csr { funct3: 1 }; [Rd, Csr, Rs1]
    Csrrs "csrrs" Zicsr Any Format::Csr { funct3: 2 }; [Rd, Csr, Rs1]
    Csrrc "csrrc" Zicsr Any Format::Csr { funct3: 3 }; [Rd, Csr, Rs1]
    Csrrwi "csrrwi" Zicsr Any Format::CsrImm { funct3: 5 }; [Rd, Csr, Zimm5]
    Csrrsi "csrrsi" Zicsr Any Format::CsrImm { funct3: 6 }; [Rd, Csr, Zimm5]
    Csrrci "csrrci" Zicsr Any Format::CsrImm { funct3: 7 }; [Rd, Csr, Zimm5]

    Mul "mul" M Any r(OP, 0, 0x01); [Rd, Rs1, Rs2]
    Mulh "mulh" M Any r(OP, 1, 0x01); [Rd, Rs1, Rs2]
    Mulhsu "mulhsu" M Any r(OP, 2, 0x01); [Rd, Rs1, Rs2]
    Mulhu "mulhu" M Any r(OP, 3, 0x01); [Rd, Rs1, Rs2]
    Div "div" M Any r(OP, 4, 0x01); [Rd, Rs1, Rs2]
    Divu "divu" M Any r(OP, 5, 0x01); [Rd, Rs1, Rs2]
    Rem "rem" M Any r(OP, 6, 0x01); [Rd, Rs1, Rs2]
    Remu "remu" M Any r(OP, 7, 0x01); [Rd, Rs1, Rs2]
    Mulw "mulw" M Rv64Only r(OP_32, 0, 0x01); [Rd, Rs1, Rs2]
    Divw "divw" M Rv64Only r(OP_32, 4, 0x01); [Rd, Rs1, Rs2]
    Divuw "divuw" M Rv64Only r(OP_32, 5, 0x01); [Rd, Rs1, Rs2]
    Remw "remw" M Rv64Only r(OP_32, 6, 0x01); [Rd, Rs1, Rs2]
    Remuw "remuw" M Rv64Only r(OP_32, 7, 0x01); [Rd, Rs1, Rs2]

    LrW "lr.w" A Any Format::Lr { funct3: 2 }; [Rd, MemNoOffset]
    ScW "sc.w" A Any amo(2, 0b00011); [Rd, Rs2, MemNoOffset]
    AmoswapW "amoswap.w" A Any amo(2, 0b00001); [Rd, Rs2, MemNoOffset]
    AmoaddW "amoadd.w" A Any amo(2, 0b00000); [Rd, Rs2, MemNoOffset]
    AmoxorW "amoxor.w" A Any amo(2, 0b00100); [Rd, Rs2, MemNoOffset]
    AmoandW "amoand.w" A Any amo(2, 0b01100); [Rd, Rs2, MemNoOffset]
    AmoorW "amoor.w" A Any amo(2, 0b01000); [Rd, Rs2, MemNoOffset]
    AmominW "amomin.w" A Any amo(2, 0b10000); [Rd, Rs2, MemNoOffset]
    AmomaxW "amomax.w" A Any amo(2, 0b10100); [Rd, Rs2, MemNoOffset]
    AmominuW "amominu.w" A Any amo(2, 0b11000); [Rd, Rs2, MemNoOffset]
    AmomaxuW "amomaxu.w" A Any amo(2, 0b11100); [Rd, Rs2, MemNoOffset]
    LrD "lr.d" A Rv64Only Format::Lr { funct3: 3 }; [Rd, MemNoOffset]
    ScD "sc.d" A Rv64Only amo(3, 0b00011); [Rd, Rs2, MemNoOffset]
    AmoswapD "amoswap.d" A Rv64Only amo(3, 0b00001); [Rd, Rs2, MemNoOffset]
    AmoaddD "amoadd.d" A Rv64Only amo(3, 0b00000); [Rd, Rs2, MemNoOffset]
    AmoxorD "amoxor.d" A Rv64Only amo(3, 0b00100); [Rd, Rs2, MemNoOffset]
    AmoandD "amoand.d" A Rv64Only amo(3, 0b01100); [Rd, Rs2, MemNoOffset]
    AmoorD "amoor.d" A Rv64Only amo(3, 0b01000); [Rd, Rs2, MemNoOffset]
    AmominD "amomin.d" A Rv64Only amo(3, 0b10000); [Rd, Rs2, MemNoOffset]
    AmomaxD "amomax.d" A Rv64Only amo(3, 0b10100); [Rd, Rs2, MemNoOffset]
    AmominuD "amominu.d" A Rv64Only amo(3, 0b11000); [Rd, Rs2, MemNoOffset]
    AmomaxuD "amomaxu.d" A Rv64Only amo(3, 0b11100); [Rd, Rs2, MemNoOffset]

    Flw "flw" F Any i(LOAD_FP, 2); [FRd, MemOffset]
    Fsw "fsw" F Any s(STORE_FP, 2); [FRs2, MemOffset]
    FmaddS "fmadd.s" F Any r4(0x43, 0); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FmsubS "fmsub.s" F Any r4(0x47, 0); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FnmsubS "fnmsub.s" F Any r4(0x4b, 0); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FnmaddS "fnmadd.s" F Any r4(0x4f, 0); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FaddS "fadd.s" F Any rrm(0x00); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FsubS "fsub.s" F Any rrm(0x04); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FmulS "fmul.s" F Any rrm(0x08); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FdivS "fdiv.s" F Any rrm(0x0c); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FsqrtS "fsqrt.s" F Any r2rm(0x2c, 0); [FRd, FRs1, OptionalRoundingMode]
    FsgnjS "fsgnj.s" F Any fp(0, 0x10); [FRd, FRs1, FRs2]
    FsgnjnS "fsgnjn.s" F Any fp(1, 0x10); [FRd, FRs1, FRs2]
    FsgnjxS "fsgnjx.s" F Any fp(2, 0x10); [FRd, FRs1, FRs2]
    FminS "fmin.s" F Any fp(0, 0x14); [FRd, FRs1, FRs2]
    FmaxS "fmax.s" F Any fp(1, 0x14); [FRd, FRs1, FRs2]
    FcvtWS "fcvt.w.s" F Any r2rm(0x60, 0); [Rd, FRs1, OptionalRoundingMode]
    FcvtWuS "fcvt.wu.s" F Any r2rm(0x60, 1); [Rd, FRs1, OptionalRoundingMode]
    FmvXW "fmv.x.w" F Any r2(OP_FP, 0, 0x70, 0); [Rd, FRs1]
    FeqS "feq.s" F Any fp(2, 0x50); [Rd, FRs1, FRs2]
    FltS "flt.s" F Any fp(1, 0x50); [Rd, FRs1, FRs2]
    FleS "fle.s" F Any fp(0, 0x50); [Rd, FRs1, FRs2]
    FclassS "fclass.s" F Any r2(OP_FP, 1, 0x70, 0); [Rd, FRs1]
    FcvtSW "fcvt.s.w" F Any r2rm(0x68, 0); [FRd, Rs1, OptionalRoundingMode]
    FcvtSWu "fcvt.s.wu" F Any r2rm(0x68, 1); [FRd, Rs1, OptionalRoundingMode]
    FmvWX "fmv.w.x" F Any r2(OP_FP, 0, 0x78, 0); [FRd, Rs1]
    FcvtLS "fcvt.l.s" F Rv64Only r2rm(0x60, 2); [Rd, FRs1, OptionalRoundingMode]
    FcvtLuS "fcvt.lu.s" F Rv64Only r2rm(0x60, 3); [Rd, FRs1, OptionalRoundingMode]
    FcvtSL "fcvt.s.l" F Rv64Only r2rm(0x68, 2); [FRd, Rs1, OptionalRoundingMode]
    FcvtSLu "fcvt.s.lu" F Rv64Only r2rm(0x68, 3); [FRd, Rs1, OptionalRoundingMode]

    Fld "fld" D Any i(LOAD_FP, 3); [FRd, MemOffset]
    Fsd "fsd" D Any s(STORE_FP, 3); [FRs2, MemOffset]
    FmaddD "fmadd.d" D Any r4(0x43, 1); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FmsubD "fmsub.d" D Any r4(0x47, 1); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FnmsubD "fnmsub.d" D Any r4(0x4b, 1); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FnmaddD "fnmadd.d" D Any r4(0x4f, 1); [FRd, FRs1, FRs2, FRs3, OptionalRoundingMode]
    FaddD "fadd.d" D Any rrm(0x01); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FsubD "fsub.d" D Any rrm(0x05); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FmulD "fmul.d" D Any rrm(0x09); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FdivD "fdiv.d" D Any rrm(0x0d); [FRd, FRs1, FRs2, OptionalRoundingMode]
    FsqrtD "fsqrt.d" D Any r2rm(0x2d, 0); [FRd, FRs1, OptionalRoundingMode]
    FsgnjD "fsgnj.d" D Any fp(0, 0x11); [FRd, FRs1, FRs2]
    FsgnjnD "fsgnjn.d" D Any fp(1, 0x11); [FRd, FRs1, FRs2]
    FsgnjxD "fsgnjx.d" D Any fp(2, 0x11); [FRd, FRs1, FRs2]
    FminD "fmin.d" D Any fp(0, 0x15); [FRd, FRs1, FRs2]
    FmaxD "fmax.d" D Any fp(1, 0x15); [FRd, FRs1, FRs2]
    FcvtSD "fcvt.s.d" D Any r2rm(0x20, 1); [FRd, FRs1, OptionalRoundingMode]
    FcvtDS "fcvt.d.s" D Any r2rm(0x21, 0); [FRd, FRs1, OptionalRoundingModeRne]
    FeqD "feq.d" D Any fp(2, 0x51); [Rd, FRs1, FRs2]
    FltD "flt.d" D Any fp(1, 0x51); [Rd, FRs1, FRs2]
    FleD "fle.d" D Any fp(0, 0x51); [Rd, FRs1, FRs2]
    FclassD "fclass.d" D Any r2(OP_FP, 1, 0x71, 0); [Rd, FRs1]
    FcvtWD "fcvt.w.d" D Any r2rm(0x61, 0); [Rd, FRs1, OptionalRoundingMode]
    FcvtWuD "fcvt.wu.d" D Any r2rm(0x61, 1); [Rd, FRs1, OptionalRoundingMode]
    FcvtDW "fcvt.d.w" D Any r2rm(0x69, 0); [FRd, Rs1, OptionalRoundingModeRne]
    FcvtDWu "fcvt.d.wu" D Any r2rm(0x69, 1); [FRd, Rs1, OptionalRoundingModeRne]
    FcvtLD "fcvt.l.d" D Rv64Only r2rm(0x61, 2); [Rd, FRs1, OptionalRoundingMode]
    FcvtLuD "fcvt.lu.d" D Rv64Only r2rm(0x61, 3); [Rd, FRs1, OptionalRoundingMode]
    FmvXD "fmv.x.d" D Rv64Only r2(OP_FP, 0, 0x71, 0); [Rd, FRs1]
    FcvtDL "fcvt.d.l" D Rv64Only r2rm(0x69, 2); [FRd, Rs1, OptionalRoundingMode]
    FcvtDLu "fcvt.d.lu" D Rv64Only r2rm(0x69, 3); [FRd, Rs1, OptionalRoundingMode]
    FmvDX "fmv.d.x" D Rv64Only r2(OP_FP, 0, 0x79, 0); [FRd, Rs1]

    Sh1add "sh1add" Zba Any r(OP, 2, 0x10); [Rd, Rs1, Rs2]
    Sh2add "sh2add" Zba Any r(OP, 4, 0x10); [Rd, Rs1, Rs2]
    Sh3add "sh3add" Zba Any r(OP, 6, 0x10); [Rd, Rs1, Rs2]
    AddUw "add.uw" Zba Rv64Only r(OP_32, 0, 0x04); [Rd, Rs1, Rs2]
    Sh1addUw "sh1add.uw" Zba Rv64Only r(OP_32, 2, 0x10); [Rd, Rs1, Rs2]
    Sh2addUw "sh2add.uw" Zba Rv64Only r(OP_32, 4, 0x10); [Rd, Rs1, Rs2]
    Sh3addUw "sh3add.uw" Zba Rv64Only r(OP_32, 6, 0x10); [Rd, Rs1, Rs2]
    SlliUw "slli.uw" Zba Rv64Only sh(OP_IMM_32, 1, 0x04); [Rd, Rs1, Shamt]

    Andn "andn" Zbb Any r(OP, 7, 0x20); [Rd, Rs1, Rs2]
    Orn "orn" Zbb Any r(OP, 6, 0x20); [Rd, Rs1, Rs2]
    Xnor "xnor" Zbb Any r(OP, 4, 0x20); [Rd, Rs1, Rs2]
    Clz "clz" Zbb Any r2(OP_IMM, 1, 0x30, 0); [Rd, Rs1]
    Ctz "ctz" Zbb Any r2(OP_IMM, 1, 0x30, 1); [Rd, Rs1]
    Cpop "cpop" Zbb Any r2(OP_IMM, 1, 0x30, 2); [Rd, Rs1]
    Max "max" Zbb Any r(OP, 6, 0x05); [Rd, Rs1, Rs2]
    Maxu "maxu" Zbb Any r(OP, 7, 0x05); [Rd, Rs1, Rs2]
    Min "min" Zbb Any r(OP, 4, 0x05); [Rd, Rs1, Rs2]
    Minu "minu" Zbb Any r(OP, 5, 0x05); [Rd, Rs1, Rs2]
    SextB "sext.b" Zbb Any r2(OP_IMM, 1, 0x30, 4); [Rd, Rs1]
    SextH "sext.h" Zbb Any r2(OP_IMM, 1, 0x30, 5); [Rd, Rs1]
    ZextH "zext.h" Zbb Any r2(OP, 4, 0x04, 0), rv64: r2(OP_32, 4, 0x04, 0); [Rd, Rs1]
    Rol "rol" Zbb Any r(OP, 1, 0x30); [Rd, Rs1, Rs2]
    Ror "ror" Zbb Any r(OP, 5, 0x30); [Rd, Rs1, Rs2]
    Rori "rori" Zbb Any sh(OP_IMM, 5, 0x30); [Rd, Rs1, Shamt]
    OrcB "orc.b" Zbb Any r2(OP_IMM, 5, 0x14, 7); [Rd, Rs1]
    Rev8 "rev8" Zbb Any r2(OP_IMM, 5, 0x34, 0x18), rv64: r2(OP_IMM, 5, 0x35, 0x18); [Rd, Rs1]
    Clzw "clzw" Zbb Rv64Only r2(OP_IMM_32, 1, 0x30, 0); [Rd, Rs1]
    Ctzw "ctzw" Zbb Rv64Only r2(OP_IMM_32, 1, 0x30, 1); [Rd, Rs1]
    Cpopw "cpopw" Zbb Rv64Only r2(OP_IMM_32, 1, 0x30, 2); [Rd, Rs1]
    Rolw "rolw" Zbb Rv64Only r(OP_32, 1, 0x30); [Rd, Rs1, Rs2]
    Rorw "rorw" Zbb Rv64Only r(OP_32, 5, 0x30); [Rd, Rs1, Rs2]
    Roriw "roriw" Zbb Rv64Only shw(5, 0x30); [Rd, Rs1, ShamtW]

    Bclr "bclr" Zbs Any r(OP, 1, 0x24); [Rd, Rs1, Rs2]
    Bclri "bclri" Zbs Any sh(OP_IMM, 1, 0x24); [Rd, Rs1, Shamt]
    Bext "bext" Zbs Any r(OP, 5, 0x24); [Rd, Rs1, Rs2]
    Bexti "bexti" Zbs Any sh(OP_IMM, 5, 0x24); [Rd, Rs1, Shamt]
    Binv "binv" Zbs Any r(OP, 1, 0x34); [Rd, Rs1, Rs2]
    Binvi "binvi" Zbs Any sh(OP_IMM, 1, 0x34); [Rd, Rs1, Shamt]
    Bset "bset" Zbs Any r(OP, 1, 0x14); [Rd, Rs1, Rs2]
    Bseti "bseti" Zbs Any sh(OP_IMM, 1, 0x14); [Rd, Rs1, Shamt]
}

impl Op {
    pub fn def(self) -> &'static InstDef {
        &TABLE[self as usize]
    }

    pub fn mnemonic(self) -> &'static str {
        self.def().mnemonic
    }

    pub fn extension(self) -> Extension {
        self.def().extension
    }

    pub fn syntax(self) -> &'static [OperandKind] {
        self.def().syntax
    }

    pub fn all() -> impl Iterator<Item = Op> {
        TABLE.iter().map(|def| def.op)
    }
}

/// Every row of the 32-bit table.
pub fn table() -> &'static [InstDef] {
    TABLE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_indexed_by_op() {
        for (index, def) in TABLE.iter().enumerate() {
            assert_eq!(def.op as usize, index, "{}", def.mnemonic);
        }
    }

    #[test]
    fn mnemonics_are_unique() {
        let mut names: Vec<_> = TABLE.iter().map(|d| d.mnemonic).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len());
    }

    #[test]
    fn encodings_do_not_overlap() {
        for xlen in [Xlen::Rv32, Xlen::Rv64] {
            let rows: Vec<_> = TABLE
                .iter()
                .filter(|d| d.xlen.allows(xlen))
                .map(|d| (d.mnemonic, d.format_for(xlen).encoding()))
                .collect();
            for (i, (a_name, a)) in rows.iter().enumerate() {
                for (b_name, b) in &rows[i + 1..] {
                    let common = a.mask() & b.mask();
                    assert_ne!(
                        a.template & common,
                        b.template & common,
                        "{a_name} overlaps {b_name} on {xlen}"
                    );
                }
            }
        }
    }
}
