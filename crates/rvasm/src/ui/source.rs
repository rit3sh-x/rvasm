use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Focus, View};
use crate::syntax;
use crate::theme;
use crate::ui::layout::inner;
use crate::ui::widgets::{fit, title};

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let focused = app.focus == Focus::Source;
    let name = app.session.source.name();
    frame.render_widget(theme::block(title(name, focused), focused), area);
    let area = inner(area);
    let total = app.session.source.line_count();
    let window = app.source.window(total, area.height as usize);
    let digits = total.to_string().len();
    let marks = app.error_lines();
    let width = area.width as usize;
    let simulating = app.view == View::Simulate;

    let lines: Vec<Line> = window
        .map(|index| {
            let mark = marks
                .iter()
                .filter(|(l, _)| *l == index)
                .map(|(_, e)| *e)
                .max();
            let current = index == app.source.sel;
            let (glyph, glyph_style) = match (mark, current) {
                (Some(true), _) => ("✗", theme::error()),
                (Some(false), _) => ("!", theme::warn()),
                (None, true) => ("▶", theme::accent()),
                (None, false) => (" ", theme::plain()),
            };
            let mut spans = vec![
                Span::styled(glyph, glyph_style),
                Span::styled(format!("{:>digits$} ", index + 1), theme::dim()),
            ];
            spans.extend(syntax::highlight(app.session.source.line_text(index + 1)));
            let row: Option<Style> = if current && (focused || simulating) {
                Some(theme::selected())
            } else if current {
                Some(theme::bold())
            } else {
                None
            };
            fit(spans, width, row)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}
