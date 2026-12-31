use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::theme;

pub fn clip(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

pub fn fit(spans: Vec<Span<'static>>, width: usize, row: Option<Style>) -> Line<'static> {
    let mut used = 0;
    let mut out: Vec<Span<'static>> = Vec::with_capacity(spans.len() + 1);
    for span in spans {
        if used >= width {
            break;
        }
        let room = width - used;
        let count = span.content.chars().count();
        if count <= room {
            used += count;
            out.push(span);
        } else {
            used = width;
            out.push(Span::styled(clip(&span.content, room), span.style));
        }
    }
    if used < width {
        out.push(Span::raw(" ".repeat(width - used)));
    }
    let line = Line::from(out);
    match row {
        Some(style) => line.style(style),
        None => line,
    }
}

pub fn title(text: &str, focused: bool) -> Line<'static> {
    let style = if focused {
        theme::accent()
    } else {
        theme::bold()
    };
    Line::from(Span::styled(format!(" {text} "), style))
}

pub fn tab_label(text: &str) -> String {
    format!(" {text} ")
}

pub fn tab_title(labels: &[String], selected: usize, focused: bool) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let style = match (i == selected, focused) {
            (true, true) => theme::accent().add_modifier(ratatui::style::Modifier::REVERSED),
            (true, false) => theme::accent(),
            _ => theme::dim(),
        };
        spans.push(Span::styled(tab_label(label), style));
    }
    Line::from(spans)
}

pub fn tab_hits(area: Rect, labels: &[String]) -> Vec<Rect> {
    let mut x = area.x + 1;
    labels
        .iter()
        .map(|label| {
            let width = label.chars().count() as u16 + 2;
            let rect = Rect::new(x, area.y, width, 1);
            x += width;
            rect
        })
        .collect()
}

pub fn row_style(selected: bool, focused: bool) -> Option<Style> {
    match (selected, focused) {
        (true, true) => Some(theme::selected()),
        (true, false) => Some(theme::bold().add_modifier(ratatui::style::Modifier::UNDERLINED)),
        _ => None,
    }
}

pub fn pc_text(pc: u64, wide: bool) -> String {
    if wide {
        format!("{pc:#018x}")
    } else {
        format!("{pc:#010x}")
    }
}
