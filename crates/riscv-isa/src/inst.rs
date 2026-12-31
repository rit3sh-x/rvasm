use crate::ctable::CompressedOp;
use crate::error::RegField;
use crate::operand::{OperandKind, RoundingMode};
use crate::table::Op;
use crate::xlen::Xlen;

/// A decoded or encodable 32-bit instruction.
///
/// Register fields hold indices `0..=31`; whether an index names an `x` or `f` register follows
/// the op's syntax. Fields the op does not use stay at their [`Inst::new`] defaults, and `encode`
/// rejects anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Inst {
    pub op: Op,
    pub rd: u8,
    pub rs1: u8,
    pub rs2: u8,
    pub rs3: u8,
    /// Immediate, sign-extended to `i64`. Branch and jump offsets are byte offsets relative to this
    /// instruction's pc. For `lui`/`auipc` it is the raw 20-bit field (`0..=0xfffff`), not the
    /// shifted value.
    pub imm: i64,
    /// CSR address (`0..=0xfff`) for `csrr*` ops.
    pub csr: u16,
    pub rm: RoundingMode,
    pub aq: bool,
    pub rl: bool,
}

impl Inst {
    /// An instance of `op` with every field at its default, `rm` is `Rne` for ops whose rounding
    /// mode defaults to `rne` and `Dyn` otherwise.
    pub fn new(op: Op) -> Inst {
        let rm = if op.syntax().contains(&OperandKind::OptionalRoundingModeRne) {
            RoundingMode::Rne
        } else {
            RoundingMode::Dyn
        };
        Inst {
            op,
            rd: 0,
            rs1: 0,
            rs2: 0,
            rs3: 0,
            imm: 0,
            csr: 0,
            rm,
            aq: false,
            rl: false,
        }
    }

    pub fn reg(&self, field: RegField) -> u8 {
        match field {
            RegField::Rd => self.rd,
            RegField::Rs1 => self.rs1,
            RegField::Rs2 => self.rs2,
            RegField::Rs3 => self.rs3,
        }
    }

    pub(crate) fn reg_mut(&mut self, field: RegField) -> &mut u8 {
        match field {
            RegField::Rd => &mut self.rd,
            RegField::Rs1 => &mut self.rs1,
            RegField::Rs2 => &mut self.rs2,
            RegField::Rs3 => &mut self.rs3,
        }
    }

    /// The mnemonic including any `.aq`/`.rl`/`.aqrl` suffix.
    pub fn mnemonic(&self) -> String {
        let base = self.op.mnemonic();
        match (self.aq, self.rl) {
            (false, false) => base.to_owned(),
            (true, false) => format!("{base}.aq"),
            (false, true) => format!("{base}.rl"),
            (true, true) => format!("{base}.aqrl"),
        }
    }
}

/// The result of [`crate::decode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Decoded {
    /// The instruction, expanded to its 32-bit equivalent when it came from a 16-bit encoding.
    pub inst: Inst,
    /// The compressed form, when the encoding was 16 bits.
    pub compressed: Option<CompressedOp>,
    /// The XLEN it was decoded for; disassembly of CSR names depends on it.
    pub xlen: Xlen,
}

impl Decoded {
    /// Encoded length in bytes: 2 or 4.
    pub fn size(&self) -> u32 {
        if self.compressed.is_some() { 2 } else { 4 }
    }
}
