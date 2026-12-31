//! The qemu-user oracle. Programs use only the Linux `write` and `exit` syscalls, so `qemu-riscv32` and
//! `qemu-riscv64` run them unchanged.

use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use riscv_isa::Xlen;

/// How long a run may take before it is killed and reported as exit code 124, like `timeout(1)`.
pub const TIMEOUT: Duration = Duration::from_secs(10);

/// The first of `qemu-riscv<XLEN>` and `qemu-riscv<XLEN>-static` that runs.
pub fn binary(xlen: Xlen) -> Option<&'static str> {
    let candidates = match xlen {
        Xlen::Rv32 => ["qemu-riscv32", "qemu-riscv32-static"],
        Xlen::Rv64 => ["qemu-riscv64", "qemu-riscv64-static"],
    };
    candidates.into_iter().find(|qemu| crate::tool_runs(qemu))
}

pub fn available(xlen: Xlen) -> bool {
    binary(xlen).is_some()
}

/// The outcome of one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub stdout: Vec<u8>,
    /// The exit status as a shell reports it: the exit code, `128 + signal` when killed by a signal, or 124
    /// after [`TIMEOUT`].
    pub exit_code: i32,
}

impl Run {
    /// `stdout` followed by `exit: N\n`, the `programs/<name>.expected` format.
    pub fn transcript(&self) -> Vec<u8> {
        let mut out = self.stdout.clone();
        out.extend_from_slice(format!("exit: {}\n", self.exit_code).as_bytes());
        out
    }
}

/// Runs `elf` under qemu-user with `-cpu max`. Panics when no qemu for `xlen` is available.
pub fn run(xlen: Xlen, elf: &Path) -> Run {
    let qemu = binary(xlen).unwrap_or_else(|| panic!("{} not found", crate::Tool::Qemu(xlen)));
    let mut child = Command::new(qemu)
        .args(["-cpu", "max"])
        .arg(elf)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{qemu}: {e}"));
    let mut pipe = child.stdout.take().expect("piped stdout");
    let reader = std::thread::spawn(move || {
        let mut stdout = Vec::new();
        pipe.read_to_end(&mut stdout).map(|_| stdout)
    });
    let deadline = Instant::now() + TIMEOUT;
    let exit_code = loop {
        if let Some(status) = child.try_wait().unwrap_or_else(|e| panic!("{qemu}: {e}")) {
            break shell_code(status);
        }
        if Instant::now() >= deadline {
            child.kill().unwrap_or_else(|e| panic!("kill {qemu}: {e}"));
            let _ = child.wait().unwrap_or_else(|e| panic!("{qemu}: {e}"));
            break 124;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let stdout = reader
        .join()
        .expect("stdout reader")
        .unwrap_or_else(|e| panic!("{qemu} stdout: {e}"));
    Run { stdout, exit_code }
}

fn shell_code(status: ExitStatus) -> i32 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal))
        .expect("an exit code or a signal")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llvm::{Layout, link};
    use crate::{Corpus, Tool, fixtures, skip_if_missing};

    #[test]
    fn transcript_appends_the_exit_line() {
        let run = Run {
            stdout: b"hi\n".to_vec(),
            exit_code: 3,
        };
        assert_eq!(run.transcript(), b"hi\nexit: 3\n");
    }

    #[test]
    fn runs_a_program_like_its_expected_file() {
        let fixture = fixtures(Corpus::Programs).into_iter().next().unwrap();
        let xlen = fixture.target.xlen;
        if skip_if_missing(Tool::Llvm) || skip_if_missing(Tool::Qemu(xlen)) {
            return;
        }
        let elf = link(&fixture.source, &fixture.target, Layout::Qemu).unwrap();
        let run = run(xlen, elf.path());
        let expected = std::fs::read(fixture.path.with_extension("expected")).unwrap();
        assert_eq!(run.transcript(), expected);
        assert_eq!(fixture.program_expectation().exit_code, run.exit_code);
    }
}
