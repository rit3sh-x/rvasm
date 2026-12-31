//! Classic 5-stage timing model over the functional [`Hart`].
//!
//! Each stage holds a [`Slot`]; every cycle all slots advance together unless the hazard unit
//! holds ID and IF. An instruction executes functionally, once, in the cycle it occupies EX, so
//! architectural results never depend on the timing configuration. Fetch follows the predictor;
//! instructions fetched down a wrong path are flushed before they reach EX.

use riscv_isa::Decoded;

use crate::hart::{HaltReason, Hart};
use crate::info::{InstClass, InstInfo, RegId};
use crate::predictor::{BranchPredictor, Prediction, Predictor};
use crate::trace::{CycleSpan, ForwardPath, InstTiming, StageName, StageSlot, Trace};

const IF: usize = 0;
const ID: usize = 1;
const EX: usize = 2;
const MEM: usize = 3;
const WB: usize = 4;

#[derive(Debug)]
struct InFlight {
    seq: u64,
    pc: u64,
    /// `Err` for an instruction that cannot execute.
    fetched: Result<Decoded, HaltReason>,
    info: Option<InstInfo>,
    disasm: String,
    prediction: Prediction,
    spans: [Option<CycleSpan>; 5],
    hazard_counted: bool,
}

impl InFlight {
    fn writes(&self, reg: RegId) -> bool {
        self.info.as_ref().is_some_and(|i| i.write == Some(reg))
    }

    fn result_after_mem(&self) -> bool {
        self.info
            .as_ref()
            .is_some_and(|i| i.class.result_after_mem())
    }

    fn mnemonic(&self) -> String {
        match &self.fetched {
            Ok(d) => d
                .compressed
                .map_or_else(|| d.inst.mnemonic(), |c| c.mnemonic().to_owned()),
            Err(_) => "?".to_owned(),
        }
    }
}

/// What a stage holds this cycle.
#[derive(Debug, Default)]
enum Slot {
    #[default]
    Bubble,
    Active(Box<InFlight>),
    /// Held in place by the hazard unit.
    Stalled(Box<InFlight>),
    /// Squashed this cycle; becomes a bubble when it advances.
    Flushed(Box<InFlight>),
}

impl Slot {
    fn live(&self) -> Option<&InFlight> {
        match self {
            Slot::Active(x) | Slot::Stalled(x) => Some(x),
            Slot::Bubble | Slot::Flushed(_) => None,
        }
    }

    fn live_mut(&mut self) -> Option<&mut InFlight> {
        match self {
            Slot::Active(x) | Slot::Stalled(x) => Some(x),
            Slot::Bubble | Slot::Flushed(_) => None,
        }
    }

    fn advance(self) -> Slot {
        match self {
            Slot::Active(x) | Slot::Stalled(x) => Slot::Active(x),
            Slot::Bubble | Slot::Flushed(_) => Slot::Bubble,
        }
    }

    fn hold(self) -> Slot {
        match self {
            Slot::Active(x) | Slot::Stalled(x) => Slot::Stalled(x),
            Slot::Bubble | Slot::Flushed(_) => Slot::Bubble,
        }
    }

    fn flush(self) -> Slot {
        match self {
            Slot::Active(x) | Slot::Stalled(x) | Slot::Flushed(x) => Slot::Flushed(x),
            Slot::Bubble => Slot::Bubble,
        }
    }

    fn view(&self, stage: StageName) -> StageSlot {
        let (x, stalled, flushed) = match self {
            Slot::Bubble => return StageSlot::bubble(stage),
            Slot::Active(x) => (x, false, false),
            Slot::Stalled(x) => (x, true, false),
            Slot::Flushed(x) => (x, false, true),
        };
        StageSlot {
            stage,
            pc: Some(x.pc),
            disasm: x.disasm.clone(),
            bubble: false,
            stalled,
            flushed,
        }
    }
}

