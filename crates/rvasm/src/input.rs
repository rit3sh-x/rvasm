use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};

use crate::action::Action;
use crate::app::{App, AsmTab, Focus, Overlay, SideTab, View};
use crate::ui::layout::{self, inner};
use crate::ui::widgets::tab_hits;
use crate::ui::{assemble, side, topbar};

const WHEEL_ROWS: isize = 3;

pub fn map_key(app: &App, key: KeyEvent) -> Option<Action> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    if ctrl && key.code == KeyCode::Char('c') {
        return Some(Action::Quit);
    }
    if app.overlay == Overlay::Help {
        return Some(match key.code {
            KeyCode::Char('q') => Action::Quit,
            KeyCode::Char('?') => Action::ToggleHelp,
            _ => Action::CloseOverlay,
        });
    }
    if let Some(action) = common(key.code) {
        return Some(action);
    }
    match app.view {
        View::Assemble => assemble_key(key.code),
        View::Simulate => simulate_key(key.code),
    }
}

fn common(code: KeyCode) -> Option<Action> {
    Some(match code {
        KeyCode::Char('q') => Action::Quit,
        KeyCode::Char('?') => Action::ToggleHelp,
        KeyCode::Char('1') => Action::SwitchView(View::Assemble),
        KeyCode::Char('2') => Action::SwitchView(View::Simulate),
        KeyCode::Char('v') => Action::ToggleView,
        KeyCode::Tab => Action::FocusNext,
        KeyCode::BackTab => Action::FocusPrev,
        KeyCode::Char('j') | KeyCode::Down => Action::Move(1),
        KeyCode::Char('k') | KeyCode::Up => Action::Move(-1),
        KeyCode::PageDown => Action::Move(crate::app::PAGE),
        KeyCode::PageUp => Action::Move(-crate::app::PAGE),
        KeyCode::Home => Action::Move(isize::MIN),
        KeyCode::End => Action::Move(isize::MAX),
        KeyCode::Char(']') => Action::NextTab,
        KeyCode::Char('[') => Action::PrevTab,
        KeyCode::Char('r') => Action::Reload,
        KeyCode::Char('t') => Action::NextTarget,
        KeyCode::Enter => Action::Activate,
        _ => return None,
    })
}

fn assemble_key(code: KeyCode) -> Option<Action> {
    Some(match code {
        KeyCode::Char('f') => Action::CycleFilter,
        KeyCode::Char('o') => Action::CycleSort,
        KeyCode::Right => Action::NextTab,
        KeyCode::Left => Action::PrevTab,
        _ => return None,
    })
}

fn simulate_key(code: KeyCode) -> Option<Action> {
    Some(match code {
        KeyCode::Char('s' | 'n') => Action::Step,
        KeyCode::Char(' ') => Action::ToggleRun,
        KeyCode::Char('+' | '=') => Action::SpeedUp,
        KeyCode::Char('-' | '_') => Action::SpeedDown,
        KeyCode::Char('e') => Action::RunToEnd,
        KeyCode::Char('R') => Action::Reset,
        KeyCode::Char('p') => Action::TogglePipeline,
        KeyCode::Char('f') => Action::ToggleForwarding,
        KeyCode::Char('b') => Action::CyclePredictor,
        KeyCode::Char('x') => Action::CycleRegFormat,
        KeyCode::Char('g') => Action::CycleMemAnchor,
        KeyCode::Left => Action::ScrollH(-1),
        KeyCode::Right => Action::ScrollH(1),
        _ => return None,
    })
}

struct Panes {
    source: Rect,
    table: Option<Rect>,
    timeline: Option<Rect>,
    registers: Option<Rect>,
    side: Option<Rect>,
}

fn panes(app: &App, body: Rect) -> Panes {
    match (app.view, &app.sim) {
        (View::Simulate, Some(_)) => {
            let a = layout::simulate(body);
            Panes {
                source: a.source,
                table: None,
                timeline: Some(a.timeline),
                registers: Some(a.registers),
                side: Some(a.side),
            }
        }
        _ => {
            let a = layout::assemble(body);
            Panes {
                source: a.source,
                table: Some(a.table),
                timeline: None,
                registers: None,
                side: None,
            }
        }
    }
}

