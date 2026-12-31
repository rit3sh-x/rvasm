use std::fmt::Write as _;
use std::fs;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use riscv_asm::{Binding, ElfError, Layout, Program, Renderer, SymbolKind, assemble_with};

use crate::cli::{BuildArgs, Format};
use crate::session::Session;

pub fn run(args: &BuildArgs) -> ExitCode {
    let session = match Session::load(&args.file, args.target) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("rvasm: cannot read {}: {e}", args.file.display());
            return ExitCode::from(2);
        }
    };
    let program = &session.program;
    if !program.diagnostics.is_empty() {
        let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
        let rendered = Renderer::new(&session.source)
            .with_color(color)
            .render_all(&program.diagnostics);
        eprint!("{rendered}");
    }
    if !program.is_ok() {
        eprintln!(
            "rvasm: {} error(s), nothing written",
            program.diagnostics.error_count()
        );
        return ExitCode::FAILURE;
    }
    let bytes = match render(&session, args.format) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("rvasm: {e}");
            return ExitCode::FAILURE;
        }
    };
    let written = match &args.output {
        Some(path) => fs::write(path, &bytes).and_then(|()| {
            if args.format == Format::Elf {
                make_executable(path)
            } else {
                Ok(())
            }
        }),
        None => std::io::stdout().lock().write_all(&bytes),
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rvasm: cannot write output: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(unix)]
fn make_executable(path: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut perms = fs::metadata(path)?.permissions();
    perms.set_mode(perms.mode() | 0o111);
    fs::set_permissions(path, perms)
}

#[cfg(not(unix))]
fn make_executable(_: &std::path::Path) -> std::io::Result<()> {
    Ok(())
}

/// Every format but ELF renders the session's program at the default layout.
fn render(session: &Session, format: Format) -> Result<Vec<u8>, ElfError> {
    let program = &session.program;
    Ok(match format {
        Format::Elf => {
            assemble_with(session.source.text(), &session.target, Layout::LINUX).to_elf()?
        }
        Format::Hex => program.to_hex().into_bytes(),
        Format::Listing => program.to_listing().into_bytes(),
        Format::Mc => program.to_mc().into_bytes(),
        Format::Bin => program.flat_image().bytes,
        Format::Symbols => symbols(program).into_bytes(),
    })
}

fn symbols(program: &Program) -> String {
    let width = (program.target.xlen.bits() / 4) as usize;
    let mut out = String::new();
    for s in &program.symbols {
        let binding = match s.binding {
            Binding::Local => "local",
            Binding::Global => "global",
            Binding::Weak => "weak",
        };
        let kind = match s.kind {
            SymbolKind::Label => "label",
            SymbolKind::Constant => "const",
        };
        let _ = writeln!(
            out,
            "{:0width$x} {binding:<6} {kind:<5} {:<8} {}",
            s.value,
            s.section.as_deref().unwrap_or("-"),
            s.name
        );
    }
    out
}