/// Where the next fetch comes from.
#[derive(Debug, Clone)]
enum Fetch {
    At(u64),
    /// No predictor: idle until the branch or jump fetched last resolves in EX.
    WaitingOn {
        pc: u64,
        mnemonic: String,
    },
    /// After an unexecutable fetch, or once the pipeline drains toward a halt.
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    /// The hart halted in EX; older instructions finish, younger ones were flushed.
    Draining,
    Halted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HazardKind {
    LoadUse,
    /// No forwarding: the consumer waits in ID until the producer reaches WB.
    AwaitWriteback,
}

#[derive(Debug)]
struct DataHazard {
    kind: HazardKind,
    reg: RegId,
    producer: String,
    producer_pc: u64,
}

impl DataHazard {
    fn describe(&self) -> String {
        let DataHazard {
            reg,
            producer,
            producer_pc,
            ..
        } = self;
        match self.kind {
            HazardKind::LoadUse => {
                format!("stall: load-use on {reg} ({producer} at {producer_pc:#x})")
            }
            HazardKind::AwaitWriteback => {
                format!("stall: {reg} waits for writeback of {producer} at {producer_pc:#x}")
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Pipeline {
    stages: [Slot; 5],
    fetch: Fetch,
    phase: Phase,
    predictor: Predictor,
    forwarding: bool,
    next_seq: u64,
}

impl Pipeline {
    pub(crate) fn new(entry: u64, forwarding: bool, predictor: BranchPredictor) -> Pipeline {
        Pipeline {
            stages: Default::default(),
            fetch: Fetch::At(entry),
            phase: Phase::Running,
            predictor: Predictor::new(predictor),
            forwarding,
            next_seq: 0,
        }
    }

    pub(crate) fn halted(&self) -> bool {
        self.phase == Phase::Halted
    }

    /// Advances one clock cycle.
    pub(crate) fn tick(&mut self, hart: &mut Hart, trace: &mut Trace) {
        if self.phase == Phase::Halted {
            return;
        }
        trace.begin_cycle();
        let cycle = trace.cycle;
        let [fetched, mut decoded, executing, memory, _] = std::mem::take(&mut self.stages);
        let mut stalled = false;

        let hazard = match decoded.live_mut() {
            Some(consumer) => {
                let (depends, hazard) = self.data_hazard(consumer, executing.live(), memory.live());
                if depends && !consumer.hazard_counted {
                    consumer.hazard_counted = true;
                    trace.counters.data_hazards += 1;
                }
                hazard
            }
            None => None,
        };

        let mut next: [Slot; 5] = Default::default();
        next[WB] = memory.advance();
        next[MEM] = executing.advance();
        if let Some(hazard) = hazard {
            trace.events.push(hazard.describe());
            stalled = true;
            next[ID] = decoded.hold();
            next[IF] = fetched.hold();
        } else {
            next[EX] = decoded.advance();
            next[ID] = fetched.advance();
            next[IF] = self.fetch_next(hart, trace, &mut stalled);
        }
        self.stages = next;

        self.execute(hart, trace);
        if stalled {
            trace.counters.stall_cycles += 1;
        }
        for (slot, span) in self.stages.iter_mut().zip(0..) {
            if let Some(x) = slot.live_mut() {
                let s = x.spans[span].get_or_insert(CycleSpan {
                    first: cycle,
                    last: cycle,
                });
                s.last = cycle;
            }
        }
        if let Some(x) = self.stages[WB].live() {
            let class = x.info.as_ref().map_or(InstClass::System, |i| i.class);
            trace.retire(
                class,
                InstTiming {
                    seq: x.seq,
                    pc: x.pc,
                    disasm: x.disasm.clone(),
                    stages: x.spans,
                },
            );
        }
        if self.forwarding {
            self.report_forwards(trace);
        }
        trace.slots = std::array::from_fn(|i| self.stages[i].view(StageName::ALL[i]));
        if self.phase == Phase::Draining && self.stages[IF..=MEM].iter().all(|s| s.live().is_none())
        {
            self.phase = Phase::Halted;
        }
    }

    /// Whether `consumer` (in ID) reads a register an instruction now in EX or MEM writes, and
    /// whether that forces a stall this cycle.
    fn data_hazard(
        &self,
        consumer: &InFlight,
        ex: Option<&InFlight>,
        mem: Option<&InFlight>,
    ) -> (bool, Option<DataHazard>) {
        let Some(info) = &consumer.info else {
            return (false, None);
        };
        let mut depends = false;
        let mut stall = None;
        for &reg in &info.reads {
            let (producer, in_ex) = match (ex, mem) {
                (Some(p), _) if p.writes(reg) => (p, true),
                (_, Some(p)) if p.writes(reg) => (p, false),
                _ => continue,
            };
            depends = true;
            let kind = if !self.forwarding {
                HazardKind::AwaitWriteback
            } else if in_ex && producer.result_after_mem() && !needed_only_in_mem(consumer, reg) {
                HazardKind::LoadUse
            } else {
                continue;
            };
            let _ = stall.get_or_insert(DataHazard {
                kind,
                reg,
                producer: producer.mnemonic(),
                producer_pc: producer.pc,
            });
        }
        (depends, stall)
    }

    fn fetch_next(&mut self, hart: &mut Hart, trace: &mut Trace, stalled: &mut bool) -> Slot {
        let pc = match &self.fetch {
            Fetch::Blocked => return Slot::Bubble,
            Fetch::WaitingOn { pc, mnemonic } => {
                trace.events.push(format!(
                    "stall: fetch waits for {mnemonic} at {pc:#x} to resolve"
                ));
                *stalled = true;
                return Slot::Bubble;
            }
            Fetch::At(pc) => *pc,
        };
        let fetched = hart.fetch(pc);
        let (info, prediction, disasm) = match &fetched {
            Ok(d) => {
                let info = InstInfo::of(&d.inst);
                let fallthrough = hart.mask(pc.wrapping_add(u64::from(d.size())));
                let prediction = self.predictor.predict(pc, fallthrough, info.class);
                (Some(info), prediction, d.to_string())
            }
            Err(reason) => (None, Prediction::Wait, format!("({reason})")),
        };
        let x = InFlight {
            seq: self.next_seq,
            pc,
            fetched,
            info,
            disasm,
            prediction,
            spans: [None; 5],
            hazard_counted: false,
        };
        self.next_seq += 1;
        self.fetch = match prediction {
            Prediction::Next(next) => Fetch::At(next),
            Prediction::Wait if x.fetched.is_ok() => Fetch::WaitingOn {
                pc,
                mnemonic: x.mnemonic(),
            },
            Prediction::Wait => Fetch::Blocked,
        };
        Slot::Active(Box::new(x))
    }

    fn execute(&mut self, hart: &mut Hart, trace: &mut Trace) {
        let Some(x) = self.stages[EX].live() else {
            return;
        };
        debug_assert_eq!(
            x.pc,
            hart.pc(),
            "EX must hold the next architectural instruction"
        );
        let retired = match hart.step() {
            Ok(retired) => retired,
            Err(reason) => {
                self.stages[EX] = Slot::Bubble;
                self.drain(reason, trace);
                return;
            }
        };
        let class = x.info.as_ref().map_or(InstClass::System, |i| i.class);
        let actual = hart.pc();
        if let Some(cf) = retired.control {
            self.predictor.update(x.pc, class, cf.taken, cf.target);
        }
        let branch = class == InstClass::Branch;
        trace.counters.branches += u64::from(branch);
        match x.prediction {
            Prediction::Wait => {
                trace.counters.control_hazards += u64::from(class.is_control());
                self.fetch = Fetch::At(actual);
            }
            Prediction::Next(predicted) if predicted != actual => {
                let event = format!(
                    "flush: mispredicted {} at {:#x} (fetch redirected to {actual:#x})",
                    x.mnemonic(),
                    x.pc
                );
                trace.events.push(event);
                trace.counters.flushes += 1;
                trace.counters.control_hazards += 1;
                trace.counters.mispredictions += u64::from(branch);
                self.squash_younger();
                self.fetch = Fetch::At(actual);
            }
            Prediction::Next(_) => {
                trace.counters.correct_predictions += u64::from(branch);
            }
        }
        if let Some(reason) = retired.halt {
            self.drain(reason, trace);
        }
    }

    fn squash_younger(&mut self) {
        for stage in [IF, ID] {
            self.stages[stage] = std::mem::take(&mut self.stages[stage]).flush();
        }
    }

    fn drain(&mut self, reason: HaltReason, trace: &mut Trace) {
        trace.events.push(halt_event(&reason));
        self.squash_younger();
        self.fetch = Fetch::Blocked;
        self.phase = Phase::Draining;
    }

    fn report_forwards(&self, trace: &mut Trace) {
        let mem = self.stages[MEM].live();
        let wb = self.stages[WB].live();
        if let Some(consumer) = self.stages[EX].live()
            && let Some(info) = &consumer.info
        {
            for &reg in &info.reads {
                let from = match (mem, wb) {
                    (Some(p), _) if p.writes(reg) => {
                        if p.result_after_mem() {
                            continue;
                        }
                        StageName::Ex
                    }
                    (_, Some(p)) if p.writes(reg) => StageName::Mem,
                    _ => continue,
                };
                trace.forwards.push(ForwardPath {
                    from,
                    to: StageName::Ex,
                    register: reg.to_string(),
                });
            }
        }
        if let Some(store) = mem
            && let Some(data) = store.info.as_ref().and_then(|i| i.store_data)
            && let Some(p) = wb
            && p.writes(data)
            && p.result_after_mem()
        {
            trace.forwards.push(ForwardPath {
                from: StageName::Mem,
                to: StageName::Mem,
                register: data.to_string(),
            });
        }
    }
}

/// A store's data register is read in MEM, so a load directly ahead can forward MEM->MEM.
fn needed_only_in_mem(consumer: &InFlight, reg: RegId) -> bool {
    let (Some(info), Ok(d)) = (&consumer.info, &consumer.fetched) else {
        return false;
    };
    info.store_data == Some(reg) && reg != RegId::X(d.inst.rs1)
}

pub(crate) fn halt_event(reason: &HaltReason) -> String {
    match reason {
        HaltReason::Exit(code) => format!("halt: exit (code {code})"),
        other => format!("halt: {other}"),
    }
}
