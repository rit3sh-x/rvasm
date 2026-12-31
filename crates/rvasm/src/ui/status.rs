use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, View};
use crate::theme;

pub fn render(app: &App, frame: &mut Frame, area: Rect) {
    let line = match &app.notice {
        Some(notice) => Line::from(Span::styled(format!(" {notice}"), theme::accent())),
        None => {
            let hints = match app.view {
                View::Assemble => {
                    " Tab focus   [ ] tabs   j/k move   Enter jump   r reload   t target   2 simulate   q quit"
                }
                View::Simulate => {
                    " s step   Space run   e end   R reset   p f b toggles   Tab focus   1 assemble   q quit"
                }
            };
            Line::from(Span::styled(hints, theme::dim()))
        }
    };
    frame.render_widget(Paragraph::new(line), area);
}
