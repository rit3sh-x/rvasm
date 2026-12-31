use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

use riscv_isa::{DecodeError, Decoded, Extension, IsaConfig, Xlen, decode};
use thiserror::Error;

use crate::exec::Effects;
use crate::image::{INITIAL_GP, INITIAL_SP, LoadImage};
use crate::memory::Memory;

/// The outcome of a branch or jump. Jumps are always taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ControlFlow {
    pub taken: bool,
    pub target: u64,
}

/// Why execution stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HaltReason {
    Exit(i64),
    Ebreak,
    EndOfText,
    Fault(Fault),
}

impl fmt::Display for HaltReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HaltReason::Exit(_) => f.write_str("exit"),
            HaltReason::Ebreak => f.write_str("ebreak"),
            HaltReason::EndOfText => f.write_str("end of text"),
            HaltReason::Fault(fault) => write!(f, "fault: {fault}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Fault {
    #[error("{error} at {pc:#x}")]
    Decode { pc: u64, error: DecodeError },
    #[error("misaligned instruction fetch at {pc:#x}")]
    MisalignedFetch { pc: u64 },
    #[error("`{mnemonic}` is not supported by the simulator (at {pc:#x})")]
    Unsupported { pc: u64, mnemonic: &'static str },
    #[error("illegal access to CSR {csr:#x} at {pc:#x}")]
    IllegalCsr { pc: u64, csr: u16 },
    #[error("invalid rounding mode {frm} in frm at {pc:#x}")]
    InvalidRoundingMode { pc: u64, frm: u8 },
    #[error("unknown syscall {number} at {pc:#x}")]
    UnknownSyscall { pc: u64, number: u64 },
}

/// One instruction that ran to completion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Retired {
    pub pc: u64,
    pub inst: Decoded,
    pub control: Option<ControlFlow>,
    /// Set when this instruction stopped the hart.
    pub halt: Option<HaltReason>,
}

/// Architectural state of one RISC-V hart plus its memory and console.
#[derive(Debug, Clone)]
pub(crate) struct Hart {
    pub(crate) isa: IsaConfig,
    pub(crate) x: [u64; 32],
    pub(crate) f: [u64; 32],
    pub(crate) pc: u64,
    pub(crate) fcsr: u8,
    pub(crate) machine: MachineCsrs,
    pub(crate) instret: u64,
    pub(crate) mem: Memory,
    pub(crate) console: Vec<u8>,
    text_range: Range<u64>,
    decode_cache: HashMap<u64, Decoded>,
    halted: Option<HaltReason>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MachineCsrs {
    pub mstatus: u64,
    pub mscratch: u64,
    pub mtvec: u64,
    pub mepc: u64,
    pub mcause: u64,
    pub mtval: u64,
}

impl Hart {
    pub(crate) fn new(image: &LoadImage) -> Hart {
        let mut mem = Memory::new();
        for segment in &image.segments {
            mem.write_bytes(segment.address, &segment.bytes);
        }
        let mut hart = Hart {
            isa: image.isa,
            x: [0; 32],
            f: [0; 32],
            pc: 0,
            fcsr: 0,
            machine: MachineCsrs::default(),
            instret: 0,
            mem,
            console: Vec::new(),
            text_range: image.text_range.clone(),
            decode_cache: HashMap::new(),
            halted: None,
        };
        hart.pc = hart.mask(image.entry);
        hart.x[2] = hart.sext(INITIAL_SP);
        hart.x[3] = hart.sext(INITIAL_GP);
        hart
    }

    pub(crate) fn isa(&self) -> IsaConfig {
        self.isa
    }

    pub(crate) fn pc(&self) -> u64 {
        self.pc
    }

    /// Integer register `index`, sign-extended from XLEN to 64 bits.
    pub(crate) fn x(&self, index: u8) -> u64 {
        self.x[usize::from(index & 31)]
    }

    /// FP register `index` as raw bits; singles are NaN-boxed.
    pub(crate) fn f(&self, index: u8) -> u64 {
        self.f[usize::from(index & 31)]
    }

    pub(crate) fn memory(&self) -> &Memory {
        &self.mem
    }

    pub(crate) fn console(&self) -> &[u8] {
        &self.console
    }

    pub(crate) fn halted(&self) -> Option<&HaltReason> {
        self.halted.as_ref()
    }

    pub(crate) fn sext(&self, v: u64) -> u64 {
        match self.isa.xlen {
            Xlen::Rv32 => v as i32 as i64 as u64,
            Xlen::Rv64 => v,
        }
    }

    /// Zero-extends the low XLEN bits: addresses and unsigned operands.
    pub(crate) fn mask(&self, v: u64) -> u64 {
        match self.isa.xlen {
            Xlen::Rv32 => v & 0xffff_ffff,
            Xlen::Rv64 => v,
        }
    }

    /// Fetches and decodes the instruction at `pc` without changing architectural state.
    pub(crate) fn fetch(&mut self, pc: u64) -> Result<Decoded, HaltReason> {
        if !self.text_range.contains(&pc) {
            return Err(HaltReason::EndOfText);
        }
        let align = if self.isa.supports(Extension::C) {
            2
        } else {
            4
        };
        if !pc.is_multiple_of(align) {
            return Err(HaltReason::Fault(Fault::MisalignedFetch { pc }));
        }
        if let Some(d) = self.decode_cache.get(&pc) {
            return Ok(*d);
        }
        let bits = self.mem.load(pc, 4) as u32;
        let d = decode(bits, &self.isa)
            .map_err(|error| HaltReason::Fault(Fault::Decode { pc, error }))?;
        let _ = self.decode_cache.insert(pc, d);
        Ok(d)
    }

    /// Executes exactly one instruction. `Err` means nothing retired and the hart is halted.
    pub(crate) fn step(&mut self) -> Result<Retired, HaltReason> {
        if let Some(reason) = &self.halted {
            return Err(reason.clone());
        }
        let pc = self.pc;
        let result = self.fetch(pc).and_then(|d| {
            let mut fx = Effects::new(self.mask(pc.wrapping_add(u64::from(d.size()))));
            self.execute(&d.inst, pc, &mut fx)
                .map_err(HaltReason::Fault)?;
            self.accrue_fflags(&fx);
            Ok((d, fx))
        });
        let (inst, fx) = match result {
            Ok(ok) => ok,
            Err(reason) => {
                self.halted = Some(reason.clone());
                return Err(reason);
            }
        };
        self.pc = fx.next_pc;
        self.instret += 1;
        self.halted.clone_from(&fx.halt);
        Ok(Retired {
            pc,
            inst,
            control: fx.control,
            halt: fx.halt,
        })
    }

    pub(crate) fn invalidate_text(&mut self, addr: u64, len: u64) {
        let end = addr.saturating_add(len);
        if addr < self.text_range.end && end > self.text_range.start.saturating_sub(2) {
            self.decode_cache.clear();
        }
    }

    pub(crate) fn flush_decode_cache(&mut self) {
        self.decode_cache.clear();
    }
}
