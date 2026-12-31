use std::ops::Range;

use riscv_asm::Program;
use riscv_isa::IsaConfig;
use thiserror::Error;

pub(crate) const INITIAL_SP: u64 = 0x7fff_fff0;
pub(crate) const INITIAL_GP: u64 = 0x1000_0800;

/// A flat, fully linked program ready to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadImage {
    pub isa: IsaConfig,
    pub entry: u64,
    pub segments: Vec<Segment>,
    /// Fetching outside this range halts with "end of text".
    pub text_range: Range<u64>,
}

/// One section's initialized bytes placed in memory. `.bss` needs no segment bytes because memory
/// is zero-filled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub address: u64,
    pub bytes: Vec<u8>,
}

/// Returned by [`LoadImage::from_program`] for a program whose assembly reported errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the program has assembly errors and cannot run")]
pub struct ProgramHasErrors;

impl LoadImage {
    pub fn from_program(program: &Program) -> Result<LoadImage, ProgramHasErrors> {
        if !program.is_ok() {
            return Err(ProgramHasErrors);
        }
        let text_range = program
            .sections
            .iter()
            .filter(|s| s.executable)
            .map(|s| s.address..s.address + s.size)
            .reduce(|a, b| a.start.min(b.start)..a.end.max(b.end))
            .unwrap_or(program.entry..program.entry);
        let segments = program
            .sections
            .iter()
            .map(|s| Segment {
                address: s.address,
                bytes: s.bytes.clone(),
            })
            .collect();
        Ok(LoadImage {
            isa: program.target,
            entry: program.entry,
            segments,
            text_range,
        })
    }
}
