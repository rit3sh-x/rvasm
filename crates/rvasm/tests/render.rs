use std::path::{Path, PathBuf};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Color;
use rvasm::action::Action;
use rvasm::app::{App, Focus, View};
use rvasm::session::Session;
use rvasm::ui;
use rvasm::update::update;

fn fixture(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(rel)
}

fn app(rel: &str) -> App {
    App::new(Session::load(&fixture(rel), None).unwrap())
}

fn draw(app: &App, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    let _ = terminal.draw(|frame| ui::view(app, frame)).unwrap();
    terminal.backend().buffer().clone()
}

fn text(buffer: &Buffer) -> String {
    let area = buffer.area;
    (0..area.height)
        .map(|y| {
            let row: String = (0..area.width).map(|x| buffer[(x, y)].symbol()).collect();
            row.trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(app: &mut App, actions: impl IntoIterator<Item = Action>) {
    for action in actions {
        let _ = update(app, action);
    }
}

#[test]
fn simulate_view_finished_program() {
    let mut app = app("programs/fibonacci.s");
    press(
        &mut app,
        [Action::SwitchView(View::Simulate), Action::RunToEnd],
    );
    let output = text(&draw(&app, 120, 40));
    assert!(output.contains("Halted"));
    assert!(output.contains("code 144"));
}

#[test]
fn help_overlay_lists_bindings() {
    let mut app = app("programs/fibonacci.s");
    press(&mut app, [Action::ToggleHelp]);
    let output = text(&draw(&app, 120, 40));
    for needle in ["run to the end", "reload the file", "quit"] {
        assert!(output.contains(needle), "{needle}");
    }
}

#[test]
fn datapath_changes_with_the_snapshot_and_forwarding_is_accented() {
    let source = "# target: rv32i\nli a0, 1\naddi a1, a0, 1\naddi a2, a1, 1\nebreak\n";
    let path = std::env::temp_dir().join("rvasm_forwarding_test.s");
    std::fs::write(&path, source).unwrap();
    let mut app = App::new(Session::load(&path, None).unwrap());
    press(&mut app, [Action::SwitchView(View::Simulate)]);
    let before = text(&draw(&app, 120, 40));
    press(
        &mut app,
        [Action::Step, Action::Step, Action::Step, Action::Step],
    );
    let buffer = draw(&app, 120, 40);
    assert_ne!(before, text(&buffer));
    let accented = buffer
        .content()
        .iter()
        .any(|cell| cell.symbol() == "▲" && cell.fg == Color::Magenta);
    assert!(
        accented,
        "an active forwarding path must be drawn in the accent color"
    );
}

fn stepped(source: &str, name: &str, steps: usize) -> App {
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, source).unwrap();
    let mut app = App::new(Session::load(&path, None).unwrap());
    press(&mut app, [Action::SwitchView(View::Simulate)]);
    press(&mut app, (0..steps).map(|_| Action::Step));
    app
}

#[test]
fn a_tall_simulate_view_is_filled() {
    for single_cycle in [true, false] {
        let mut app = app("programs/fibonacci.s");
        press(&mut app, [Action::SwitchView(View::Simulate)]);
        if single_cycle {
            press(&mut app, [Action::TogglePipeline]);
        }
        press(&mut app, (0..206).map(|_| Action::Step));
        let buffer = draw(&app, 274, 67);
        let output = text(&buffer);
        let lines: Vec<&str> = output.lines().collect();
        let head = lines
            .iter()
            .position(|l| l.contains("pc    instruction"))
            .unwrap();
        // The last two lines are the pane's bottom border and the status bar.
        for line in &lines[head + 1..lines.len() - 2] {
            let pane: String = line.chars().skip(58).take(24).collect();
            assert!(!pane.trim().is_empty(), "empty timeline row: {line}");
        }
    }
}

#[test]
fn every_supported_size_renders() {
    let mut app = app("programs/fibonacci.s");
    press(&mut app, [Action::SwitchView(View::Simulate)]);
    press(&mut app, (0..40).map(|_| Action::Step));
    for width in (100..=400).step_by(7) {
        for height in [30, 41, 52, 67, 90] {
            assert!(text(&draw(&app, width, height)).contains("Datapath"));
        }
    }
}

#[test]
fn a_load_forwarded_to_a_store_enters_mem_and_not_ex() {
    let source = "# target: rv32i\nlw a0, 0(sp)\nsw a0, 4(sp)\nebreak\n";
    let app = stepped(source, "rvasm_mem_mem_test.s", 5);
    let buffer = draw(&app, 120, 40);
    let lit: Vec<u16> = (0..buffer.area.height)
        .flat_map(|y| (0..buffer.area.width).map(move |x| (x, y)))
        .filter(|&p| buffer[p].symbol() == "▲" && buffer[p].fg == Color::Magenta)
        .map(|(x, _)| x)
        .collect();
    let screen = text(&buffer);
    let mem_box = screen
        .lines()
        .find_map(|l| {
            l.split_once("┌─MEM─┐")
                .map(|(before, _)| before.chars().count())
        })
        .unwrap() as u16;
    assert_eq!(lit.len(), 1, "{screen}");
    assert!((mem_box..mem_box + 7).contains(&lit[0]), "{screen}");
}

#[test]
fn a_halt_flushes_without_lighting_the_branch_redirect() {
    let source = "# target: rv32i\nli a7, 93\necall\naddi s0, s0, 1\naddi s1, s1, 1\n";
    let app = stepped(source, "rvasm_halt_test.s", 4);
    assert!(app.sim.as_ref().unwrap().snapshot.pipeline[1].flushed);
    let buffer = draw(&app, 120, 40);
    assert!(text(&buffer).contains("branch redirect"));
    let lit = buffer
        .content()
        .iter()
        .any(|cell| cell.symbol() == "▼" && cell.fg == Color::Magenta);
    assert!(!lit);
}

#[test]
fn error_lines_are_marked_in_the_source_gutter() {
    let app = app("errors/duplicate_symbol.s");
    let output = text(&draw(&app, 120, 40));
    assert!(output.contains('✗'));
    assert!(output.contains("2 errors") || output.contains("1 error"));
}

#[test]
fn small_terminals_get_a_size_message() {
    let app = app("programs/fibonacci.s");
    assert!(text(&draw(&app, 60, 20)).contains("needs at least"));
}

#[test]
fn focus_border_uses_the_accent() {
    let mut app = app("programs/fibonacci.s");
    press(&mut app, [Action::FocusPane(Focus::Source)]);
    let buffer = draw(&app, 120, 40);
    assert_eq!(buffer[(0, 2)].fg, Color::Magenta);
}
