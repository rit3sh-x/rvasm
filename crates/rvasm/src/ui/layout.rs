use ratatui::layout::{Constraint, Layout, Rect};

use crate::app::View;

pub const MIN_WIDTH: u16 = 100;
pub const MIN_HEIGHT: u16 = 30;

#[derive(Debug, Clone, Copy)]
pub struct Areas {
    pub top: Rect,
    pub controls: Rect,
    pub body: Rect,
    pub status: Rect,
}

pub fn screen(area: Rect, view: View) -> Areas {
    let controls = if view == View::Simulate { 2 } else { 0 };
    let [top, controls, body, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(controls),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(area);
    Areas {
        top,
        controls,
        body,
        status,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AssembleAreas {
    pub source: Rect,
    pub table: Rect,
}

pub fn assemble(body: Rect) -> AssembleAreas {
    let source = (body.width * 38 / 100).clamp(36, 70);
    let [source, table] =
        Layout::horizontal([Constraint::Length(source), Constraint::Min(0)]).areas(body);
    AssembleAreas { source, table }
}

#[derive(Debug, Clone, Copy)]
pub struct SimulateAreas {
    pub source: Rect,
    pub strip: Rect,
    pub datapath: Rect,
    pub timeline: Rect,
    pub registers: Rect,
    pub side: Rect,
}

pub fn simulate(body: Rect) -> SimulateAreas {
    let source = (body.width * 26 / 100).clamp(30, 56);
    let right = (body.width * 35 / 100).clamp(42, 60);
    let [source, rest] =
        Layout::horizontal([Constraint::Length(source), Constraint::Min(0)]).areas(body);
    let [strip, lower] = Layout::vertical([Constraint::Length(5), Constraint::Min(0)]).areas(rest);
    let [middle, right] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right)]).areas(lower);
    let datapath = (middle.height * 30 / 100).clamp(11, 17);
    let [datapath, timeline] =
        Layout::vertical([Constraint::Length(datapath), Constraint::Min(0)]).areas(middle);
    let [registers, side] =
        Layout::vertical([Constraint::Length(18), Constraint::Min(0)]).areas(right);
    SimulateAreas {
        source,
        strip,
        datapath,
        timeline,
        registers,
        side,
    }
}

pub fn inner(area: Rect) -> Rect {
    Rect::new(
        area.x.saturating_add(1),
        area.y.saturating_add(1),
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    )
}
