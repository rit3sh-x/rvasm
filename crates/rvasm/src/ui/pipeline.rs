use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use riscv_sim::StageSlot;

use crate::app::SimState;
use crate::theme;
use crate::ui::layout::inner;
use crate::ui::widgets::{clip, pc_text, title};

const NAMES: [&str; 5] = ["Fetch", "Decode", "Execute", "Memory", "Write back"];

pub fn render(sim: &SimState, frame: &mut Frame, area: Rect) {
    frame.render_widget(theme::block(title("Pipeline", false), false), area);
    let cells: [Rect; 5] = Layout::horizontal([Constraint::Ratio(1, 5); 5]).areas(inner(area));
    let wide = sim.snapshot.xlen == riscv_isa::Xlen::Rv64;
    for (i, (slot, cell)) in sim.snapshot.pipeline.iter().zip(cells).enumerate() {
        let width = cell.width.saturating_sub(1) as usize;
        frame.render_widget(Paragraph::new(stage(slot, NAMES[i], width, wide)), cell);
    }
}

fn stage(slot: &StageSlot, name: &str, width: usize, wide: bool) -> Vec<Line<'static>> {
    let (head_style, body_style, tag) = if slot.bubble {
        (theme::dim(), theme::dim(), None)
    } else if slot.flushed {
        (
            theme::dim(),
            theme::flushed(),
            Some(("flushed", theme::error())),
        )
    } else if slot.stalled {
        (
            theme::warn(),
            theme::warn(),
            Some(("stalled", theme::warn())),
        )
    } else {
        (theme::accent(), theme::plain(), None)
    };
    let mut head = vec![
        Span::styled(slot.stage.name().to_owned(), head_style),
        Span::styled(format!(" {name}"), theme::dim()),
    ];
    if let Some((text, style)) = tag {
        head.push(Span::styled(format!(" {text}"), style));
    }
    let (pc, disasm) = match slot.pc {
        Some(pc) if !slot.bubble => (pc_text(pc, wide), slot.disasm.clone()),
        _ => (String::new(), "bubble".to_owned()),
    };
    vec![
        Line::from(head),
        Line::from(Span::styled(clip(&pc, width), theme::dim())),
        Line::from(Span::styled(clip(&disasm, width), body_style)),
    ]
}
