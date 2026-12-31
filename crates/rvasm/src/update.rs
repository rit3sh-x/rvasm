use riscv_isa::IsaConfig;

use crate::action::{Action, Effect};
use crate::app::{App, AsmTab, Focus, Overlay, RUN_BUDGET, RunState, SideTab, View};
use crate::hexdump;

const MAX_TICK_STEPS: u64 = 5_000;

pub fn update(app: &mut App, action: Action) -> Effect {
    if !matches!(action, Action::Tick(_)) {
        app.notice = None;
    }
    if app.overlay == Overlay::Help {
        match action {
            Action::Quit => return Effect::Quit,
            Action::ToggleHelp | Action::CloseOverlay => app.overlay = Overlay::None,
            _ => {}
        }
        return Effect::None;
    }
    match action {
        Action::Quit => return Effect::Quit,
        Action::Reload => return Effect::Reload,
        Action::ToggleHelp => app.overlay = Overlay::Help,
        Action::CloseOverlay => {}
        Action::SwitchView(view) => switch_view(app, view),
        Action::ToggleView => {
            let next = match app.view {
                View::Assemble => View::Simulate,
                View::Simulate => View::Assemble,
            };
            switch_view(app, next);
        }
        Action::FocusNext => cycle_focus(app, 1),
        Action::FocusPrev => cycle_focus(app, -1),
        Action::FocusPane(focus) => {
            if app.view.panes().contains(&focus) {
                app.focus = focus;
            }
        }
        Action::Move(delta) => move_cursor(app, delta),
        Action::ScrollH(delta) => scroll_horizontal(app, delta),
        Action::NextTab => cycle_tab(app, 1),
        Action::PrevTab => cycle_tab(app, -1),
        Action::SelectAsmTab(tab) => select_asm_tab(app, tab),
        Action::SelectSideTab(tab) => {
            if let Some(sim) = &mut app.sim {
                sim.side = tab;
            }
        }
        Action::Activate => activate(app),
        Action::Step => simulate(app, |app| {
            if let Some(sim) = &mut app.sim {
                sim.advance(1);
            }
        }),
        Action::ToggleRun => toggle_run(app),
        Action::SpeedUp => set_speed(app, |s| s.faster()),
        Action::SpeedDown => set_speed(app, |s| s.slower()),
        Action::SetSpeed(speed) => set_speed(app, |_| speed),
        Action::RunToEnd => run_to_end(app),
        Action::Reset => simulate(app, |app| {
            if let Some(sim) = &mut app.sim {
                sim.reset();
            }
        }),
        Action::TogglePipeline => reconfigure(app, |c, _| c.pipeline = !c.pipeline),
        Action::ToggleForwarding => reconfigure(app, |c, _| c.forwarding = !c.forwarding),
        Action::CyclePredictor => reconfigure(app, |c, next| c.branch_prediction = next),
        Action::CycleRegFormat => {
            if let Some(sim) = &mut app.sim {
                sim.reg_format = sim.reg_format.next();
            }
        }
        Action::CycleMemAnchor => {
            if let Some(sim) = &mut app.sim {
                sim.mem.anchor = sim.mem.anchor.next();
                sim.mem.offset = 0;
            }
        }
        Action::CycleFilter => {
            let sections = app.session.program.sections.len();
            app.asm.filter = app.asm.filter.next(sections);
            app.asm.dump.sel = 0;
        }
        Action::CycleSort => {
            app.asm.sort = app.asm.sort.next();
            app.asm.symbols.sel = 0;
        }
        Action::NextTarget => next_target(app),
        Action::Loaded(result) => match *result {
            Ok(session) => {
                app.replace_session(session);
                app.notice = Some("reloaded from disk".into());
            }
            Err(message) => app.notice = Some(message),
        },
        Action::Tick(ms) => tick(app, ms),
        Action::ClickRow(focus, row) => click_row(app, focus, row),
    }
    Effect::None
}

