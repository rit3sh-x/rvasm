//! The RISC-V ISA: targets, registers, CSRs, and one instruction table from which encoding,
//! compression, decoding and disassembly derive.

mod compress;
mod config;
pub mod csr;
mod ctable;
mod decode;
mod disasm;
mod encode;
mod error;
mod extension;
mod inst;
mod layout;
mod mnemonic;
mod operand;
mod reg;
mod table;
mod xlen;

pub use compress::{Compressed, compress, compress_form};
pub use config::IsaConfig;
pub use ctable::{CompressedDef, CompressedOp, compressed_table};
pub use decode::decode;
pub use disasm::InstDisplay;
pub use encode::{encode, encode_compressed};
pub use error::{
    DecodeError, EncodeError, ImmRange, OperandError, ParseIsaError, ParseOperandError,
    ParseRegError, RegField, RegRequirement,
};
pub use extension::{Extension, ExtensionSet};
pub use inst::{Decoded, Inst};
pub use mnemonic::{Form, MnemonicMatch, lookup};
pub use operand::{FenceSet, Operand, OperandKind, RoundingMode};
pub use reg::{FReg, Reg};
pub use table::{Format, InstDef, Op, table};
pub use xlen::{Xlen, XlenReq};
