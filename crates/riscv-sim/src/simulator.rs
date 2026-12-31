use riscv_isa::{Extension, Xlen};

use crate::hart::{HaltReason, Hart};
use crate::image::LoadImage;
use crate::info::InstClass;
use crate::pipeline::{Pipeline, halt_event};
use crate::predictor::BranchPredictor;
use crate::trace::{CycleSpan, ForwardPath, InstTiming, SimStats, StageName, StageSlot, Trace};

/// Timing configuration. Architectural results are identical under every configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SimConfig {
    /// `false`: one instruction per step, CPI 1.
    pub pipeline: bool,
    pub forwarding: bool,
    pub branch_prediction: BranchPredictor,
}

impl Default for SimConfig {
    fn default() -> SimConfig {
        SimConfig {
            pipeline: true,
            forwarding: true,
            branch_prediction: BranchPredictor::StaticNotTaken,
        }
    }
}

/// The simulator's state after a step, field for field the contract's `SimSnapshot`.
#[derive(Debug, Clone, PartialEq)]
pub struct SimSnapshot {
    pub xlen: Xlen,
    /// The next instruction to execute architecturally.
    pub pc: u64,
    pub cycle: u64,
    /// True once nothing is left in flight.
    pub halted: bool,
    pub exit_code: Option<i64>,
    /// Display gives the contract strings: `"exit"`, `"ebreak"`, `"end of text"`, `"fault: ..."`.
    pub halt_reason: Option<HaltReason>,
    /// Zero-extended to XLEN.
    pub registers: [u64; 32],
    /// Present when F is enabled; zero-extended to FLEN.
    pub fregisters: Option<[u64; 32]>,
    /// 64 with D, 32 with F only, 0 without F.
    pub flen: u32,
    /// IF, ID, EX, MEM, WB in that order. Non-pipelined mode uses only EX.
    pub pipeline: [StageSlot; 5],
    pub forwards: Vec<ForwardPath>,
    pub events: Vec<String>,
    pub stats: SimStats,
    pub console: String,
}

impl SimSnapshot {
    /// Registers as `0x`-prefixed hex, XLEN/4 digits.
    pub fn register_hex(&self) -> Vec<String> {
        let digits = (self.xlen.bits() / 4) as usize;
        self.registers
            .iter()
            .map(|v| format!("{v:#0w$x}", w = digits + 2))
            .collect()
    }

    /// FP registers as `0x`-prefixed hex, FLEN/4 digits.
    pub fn fregister_hex(&self) -> Option<Vec<String>> {
        let regs = self.fregisters?;
        let digits = (self.flen / 4) as usize;
        Some(
            regs.iter()
                .map(|v| format!("{v:#0w$x}", w = digits + 2))
                .collect(),
        )
    }
}

#[derive(Debug)]
enum Model {
    /// One instruction per step.
    SingleCycle,
    Pipelined(Box<Pipeline>),
}

/// A program loaded into a hart, driven by a timing model.
#[derive(Debug)]
pub struct Simulator {
    image: LoadImage,
    config: SimConfig,
    hart: Hart,
    model: Model,
    trace: Trace,
}

impl Simulator {
    pub fn new(image: LoadImage, config: SimConfig) -> Simulator {
        let hart = Hart::new(&image);
        let model = if config.pipeline {
            Model::Pipelined(Box::new(Pipeline::new(
                hart.pc(),
                config.forwarding,
                config.branch_prediction,
            )))
        } else {
            Model::SingleCycle
        };
        Simulator {
            image,
            config,
            hart,
            model,
            trace: Trace::new(),
        }
    }

    /// True once nothing is left in flight; the same as [`SimSnapshot::halted`].
    pub fn is_halted(&self) -> bool {
        match &self.model {
            Model::SingleCycle => self.hart.halted().is_some(),
            Model::Pipelined(p) => p.halted(),
        }
    }

