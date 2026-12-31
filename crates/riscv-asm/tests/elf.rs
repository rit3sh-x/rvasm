//! `Program::to_elf` in `Layout::LINUX` produces executables that qemu-user
//! runs like the simulator, that `llvm-readelf` reads without complaint, and
//! whose loaded memory equals what `ld.lld` links from the same source.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use riscv_asm::{ElfError, IsaConfig, Layout, Program, assemble_with};
use riscv_testkit::llvm::{self, QEMU_TEXT_BASE};
use riscv_testkit::{Corpus, Fixture, Tool, fixtures, qemu, skip_if_missing};
use tempfile::TempDir;

/// Fixtures that call the RARS-style print syscalls (`a7` = 1, 4 or 11). Only
/// the simulator implements those, so they cannot run under Linux.
const SIMULATOR_ONLY: &[(&str, &str)] = &[];

const LINUX_SYSCALLS: [i64; 2] = [64, 93];

/// Every `li a7, N` in `source`.
fn syscall_numbers(source: &str) -> Vec<i64> {
    source
        .lines()
        .filter_map(|line| {
            let code = line.split('#').next()?.trim();
            let rest = code.strip_prefix("li")?.trim_start();
            let (reg, value) = rest.split_once(',')?;
            (reg.trim() == "a7").then(|| value.trim().parse().ok())?
        })
        .collect()
}

fn linux_programs() -> Vec<Fixture> {
    let mut runnable = Vec::new();
    for fixture in fixtures(Corpus::Programs) {
        let foreign: Vec<i64> = syscall_numbers(&fixture.source)
            .into_iter()
            .filter(|n| !LINUX_SYSCALLS.contains(n))
            .collect();
        let listed = SIMULATOR_ONLY.iter().any(|(name, _)| *name == fixture.name);
        assert_eq!(
            !foreign.is_empty(),
            listed,
            "{}: syscalls {foreign:?} outside write/exit must match SIMULATOR_ONLY",
            fixture.name
        );
        if !listed {
            runnable.push(fixture);
        }
    }
    runnable
}

fn assemble_linux(source: &str, target: &IsaConfig, what: &str) -> Program {
    let program = assemble_with(source, target, Layout::LINUX);
    assert!(program.is_ok(), "{what}: {:?}", program.diagnostics);
    program
}

fn write_executable(dir: &TempDir, name: &str, program: &Program) -> PathBuf {
    let path = dir.path().join(name);
    let elf = program.to_elf().expect("an error-free program");
    std::fs::write(&path, elf).expect("write the ELF");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod +x");
    path
}

#[test]
fn every_linux_program_runs_under_qemu_like_its_expected_file() {
    let dir = TempDir::new().expect("temp dir");
    for fixture in linux_programs() {
        let xlen = fixture.target.xlen;
        if skip_if_missing(Tool::Qemu(xlen)) {
            continue;
        }
        let program = assemble_linux(&fixture.source, &fixture.target, &fixture.name);
        let path = write_executable(&dir, &fixture.name, &program);
        let run = qemu::run(xlen, &path);
        let expected = fixture.program_expectation();
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            expected.stdout,
            "{} stdout",
            fixture.name
        );
        assert_eq!(run.exit_code, expected.exit_code, "{} exit", fixture.name);
    }
}

/// The fields of an ELF file this test compares.
#[derive(Debug, PartialEq, Eq)]
struct Loaded {
    entry: u64,
    flags: u32,
    /// Every byte a loader maps, by address; `.bss` reads as zero.
    memory: BTreeMap<u64, u8>,
}

fn read_elf(bytes: &[u8]) -> Loaded {
    let wide = bytes[4] == 2;
    let int = |at: usize, len: usize| {
        let mut buf = [0; 8];
        buf[..len].copy_from_slice(&bytes[at..at + len]);
        u64::from_le_bytes(buf)
    };
    let word = |at: usize| if wide { int(at, 8) } else { int(at, 4) };
    let entry = word(24);
    let (phoff, flags_at, phentsize_at) = if wide { (32, 48, 54) } else { (28, 36, 42) };
    let phoff = word(phoff) as usize;
    let phentsize = int(phentsize_at, 2) as usize;
    let phnum = int(phentsize_at + 2, 2) as usize;
    let mut memory = BTreeMap::new();
    for header in (0..phnum).map(|i| phoff + i * phentsize) {
        if int(header, 4) != 1 {
            continue;
        }
        let [offset, vaddr, filesz, memsz] = if wide {
            [8, 16, 32, 40].map(|f| int(header + f, 8))
        } else {
            [4, 8, 16, 20].map(|f| int(header + f, 4))
        };
        for i in 0..memsz {
            let byte = if i < filesz {
                bytes[(offset + i) as usize]
            } else {
                0
            };
            let _ = memory.insert(vaddr + i, byte);
        }
    }
    Loaded {
        entry,
        flags: int(flags_at, 4) as u32,
        memory,
    }
}

/// Branch relaxation (compressed, full and inverted-over-`jal` forms), `call`,
/// `la`, `%hi`/`%lo` and absolute data references, all at the Linux base.
const RELOCATIONS: &str = "\
    .globl _start
