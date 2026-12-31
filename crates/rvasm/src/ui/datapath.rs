use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use riscv_sim::{SimSnapshot, StageName, StageSlot};

use crate::app::SimState;
use crate::theme;
use crate::ui::layout::inner;
use crate::ui::widgets::title;

const MIN_WIDTH: usize = 45;
const MIN_HEIGHT: usize = 9;
const BOX_TOP: usize = 2;
const STAGES: [&str; 5] = ["IF", "ID", "EX", "MEM", "WB"];

struct Grid {
    cells: Vec<Vec<(char, Style)>>,
}

impl Grid {
    fn new(width: usize, height: usize) -> Grid {
        Grid {
            cells: vec![vec![(' ', theme::plain()); width]; height],
        }
    }

    fn put(&mut self, x: usize, y: usize, ch: char, style: Style) {
        if let Some(cell) = self.cells.get_mut(y).and_then(|row| row.get_mut(x)) {
            *cell = (ch, style);
        }
    }

    fn text(&mut self, x: usize, y: usize, text: &str, style: Style) {
        for (i, ch) in text.chars().enumerate() {
            self.put(x + i, y, ch, style);
        }
    }

    fn hline(&mut self, x0: usize, x1: usize, y: usize, style: Style) {
        for x in x0..=x1 {
            self.put(x, y, '─', style);
        }
    }

    /// A bypass route under the boxes: down from `from`, left along row `y`, up into `to`.
    fn bypass(&mut self, route: Bypass, top: usize, style: Style) {
        let Bypass { from, to, y } = route;
        self.put(to, top, '▲', style);
        for row in top..y {
            if row > top {
                self.put(to, row, '│', style);
            }
            self.put(from, row, '│', style);
        }
        self.put(to, y, '└', style);
        self.hline(to + 1, from - 1, y, style);
        self.put(from, y, '┘', style);
    }

    /// Writes `text` centred in the open columns `x0..x1` of row `y`, if it fits.
    fn label(&mut self, x0: usize, x1: usize, y: usize, text: &str, style: Style) {
        let len = text.chars().count();
        if x0 + len <= x1 {
            self.text(x0 + (x1 - x0 - len) / 2, y, text, style);
        }
    }

    fn lines(self) -> Vec<Line<'static>> {
        self.cells
            .into_iter()
            .map(|row| {
                let mut spans: Vec<Span<'static>> = Vec::new();
                let mut run = String::new();
                let mut run_style = None;
                for (ch, style) in row {
                    if run_style != Some(style) {
                        if let Some(s) = run_style {
                            spans.push(Span::styled(std::mem::take(&mut run), s));
                        }
                        run_style = Some(style);
                    }
                    run.push(ch);
                }
                if let Some(s) = run_style {
                    spans.push(Span::styled(run, s));
                }
                Line::from(spans)
            })
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Bypass {
    from: usize,
    to: usize,
    y: usize,
}

/// Where everything goes for a given pane size.
struct Geometry {
    left: usize,
    stride: usize,
    box_w: usize,
    /// Text rows inside each box.
    rows: usize,
    /// Rows between one bypass route and the next.
    track: usize,
}

impl Geometry {
    fn new(width: usize, height: usize) -> Geometry {
        let stride = width / STAGES.len();
        let gap = (stride / 5).max(2);
        let spare = height - MIN_HEIGHT;
        Geometry {
            left: (width + gap - stride * STAGES.len()) / 2,
            stride,
            box_w: stride - gap,
            rows: 1 + spare.min(4) / 2 * 2,
            track: if spare >= 6 { 2 } else { 1 },
        }
    }

    fn box_x(&self, stage: StageName) -> usize {
        self.left + self.stride * stage as usize
    }

    fn center(&self, stage: StageName) -> usize {
        self.box_x(stage) + self.box_w / 2
    }

    fn box_bottom(&self) -> usize {
        BOX_TOP + self.rows + 1
    }
}

fn slot_style(slot: &StageSlot) -> Style {
    if slot.bubble || slot.flushed {
        theme::dim()
    } else if slot.stalled {
        theme::warn()
    } else {
        theme::plain()
    }
}

fn centered(text: &str, width: usize) -> String {
    let text: String = text.chars().take(width).collect();
    let fill = width - text.chars().count();
    let left = fill / 2;
    format!("{}{}{}", " ".repeat(left), text, " ".repeat(fill - left))
}

fn redirect_target(events: &[String]) -> Option<&str> {
    events.iter().find_map(|e| {
        let rest = e.split("redirected to ").nth(1)?;
        rest.split(')').next()
    })
}

/// What a box says: the mnemonic, the whole instruction when the box is wide enough, and the pc
/// under it when there are rows to spare.
fn box_text(slot: &StageSlot, width: usize, rows: usize) -> Vec<String> {
    if slot.bubble {
        return vec!["·".to_owned()];
    }
    let text = if slot.disasm.chars().count() <= width {
        slot.disasm.clone()
    } else {
        slot.disasm
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_owned()
    };
    match slot.pc {
        Some(pc) if rows >= 3 && width >= 10 => vec![text, format!("{pc:#010x}")],
        _ => vec![text],
    }
}

fn draw_box(g: &mut Grid, geo: &Geometry, slot: &StageSlot) {
    let x = geo.box_x(slot.stage);
    let right = x + geo.box_w - 1;
    let bottom = geo.box_bottom();
    let width = geo.box_w - 2;
    let style = slot_style(slot);
    for (y, start, end) in [(BOX_TOP, '┌', '┐'), (bottom, '└', '┘')] {
        g.put(x, y, start, style);
        g.hline(x + 1, right - 1, y, style);
        g.put(right, y, end, style);
    }
    let name = STAGES[slot.stage as usize];
    g.text(
        x + 1 + (width - name.len()) / 2,
        BOX_TOP,
        name,
        style.add_modifier(ratatui::style::Modifier::BOLD),
    );
    for y in BOX_TOP + 1..bottom {
        g.put(x, y, '│', style);
        g.put(right, y, '│', style);
    }
    let text = box_text(slot, width, geo.rows);
    let first = BOX_TOP + 1 + (geo.rows - text.len()) / 2;
    for (i, line) in text.iter().enumerate() {
        g.text(x + 1, first + i, &centered(line, width), style);
    }
}

/// Draws the datapath `width` by `height` cells, or at its minimum size if that is larger.
pub fn art(snap: &SimSnapshot, width: usize, height: usize) -> Vec<Line<'static>> {
    let (width, height) = (width.max(MIN_WIDTH), height.max(MIN_HEIGHT));
    let mut g = Grid::new(width, height);
    let geo = Geometry::new(width, height);
    let lit = |on: bool| if on { theme::accent() } else { theme::dim() };