    /// One cycle when pipelined, one instruction otherwise. Does nothing once halted.
    pub fn step(&mut self) {
        match &mut self.model {
            Model::Pipelined(p) => p.tick(&mut self.hart, &mut self.trace),
            Model::SingleCycle => single_step(&mut self.hart, &mut self.trace),
        }
    }

    /// Steps until halted or `max_cycles` steps have run; returns the steps taken.
    pub fn run(&mut self, max_cycles: u64) -> u64 {
        let mut steps = 0;
        while steps < max_cycles && !self.is_halted() {
            self.step();
            steps += 1;
        }
        steps
    }

    /// Reloads the image and clears all state, keeping the configuration.
    pub fn reset(&mut self) {
        *self = Simulator::new(self.image.clone(), self.config);
    }

    pub fn snapshot(&self) -> SimSnapshot {
        let halted = self.is_halted();
        let halt_reason = halted.then(|| self.hart.halted().cloned()).flatten();
        let exit_code = match halt_reason {
            Some(HaltReason::Exit(code)) => Some(code),
            _ => None,
        };
        let isa = self.hart.isa();
        let xmask = match isa.xlen {
            Xlen::Rv32 => u64::from(u32::MAX),
            Xlen::Rv64 => u64::MAX,
        };
        let (flen, fmask) = if isa.supports(Extension::D) {
            (64, u64::MAX)
        } else if isa.supports(Extension::F) {
            (32, u64::from(u32::MAX))
        } else {
            (0, 0)
        };
        SimSnapshot {
            xlen: isa.xlen,
            pc: self.hart.pc(),
            cycle: self.trace.cycle,
            halted,
            exit_code,
            halt_reason,
            registers: std::array::from_fn(|i| self.hart.x(i as u8) & xmask),
            fregisters: isa
                .supports(Extension::F)
                .then(|| std::array::from_fn(|i| self.hart.f(i as u8) & fmask)),
            flen,
            pipeline: self.trace.slots.clone(),
            forwards: self.trace.forwards.clone(),
            events: self.trace.events.clone(),
            stats: self.stats(),
            console: String::from_utf8_lossy(self.console()).into_owned(),
        }
    }

    pub fn stats(&self) -> SimStats {
        self.trace.stats()
    }

    /// `len` bytes from `addr`. Memory the image and the program never wrote reads as zero.
    pub fn read_memory(&self, addr: u64, len: usize) -> Vec<u8> {
        self.hart.memory().read_bytes(addr, len)
    }

    /// The bytes the program has written so far. [`SimSnapshot::console`] holds the same output
    /// as text.
    pub fn console(&self) -> &[u8] {
        self.hart.console()
    }

    /// The last [`crate::HISTORY_LIMIT`] retired instructions, oldest first.
    pub fn history(&self) -> impl ExactSizeIterator<Item = &InstTiming> {
        self.trace.history.iter()
    }
}

fn single_step(hart: &mut Hart, trace: &mut Trace) {
    if hart.halted().is_some() {
        return;
    }
    match hart.step() {
        Ok(retired) => {
            trace.begin_cycle();
            let class = InstClass::of(retired.inst.inst.op);
            trace.counters.branches += u64::from(class == InstClass::Branch);
            let disasm = retired.inst.to_string();
            let mut slots = StageSlot::empty_pipeline();
            slots[2] = StageSlot {
                stage: StageName::Ex,
                pc: Some(retired.pc),
                disasm: disasm.clone(),
                bubble: false,
                stalled: false,
                flushed: false,
            };
            trace.slots = slots;
            let span = CycleSpan {
                first: trace.cycle,
                last: trace.cycle,
            };
            let timing = InstTiming {
                seq: trace.counters.retired,
                pc: retired.pc,
                disasm,
                stages: [None, None, Some(span), None, None],
            };
            trace.retire(class, timing);
            if let Some(reason) = &retired.halt {
                trace.events.push(halt_event(reason));
            }
        }
        Err(reason) => {
            trace.events.clear();
            trace.forwards.clear();
            trace.slots = StageSlot::empty_pipeline();
            trace.events.push(halt_event(&reason));
        }
    }
}
