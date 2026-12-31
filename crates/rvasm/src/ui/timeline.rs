use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Focus, SimState};
use crate::theme;
use crate::timeline::{CellState, Row};
use crate::ui::layout::inner;
use crate::ui::widgets::{clip, fit};

const LABEL: usize = 22;
const MIN_CELL: usize = 3;

pub fn render(app: &App, sim: &SimState, frame: &mut Frame, area: Rect) {
    let focused = app.focus == Focus::Timeline;
    let heading = Line::from(vec![
        Span::styled(
            " Timeline ",
            if focused {
                theme::accent()
            } else {
                theme::bold()
            },
        ),
        Span::styled("F D X M W", theme::plain()),
        Span::styled(" stage  ", theme::dim()),
        Span::styled("D", theme::warn()),
        Span::styled(" stall  ", theme::dim()),
        Span::styled("F", theme::flushed()),
        Span::styled(" flushed ", theme::dim()),
    ]);
    frame.render_widget(theme::block(heading, focused), area);
    let area = inner(area);
    let tl = &sim.timeline;
    let Some(last) = tl.cycle else {
        frame.render_widget(
            Paragraph::new(
                "Step the simulator to draw one row per instruction and one column per cycle.",
            )
            .style(theme::dim())
            .wrap(ratatui::widgets::Wrap { trim: true }),
            area,
        );
        return;
    };
    let width = area.width as usize;
    let cell = (last.to_string().len() + 1).max(MIN_CELL);
    let columns = (width.saturating_sub(LABEL + 1) / cell).max(1);
    let newest = last
        .saturating_sub(sim.timeline_back as u64)
        .max(tl.first_cycle());
    let first = (newest + 1)
        .saturating_sub(columns as u64)
        .max(tl.first_cycle());
    let shown = (newest + 1 - first) as usize;

    let mut head = vec![Span::styled(
        format!("{:<LABEL$} ", "pc    instruction"),
        theme::dim(),
    )];
    for c in first..=newest {
        let style = if c == last {
            theme::accent()
        } else {
            theme::dim()
        };
        head.push(Span::styled(format!(" {:<w$}", c, w = cell - 1), style));
    }
    let mut lines = vec![fit(head, width, None)];

    let body_rows = (area.height as usize).saturating_sub(1);
    let overlaps = |r: &Row| r.start <= newest && r.start + r.cells.len() as u64 > first;
    // Only about as many rows as columns have cells in view, so a tall pane tops up with older ones.
    let base = tl
        .rows
        .iter()
        .position(overlaps)
        .unwrap_or(0)
        .min(tl.rows.len().saturating_sub(body_rows));
    let visible = &tl.rows[base..];
    let window = sim.timeline_rows.window_at(
        sim.timeline_rows.sel.saturating_sub(base),
        visible.len(),
        body_rows,
    );
    for i in window {
        let row = &visible[i];
        let selected = base + i == sim.timeline_rows.sel && focused;
        lines.push(row_line(row, first, shown, cell, width, selected));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn row_line(
    row: &Row,
    first: u64,
    shown: usize,
    cell_width: usize,
    width: usize,
    selected: bool,
) -> Line<'static> {
    let label = clip(&format!("{:04x}  {}", row.pc & 0xffff, row.disasm), LABEL);
    let label_style = if row.done {
        theme::dim()
    } else {
        theme::plain()
    };
    let mut spans = vec![Span::styled(format!("{label:<LABEL$} "), label_style)];
    let scrolled_off = row.start + row.cells.len() as u64 <= first;
    for k in 0..shown {
        if k == 0 && scrolled_off {
            spans.push(Span::styled(
                format!(" {:<w$}", "‹", w = cell_width - 1),
                theme::dim(),
            ));
            continue;
        }
        let cell = row.cell_at(first + k as u64);
        spans.push(match cell {
            None => Span::raw(" ".repeat(cell_width)),
            Some(c) => {
                let style = match c.state {
                    CellState::Run => theme::bold(),
                    CellState::Stall => theme::warn().add_modifier(ratatui::style::Modifier::BOLD),
                    CellState::Flush => theme::flushed(),
                };
                Span::styled(format!(" {:<w$}", c.letter(), w = cell_width - 1), style)
            }
        });
    }
    fit(spans, width, selected.then(theme::selected))
}
