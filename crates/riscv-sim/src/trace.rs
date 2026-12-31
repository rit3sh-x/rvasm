//! What the timing models report: per-cycle stage slots, forwards and events, counters, and the
//! bounded per-instruction timeline.

use std::collections::VecDeque;
use std::fmt;

use crate::info::InstClass;

/// How many retired instructions [`crate::Simulator::history`] keeps.
pub const HISTORY_LIMIT: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageName {
    If,
    Id,
    Ex,
    Mem,
    Wb,
}

impl StageName {
    pub const ALL: [StageName; 5] = [
        StageName::If,
        StageName::Id,
        StageName::Ex,
        StageName::Mem,
        StageName::Wb,
    ];

    /// `"IF"`, `"ID"`, `"EX"`, `"MEM"`, `"WB"`.
    pub const fn name(self) -> &'static str {
        match self {
            StageName::If => "IF",
            StageName::Id => "ID",
            StageName::Ex => "EX",
            StageName::Mem => "MEM",
            StageName::Wb => "WB",
        }
    }
}

impl fmt::Display for StageName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One stage during one cycle. A bubble has `pc == None` and empty `disasm`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageSlot {
    pub stage: StageName,
    pub pc: Option<u64>,
    pub disasm: String,
    pub bubble: bool,
    pub stalled: bool,
    pub flushed: bool,
}

impl StageSlot {
    pub(crate) fn bubble(stage: StageName) -> StageSlot {
        StageSlot {
            stage,
            pc: None,
            disasm: String::new(),
            bubble: true,
            stalled: false,
            flushed: false,
        }
    }

    pub(crate) fn empty_pipeline() -> [StageSlot; 5] {
        StageName::ALL.map(StageSlot::bubble)
    }
}

/// A forwarding path in use this cycle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForwardPath {
    pub from: StageName,
    pub to: StageName,
    /// ABI name, `"a0"` or `"fa0"`.
    pub register: String,
}

/// Inclusive range of cycles an instruction spent in one stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CycleSpan {
    pub first: u64,
    pub last: u64,
}

/// The cycles one retired instruction occupied each stage, for a cycle-by-instruction chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstTiming {
    /// Fetch order, counting wrong-path fetches.
    pub seq: u64,
    pub pc: u64,
    pub disasm: String,
    pub stages: [Option<CycleSpan>; 5],
}

/// Statistics, field for field the contract's `SimStats`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SimStats {
    pub cycles: u64,
    pub instructions_retired: u64,
    /// `cycles / instructions_retired`, 0 before anything retires.
    pub cpi: f64,
    /// Cycles in which a stage was held or fetch idled waiting on an unpredicted branch.
    pub stalls: u64,
    /// Instructions that read a register an older in-flight instruction had not yet written back.
    pub data_hazards: u64,
    /// Branches and jumps that cost fetch cycles.
    pub control_hazards: u64,
    /// Flush events.
    pub flushes: u64,
    /// Conditional branches executed.
    pub branches: u64,
    /// Conditional branches whose predicted next pc was wrong.
    pub mispredictions: u64,
    /// Fraction of conditional branches fetched down the correct path without waiting, 0 with no
    /// predictor, in non-pipelined mode, or before any branch.
    pub prediction_accuracy: f64,
    /// Loads, including `lr`, `sc` and `amo*`.
    pub loads: u64,
    pub stores: u64,
    /// Integer and FP computational instructions.
    pub alu: u64,
    /// Branches and jumps.
    pub control_flow: u64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Counters {
    pub retired: u64,
    pub stall_cycles: u64,
    pub data_hazards: u64,
    pub control_hazards: u64,
    pub flushes: u64,
    pub branches: u64,
    pub mispredictions: u64,
    pub correct_predictions: u64,
    pub loads: u64,
    pub stores: u64,
    pub alu: u64,
    pub control_flow: u64,
}

/// State a timing model reports, shared by both models.
#[derive(Debug, Clone)]
pub(crate) struct Trace {
    pub cycle: u64,
    pub counters: Counters,
    pub slots: [StageSlot; 5],
    pub forwards: Vec<ForwardPath>,
    pub events: Vec<String>,
    pub history: VecDeque<InstTiming>,
}

impl Trace {
    pub(crate) fn new() -> Trace {
        Trace {
            cycle: 0,
            counters: Counters::default(),
            slots: StageSlot::empty_pipeline(),
            forwards: Vec::new(),
            events: Vec::new(),
            history: VecDeque::with_capacity(HISTORY_LIMIT),
        }
    }

    pub(crate) fn begin_cycle(&mut self) {
        self.cycle += 1;
        self.forwards.clear();
        self.events.clear();
    }

    pub(crate) fn retire(&mut self, class: InstClass, timing: InstTiming) {
        let c = &mut self.counters;
        c.retired += 1;
        match class {
            InstClass::Load | InstClass::Atomic => c.loads += 1,
            InstClass::Store => c.stores += 1,
            InstClass::Alu => c.alu += 1,
            InstClass::Branch | InstClass::Jump => c.control_flow += 1,
            InstClass::System => {}
        }
        if self.history.len() == HISTORY_LIMIT {
            let _ = self.history.pop_front();
        }
        self.history.push_back(timing);
    }

    pub(crate) fn stats(&self) -> SimStats {
        let c = &self.counters;
        let ratio = |n: u64, d: u64| if d == 0 { 0.0 } else { n as f64 / d as f64 };
        SimStats {
            cycles: self.cycle,
            instructions_retired: c.retired,
            cpi: ratio(self.cycle, c.retired),
            stalls: c.stall_cycles,
            data_hazards: c.data_hazards,
            control_hazards: c.control_hazards,
            flushes: c.flushes,
            branches: c.branches,
            mispredictions: c.mispredictions,
            prediction_accuracy: ratio(c.correct_predictions, c.branches),
            loads: c.loads,
            stores: c.stores,
            alu: c.alu,
            control_flow: c.control_flow,
        }
    }
}
