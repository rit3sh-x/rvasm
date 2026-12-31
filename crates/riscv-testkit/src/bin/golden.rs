//! Regenerates the LLVM-oracle goldens for `fixtures/asm` and `fixtures/programs`, and verifies
//! `fixtures/errors` against LLVM and `fixtures/programs` under qemu-user.
//!
//! - `golden` writes goldens in place, then verifies.
//! - `golden --check` regenerates in memory, diffs against the tree, then verifies.

use std::fmt;
use std::fs;
use std::process::ExitCode;

use riscv_testkit::llvm::{self, GoldenError, Layout};
use riscv_testkit::{Corpus, ExpectedError, Fixture, Tool, diff, error_kinds, fixtures, qemu};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Write,
    Check,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Mode::Write => "write",
            Mode::Check => "check",
        })
    }
}

#[derive(Debug, Default)]
struct Failures(usize);

impl Failures {
    fn fail(&mut self, message: impl fmt::Display) {
        eprintln!("FAIL: {message}");
        self.0 += 1;
    }
}

/// One rendered golden, `<name>.<ext>`, for a fixture that LLVM accepted.
#[derive(Debug)]
struct Rendered {
    file: String,
    text: String,
}

fn main() -> ExitCode {
    let mode = match std::env::args().nth(1).as_deref() {
        None | Some("") => Mode::Write,
        Some("--check") => Mode::Check,
        Some(_) => {
            eprintln!("usage: golden [--check]");
            return ExitCode::from(2);
        }
    };
    if let Some(tool) = llvm::missing() {
        eprintln!("error: {tool} not found");
        return ExitCode::from(2);
    }

    let mut failures = Failures::default();
    let asm = fixtures(Corpus::Asm);
    let programs = fixtures(Corpus::Programs);
    let errors = fixtures(Corpus::Errors);

    let generated = [
        (Corpus::Asm, generate(&asm, &mut failures)),
        (Corpus::Programs, generate(&programs, &mut failures)),
    ];
    for (corpus, rendered) in &generated {
        sync(*corpus, rendered, mode, &mut failures);
    }
    verify_errors(&errors, &mut failures);
    verify_programs(&programs, &mut failures);

    if failures.0 > 0 {
        eprintln!("{} failure(s)", failures.0);
        return ExitCode::from(1);
    }
    println!(
        "ok ({mode}): {} asm, {} programs, {} errors",
        asm.len(),
        programs.len(),
        errors.len()
    );
    ExitCode::SUCCESS
}

fn generate(fixtures: &[Fixture], failures: &mut Failures) -> Vec<Rendered> {
    let mut rendered = Vec::new();
    for fixture in fixtures {
        let dir = fixture.corpus.name();
        let name = &fixture.name;
        match llvm::golden(fixture) {
            Ok(golden) => rendered.push(Rendered {
                file: file_name(fixture),
                text: golden.to_string(),
            }),
            Err(GoldenError::Rejected(rejection)) => {
                failures.fail(format_args!("{dir}/{name}.s does not assemble with LLVM:"));
                for line in rejection.log.lines() {
                    eprintln!("    {line}");
                }
            }
            Err(GoldenError::DataInText) => {
                eprintln!(
                    "error: {} puts data in .text; the golden format cannot represent it",
                    fixture.path.display()
                );
                failures.fail(format_args!("{dir}/{name}.s"));
            }
        }
    }
    rendered
}

fn file_name(fixture: &Fixture) -> String {
    let path = fixture.golden_path();
    let file = path.file_name().expect("a golden file name");
    file.to_str().expect("a UTF-8 golden file name").to_owned()
}