fn switch_view(app: &mut App, view: View) {
    if view == View::Simulate && app.sim.is_none() {
        let errors = app.session.program.diagnostics.error_count();
        app.notice = Some(format!("cannot simulate: {errors} assembly error(s)"));
        return;
    }
    app.view = view;
    if !view.panes().contains(&app.focus) {
        app.focus = view.panes()[0];
    }
    match view {
        View::Simulate => app.follow_pc(),
        View::Assemble => sync_source_from_table(app),
    }
}

fn cycle_focus(app: &mut App, step: isize) {
    let panes = app.view.panes();
    let at = panes.iter().position(|p| *p == app.focus).unwrap_or(0);
    let next = (at as isize + step).rem_euclid(panes.len() as isize) as usize;
    app.focus = panes[next];
}

fn cycle_tab(app: &mut App, step: isize) {
    match app.view {
        View::Assemble => {
            let all = AsmTab::ALL;
            let at = all.iter().position(|t| *t == app.asm.tab).unwrap_or(0);
            let next = (at as isize + step).rem_euclid(all.len() as isize) as usize;
            select_asm_tab(app, all[next]);
        }
        View::Simulate => {
            if let Some(sim) = &mut app.sim {
                let all = SideTab::ALL;
                let at = all.iter().position(|t| *t == sim.side).unwrap_or(0);
                let next = (at as isize + step).rem_euclid(all.len() as isize) as usize;
                sim.side = all[next];
            }
        }
    }
}

fn select_asm_tab(app: &mut App, tab: AsmTab) {
    app.asm.tab = tab;
    sync_source_from_table(app);
}

fn problem_line(app: &App, index: usize) -> Option<usize> {
    let d = app.session.program.diagnostics.as_slice().get(index)?;
    Some(
        app.session
            .source
            .position(d.span.start)
            .line
            .saturating_sub(1),
    )
}

fn sync_source_from_table(app: &mut App) {
    let line = match app.asm.tab {
        AsmTab::Listing => app
            .session
            .program
            .listing
            .get(app.asm.listing.sel)
            .map(|l| l.line as usize - 1),
        AsmTab::Problems => problem_line(app, app.asm.problems.sel),
        AsmTab::Memory | AsmTab::Symbols => None,
    };
    if let Some(line) = line {
        app.source.sel = line;
    }
}

fn sync_listing_from_source(app: &mut App) {
    let line = app.source.sel as u32 + 1;
    if let Some(row) = app
        .session
        .program
        .listing
        .iter()
        .position(|l| l.line == line)
    {
        app.asm.listing.sel = row;
    }
    if let Some(i) = (0..app.session.program.diagnostics.len())
        .find(|&i| problem_line(app, i) == Some(app.source.sel))
    {
        app.asm.problems.sel = i;
    }
}

fn move_cursor(app: &mut App, delta: isize) {
    let lines = app.session.source.line_count();
    match app.focus {
        Focus::Source => {
            app.source.move_by(delta, lines);
            sync_listing_from_source(app);
        }
        Focus::Table => {
            let program = &app.session.program;
            match app.asm.tab {
                AsmTab::Listing => app.asm.listing.move_by(delta, program.listing.len()),
                AsmTab::Memory => app
                    .asm
                    .dump
                    .move_by(delta, hexdump::row_count(program, app.asm.filter)),
                AsmTab::Symbols => app.asm.symbols.move_by(delta, program.symbols.len()),
                AsmTab::Problems => app.asm.problems.move_by(delta, program.diagnostics.len()),
            }
            sync_source_from_table(app);
        }
        Focus::Timeline => {
            if let Some(sim) = &mut app.sim {
                sim.timeline_rows.move_by(delta, sim.timeline.rows.len());
            }
        }
        Focus::Registers => {}
        Focus::Side => {
            if let Some(sim) = &mut app.sim {
                match sim.side {
                    SideTab::Console => {
                        let n = sim.snapshot.console.lines().count().max(1);
                        sim.console.move_by(delta, n);
                    }
                    SideTab::Events => sim.events.move_by(delta, sim.log.len()),
                    SideTab::Memory => {
                        if delta.unsigned_abs() > 1_000 {
                            sim.mem.offset = 0;
                        } else {
                            sim.mem.offset = sim.mem.offset.saturating_add(delta as i64 * 16);
                        }
                    }
                    SideTab::Stats => {}
                }
            }
        }
    }
}

