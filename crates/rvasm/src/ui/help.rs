use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::theme;
use crate::ui::widgets::title;

pub const BINDINGS: &[(&str, &[(&str, &str)])] = &[
    (
        "Everywhere",
        &[
            ("1 / 2 / v", "Assemble view / Simulate view / toggle"),
            ("Tab, Shift-Tab", "focus next / previous pane"),
            ("j k, Up Down", "move the cursor in the focused pane"),
            ("PgUp PgDn", "move ten rows"),
            ("Home End", "first / last row"),
            ("[ ]", "previous / next tab"),
            ("r", "reload the file from disk and reassemble"),
            ("t", "cycle the target ISA preset"),
            ("?", "toggle this help"),
            ("q, Ctrl-C", "quit"),
        ],
    ),
    (
        "Assemble",
        &[
            (
                "Enter",
                "listing or problem: jump to the source line; symbol: jump to its listing row",
            ),
            ("f", "memory tab: cycle the section filter"),
            ("o", "symbols tab: cycle the sort order"),
        ],
    ),
    (
        "Simulate",
        &[
            ("s", "step one cycle (one instruction without the pipeline)"),
            ("Space", "run / pause"),
            (
                "+ -",
                "faster / slower: 1, 4, 16, 64 cycles per second, Max",
            ),
            ("e", "run to the end"),
            ("R", "reset"),
            ("p", "toggle the pipeline"),
            ("f", "toggle forwarding"),
            ("b", "cycle the branch predictor"),
            ("x", "registers: hex / decimal / signed"),
            ("g", "memory tab: cycle the anchor (sp, gp, .text, .data)"),
            ("Left Right", "timeline: scroll through earlier cycles"),
        ],
    ),
    (
        "Mouse",
        &[
            (
                "click",
                "switch view, pick a tab, focus a pane, select a row",
            ),
            ("wheel", "scroll the pane under the pointer"),
        ],
    ),
];

pub fn render(frame: &mut Frame, area: Rect) {
    let mut lines: Vec<Line> = Vec::new();
    for (section, rows) in BINDINGS {
        lines.push(Line::from(Span::styled(
            (*section).to_owned(),
            theme::accent(),
        )));
        for (keys, what) in *rows {
            lines.push(Line::from(vec![
                Span::styled(format!("  {keys:<16}"), theme::bold()),
                Span::raw((*what).to_owned()),
            ]));
        }
        lines.push(Line::raw(""));
    }
    let _ = lines.pop();
    let width = 96.min(area.width.saturating_sub(4));
    let height = (lines.len() as u16 + 2).min(area.height.saturating_sub(2));
    let rect = Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(lines).block(theme::block(title("Keys  (any key closes)", true), true)),
        rect,
    );
}