/// Removes or reports goldens without a source, then writes or diffs every rendered golden.
fn sync(corpus: Corpus, rendered: &[Rendered], mode: Mode, failures: &mut Failures) {
    let dir = corpus.dir();
    let ext = corpus.golden_extension().expect("a corpus with goldens");
    let mut orphans: Vec<String> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|file| {
            let stem = file.strip_suffix(&format!(".{ext}"));
            !file.starts_with('.')
                && stem.is_some_and(|stem| !dir.join(format!("{stem}.s")).exists())
        })
        .collect();
    orphans.sort();
    for file in orphans {
        match mode {
            Mode::Write => {
                let path = dir.join(&file);
                fs::remove_file(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            }
            Mode::Check => failures.fail(format_args!(
                "{}/{file} has no source fixture",
                corpus.name()
            )),
        }
    }

    for Rendered { file, text } in rendered {
        let path = dir.join(file);
        let current = fs::read(&path).unwrap_or_default();
        if current == text.as_bytes() {
            continue;
        }
        match mode {
            Mode::Write => {
                fs::write(&path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            }
            Mode::Check => {
                eprint!("{}", diff(&String::from_utf8_lossy(&current), text));
                failures.fail(format_args!("{}/{file} is stale", corpus.name()));
            }
        }
    }
}

fn verify_errors(fixtures: &[Fixture], failures: &mut Failures) {
    let kinds = error_kinds();
    for fixture in fixtures {
        let name = &fixture.name;
        let path = fixture.path.with_file_name(format!("{name}.expected"));
        if !path.is_file() {
            failures.fail(format_args!("errors/{name}.s has no .expected"));
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let lines: Vec<&str> = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .collect();
        let lines: &[&str] = if text.is_empty() { &[] } else { &lines };
        let parsed: Vec<Result<ExpectedError, _>> = lines.iter().map(|line| line.parse()).collect();
        let bad: Vec<&str> = lines
            .iter()
            .zip(&parsed)
            .filter_map(|(line, parsed)| parsed.is_err().then_some(*line))
            .collect();
        if !bad.is_empty() {
            failures.fail(format_args!(
                "errors/{name}.expected has malformed lines: {}",
                bad.join("\n").trim_end_matches('\n')
            ));
            continue;
        }
        let expected: Vec<ExpectedError> = parsed.into_iter().flatten().collect();
        for error in &expected {
            if !kinds.contains(&error.kind) {
                failures.fail(format_args!(
                    "errors/{name}.expected uses unknown kind '{}'",
                    error.kind
                ));
            }
        }
        let rejection = match llvm::link(&fixture.source, &fixture.target, Layout::Image) {
            Ok(_) => {
                failures.fail(format_args!(
                    "errors/{name}.s assembles and links cleanly with LLVM"
                ));
                continue;
            }
            Err(rejection) => rejection,
        };
        let llvm_lines = rejection.error_lines();
        let mut want_lines: Vec<u32> = expected.iter().map(|e| e.line).collect();
        want_lines.sort_unstable();
        want_lines.dedup();
        if !llvm_lines.is_empty() && llvm_lines != want_lines {
            failures.fail(format_args!(
                "errors/{name}: LLVM reports error lines [{}], .expected has [{}]",
                spaced(&llvm_lines),
                spaced(&want_lines)
            ));
        }
    }
}

fn spaced(lines: &[u32]) -> String {
    lines
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

fn verify_programs(fixtures: &[Fixture], failures: &mut Failures) {
    for fixture in fixtures {
        let name = &fixture.name;
        let path = fixture.path.with_file_name(format!("{name}.expected"));
        if !path.is_file() {
            failures.fail(format_args!("programs/{name}.s has no .expected"));
            continue;
        }
        let xlen = fixture.target.xlen;
        if !qemu::available(xlen) {
            eprintln!(
                "notice: {} not found, skipping run of programs/{name}",
                Tool::Qemu(xlen)
            );
            continue;
        }
        let Ok(elf) = llvm::link(&fixture.source, &fixture.target, Layout::Qemu) else {
            failures.fail(format_args!("programs/{name}.s does not link for qemu"));
            continue;
        };
        let actual = qemu::run(xlen, elf.path()).transcript();
        let expected = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if actual != expected {
            eprint!(
                "{}",
                diff(
                    &String::from_utf8_lossy(&expected),
                    &String::from_utf8_lossy(&actual)
                )
            );
            failures.fail(format_args!(
                "programs/{name}: qemu run differs from .expected"
            ));
        }
    }
}