fn hit(rect: Option<Rect>, pos: Position) -> Option<Rect> {
    rect.filter(|r| r.contains(pos))
}

pub fn map_mouse(app: &App, area: Rect, event: MouseEvent) -> Vec<Action> {
    if area.width < layout::MIN_WIDTH || area.height < layout::MIN_HEIGHT {
        return Vec::new();
    }
    if app.overlay == Overlay::Help {
        return Vec::new();
    }
    let pos = Position::new(event.column, event.row);
    let areas = layout::screen(area, app.view);
    let panes = panes(app, areas.body);
    match event.kind {
        MouseEventKind::Down(MouseButton::Left) => click(app, &areas, &panes, pos),
        MouseEventKind::ScrollUp => scroll(&panes, pos, -WHEEL_ROWS),
        MouseEventKind::ScrollDown => scroll(&panes, pos, WHEEL_ROWS),
        _ => Vec::new(),
    }
}

fn scroll(panes: &Panes, pos: Position, delta: isize) -> Vec<Action> {
    let target = if panes.source.contains(pos) {
        Some(Focus::Source)
    } else if hit(panes.table, pos).is_some() {
        Some(Focus::Table)
    } else if hit(panes.timeline, pos).is_some() {
        Some(Focus::Timeline)
    } else if hit(panes.side, pos).is_some() {
        Some(Focus::Side)
    } else {
        None
    };
    target
        .map(|f| vec![Action::FocusPane(f), Action::Move(delta)])
        .unwrap_or_default()
}

fn click(app: &App, areas: &layout::Areas, panes: &Panes, pos: Position) -> Vec<Action> {
    if areas.top.contains(pos) {
        return topbar::switch_rects(areas.top)
            .iter()
            .zip(View::ALL)
            .find(|(r, _)| r.contains(pos))
            .map(|(_, v)| vec![Action::SwitchView(v)])
            .unwrap_or_default();
    }
    if panes.source.contains(pos) {
        return row_in(panes.source, pos, 0, app.source.top())
            .map(|row| vec![Action::ClickRow(Focus::Source, row)])
            .unwrap_or_else(|| vec![Action::FocusPane(Focus::Source)]);
    }
    if let Some(table) = hit(panes.table, pos) {
        if pos.y == table.y {
            let hits = tab_hits(table, &assemble::tab_labels(app));
            return hits
                .iter()
                .zip(AsmTab::ALL)
                .find(|(r, _)| r.contains(pos))
                .map(|(_, t)| vec![Action::SelectAsmTab(t)])
                .unwrap_or_default();
        }
        let (header, divisor, top) = match app.asm.tab {
            AsmTab::Listing => (1, 1, app.asm.listing.top()),
            AsmTab::Symbols => (1, 1, app.asm.symbols.top()),
            AsmTab::Problems => (0, 2, app.asm.problems.top()),
            AsmTab::Memory => return vec![Action::FocusPane(Focus::Table)],
        };
        let row = row_in(table, pos, header, 0).map(|r| top + r / divisor);
        return row
            .map(|r| vec![Action::ClickRow(Focus::Table, r)])
            .unwrap_or_else(|| vec![Action::FocusPane(Focus::Table)]);
    }
    if let (Some(side_rect), Some(sim)) = (hit(panes.side, pos), &app.sim) {
        if pos.y == side_rect.y {
            let hits = tab_hits(side_rect, &side::tab_labels(sim));
            return hits
                .iter()
                .zip(SideTab::ALL)
                .find(|(r, _)| r.contains(pos))
                .map(|(_, t)| vec![Action::SelectSideTab(t)])
                .unwrap_or_default();
        }
        return vec![Action::FocusPane(Focus::Side)];
    }
    if hit(panes.timeline, pos).is_some() {
        return vec![Action::FocusPane(Focus::Timeline)];
    }
    if hit(panes.registers, pos).is_some() {
        return vec![Action::FocusPane(Focus::Registers)];
    }
    Vec::new()
}

fn row_in(rect: Rect, pos: Position, header: u16, top: usize) -> Option<usize> {
    let body = inner(rect);
    let first = body.y + header;
    (pos.y >= first && pos.y < body.bottom() && body.contains(pos))
        .then(|| top + (pos.y - first) as usize)
}
