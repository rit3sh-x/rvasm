use crate::app::{AsmTab, Focus, SideTab, Speed, View};
use crate::session::Session;

#[derive(Debug, Clone)]
pub enum Action {
    Quit,
    ToggleHelp,
    CloseOverlay,
    SwitchView(View),
    ToggleView,
    FocusNext,
    FocusPrev,
    FocusPane(Focus),
    Move(isize),
    ScrollH(isize),
    NextTab,
    PrevTab,
    SelectAsmTab(AsmTab),
    SelectSideTab(SideTab),
    Activate,
    Step,
    ToggleRun,
    SpeedUp,
    SpeedDown,
    SetSpeed(Speed),
    RunToEnd,
    Reset,
    TogglePipeline,
    ToggleForwarding,
    CyclePredictor,
    CycleRegFormat,
    CycleMemAnchor,
    CycleFilter,
    CycleSort,
    NextTarget,
    Reload,
    Loaded(Box<Result<Session, String>>),
    Tick(u64),
    ClickRow(Focus, usize),
}

/// Work `update` cannot do itself because it touches the outside world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Reload,
}
