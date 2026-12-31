use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use riscv_asm::{LineKind, Program, Severity};

use crate::app::{App, AsmTab, Focus};
use crate::hexdump::{self, DumpRow, SectionFilter};
use crate::theme;
use crate::ui::layout::{AssembleAreas, inner};
use crate::ui::widgets::{fit, row_style, tab_title};

pub fn tab_labels(app: &App) -> Vec<String> {
    let problems = app.session.program.diagnostics.len();
    AsmTab::ALL
        .iter()
        .map(|t| match (t, problems) {
            (AsmTab::Problems, n) if n > 0 => format!("{} {n}", t.title()),
            _ => t.title().to_owned(),
        })
        .collect()
}

pub fn render(app: &App, frame: &mut Frame, areas: AssembleAreas) {
    crate::ui::source::render(app, frame, areas.source);
    let focused = app.focus == Focus::Table;
    let selected = AsmTab::ALL
        .iter()
        .position(|t| *t == app.asm.tab)
        .unwrap_or(0);
    let title = tab_title(&tab_labels(app), selected, focused);
    frame.render_widget(theme::block(title, focused), areas.table);
    let area = inner(areas.table);
    match app.asm.tab {
        AsmTab::Listing => listing(app, frame, area, focused),
        AsmTab::Memory => memory(app, frame, area, focused),
        AsmTab::Symbols => symbols(app, frame, area, focused),
        AsmTab::Problems => problems(app, frame, area, focused),
    }
}

fn header(text: String, width: usize) -> Line<'static> {
    fit(vec![Span::styled(text, theme::dim())], width, None)
}

fn address_width(program: &Program) -> usize {
    (program.target.xlen.bits() / 4) as usize
}

fn listing(app: &App, frame: &mut Frame, area: Rect, focused: bool) {
    let program = &app.session.program;
    let width = area.width as usize;
    let aw = address_width(program);
    if program.listing.is_empty() {
        frame.render_widget(
            Paragraph::new("Nothing assembled yet.").style(theme::dim()),
            area,
        );
        return;
    }
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    frame.render_widget(
        Paragraph::new(header(
            format!(
                " {:<aw$} {:<8} c  {:<24} {:>4}  source",
                "address", "hex", "disassembly", "line"
            ),
            width,
        )),
        head,
    );
    let rows = &program.listing;
    let window = app.asm.listing.window(rows.len(), body.height as usize);
    let lines: Vec<Line> = window
        .map(|i| {
            let row = &rows[i];
            let same_as_prev = i > 0 && rows[i - 1].line == row.line;
            let same_as_next = rows.get(i + 1).is_some_and(|n| n.line == row.line);
            let group = match (same_as_prev, same_as_next) {
                (false, false) => ' ',
                (false, true) => '┌',
                (true, true) => '│',
                (true, false) => '└',
            };
            let compressed = row.kind == LineKind::Instruction && row.size == 2;
            let hex = row.hex.split(' ').next().unwrap_or("");
            let line_no = if same_as_prev {
                "    ".to_owned()
            } else {
                format!("{:>4}", row.line)
            };
            let source = if same_as_prev || row.kind == LineKind::Padding {
                ""
            } else {
                row.source.as_str()
            };
            let disasm_style = match row.kind {
                LineKind::Instruction => theme::plain(),
                _ => theme::dim(),
            };
            let shown = if row.kind == LineKind::Instruction {
                row.disasm.clone()
            } else {
                format!("{} ({} B)", row.hex, row.size)
            };
            let spans = vec![
                Span::styled(group.to_string(), theme::dim()),
                Span::styled(format!("{:0aw$x} ", row.address), theme::dim()),
                Span::raw(format!("{hex:<8} ")),
                Span::styled(if compressed { "c " } else { "  " }, theme::accent()),
                Span::styled(format!("{shown:<24} "), disasm_style),
                Span::styled(format!("{line_no}  "), theme::dim()),
                Span::styled(source.to_owned(), theme::dim()),
            ];
            fit(spans, width, row_style(i == app.asm.listing.sel, focused))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), body);
}