fn scroll_horizontal(app: &mut App, delta: isize) {
    if app.focus != Focus::Timeline {
        return;
    }
    if let Some(sim) = &mut app.sim {
        sim.timeline_back = sim.timeline_back.saturating_add_signed(-delta);
    }
}

fn activate(app: &mut App) {
    if app.focus != Focus::Table {
        return;
    }
    match app.asm.tab {
        AsmTab::Listing | AsmTab::Problems => {
            sync_source_from_table(app);
            app.focus = Focus::Source;
        }
        AsmTab::Symbols => {
            let sorted = app.asm.sort.sorted(&app.session.program);
            let Some(symbol) = sorted.get(app.asm.symbols.sel) else {
                return;
            };
            let value = symbol.value;
            let row = app
                .session
                .program
                .listing
                .iter()
                .position(|l| l.address == value);
            if let Some(row) = row {
                app.asm.listing.sel = row;
                app.asm.tab = AsmTab::Listing;
                sync_source_from_table(app);
            } else {
                app.notice = Some(format!("{} has no listing row", symbol.name));
            }
        }
        AsmTab::Memory => {}
    }
}

fn click_row(app: &mut App, focus: Focus, row: usize) {
    if !app.view.panes().contains(&focus) {
        return;
    }
    app.focus = focus;
    match focus {
        Focus::Source => {
            app.source.set(row, app.session.source.line_count());
            sync_listing_from_source(app);
        }
        Focus::Table => {
            let program = &app.session.program;
            match app.asm.tab {
                AsmTab::Listing => app.asm.listing.set(row, program.listing.len()),
                AsmTab::Symbols => app.asm.symbols.set(row, program.symbols.len()),
                AsmTab::Problems => app.asm.problems.set(row, program.diagnostics.len()),
                AsmTab::Memory => app
                    .asm
                    .dump
                    .set(row, hexdump::row_count(program, app.asm.filter)),
            }
            sync_source_from_table(app);
        }
        Focus::Timeline | Focus::Registers | Focus::Side => {}
    }
}

fn after_advance(app: &mut App) {
    app.follow_pc();
    if let Some(sim) = &mut app.sim {
        if sim.snapshot.halted {
            sim.run = RunState::Paused;
        }
        sim.timeline_rows.sel = sim.timeline.rows.len().saturating_sub(1);
        sim.console.sel = sim.snapshot.console.lines().count().saturating_sub(1);
        sim.events.sel = sim.log.len().saturating_sub(1);
    }
}

fn simulate(app: &mut App, work: impl FnOnce(&mut App)) {
    if app.view != View::Simulate || app.sim.is_none() {
        return;
    }
    work(app);
    after_advance(app);
}

fn toggle_run(app: &mut App) {
    if app.view != View::Simulate {
        return;
    }
    let Some(sim) = &mut app.sim else { return };
    if sim.snapshot.halted {
        app.notice = Some("halted: press R to reset".into());
        return;
    }
    sim.run = match sim.run {
        RunState::Paused => RunState::Running { credit: 0 },
        RunState::Running { .. } => RunState::Paused,
    };
}

fn set_speed(app: &mut App, pick: impl FnOnce(crate::app::Speed) -> crate::app::Speed) {
    if let Some(sim) = &mut app.sim {
        sim.speed = pick(sim.speed);
    }
}

fn run_to_end(app: &mut App) {
    let mut exhausted = false;
    simulate(app, |app| {
        if let Some(sim) = &mut app.sim {
            exhausted = !sim.run_to_end();
        }
    });
    if exhausted {
        app.notice = Some(format!("stopped after {RUN_BUDGET} cycles without halting"));
    }
}