    let middle = BOX_TOP + 1 + geo.rows / 2;
    for (i, slot) in snap.pipeline.iter().enumerate() {
        draw_box(&mut g, &geo, slot);
        if i + 1 < STAGES.len() {
            let flowing = if slot.bubble || slot.flushed {
                theme::dim()
            } else {
                theme::plain()
            };
            let start = geo.box_x(slot.stage) + geo.box_w;
            let end = geo.left + geo.stride * (i + 1) - 1;
            g.hline(start, end - 1, middle, flowing);
            g.put(end, middle, '▶', flowing);
        }
    }

    let target = redirect_target(&snap.events);
    let redirect = lit(target.is_some());
    let (from, to) = (geo.center(StageName::Ex), geo.center(StageName::If));
    g.put(to, 0, '┌', redirect);
    g.hline(to + 1, from - 1, 0, redirect);
    g.put(from, 0, '┐', redirect);
    g.put(to, 1, '▼', redirect);
    g.put(from, 1, '│', redirect);
    let label = target.map_or(" branch redirect ".to_owned(), |t| format!(" flush → {t} "));
    let label: String = label.chars().take(from - to - 1).collect();
    g.label(to + 1, from, 0, &label, redirect);

    let forwarded = |from: StageName, to: StageName| {
        snap.forwards
            .iter()
            .find(|p| p.from == from && p.to == to)
            .map(|p| format!("{:^6}", p.register))
    };
    let ex_ex = forwarded(StageName::Ex, StageName::Ex);
    let mem_ex = forwarded(StageName::Mem, StageName::Ex);
    let mem_mem = forwarded(StageName::Mem, StageName::Mem);

    let top = geo.box_bottom() + 1;
    let near = top + geo.track;
    let far = near + geo.track;
    let spread = (geo.box_w / 4).max(2);
    let (ex, mem, wb) = (
        geo.center(StageName::Ex),
        geo.center(StageName::Mem),
        geo.center(StageName::Wb),
    );
    let mut routes = [
        (
            Bypass {
                from: mem,
                to: ex - spread,
                y: near,
            },
            // Clear of the MEM/WB riser, which crosses this row.
            ex + spread + 1,
            "EX/MEM",
            ex_ex,
        ),
        (
            Bypass {
                from: wb,
                to: ex + spread,
                y: far,
            },
            ex + spread + 1,
            "MEM/WB",
            mem_ex,
        ),
        (
            Bypass {
                from: wb - spread,
                to: mem + spread,
                y: near,
            },
            mem + spread + 1,
            "MEM/WB",
            mem_mem,
        ),
    ];
    // Active routes go last, so an idle one never breaks them where they cross.
    routes.sort_by_key(|(.., register)| register.is_some());
    for (route, label_from, name, register) in &routes {
        let style = lit(register.is_some());
        g.bypass(*route, top, style);
        let text = register.as_deref().unwrap_or(name);
        g.label(*label_from, route.from, route.y, text, style);
    }

    g.lines()
}

pub fn render(sim: &SimState, frame: &mut Frame, area: Rect) {
    let legend = Line::from(vec![
        Span::styled(" ━ ", theme::accent()),
        Span::styled("active  ", theme::dim()),
        Span::styled("─ ", theme::dim()),
        Span::styled("idle  ", theme::dim()),
        Span::styled("▮ ", theme::warn()),
        Span::styled("stall ", theme::dim()),
    ])
    .alignment(Alignment::Left);
    let heading = if sim.config.pipeline {
        "Datapath"
    } else {
        "Datapath (single cycle)"
    };
    frame.render_widget(
        theme::block(title(heading, false), false).title_bottom(legend),
        area,
    );
    let area = inner(area);
    let drawing = art(&sim.snapshot, area.width.into(), area.height.into());
    frame.render_widget(Paragraph::new(drawing), area);
}