fn memory(app: &App, frame: &mut Frame, area: Rect, focused: bool) {
    let program = &app.session.program;
    let width = area.width as usize;
    let aw = address_width(program);
    if program.sections.is_empty() {
        frame.render_widget(Paragraph::new("No sections.").style(theme::dim()), area);
        return;
    }
    let map_rows = (program.sections.len() as u16 + 1).min(8);
    let [map, rest] =
        Layout::vertical([Constraint::Length(map_rows), Constraint::Min(0)]).areas(area);
    let mut lines = vec![header(
        format!(
            "  {:<10} {:<aw$}  {:<aw$}  {:>8}  flags",
            "section", "start", "end", "size"
        ),
        width,
    )];
    for (i, s) in program
        .sections
        .iter()
        .enumerate()
        .take(map_rows as usize - 1)
    {
        let marker = match app.asm.filter {
            SectionFilter::One(f) if f == i => "▶",
            _ => " ",
        };
        let flags = [s.executable.then_some("exec"), s.nobits.then_some("nobits")]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(fit(
            vec![
                Span::styled(marker, theme::accent()),
                Span::raw(format!(
                    " {:<10} {:0aw$x}  {:0aw$x}  {:>8}  ",
                    s.name,
                    s.address,
                    s.end(),
                    s.size
                )),
                Span::styled(flags, theme::dim()),
            ],
            width,
            None,
        ));
    }
    frame.render_widget(Paragraph::new(lines), map);

    let [label, dump] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(rest);
    let filter = match app.asm.filter {
        SectionFilter::All => "all sections".to_owned(),
        SectionFilter::One(i) => program
            .sections
            .get(i)
            .map_or_else(|| "all sections".into(), |s| s.name.clone()),
    };
    frame.render_widget(
        Paragraph::new(fit(
            vec![
                Span::styled("─ filter ", theme::dim()),
                Span::styled(filter, theme::accent()),
                Span::styled(" (f to change) ─", theme::dim()),
            ],
            width,
            None,
        )),
        label,
    );
    let total = hexdump::row_count(program, app.asm.filter);
    let window = app.asm.dump.window(total, dump.height as usize);
    let lines: Vec<Line> = hexdump::rows(program, app.asm.filter, window.clone())
        .into_iter()
        .enumerate()
        .map(|(n, row)| {
            let selected = window.start + n == app.asm.dump.sel;
            let spans = match row {
                DumpRow::Header(s) => vec![Span::styled(
                    format!("{} @ {:#x} ({} bytes)", s.name, s.address, s.size),
                    theme::bold(),
                )],
                DumpRow::Zeroed(s) => vec![Span::styled(
                    format!("  zero-initialised, {} bytes (nobits)", s.size),
                    theme::dim(),
                )],
                DumpRow::Bytes { address, bytes } => {
                    let mut hex = String::new();
                    for i in 0..hexdump::ROW_BYTES {
                        if i == 8 {
                            hex.push(' ');
                        }
                        match bytes.get(i) {
                            Some(b) => hex.push_str(&format!("{b:02x} ")),
                            None => hex.push_str("   "),
                        }
                    }
                    vec![
                        Span::styled(format!("  {address:0aw$x}  "), theme::dim()),
                        Span::raw(hex),
                        Span::styled(format!(" |{}|", hexdump::ascii(bytes)), theme::dim()),
                    ]
                }
            };
            fit(spans, width, row_style(selected, focused))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), dump);
}

fn symbols(app: &App, frame: &mut Frame, area: Rect, focused: bool) {
    let program = &app.session.program;
    let width = area.width as usize;
    let aw = address_width(program);
    let sorted = app.asm.sort.sorted(program);
    if sorted.is_empty() {
        frame.render_widget(Paragraph::new("No symbols.").style(theme::dim()), area);
        return;
    }
    let [head, body] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
    frame.render_widget(
        Paragraph::new(fit(
            vec![
                Span::styled(
                    format!(
                        "  {:<aw$}  {:<8} {:<7} {:<6} name",
                        "value", "section", "bind", "kind"
                    ),
                    theme::dim(),
                ),
                Span::styled(
                    format!("   sorted by {} (o)", app.asm.sort.title()),
                    theme::accent(),
                ),
            ],
            width,
            None,
        )),
        head,
    );
    let window = app.asm.symbols.window(sorted.len(), body.height as usize);
    let lines: Vec<Line> = window
        .map(|i| {
            let s = sorted[i];
            let spans = vec![
                Span::styled(format!("  {:0aw$x}  ", s.value), theme::dim()),
                Span::raw(format!(
                    "{:<8} {:<7} {:<6} ",
                    s.section.as_deref().unwrap_or("-"),
                    s.binding.as_str(),
                    s.kind.as_str()
                )),
                Span::styled(s.name.clone(), theme::bold()),
            ];
            fit(spans, width, row_style(i == app.asm.symbols.sel, focused))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), body);
}

fn severity_style(severity: Severity) -> Style {
    match severity {
        Severity::Error => theme::error(),
        Severity::Warning => theme::warn().add_modifier(ratatui::style::Modifier::BOLD),
        Severity::Note => theme::note().add_modifier(ratatui::style::Modifier::BOLD),
    }
}

fn problems(app: &App, frame: &mut Frame, area: Rect, focused: bool) {
    let diagnostics = app.session.program.diagnostics.as_slice();
    let width = area.width as usize;
    if diagnostics.is_empty() {
        frame.render_widget(
            Paragraph::new("No problems. The program assembled cleanly.").style(theme::dim()),
            area,
        );
        return;
    }
    let window = app
        .asm
        .problems
        .window(diagnostics.len(), (area.height as usize / 2).max(1));
    let mut lines = Vec::new();
    for i in window {
        let d = &diagnostics[i];
        let pos = app.session.source.position(d.span.start);
        let selected = i == app.asm.problems.sel;
        let kind = d.kind.map_or(String::new(), |k| format!(" [{k}]"));
        lines.push(fit(
            vec![
                Span::styled(
                    format!("{:<7}", d.severity.as_str()),
                    severity_style(d.severity),
                ),
                Span::raw(format!(" {}:{}", pos.line, pos.char_column)),
                Span::styled(kind, theme::dim()),
                Span::raw(format!("  {}", d.message)),
            ],
            width,
            row_style(selected, focused),
        ));
        let help = d
            .help
            .as_deref()
            .map_or(String::new(), |h| format!("        help: {h}"));
        lines.push(fit(
            vec![Span::styled(help, theme::dim())],
            width,
            row_style(selected, focused),
        ));
    }
    frame.render_widget(Paragraph::new(lines), area);
}
