use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::app::{App, Focus, SideTab, SimState};
use crate::hexdump::ascii;
use crate::theme;
use crate::ui::layout::inner;
use crate::ui::widgets::{fit, tab_title};

pub fn tab_labels(sim: &SimState) -> Vec<String> {
    SideTab::ALL
        .iter()
        .map(|t| match t {
            SideTab::Events if !sim.snapshot.events.is_empty() => {
                format!("{} {}", t.title(), sim.snapshot.events.len())
            }
            _ => t.title().to_owned(),
        })
        .collect()
}

pub fn render(app: &App, sim: &SimState, frame: &mut Frame, area: Rect) {
    let focused = app.focus == Focus::Side;
    let selected = SideTab::ALL
        .iter()
        .position(|t| *t == sim.side)
        .unwrap_or(0);
    let title = tab_title(&tab_labels(sim), selected, focused);
    frame.render_widget(theme::block(title, focused), area);
    let area = inner(area);
    match sim.side {
        SideTab::Console => console(sim, frame, area),
        SideTab::Memory => memory(app, sim, frame, area),
        SideTab::Events => events(sim, frame, area),
        SideTab::Stats => stats(sim, frame, area),
    }
}

fn console(sim: &SimState, frame: &mut Frame, area: Rect) {
    if sim.snapshot.console.is_empty() {
        frame.render_widget(
            Paragraph::new("Program output appears here. ecall with a7=1 prints a0, 4 prints a string, 11 a character, 64 writes a buffer.")
                .style(theme::dim())
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let lines: Vec<&str> = sim.snapshot.console.lines().collect();
    let rows = area.height as usize;
    let window = sim.console.window(lines.len(), rows);
    let text: Vec<Line> = window.map(|i| Line::raw(lines[i].to_owned())).collect();
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
}

fn memory(app: &App, sim: &SimState, frame: &mut Frame, area: Rect) {
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    let program = &app.session.program;
    let base = sim.mem.base(program, &sim.snapshot);
    let wide = area.width >= 44;
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(sim.mem.anchor.title(), theme::accent()),
            Span::styled(" (g)  ", theme::dim()),
            Span::styled(format!("{base:#x}"), theme::bold()),
        ])),
        head,
    );
    let per_row = 8usize;
    let bytes = sim.sim.read_memory(base, per_row * body.height as usize);
    let sp = sim.snapshot.registers[2];
    let lines: Vec<Line> = bytes
        .chunks(per_row)
        .enumerate()
        .map(|(i, chunk)| {
            let address = base.wrapping_add((i * per_row) as u64);
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            let holds_sp = (address..address + per_row as u64).contains(&sp);
            let mut spans = vec![
                Span::styled(format!("{address:08x} "), theme::dim()),
                Span::styled(
                    hex.join(" "),
                    if holds_sp {
                        theme::accent()
                    } else {
                        theme::plain()
                    },
                ),
            ];
            if wide {
                spans.push(Span::styled(format!(" {}", ascii(chunk)), theme::dim()));
            }
            fit(spans, body.width as usize, None)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), body);
}

fn events(sim: &SimState, frame: &mut Frame, area: Rect) {
    if sim.log.is_empty() {
        frame.render_widget(
            Paragraph::new("Stalls, flushes and halts are logged here as the simulator runs.")
                .style(theme::dim())
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    let window = sim.events.window(sim.log.len(), area.height as usize);
    let lines: Vec<Line> = window
        .map(|i| {
            let entry = &sim.log[i];
            let style = if entry.contains("flush") {
                theme::error()
            } else if entry.contains("stall") {
                theme::warn()
            } else if entry.contains("halt") {
                theme::accent()
            } else {
                theme::plain()
            };
            Line::from(Span::styled(entry.clone(), style))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

fn stats(sim: &SimState, frame: &mut Frame, area: Rect) {
    let s = &sim.snapshot.stats;
    let rows: [(&str, String); 14] = [
        ("cycles", s.cycles.to_string()),
        ("retired", s.instructions_retired.to_string()),
        ("CPI", format!("{:.2}", s.cpi)),
        ("stalls", s.stalls.to_string()),
        ("data hazards", s.data_hazards.to_string()),
        ("ctrl hazards", s.control_hazards.to_string()),
        ("flushes", s.flushes.to_string()),
        ("branches", s.branches.to_string()),
        ("mispredicts", s.mispredictions.to_string()),
        ("accuracy", format!("{:.0}%", s.prediction_accuracy * 100.0)),
        ("loads", s.loads.to_string()),
        ("stores", s.stores.to_string()),
        ("alu", s.alu.to_string()),
        ("control flow", s.control_flow.to_string()),
    ];
    let [left, right] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(area);
    let per_column = rows.len().div_ceil(2);
    for (column, chunk) in [left, right].into_iter().zip(rows.chunks(per_column)) {
        let width = column.width as usize;
        let lines: Vec<Line> = chunk
            .iter()
            .map(|(label, value)| {
                let gap = width.saturating_sub(label.len() + value.len() + 1).max(1);
                Line::from(vec![
                    Span::styled(*label, theme::dim()),
                    Span::raw(" ".repeat(gap)),
                    Span::styled(value.clone(), theme::bold()),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), column);
    }
}
