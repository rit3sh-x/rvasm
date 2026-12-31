pub mod assemble;
pub mod controls;
pub mod datapath;
pub mod help;
pub mod layout;
pub mod pipeline;
pub mod registers;
pub mod side;
pub mod source;
pub mod status;
pub mod timeline;
pub mod topbar;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::app::{App, Overlay, View};
use crate::theme;

pub fn view(app: &App, frame: &mut Frame) {
    let area = frame.area();
    if area.width < layout::MIN_WIDTH || area.height < layout::MIN_HEIGHT {
        too_small(frame, area);
        return;
    }
    let areas = layout::screen(area, app.view);
    topbar::render(app, frame, areas.top);
    match (app.view, &app.sim) {
        (View::Simulate, Some(sim)) => {
            controls::render(sim, frame, areas.controls);
            let sim_areas = layout::simulate(areas.body);
            source::render(app, frame, sim_areas.source);
            pipeline::render(sim, frame, sim_areas.strip);
            datapath::render(sim, frame, sim_areas.datapath);
            timeline::render(app, sim, frame, sim_areas.timeline);
            registers::render(app, sim, frame, sim_areas.registers);
            side::render(app, sim, frame, sim_areas.side);
        }
        _ => assemble::render(app, frame, layout::assemble(areas.body)),
    }
    status::render(app, frame, areas.status);
    if app.overlay == Overlay::Help {
        help::render(frame, area);
    }
}

fn too_small(frame: &mut Frame, area: Rect) {
    let message = format!(
        "rvasm needs at least {}x{} cells (this terminal is {}x{})",
        layout::MIN_WIDTH,
        layout::MIN_HEIGHT,
        area.width,
        area.height
    );
    frame.render_widget(Paragraph::new(Line::styled(message, theme::warn())), area);
}