fn reconfigure(
    app: &mut App,
    change: impl FnOnce(&mut riscv_sim::SimConfig, riscv_sim::BranchPredictor),
) {
    simulate(app, |app| {
        if let Some(sim) = &mut app.sim {
            let mut config = sim.config;
            change(&mut config, sim.next_predictor());
            sim.rebuild(config);
        }
    });
}

fn tick(app: &mut App, ms: u64) {
    let Some(sim) = &mut app.sim else { return };
    let RunState::Running { credit } = sim.run else {
        return;
    };
    let credit = credit + sim.speed.per_second() * ms;
    let steps = (credit / 1000).min(MAX_TICK_STEPS);
    sim.run = RunState::Running {
        credit: credit % 1000,
    };
    if steps > 0 {
        sim.advance(steps);
        after_advance(app);
    }
}

fn next_target(app: &mut App) {
    let presets = IsaConfig::PRESETS;
    let current = presets.iter().position(|(_, t)| *t == app.session.target);
    let next = current.map_or(0, |i| (i + 1) % presets.len());
    let (name, target) = presets[next];
    let session = app.session.retargeted(target);
    app.replace_session(session);
    app.notice = Some(format!("target {name}"));
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::session::Session;

    fn fixture(rel: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(rel)
    }

    fn app(rel: &str) -> App {
        App::new(Session::load(&fixture(rel), None).unwrap())
    }

    fn sim_app() -> App {
        let mut app = app("programs/fibonacci.s");
        let _ = update(&mut app, Action::SwitchView(View::Simulate));
        app
    }

    #[test]
    fn view_switching_moves_focus_to_a_valid_pane() {
        let mut app = app("programs/fibonacci.s");
        assert_eq!((app.view, app.focus), (View::Assemble, Focus::Table));
        let _ = update(&mut app, Action::SwitchView(View::Simulate));
        assert_eq!(app.view, View::Simulate);
        let _ = update(&mut app, Action::FocusPane(Focus::Registers));
        let _ = update(&mut app, Action::SwitchView(View::Assemble));
        assert_eq!(app.focus, Focus::Source);
    }

    #[test]
    fn programs_with_errors_cannot_simulate() {
        let mut app = app("errors/duplicate_symbol.s");
        assert_eq!(app.asm.tab, AsmTab::Problems);
        let _ = update(&mut app, Action::SwitchView(View::Simulate));
        assert_eq!(app.view, View::Assemble);
        assert!(app.notice.as_deref().unwrap().contains("cannot simulate"));
    }

    #[test]
    fn step_advances_and_reset_rewinds() {
        let mut app = sim_app();
        for _ in 0..5 {
            let _ = update(&mut app, Action::Step);
        }
        assert_eq!(app.sim.as_ref().unwrap().snapshot.cycle, 5);
        let _ = update(&mut app, Action::Reset);
        let sim = app.sim.as_ref().unwrap();
        assert_eq!(sim.snapshot.cycle, 0);
        assert!(sim.timeline.rows.is_empty());
    }

    #[test]
    fn step_is_ignored_outside_the_simulate_view() {
        let mut app = app("programs/fibonacci.s");
        let _ = update(&mut app, Action::Step);
        assert_eq!(app.sim.as_ref().unwrap().snapshot.cycle, 0);
    }

    #[test]
    fn run_to_end_halts_with_the_fixture_exit_code() {
        let mut app = sim_app();
        let _ = update(&mut app, Action::RunToEnd);
        let snap = &app.sim.as_ref().unwrap().snapshot;
        assert!(snap.halted);
        assert_eq!(snap.exit_code, Some(144));
        assert!(snap.console.starts_with("0 1 1 2 3 5 8 13"));
        assert!(!app.sim.as_ref().unwrap().timeline.rows.is_empty());
    }

    #[test]
    fn run_to_end_from_mid_run_reaches_the_same_halt() {
        let mut app = sim_app();
        for _ in 0..9 {
            let _ = update(&mut app, Action::Step);
        }
        let _ = update(&mut app, Action::RunToEnd);
        let sim = app.sim.as_ref().unwrap();
        assert!(sim.snapshot.halted);
        assert_eq!(sim.snapshot.exit_code, Some(144));
        assert_eq!(sim.timeline.cycle, Some(sim.snapshot.cycle));
    }

    #[test]
    fn toggles_rebuild_the_simulator() {
        let mut app = sim_app();
        let _ = update(&mut app, Action::Step);
        let _ = update(&mut app, Action::Step);
        let _ = update(&mut app, Action::TogglePipeline);
        let sim = app.sim.as_ref().unwrap();
        assert!(!sim.config.pipeline);
        assert_eq!(sim.snapshot.cycle, 0);
        let _ = update(&mut app, Action::ToggleForwarding);
        assert!(!app.sim.as_ref().unwrap().config.forwarding);
        let before = app.sim.as_ref().unwrap().config.branch_prediction;
        let _ = update(&mut app, Action::CyclePredictor);
        assert_ne!(app.sim.as_ref().unwrap().config.branch_prediction, before);
    }

    #[test]
    fn running_ticks_until_halt_then_pauses() {
        let mut app = sim_app();
        let _ = update(&mut app, Action::SetSpeed(crate::app::Speed::Max));
        let _ = update(&mut app, Action::ToggleRun);
        let mut guard = 0;
        while matches!(app.sim.as_ref().unwrap().run, RunState::Running { .. }) {
            let _ = update(&mut app, Action::Tick(33));
            guard += 1;
            assert!(guard < 1000);
        }
        assert_eq!(app.sim.as_ref().unwrap().snapshot.exit_code, Some(144));
        assert_eq!(app.sim.as_ref().unwrap().status(), "Halted");
    }

    #[test]
    fn speed_one_accumulates_credit_across_ticks() {
        let mut app = sim_app();
        let _ = update(&mut app, Action::SetSpeed(crate::app::Speed::X1));
        let _ = update(&mut app, Action::ToggleRun);
        let _ = update(&mut app, Action::Tick(400));
        assert_eq!(app.sim.as_ref().unwrap().snapshot.cycle, 0);
        let _ = update(&mut app, Action::Tick(700));
        assert_eq!(app.sim.as_ref().unwrap().snapshot.cycle, 1);
    }

    #[test]
    fn listing_selection_drives_the_source_line_and_back() {
        let mut app = app("programs/fibonacci.s");
        let _ = update(&mut app, Action::Move(3));
        let line = app.session.program.listing[3].line as usize - 1;
        assert_eq!(app.source.sel, line);
        let _ = update(&mut app, Action::FocusPane(Focus::Source));
        let _ = update(&mut app, Action::Move(2));
        let row = &app.session.program.listing[app.asm.listing.sel];
        assert_eq!(row.line as usize - 1, app.source.sel);
    }

    #[test]
    fn enter_on_a_problem_jumps_to_its_line() {
        let mut app = app("errors/duplicate_symbol.s");
        let _ = update(&mut app, Action::Activate);
        assert_eq!(app.focus, Focus::Source);
        assert_eq!(app.source.sel, 3);
    }

    #[test]
    fn help_overlay_swallows_other_actions() {
        let mut app = sim_app();
        let _ = update(&mut app, Action::ToggleHelp);
        let _ = update(&mut app, Action::Step);
        assert_eq!(app.sim.as_ref().unwrap().snapshot.cycle, 0);
        let _ = update(&mut app, Action::ToggleHelp);
        let _ = update(&mut app, Action::Step);
        assert_eq!(app.sim.as_ref().unwrap().snapshot.cycle, 1);
    }

    #[test]
    fn quit_and_reload_are_effects() {
        let mut app = sim_app();
        assert_eq!(update(&mut app, Action::Reload), Effect::Reload);
        assert_eq!(update(&mut app, Action::Quit), Effect::Quit);
    }

    #[test]
    fn target_cycling_reassembles() {
        let mut app = app("programs/fibonacci.s");
        let _ = update(&mut app, Action::NextTarget);
        assert_ne!(app.session.target, IsaConfig::RV32IM);
        assert!(app.notice.as_deref().unwrap().starts_with("target "));
    }
}
