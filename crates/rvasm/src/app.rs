use std::cell::Cell;
use std::ops::Range;

use riscv_asm::{Program, Symbol};
use riscv_sim::{BranchPredictor, LoadImage, SimConfig, SimSnapshot, Simulator};

use crate::hexdump::SectionFilter;
use crate::session::Session;
use crate::timeline::Timeline;

pub const FOLD_TAIL: u64 = 48;
pub const RUN_BUDGET: u64 = 1_000_000;
pub const MAX_LOG: usize = 1000;
pub const PAGE: isize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Assemble,
    Simulate,
}

impl View {
    pub const ALL: [View; 2] = [View::Assemble, View::Simulate];

    pub const fn title(self) -> &'static str {
        match self {
            View::Assemble => "Assemble",
            View::Simulate => "Simulate",
        }
    }

    pub const fn panes(self) -> &'static [Focus] {
        match self {
            View::Assemble => &[Focus::Source, Focus::Table],
            View::Simulate => &[
                Focus::Source,
                Focus::Timeline,
                Focus::Registers,
                Focus::Side,
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Source,
    Table,
    Timeline,
    Registers,
    Side,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    None,
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsmTab {
    Listing,
    Memory,
    Symbols,
    Problems,
}

impl AsmTab {
    pub const ALL: [AsmTab; 4] = [
        AsmTab::Listing,
        AsmTab::Memory,
        AsmTab::Symbols,
        AsmTab::Problems,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            AsmTab::Listing => "Listing",
            AsmTab::Memory => "Memory",
            AsmTab::Symbols => "Symbols",
            AsmTab::Problems => "Problems",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideTab {
    Console,
    Memory,
    Events,
    Stats,
}

impl SideTab {
    pub const ALL: [SideTab; 4] = [
        SideTab::Console,
        SideTab::Memory,
        SideTab::Events,
        SideTab::Stats,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            SideTab::Console => "Console",
            SideTab::Memory => "Memory",
            SideTab::Events => "Events",
            SideTab::Stats => "Stats",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolSort {
    Definition,
    Name,
    Address,
}

impl SymbolSort {
    pub const fn next(self) -> SymbolSort {
        match self {
            SymbolSort::Definition => SymbolSort::Name,
            SymbolSort::Name => SymbolSort::Address,
            SymbolSort::Address => SymbolSort::Definition,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            SymbolSort::Definition => "definition order",
            SymbolSort::Name => "name",
            SymbolSort::Address => "value",
        }
    }

    pub fn sorted(self, program: &Program) -> Vec<&Symbol> {
        let mut symbols: Vec<&Symbol> = program.symbols.iter().collect();
        match self {
            SymbolSort::Definition => {}
            SymbolSort::Name => symbols.sort_by(|a, b| a.name.cmp(&b.name)),
            SymbolSort::Address => symbols.sort_by_key(|s| (s.value, s.name.clone())),
        }
        symbols
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegFormat {
    Hex,
    Unsigned,
    Signed,
}

impl RegFormat {
    pub const fn next(self) -> RegFormat {
        match self {
            RegFormat::Hex => RegFormat::Unsigned,
            RegFormat::Unsigned => RegFormat::Signed,
            RegFormat::Signed => RegFormat::Hex,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            RegFormat::Hex => "hex",
            RegFormat::Unsigned => "dec",
            RegFormat::Signed => "signed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    X1,
    X4,
    X16,
    X64,
    Max,
}

impl Speed {
    pub const ALL: [Speed; 5] = [Speed::X1, Speed::X4, Speed::X16, Speed::X64, Speed::Max];

    pub const fn label(self) -> &'static str {
        match self {
            Speed::X1 => "1",
            Speed::X4 => "4",
            Speed::X16 => "16",
            Speed::X64 => "64",
            Speed::Max => "Max",
        }
    }

    pub const fn per_second(self) -> u64 {
        match self {
            Speed::X1 => 1,
            Speed::X4 => 4,
            Speed::X16 => 16,
            Speed::X64 => 64,
            Speed::Max => 100_000,
        }
    }

    pub fn faster(self) -> Speed {
        let i = Speed::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Speed::ALL[(i + 1).min(Speed::ALL.len() - 1)]
    }

    pub fn slower(self) -> Speed {
        let i = Speed::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Speed::ALL[i.saturating_sub(1)]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Paused,
    Running { credit: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemAnchor {
    Sp,
    Gp,
    Text,
    Data,
}

impl MemAnchor {
    pub const fn next(self) -> MemAnchor {
        match self {
            MemAnchor::Sp => MemAnchor::Gp,
            MemAnchor::Gp => MemAnchor::Text,
            MemAnchor::Text => MemAnchor::Data,
            MemAnchor::Data => MemAnchor::Sp,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            MemAnchor::Sp => "follow sp",
            MemAnchor::Gp => "gp",
            MemAnchor::Text => ".text",
            MemAnchor::Data => ".data",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemView {
    pub anchor: MemAnchor,
    pub offset: i64,
}

impl MemView {
    pub fn base(self, program: &Program, snapshot: &SimSnapshot) -> u64 {
        let anchor = match self.anchor {
            MemAnchor::Sp => snapshot.registers[2],
            MemAnchor::Gp => snapshot.registers[3],
            MemAnchor::Text => program
                .sections
                .iter()
                .find(|s| s.executable)
                .map_or(program.entry, |s| s.address),
            MemAnchor::Data => program
                .sections
                .iter()
                .find(|s| !s.executable)
                .map_or(0, |s| s.address),
        };
        let mask = match snapshot.xlen {
            riscv_isa::Xlen::Rv32 => u64::from(u32::MAX),
            riscv_isa::Xlen::Rv64 => u64::MAX,
        };
        (anchor & !15).wrapping_add_signed(self.offset) & mask
    }
}

#[derive(Debug, Clone, Default)]
pub struct Cursor {
    pub sel: usize,
    top: Cell<usize>,
}

impl Cursor {
    pub fn at(sel: usize) -> Cursor {
        Cursor {
            sel,
            top: Cell::new(0),
        }
    }

    pub fn top(&self) -> usize {
        self.top.get()
    }

    pub fn move_by(&mut self, delta: isize, len: usize) {
        self.set(self.sel.saturating_add_signed(delta), len);
    }

    pub fn set(&mut self, index: usize, len: usize) {
        self.sel = index.min(len.saturating_sub(1));
    }

    pub fn window(&self, len: usize, rows: usize) -> Range<usize> {
        self.window_at(self.sel, len, rows)
    }

    pub fn window_at(&self, sel: usize, len: usize, rows: usize) -> Range<usize> {
        let rows = rows.max(1);
        let sel = sel.min(len.saturating_sub(1));
        let mut top = self.top.get().min(len.saturating_sub(rows));
        if sel < top {
            top = sel;
        } else if sel >= top + rows {
            top = sel + 1 - rows;
        }
        self.top.set(top);
        top..(top + rows).min(len)
    }
}

#[derive(Debug, Clone)]
pub struct AsmState {
    pub tab: AsmTab,
    pub listing: Cursor,
    pub dump: Cursor,
    pub filter: SectionFilter,
    pub symbols: Cursor,
    pub sort: SymbolSort,
    pub problems: Cursor,
}

impl AsmState {
    fn new() -> AsmState {
        AsmState {
            tab: AsmTab::Listing,
            listing: Cursor::default(),
            dump: Cursor::default(),
            filter: SectionFilter::All,
            symbols: Cursor::default(),
            sort: SymbolSort::Definition,
            problems: Cursor::default(),
        }
    }
}

pub struct SimState {
    pub config: SimConfig,
    pub image: LoadImage,
    pub sim: Simulator,
    pub snapshot: SimSnapshot,
    pub prev_regs: [u64; 32],
    pub timeline: Timeline,
    pub log: Vec<String>,
    pub run: RunState,
    pub speed: Speed,
    pub reg_format: RegFormat,
    pub side: SideTab,
    pub mem: MemView,
    pub timeline_rows: Cursor,
    pub timeline_back: usize,
    pub console: Cursor,
    pub events: Cursor,
}

impl std::fmt::Debug for SimState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SimState")
            .field("config", &self.config)
            .field("cycle", &self.snapshot.cycle)
            .field("run", &self.run)
            .finish_non_exhaustive()
    }
}

impl SimState {
    pub fn new(program: &Program, config: SimConfig) -> Option<SimState> {
        let image = LoadImage::from_program(program).ok()?;
        let sim = Simulator::new(image.clone(), config);
        let snapshot = sim.snapshot();
        Some(SimState {
            config,
            image,
            sim,
            prev_regs: snapshot.registers,
            snapshot,
            timeline: Timeline::default(),
            log: Vec::new(),
            run: RunState::Paused,
            speed: Speed::X16,
            reg_format: RegFormat::Hex,
            side: SideTab::Console,
            mem: MemView {
                anchor: MemAnchor::Sp,
                offset: 0,
            },
            timeline_rows: Cursor::default(),
            timeline_back: 0,
            console: Cursor::default(),
            events: Cursor::default(),
        })
    }

    pub fn rebuild(&mut self, config: SimConfig) {
        self.config = config;
        self.sim = Simulator::new(self.image.clone(), config);
        self.restart();
    }

    pub fn reset(&mut self) {
        self.sim.reset();
        self.restart();
    }

    fn restart(&mut self) {
        self.snapshot = self.sim.snapshot();
        self.prev_regs = self.snapshot.registers;
        self.timeline.clear();
        self.log.clear();
        self.timeline_back = 0;
        self.run = RunState::Paused;
    }

    pub fn advance(&mut self, steps: u64) {
        self.prev_regs = self.snapshot.registers;
        let silent = steps.saturating_sub(FOLD_TAIL);
        let _ = self.sim.run(silent);
        for _ in silent..steps {
            if self.sim.is_halted() {
                break;
            }
            self.sim.step();
            let snap = self.sim.snapshot();
            self.timeline.fold(&snap);
            self.log.extend(
                snap.events
                    .iter()
                    .map(|e| format!("{:>5}  {e}", snap.cycle)),
            );
        }
        if self.log.len() > MAX_LOG {
            let _ = self.log.drain(..self.log.len() - MAX_LOG);
        }
        self.snapshot = self.sim.snapshot();
        self.timeline_back = 0;
    }

    /// Returns false when the cycle budget ran out before the program halted.
    pub fn run_to_end(&mut self) -> bool {
        let before = self.snapshot.registers;
        let _ = self.sim.run(RUN_BUDGET);
        let total = self.sim.snapshot().cycle;
        let halted = self.sim.is_halted();
        self.sim.reset();
        self.timeline.clear();
        self.snapshot = self.sim.snapshot();
        self.advance(total);
        self.prev_regs = before;
        self.run = RunState::Paused;
        halted
    }

    pub fn status(&self) -> &'static str {
        if self.snapshot.halted {
            "Halted"
        } else if matches!(self.run, RunState::Running { .. }) {
            "Running"
        } else if self.snapshot.cycle == 0 {
            "Ready"
        } else {
            "Paused"
        }
    }

    pub fn next_predictor(&self) -> BranchPredictor {
        let all = BranchPredictor::ALL;
        let i = all
            .iter()
            .position(|p| *p == self.config.branch_prediction)
            .unwrap_or(0);
        all[(i + 1) % all.len()]
    }
}

#[derive(Debug)]
pub struct App {
    pub session: Session,
    pub view: View,
    pub focus: Focus,
    pub overlay: Overlay,
    pub notice: Option<String>,
    pub source: Cursor,
    pub asm: AsmState,
    pub sim: Option<SimState>,
    pub watching: bool,
}

impl App {
    pub fn new(session: Session) -> App {
        let sim = SimState::new(&session.program, SimConfig::default());
        let mut app = App {
            session,
            view: View::Assemble,
            focus: Focus::Table,
            overlay: Overlay::None,
            notice: None,
            source: Cursor::default(),
            asm: AsmState::new(),
            sim,
            watching: false,
        };
        let first_problem = app.session.program.diagnostics.iter().next();
        if let Some(d) = first_problem {
            app.asm.tab = AsmTab::Problems;
            app.source.sel = app
                .session
                .source
                .position(d.span.start)
                .line
                .saturating_sub(1);
        }
        app
    }

    pub fn replace_session(&mut self, session: Session) {
        let view = self.view;
        let sim_prefs = self.sim.as_ref().map(|s| (s.config, s.speed, s.reg_format));
        let watching = self.watching;
        *self = App::new(session);
        self.watching = watching;
        if let (Some(sim), Some((config, speed, fmt))) = (&mut self.sim, sim_prefs) {
            sim.rebuild(config);
            sim.speed = speed;
            sim.reg_format = fmt;
        }
        if view == View::Simulate && self.sim.is_some() {
            self.view = View::Simulate;
            self.focus = Focus::Source;
            self.follow_pc();
        }
    }

    pub fn line_of_address(&self, address: u64) -> Option<usize> {
        self.session
            .program
            .listing
            .iter()
            .find(|l| l.address == address)
            .map(|l| l.line as usize - 1)
    }

    pub fn pc_line(&self) -> Option<usize> {
        self.sim
            .as_ref()
            .and_then(|s| self.line_of_address(s.snapshot.pc))
    }

    pub fn follow_pc(&mut self) {
        if let Some(line) = self.pc_line() {
            self.source.sel = line;
        }
    }

    pub fn error_lines(&self) -> Vec<(usize, bool)> {
        self.session
            .program
            .diagnostics
            .iter()
            .map(|d| {
                (
                    self.session
                        .source
                        .position(d.span.start)
                        .line
                        .saturating_sub(1),
                    d.is_error(),
                )
            })
            .collect()
    }

    pub fn status_line_counts(&self) -> (usize, usize) {
        let d = &self.session.program.diagnostics;
        (d.error_count(), d.len() - d.error_count())
    }
}
