//! Dev-only test kit for the fixture corpus in `fixtures/` and the two external oracles, LLVM and qemu-user.
//! The file formats are specified in `fixtures/README.md`. Every crate's tests read the corpus through this
//! crate, and nothing else parses a fixture header, a golden file or LLVM's output.
//!
//! # When each oracle runs
//!
//! The default test run is hermetic. Tests compare against the checked-in goldens and need neither tool.
//! The `golden` binary is the only writer of goldens.

mod corpus;
mod expect;
mod golden;
pub mod llvm;
pub mod qemu;

use std::fmt;

use riscv_isa::Xlen;

pub use corpus::{Corpus, Fixture, fixtures, parse_target, workspace_root};
pub use expect::{ExpectedError, ProgramExpectation, error_kinds};
pub use golden::{Block, Golden, Insn, Oracle};

/// A malformed fixture header or expected file. The message names the offending line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

/// An external oracle a test depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// `llvm-mc`, `ld.lld`, `llvm-objcopy` and `llvm-objdump`.
    Llvm,
    /// `qemu-riscv32` or `qemu-riscv64`, plain or `-static`.
    Qemu(Xlen),
}

impl Tool {
    pub fn available(self) -> bool {
        match self {
            Tool::Llvm => llvm::available(),
            Tool::Qemu(xlen) => qemu::available(xlen),
        }
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Tool::Llvm => f.write_str(&llvm::TOOLS.join("/")),
            Tool::Qemu(xlen) => write!(f, "qemu-riscv{}", xlen.bits()),
        }
    }
}

pub(crate) fn tool_runs(tool: &str) -> bool {
    std::process::Command::new(tool)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Returns `true` after printing `notice: <tool> not found, skipping <test>` to stderr when `tool` is absent,
/// so a test reads `if skip_if_missing(Tool::Llvm) { return; }`.
pub fn skip_if_missing(tool: Tool) -> bool {
    if tool.available() {
        return false;
    }
    let thread = std::thread::current();
    eprintln!(
        "notice: {tool} not found, skipping {}",
        thread.name().unwrap_or("test")
    );
    true
}

/// A unified diff from `expected` to `actual`, empty when they are equal.
pub fn diff(expected: &str, actual: &str) -> String {
    if expected == actual {
        return String::new();
    }
    similar::TextDiff::from_lines(expected, actual)
        .unified_diff()
        .header("expected", "actual")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names() {
        assert_eq!(
            Tool::Llvm.to_string(),
            "llvm-mc/ld.lld/llvm-objcopy/llvm-objdump"
        );
        assert_eq!(Tool::Qemu(Xlen::Rv32).to_string(), "qemu-riscv32");
        assert_eq!(Tool::Qemu(Xlen::Rv64).to_string(), "qemu-riscv64");
    }

    #[test]
    fn diff_is_empty_only_for_equal_inputs() {
        assert_eq!(diff("a\nb\n", "a\nb\n"), "");
        let d = diff("a\nb\n", "a\nc\n");
        assert!(d.starts_with("--- expected\n+++ actual\n"), "{d}");
        assert!(d.contains("-b\n+c\n"), "{d}");
    }
}
