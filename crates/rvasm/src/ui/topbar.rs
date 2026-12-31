use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, View};
use crate::session::TargetOrigin;
use crate::theme;

const BRAND: &str = " rvasm ";
const GAP: u16 = 2;

pub fn switch_rects(area: Rect) -> [Rect; 2] {
    let mut x = area.x + BRAND.len() as u16 + GAP;
    View::ALL.map(|v| {
        let w = v.title().len() as u16 + 2;
        let rect = Rect::new(x, area.y, w, 1);
        x += w;
        rect
    })
}

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let mut left = vec![
        Span::styled(BRAND, theme::accent()),
        Span::raw(" ".repeat(GAP as usize)),
    ];
    for view in View::ALL {
        let style = if view == app.view {
            theme::accent().add_modifier(Modifier::REVERSED)
        } else {
            theme::dim()
        };
        left.push(Span::styled(format!(" {} ", view.title()), style));
    }
    let origin = match app.session.origin {
        TargetOrigin::Flag => "flag",
        TargetOrigin::Header => "header",
        TargetOrigin::Default => "default",
    };
    left.push(Span::raw("  "));
    left.push(Span::styled(
        app.session.target.to_string().to_lowercase(),
        theme::bold(),
    ));
    left.push(Span::styled(format!(" ({origin}, t)"), theme::dim()));
    left.push(Span::raw("   "));
    left.extend(status(app));
    frame.render_widget(Paragraph::new(Line::from(left)), area);

    let mut right = vec![Span::styled(
        app.session.source.name().to_owned(),
        theme::dim(),
    )];
    if app.watching {
        right.push(Span::styled("  watching", theme::note()));
    }
    right.push(Span::styled("  ? help ", theme::dim()));
    frame.render_widget(
        Paragraph::new(Line::from(right)).alignment(Alignment::Right),
        area,
    );
}

fn status(app: &App) -> Vec<Span<'static>> {
    let program = &app.session.program;
    let (errors, warnings) = app.status_line_counts();
    if errors > 0 {
        let plural = if errors == 1 { "" } else { "s" };
        let mut spans = vec![Span::styled(
            format!("{errors} error{plural}"),
            theme::error(),
        )];
        if warnings > 0 {
            spans.push(Span::styled(
                format!("  {warnings} warning(s)"),
                theme::warn(),
            ));
        }
        return spans;
    }
    let s = program.stats;
    let mut spans = vec![Span::styled(
        format!(
            "assembled  {} instr  {} B text  {} B data",
            s.instructions, s.text_bytes, s.data_bytes
        ),
        theme::dim(),
    )];
    if warnings > 0 {
        spans.push(Span::styled(
            format!("  {warnings} warning(s)"),
            theme::warn(),
        ));
    }
    spans
}
