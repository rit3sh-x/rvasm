//! RISC-V functional simulator with a 5-stage pipeline timing model.
//!
//! Provides instruction execution, memory, CSR and syscall handling, hazard detection,
//! forwarding, branch prediction, and cycle-level pipeline statistics.
#![deny(unreachable_pub)]

mod exec;
mod fpu;
mod hart;
mod image;
mod info;
mod memory;
mod pipeline;
mod predictor;
mod simulator;
mod trace;

pub use hart::{Fault, HaltReason};
pub use image::{LoadImage, ProgramHasErrors, Segment};
pub use predictor::BranchPredictor;
pub use simulator::{SimConfig, SimSnapshot, Simulator};
pub use trace::{
    CycleSpan, ForwardPath, HISTORY_LIMIT, InstTiming, SimStats, StageName, StageSlot,
};
