use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use riscv_isa::{Reg, Xlen};

use crate::app::{App, Focus, RegFormat, SimState};
use crate::theme;
use crate::ui::layout::inner;
use crate::ui::widgets::title;

const VALUE: usize = 10;

pub fn format_value(value: u64, xlen: Xlen, format: RegFormat) -> String {
    let text = match (format, xlen) {
        (RegFormat::Hex, Xlen::Rv32) => format!("{value:#010x}"),
        (RegFormat::Hex, Xlen::Rv64) => format!("{value:#x}"),
        (RegFormat::Unsigned, _) => value.to_string(),
        (RegFormat::Signed, Xlen::Rv32) => (value as u32 as i32).to_string(),
        (RegFormat::Signed, Xlen::Rv64) => (value as i64).to_string(),
    };
    let len = text.chars().count();
    if len > VALUE {
        let tail: String = text.chars().skip(len - (VALUE - 1)).collect();
        format!("…{tail}")
    } else {
        format!("{text:>VALUE$}")
    }
}

pub fn render(app: &App, sim: &SimState, frame: &mut Frame, area: Rect) {
    let focused = app.focus == Focus::Registers;
    let heading = format!("Registers ({}, x to change)", sim.reg_format.title());
    frame.render_widget(theme::block(title(&heading, focused), focused), area);
    let [left, right] = Layout::horizontal([Constraint::Ratio(1, 2); 2]).areas(inner(area));
    for (half, column) in [left, right].into_iter().enumerate() {
        let lines: Vec<Line> = (0..16)
            .map(|i| {
                let index = half * 16 + i;
                let value = sim.snapshot.registers[index];
                let changed = value != sim.prev_regs[index];
                let abi = Reg::new(index as u8).map_or("", Reg::abi_name);
                let value_style = if changed {
                    theme::accent()
                } else if index == 0 {
                    theme::dim()
                } else {
                    theme::plain()
                };
                Line::from(vec![
                    Span::styled(format!("x{index:<2} "), theme::dim()),
                    Span::raw(format!("{abi:<4} ")),
                    Span::styled(
                        format_value(value, sim.snapshot.xlen, sim.reg_format),
                        value_style,
                    ),
                ])
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), column);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_per_mode() {
        assert_eq!(
            format_value(0xffff_fff0, Xlen::Rv32, RegFormat::Hex),
            "0xfffffff0"
        );
        assert_eq!(
            format_value(0xffff_fff0, Xlen::Rv32, RegFormat::Signed),
            "       -16"
        );
        assert_eq!(
            format_value(0xffff_fff0, Xlen::Rv32, RegFormat::Unsigned),
            "4294967280"
        );
        assert_eq!(
            format_value(u64::MAX, Xlen::Rv64, RegFormat::Hex)
                .chars()
                .count(),
            VALUE
        );
    }
}