_start:
    call far
    la a0, value
    lui a1, %hi(value)
    lw a1, %lo(value)(a1)
    beqz a0, far
    bnez a0, near
near:
    .rept 1200
    addi a0, a0, 1
    .endr
    .rept 1200
    add a0, a0, a1
    .endr
    beq a0, a1, near
far:
    li a0, 0
    li a7, 93
    ecall
.data
value: .word far, _start, near
.section .rodata
message: .asciz \"hi\"
.bss
buffer: .zero 64
";

#[test]
fn loaded_memory_entry_and_flags_match_ld_lld() {
    if skip_if_missing(Tool::Llvm) {
        return;
    }
    let mut cases: Vec<(String, String, IsaConfig)> = linux_programs()
        .into_iter()
        .map(|f| (f.name, f.source, f.target))
        .collect();
    for target in ["rv32i", "rv32imc", "rv64gc", "rv32imf", "rv64imfc"] {
        cases.push((
            format!("relocations on {target}"),
            RELOCATIONS.to_owned(),
            target.parse().expect("target"),
        ));
    }
    for (name, source, target) in cases {
        let ours = assemble_linux(&source, &target, &name);
        let ours = read_elf(&ours.to_elf().expect("an error-free program"));
        let lld = llvm::link(&source, &target, llvm::Layout::Qemu)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let lld = read_elf(&std::fs::read(lld.path()).expect("read the lld output"));
        assert_eq!(ours.entry, QEMU_TEXT_BASE, "{name}");
        assert_eq!(ours.entry, lld.entry, "{name} entry");
        assert_eq!(ours.flags, lld.flags, "{name} e_flags");
        assert!(
            ours.memory == lld.memory,
            "{name}: loaded memory differs; first difference at {:?}",
            ours.memory.iter().zip(&lld.memory).find(|(a, b)| a != b)
        );
    }
}

fn readelf(path: &Path) -> String {
    let out = Command::new("llvm-readelf")
        .args(["-h", "-l", "-S", "-s"])
        .arg(path)
        .output()
        .expect("run llvm-readelf");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && stderr.trim().is_empty(),
        "llvm-readelf on {}: {stderr}",
        path.display()
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The whitespace-separated fields after `marker` on the first line of
/// `text` containing it.
fn fields<'t>(text: &'t str, marker: &str) -> Vec<&'t str> {
    text.lines()
        .find_map(|line| line.split_once(marker).map(|(_, rest)| rest))
        .unwrap_or_else(|| panic!("no `{marker}` line in:\n{text}"))
        .split_whitespace()
        .collect()
}

#[test]
fn llvm_readelf_reads_headers_segments_sections_and_symbols() {
    if skip_if_missing(Tool::Llvm) {
        return;
    }
    let dir = TempDir::new().expect("temp dir");
    let target: IsaConfig = "rv64gc".parse().expect("rv64gc");
    let program = assemble_linux(RELOCATIONS, &target, "relocations");
    let text = readelf(&write_executable(&dir, "relocations", &program));
    assert_eq!(fields(&text, "Class:"), ["ELF64"]);
    assert_eq!(fields(&text, "Type:"), ["EXEC", "(Executable", "file)"]);
    assert_eq!(fields(&text, "Machine:"), ["RISC-V"]);
    assert_eq!(fields(&text, "Entry point address:"), ["0x10000"]);
    assert_eq!(
        fields(&text, "Flags:"),
        ["0x5,", "RVC,", "double-float", "ABI"]
    );
    let segments: Vec<Vec<&str>> = text
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("LOAD"))
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert_eq!(segments.len(), 2, "{text}");
    assert_eq!(segments[0][1], "0x0000000000010000");
    assert_eq!(segments[0][5..], ["R", "E", "0x1000"]);
    assert_eq!(segments[1][1], "0x0000000010000000");
    assert_eq!(segments[1][5..], ["RW", "0x1000"]);
    assert!(segments[1][4] > segments[1][3], ".bss widens memsz");
    for (section, flags) in [
        (".text", "AX"),
        (".data", "WA"),
        (".rodata", "A"),
        (".bss", "WA"),
    ] {
        let row = fields(&text, &format!("] {section} "));
        assert_eq!(row[5], flags, "{section}: {row:?}");
    }
    for (symbol, binding) in [
        ("_start", "GLOBAL"),
        ("far", "LOCAL"),
        ("value", "LOCAL"),
        ("buffer", "LOCAL"),
    ] {
        let row: Vec<&str> = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .find(|f| f.last() == Some(&symbol) && f.len() == 8)
            .unwrap_or_else(|| panic!("no symbol {symbol} in:\n{text}"));
        assert_eq!(row[4], binding, "{symbol}");
        assert_ne!(row[6], "UND", "{symbol}");
    }

    for fixture in linux_programs() {
        let program = assemble_linux(&fixture.source, &fixture.target, &fixture.name);
        let _ = readelf(&write_executable(&dir, &fixture.name, &program));
    }
}

#[test]
fn a_program_with_errors_is_refused() {
    let program = assemble_with("bogus a0\n", &IsaConfig::RV32I, Layout::LINUX);
    assert_eq!(program.to_elf(), Err(ElfError::HasErrors));
}
