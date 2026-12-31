use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn rvasm(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rvasm"))
        .args(args)
        .output()
        .unwrap()
}

fn expected_hex(name: &str) -> String {
    let expected =
        std::fs::read_to_string(fixtures().join("asm").join(format!("{name}.expected"))).unwrap();
    let body: Vec<&str> = expected.lines().filter(|l| !l.starts_with('#')).collect();
    format!("{}\n", body.join("\n"))
}

fn asm_fixtures() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures().join("asm"))
        .unwrap()
        .filter_map(|e| {
            let path = e.unwrap().path();
            (path.extension()? == "s")
                .then(|| path.file_stem().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    names
}

#[test]
fn hex_output_matches_every_asm_fixture_golden() {
    let names = asm_fixtures();
    assert!(!names.is_empty());
    let mut mismatches = Vec::new();
    for name in &names {
        let source = fixtures().join("asm").join(format!("{name}.s"));
        let out = rvasm(&["build", source.to_str().unwrap(), "--format", "hex"]);
        if !out.status.success() || String::from_utf8_lossy(&out.stdout) != expected_hex(name) {
            mismatches.push(name.clone());
        }
    }
    assert!(
        mismatches.is_empty(),
        "hex differs from golden for {mismatches:?}"
    );
}

#[test]
fn hex_is_the_default_format() {
    let source = fixtures().join("asm/alias_reg_imm.s");
    let out = rvasm(&["build", source.to_str().unwrap()]);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        expected_hex("alias_reg_imm")
    );
}

#[test]
fn target_flag_overrides_the_header() {
    let source = fixtures().join("programs/fibonacci.s");
    let out = rvasm(&[
        "build",
        source.to_str().unwrap(),
        "--target",
        "rv64im",
        "--format",
        "symbols",
    ]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("0000000000000000 local  label"), "{text}");
}

#[test]
fn listing_symbols_mc_and_bin_formats() {
    let source = fixtures().join("programs/fibonacci.s");
    let path = source.to_str().unwrap();
    let listing = String::from_utf8(rvasm(&["build", path, "--format", "listing"]).stdout).unwrap();
    assert!(listing.starts_with(".text:\n"));
    assert!(listing.contains("addi s0, zero, 0"));
    let symbols = String::from_utf8(rvasm(&["build", path, "--format", "symbols"]).stdout).unwrap();
    assert!(symbols.contains("print_uint"));
    let mc = String::from_utf8(rvasm(&["build", path, "--format", "mc"]).stdout).unwrap();
    assert!(mc.contains("<END_OF_TEXT>"));
    let bin = rvasm(&["build", path, "--format", "bin"]).stdout;
    assert_eq!(&bin[..4], &[0x13, 0x04, 0x00, 0x00]);
    assert_eq!(bin.len(), 204);
}

#[test]
fn output_flag_writes_a_file() {
    let source = fixtures().join("asm/alias_reg_imm.s");
    let out_path = std::env::temp_dir().join("rvasm_cli_test_out.hex");
    let out = rvasm(&[
        "build",
        source.to_str().unwrap(),
        "-o",
        out_path.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    assert_eq!(
        std::fs::read_to_string(&out_path).unwrap(),
        expected_hex("alias_reg_imm")
    );
}

#[test]
fn errors_render_rustc_style_to_stderr_and_exit_one() {
    let source = fixtures().join("errors/duplicate_symbol.s");
    let out = rvasm(&["build", source.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("error"), "{stderr}");
    assert!(stderr.contains("duplicate_symbol.s:4:1"), "{stderr}");
    assert!(stderr.contains("loop"), "{stderr}");
    assert!(
        !stderr.contains("\u{1b}["),
        "no color when stderr is not a tty"
    );
}

#[test]
fn every_error_fixture_fails() {
    for entry in std::fs::read_dir(fixtures().join("errors")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "s") {
            let out = rvasm(&["build", path.to_str().unwrap()]);
            assert_eq!(out.status.code(), Some(1), "{}", path.display());
        }
    }
}

#[test]
fn missing_file_is_a_usage_failure() {
    let out = rvasm(&["build", "/nonexistent/file.s"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot read"));
}

#[test]
fn unknown_target_is_rejected_by_clap() {
    let source = fixtures().join("programs/fibonacci.s");
    let out = rvasm(&["build", source.to_str().unwrap(), "--target", "rv99"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn elf_output_runs_under_qemu_like_the_expected_transcript() {
    use riscv_testkit::{Corpus, Tool, fixtures, qemu, skip_if_missing};
    let dir = tempfile::tempdir().unwrap();
    for fixture in fixtures(Corpus::Programs) {
        let xlen = fixture.target.xlen;
        if skip_if_missing(Tool::Qemu(xlen)) {
            continue;
        }
        let elf = dir.path().join(&fixture.name);
        let out = rvasm(&[
            "build",
            fixture.path.to_str().unwrap(),
            "--format",
            "elf",
            "-o",
            elf.to_str().unwrap(),
        ]);
        assert!(out.status.success(), "{}: {out:?}", fixture.name);
        let run = qemu::run(xlen, &elf);
        let expected = fixture.program_expectation();
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            expected.stdout,
            "{}",
            fixture.name
        );
        assert_eq!(run.exit_code, expected.exit_code, "{}", fixture.name);
    }
}

#[test]
fn elf_refuses_a_program_with_errors() {
    let source = fixtures().join("errors/unknown_mnemonic.s");
    let out = rvasm(&["build", source.to_str().unwrap(), "--format", "elf"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}
