//! Golden tests against the LLVM-produced corpus in `fixtures/`.

use riscv_asm::{Program, Severity, SourceMap, assemble};
use riscv_testkit::{Corpus, diff, fixtures};

fn describe_errors(program: &Program, source: &str) -> String {
    let map = SourceMap::new("", source);
    program
        .diagnostics
        .iter()
        .map(|d| {
            let p = map.position(d.span.start);
            format!(
                "  {}:{}: {}: {}\n",
                p.line, p.char_column, d.severity, d.message
            )
        })
        .collect()
}

fn check_goldens(corpus: Corpus) -> (usize, Vec<String>) {
    let mut failures = Vec::new();
    let all = fixtures(corpus);
    for fixture in &all {
        let program = assemble(&fixture.source, &fixture.target);
        let name = format!("{}/{}.s", corpus.name(), fixture.name);
        if !program.is_ok() {
            failures.push(format!(
                "{name}: assembly failed\n{}",
                describe_errors(&program, &fixture.source)
            ));
            continue;
        }
        let expected = fixture.golden().body();
        let actual = program.to_hex();
        if actual != expected {
            failures.push(format!(
                "{name}: output differs from {}\n{}",
                fixture.golden_path().display(),
                diff(&expected, &actual)
            ));
        }
    }
    (all.len(), failures)
}

fn report(what: &str, total: usize, failures: &[String]) {
    assert!(total > 0, "no {what} fixtures found");
    assert!(
        failures.is_empty(),
        "{} of {total} {what} fixtures failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn asm_fixtures_match_llvm() {
    let (total, failures) = check_goldens(Corpus::Asm);
    report("asm", total, &failures);
}

#[test]
fn program_images_match_llvm() {
    let (total, failures) = check_goldens(Corpus::Programs);
    report("program", total, &failures);
}

#[test]
fn error_fixtures_report_expected_kinds() {
    let all = fixtures(Corpus::Errors);
    let mut failures = Vec::new();
    for fixture in &all {
        let expected: String = fixture
            .expected_errors()
            .iter()
            .map(|e| format!("{e}\n"))
            .collect();
        let program = assemble(&fixture.source, &fixture.target);
        let map = SourceMap::new("", &fixture.source);
        let actual: String = program
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let p = map.position(d.span.start);
                let kind = d.kind.map_or("<untagged>", |k| k.code());
                format!("{}:{} error {kind}\n", p.line, p.char_column)
            })
            .collect();
        if actual != expected {
            failures.push(format!(
                "errors/{}.s:\n{}  messages:\n{}",
                fixture.name,
                diff(&expected, &actual),
                describe_errors(&program, &fixture.source)
            ));
        }
    }
    report("error", all.len(), &failures);
}
