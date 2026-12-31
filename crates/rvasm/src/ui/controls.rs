use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{RunState, SimState, Speed};
use crate::theme;

fn key(k: &str) -> Span<'static> {
    Span::styled(format!(" {k} "), theme::accent())
}

fn label(text: &str) -> Span<'static> {
    Span::raw(format!("{text} "))
}

fn toggle(on: bool) -> Span<'static> {
    if on {
        Span::styled("on ", theme::accent())
    } else {
        Span::styled("off", theme::dim())
    }
}

pub fn render(sim: &SimState, frame: &mut Frame, area: Rect) {
    let running = matches!(sim.run, RunState::Running { .. });
    let mut first = vec![
        key("s"),
        label("Step"),
        key("Space"),
        label(if running { "Pause" } else { "Run  " }),
        key("e"),
        label("Run to end"),
        key("R"),
        label("Reset"),
        Span::styled("   speed ", theme::dim()),
    ];
    for speed in Speed::ALL {
        if speed == sim.speed {
            first.push(Span::styled(
                format!("[{}]", speed.label()),
                theme::accent(),
            ));
        } else {
            first.push(Span::styled(format!(" {} ", speed.label()), theme::dim()));
        }
    }
    first.push(Span::styled(" (+/-)", theme::dim()));

    let snap = &sim.snapshot;
    let status_style = match sim.status() {
        "Halted" => theme::bold(),
        "Running" => theme::accent(),
        _ => theme::dim(),
    };
    let mut second = vec![
        key("p"),
        label("Pipeline"),
        toggle(sim.config.pipeline),
        key("f"),
        label("Forwarding"),
        toggle(sim.config.forwarding),
        key("b"),
        label("Predictor"),
        Span::styled(sim.config.branch_prediction.name(), theme::bold()),
        Span::styled("   │  ", theme::dim()),
        Span::styled("cycle ", theme::dim()),
        Span::styled(format!("{}", snap.cycle), theme::bold()),
        Span::styled("   pc ", theme::dim()),
        Span::styled(format!("{:#010x}", snap.pc), theme::bold()),
        Span::raw("   "),
        Span::styled(sim.status(), status_style),
    ];
    if let Some(reason) = &snap.halt_reason {
        let detail = match snap.exit_code {
            Some(code) => format!(" ({reason}, code {code})"),
            None => format!(" ({reason})"),
        };
        second.push(Span::styled(detail, theme::dim()));
    }
    frame.render_widget(
        Paragraph::new(vec![Line::from(first), Line::from(second)]),
        area,
    );
}
