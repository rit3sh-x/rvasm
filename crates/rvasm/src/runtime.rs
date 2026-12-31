use std::ffi::OsStr;
use std::io::{self, stdout};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::Rect;
use riscv_isa::IsaConfig;

use crate::action::{Action, Effect};
use crate::app::{App, RunState};
use crate::input;
use crate::session::Session;
use crate::ui;
use crate::update::update;

const FRAME: Duration = Duration::from_millis(33);
const IDLE: Duration = Duration::from_millis(200);

pub fn run(file: &Path, target: Option<IsaConfig>, watch: bool) -> ExitCode {
    let session = match Session::load(file, target) {
        Ok(session) => session,
        Err(e) => {
            eprintln!("rvasm: cannot read {}: {e}", file.display());
            return ExitCode::from(2);
        }
    };
    let mut app = App::new(session);
    let changes = watch.then(|| watch_file(file)).transpose();
    let (_watcher, changes) = match changes {
        Ok(Some((watcher, rx))) => {
            app.watching = true;
            (Some(watcher), Some(rx))
        }
        Ok(None) => (None, None),
        Err(e) => {
            app.notice = Some(format!("cannot watch the file: {e}"));
            (None, None)
        }
    };

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(stdout(), DisableMouseCapture);
        previous(info);
    }));

    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(e) => {
            eprintln!("rvasm: cannot start the terminal UI: {e}");
            return ExitCode::from(2);
        }
    };
    let _ = execute!(stdout(), EnableMouseCapture);
    let result = event_loop(&mut terminal, &mut app, changes.as_ref());
    let _ = execute!(stdout(), DisableMouseCapture);
    ratatui::restore();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rvasm: {e}");
            ExitCode::FAILURE
        }
    }
}

fn watch_file(path: &Path) -> notify::Result<(RecommendedWatcher, Receiver<()>)> {
    let (tx, rx) = mpsc::channel();
    let name = path.file_name().map(OsStr::to_owned);
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let relevant = matches!(event.kind, EventKind::Modify(_) | EventKind::Create(_));
        if relevant && event.paths.iter().any(|p| p.file_name() == name.as_deref()) {
            let _ = tx.send(());
        }
    })?;
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    watcher.watch(dir, RecursiveMode::NonRecursive)?;
    Ok((watcher, rx))
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    changes: Option<&Receiver<()>>,
) -> io::Result<()> {
    let mut last = Instant::now();
    let mut dirty = true;
    loop {
        if dirty {
            let _ = terminal.draw(|frame| ui::view(app, frame))?;
            dirty = false;
        }
        let running = app
            .sim
            .as_ref()
            .is_some_and(|s| matches!(s.run, RunState::Running { .. }));
        if event::poll(if running { FRAME } else { IDLE })? {
            dirty = true;
            let actions = match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    input::map_key(app, key).into_iter().collect()
                }
                Event::Mouse(mouse) => {
                    let size = terminal.size()?;
                    input::map_mouse(app, Rect::new(0, 0, size.width, size.height), mouse)
                }
                _ => Vec::new(),
            };
            for action in actions {
                if dispatch(app, action) {
                    return Ok(());
                }
            }
        }
        let now = Instant::now();
        let elapsed = now.duration_since(last);
        last = now;
        if changes.is_some_and(|rx| rx.try_iter().count() > 0) {
            dirty = true;
            if dispatch(app, Action::Reload) {
                return Ok(());
            }
        }
        if running {
            dirty = true;
            if dispatch(app, Action::Tick(elapsed.as_millis() as u64)) {
                return Ok(());
            }
        }
    }
}

fn dispatch(app: &mut App, action: Action) -> bool {
    match update(app, action) {
        Effect::None => false,
        Effect::Quit => true,
        Effect::Reload => {
            let loaded = Session::load(&app.session.path, app.session.target_override())
                .map_err(|e| format!("reload failed: {e}"));
            let _ = update(app, Action::Loaded(Box::new(loaded)));
            false
        }
    }
}
