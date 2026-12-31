//! The LLVM oracle: `llvm-mc -filetype=obj` then `ld.lld -T link.ld --no-relax`, with `llvm-objdump` and
//! `llvm-objcopy` to read the result. The linker script is embedded, so nothing depends on the working
//! directory.
//!
//! Tool failures other than LLVM rejecting the input panic.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use riscv_isa::{Extension, IsaConfig, Xlen};
use tempfile::TempDir;

use crate::{Block, Fixture, Golden, Insn, Oracle};

/// Every binary this module runs.
pub const TOOLS: [&str; 4] = ["llvm-mc", "ld.lld", "llvm-objcopy", "llvm-objdump"];

/// `crates/riscv-testkit/link.ld`, the fixed memory layout of `fixtures/README.md`.
pub const LINKER_SCRIPT: &str = include_str!("../link.ld");

/// The first of [`TOOLS`] that does not run, if any.
pub fn missing() -> Option<&'static str> {
    TOOLS.into_iter().find(|tool| !crate::tool_runs(tool))
}

pub fn available() -> bool {
    missing().is_none()
}

fn output(command: &mut Command) -> Output {
    command
        .output()
        .unwrap_or_else(|e| panic!("{}: {e}", command.get_program().display()))
}

fn checked(command: &mut Command) -> Vec<u8> {
    let out = output(command);
    assert!(
        out.status.success(),
        "{} failed: {}",
        command.get_program().display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// `riscv32` or `riscv64`.
pub const fn triple(xlen: Xlen) -> &'static str {
    match xlen {
        Xlen::Rv32 => "riscv32",
        Xlen::Rv64 => "riscv64",
    }
}

/// The `-mattr` value for `config`: `+<ext>` for every enabled extension except `I`, in canonical order,
/// then `-relax`. `rv64gc` gives `+m,+a,+f,+d,+c,+zicsr,+zifencei,-relax`.
pub fn mattr(config: &IsaConfig) -> String {
    let mut attrs: Vec<&str> = config
        .extensions
        .iter()
        .filter_map(|ext| match ext {
            Extension::I => None,
            Extension::M => Some("+m"),
            Extension::A => Some("+a"),
            Extension::F => Some("+f"),
            Extension::D => Some("+d"),
            Extension::C => Some("+c"),
            Extension::Zicsr => Some("+zicsr"),
            Extension::Zifencei => Some("+zifencei"),
            Extension::Zba => Some("+zba"),
            Extension::Zbb => Some("+zbb"),
            Extension::Zbs => Some("+zbs"),
        })
        .collect();
    attrs.push("-relax");
    attrs.join(",")
}

/// Where the linker places `.text`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The fixture layout: `.text` at 0, entry 0. Goldens and differential tests use it.
    Image,
    /// `.text` at [`QEMU_TEXT_BASE`], entry there, because qemu-user cannot map page zero.
    Qemu,
}

pub const QEMU_TEXT_BASE: u64 = 0x10000;

/// LLVM rejected the input. `log` is the combined stderr of `llvm-mc` and `ld.lld`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejection {
    pub log: String,
}

impl Rejection {
    /// The sorted, deduplicated line numbers of `llvm-mc`'s `<file>.s:LINE:COL: error:` diagnostics. Empty
    /// when `ld.lld` was the failing tool.
    pub fn error_lines(&self) -> Vec<u32> {
        let mut lines: Vec<u32> = self.log.split('\n').filter_map(diagnostic_line).collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }
}

/// The `LINE` of `^[^:]*\.s:LINE:[0-9]*: error:`.
fn diagnostic_line(line: &str) -> Option<u32> {
    let (file, rest) = line.split_once(':')?;
    if !file.ends_with(".s") {
        return None;
    }
    let (number, rest) = rest.split_once(':')?;
    let col_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if !rest[col_end..].starts_with(": error:") || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    number.parse().ok()
}

impl fmt::Display for Rejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LLVM rejected the input:\n{}", self.log)
    }
}

impl std::error::Error for Rejection {}

/// A linked executable in its own temp dir, deleted on drop.
#[derive(Debug)]
pub struct Elf {
    dir: TempDir,
    path: PathBuf,
}

/// A loaded section of an [`Elf`], as `llvm-objdump -h` classifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedSection {
    pub name: String,
    pub address: u64,
    pub contents: Contents,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    /// `TEXT`.
    Code(Vec<u8>),
    /// `DATA`.
    Data(Vec<u8>),
    /// `BSS`.
    Bss { size: u64 },
}

impl LinkedSection {
    pub fn size(&self) -> u64 {
        match &self.contents {
            Contents::Code(bytes) | Contents::Data(bytes) => bytes.len() as u64,
            Contents::Bss { size } => *size,
        }
    }

    /// `None` for BSS.
    pub fn bytes(&self) -> Option<&[u8]> {
        match &self.contents {
            Contents::Code(bytes) | Contents::Data(bytes) => Some(bytes),
            Contents::Bss { .. } => None,
        }
    }
}

impl Elf {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every non-empty `TEXT`, `DATA` or `BSS` section whose name starts with `.`, in header order.
    pub fn sections(&self) -> Vec<LinkedSection> {
        let headers = checked(Command::new("llvm-objdump").arg("-h").arg(&self.path));
        let headers = String::from_utf8_lossy(&headers);
        let mut sections = Vec::new();
        for line in headers.lines() {
            let [_, name, size, vma, kind, ..] = line.split_whitespace().collect::<Vec<_>>()[..]
            else {
                continue;
            };
            if !name.starts_with('.') || !matches!(kind, "TEXT" | "DATA" | "BSS") {
                continue;
            }
            let hex = |field: &str| {
                u64::from_str_radix(field, 16)
                    .unwrap_or_else(|e| panic!("llvm-objdump -h: `{line}`: {e}"))
            };
            let size = hex(size);
            if size == 0 {
                continue;
            }
            let contents = match kind {
                "BSS" => Contents::Bss { size },
                "TEXT" => Contents::Code(self.section_bytes(name)),
                _ => Contents::Data(self.section_bytes(name)),
            };
            sections.push(LinkedSection {
                name: name.to_owned(),
                address: hex(vma),
                contents,
            });
        }
        sections
    }

    fn section_bytes(&self, name: &str) -> Vec<u8> {
        let out = self.dir.path().join("section.bin");
        let _ = checked(
            Command::new("llvm-objcopy")
                .args(["-O", "binary", &format!("--only-section={name}")])
                .arg(&self.path)
                .arg(&out),
        );
        std::fs::read(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()))
    }

    /// Whether a `$d` mapping symbol marks data inside `.text`.
    pub fn has_data_in_text(&self) -> bool {
        let symbols = checked(Command::new("llvm-objdump").arg("-t").arg(&self.path));
        String::from_utf8_lossy(&symbols).lines().any(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            matches!(fields[..], [.., section, _, last] if last.starts_with("$d") && section == ".text")
        })
    }
}

/// Assembles `source` for `config` and links it with [`LINKER_SCRIPT`] in `layout`.
pub fn link(source: &str, config: &IsaConfig, layout: Layout) -> Result<Elf, Rejection> {
    let dir = TempDir::new().expect("create a temp dir");
    let write = |name: &str, contents: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, contents).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        path
    };
    let _ = write("source.s", source);
    let script = write("link.ld", LINKER_SCRIPT);
    let obj = dir.path().join("source.o");
    let path = dir.path().join("source.elf");

    let assembled = output(
        Command::new("llvm-mc")
            .arg(format!("-triple={}", triple(config.xlen)))
            .arg(format!("-mattr={}", mattr(config)))
            .arg("-filetype=obj")
            .arg("source.s")
            .current_dir(dir.path())
            .arg("-o")
            .arg(&obj),
    );
    let mut log = String::from_utf8_lossy(&assembled.stderr).into_owned();
    if !assembled.status.success() {
        return Err(Rejection { log });
    }

    let mut ld = Command::new("ld.lld");
    let _ = ld.arg("-T").arg(&script).args(["--no-relax", "-e", "0"]);
    if layout == Layout::Qemu {
        let base = format!("{QEMU_TEXT_BASE:#x}");
        let _ = ld
            .arg(format!("--defsym=__text_base={base}"))
            .args(["-e", &base]);
    }
    let linked = output(ld.arg(&obj).arg("-o").arg(&path));
    log.push_str(&String::from_utf8_lossy(&linked.stderr));
    if !linked.status.success() {
        return Err(Rejection { log });
    }
    Ok(Elf { dir, path })
}

/// Why [`golden`] produced no image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoldenError {
    Rejected(Rejection),
    /// The fixture has data directives in `.text`, which the golden format cannot represent.
    DataInText,
}

impl fmt::Display for GoldenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GoldenError::Rejected(rejection) => rejection.fmt(f),
            GoldenError::DataInText => {
                f.write_str("data in .text, which the golden format cannot represent")
            }
        }
    }
}

impl std::error::Error for GoldenError {}

/// The golden image of `fixture`, linked in [`Layout::Image`], with `# oracle: llvm`.
pub fn golden(fixture: &Fixture) -> Result<Golden, GoldenError> {
    let elf =
        link(&fixture.source, &fixture.target, Layout::Image).map_err(GoldenError::Rejected)?;
    if elf.has_data_in_text() {
        return Err(GoldenError::DataInText);
    }
    let mut text = Vec::new();
    let mut blocks = Vec::new();
    for section in elf.sections() {
        match section.contents {
            Contents::Code(bytes) if section.name == ".text" => text = Insn::split(&bytes),
            Contents::Code(_) => {}
            Contents::Data(bytes) => blocks.push(Block::Bytes {
                name: section.name,
                address: section.address,
                bytes,
            }),
            Contents::Bss { size } => blocks.push(Block::Bss {
                name: section.name,
                size,
            }),
        }
    }
    Ok(Golden {
        target: fixture.target,
        target_name: fixture.target_name.clone(),
        oracle: Oracle::Llvm,
        text,
        blocks,
    })
}

/// One instruction as `llvm-mc -show-encoding -riscv-no-aliases` prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    /// The printed instruction with runs of whitespace collapsed to one space.
    pub text: String,
    /// The encoding bytes in memory order.
    pub bytes: Vec<u8>,
}

/// Assembles `lines` in one `llvm-mc` batch and returns one [`Encoded`] per line. Any stderr output is a
/// rejection. Panics if the count of encodings differs from `lines.len()`.
pub fn encodings(config: &IsaConfig, lines: &[String]) -> Result<Vec<Encoded>, Rejection> {
    let mut child = Command::new("llvm-mc")
        .arg(format!("-triple={}", triple(config.xlen)))
        .arg(format!("-mattr={}", mattr(config)))
        .args(["-riscv-no-aliases", "-show-encoding"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("llvm-mc: {e}"));
    let mut stdin = child.stdin.take().expect("piped stdin");
    let input = lines.join("\n");
    let out = std::thread::scope(|scope| {
        let _ = scope.spawn(move || {
            stdin
                .write_all(input.as_bytes())
                .expect("write llvm-mc input")
        });
        child.wait_with_output().expect("llvm-mc output")
    });
    let stderr = String::from_utf8_lossy(&out.stderr);
    if !stderr.trim().is_empty() {
        return Err(Rejection {
            log: stderr.into_owned(),
        });
    }
    let encoded: Vec<Encoded> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let (text, encoding) = line.split_once("# encoding: [")?;
            let bytes = encoding
                .trim_end_matches(']')
                .split(',')
                .map(|b| {
                    let b = b.trim();
                    u8::from_str_radix(b.trim_start_matches("0x"), 16)
                        .unwrap_or_else(|e| panic!("llvm-mc encoding byte `{b}` in `{line}`: {e}"))
                })
                .collect();
            Some(Encoded {
                text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                bytes,
            })
        })
        .collect();
    assert_eq!(
        encoded.len(),
        lines.len(),
        "llvm-mc printed one encoding per input line"
    );
    Ok(encoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Corpus, Tool, fixtures, skip_if_missing};

    fn config(target: &str) -> IsaConfig {
        target.parse().unwrap()
    }

    #[test]
    fn mattr_lists_extensions_in_canonical_order() {
        let cases = [
            ("rv32i", "-relax"),
            ("rv32imc", "+m,+c,-relax"),
            ("rv64gc", "+m,+a,+f,+d,+c,+zicsr,+zifencei,-relax"),
            ("rv32imfc_zicsr", "+m,+f,+c,+zicsr,-relax"),
            ("rv32id", "+f,+d,+zicsr,-relax"),
            ("rv64ib", "+zba,+zbb,+zbs,-relax"),
            (
                "rv32imafdc_zicsr_zifencei_zba_zbb_zbs",
                "+m,+a,+f,+d,+c,+zicsr,+zifencei,+zba,+zbb,+zbs,-relax",
            ),
        ];
        for (target, want) in cases {
            assert_eq!(mattr(&config(target)), want, "{target}");
        }
        assert_eq!(triple(Xlen::Rv32), "riscv32");
        assert_eq!(triple(Xlen::Rv64), "riscv64");
    }

    #[test]
    fn error_lines_are_sorted_and_unique() {
        let log = "/tmp/x/source.s:7:5: error: bad\n    bogus\n/tmp/x/source.s:3:1: error: worse\n\
                   /tmp/x/source.s:7:9: error: again\n/tmp/x/source.s:2:1: warning: meh\n\
                   ld.lld: error: undefined symbol: nowhere\n";
        let rejection = Rejection { log: log.into() };
        assert_eq!(rejection.error_lines(), [3, 7]);
    }

    #[test]
    fn links_text_data_and_bss() {
        if skip_if_missing(Tool::Llvm) {
            return;
        }
        let source = "addi a0, a0, 1\n.data\n.word 0x11223344\n.bss\n.zero 12\n";
        let elf = link(source, &config("rv32i"), Layout::Image).unwrap();
        assert!(!elf.has_data_in_text());
        let sections = elf.sections();
        let summary: Vec<_> = sections
            .iter()
            .map(|s| (s.name.as_str(), s.address, s.size()))
            .collect();
        assert_eq!(
            summary,
            [
                (".text", 0, 4),
                (".data", 0x1000_0000, 4),
                (".bss", 0x1000_0004, 12)
            ]
        );
        assert_eq!(
            sections[0].contents,
            Contents::Code(vec![0x13, 0x05, 0x15, 0x00])
        );
        assert_eq!(sections[1].bytes(), Some(&[0x44, 0x33, 0x22, 0x11][..]));
        assert_eq!(sections[2].bytes(), None);

        let qemu = link(source, &config("rv32i"), Layout::Qemu).unwrap();
        assert_eq!(qemu.sections()[0].address, QEMU_TEXT_BASE);
        assert_eq!(qemu.sections()[1].address, 0x1000_0000);

        let rejection = link("nop\nbogus a0\n", &config("rv32i"), Layout::Image).unwrap_err();
        assert_eq!(rejection.error_lines(), [2]);
        let data = link("nop\n.word 1\n", &config("rv32i"), Layout::Image).unwrap();
        assert!(data.has_data_in_text());
    }

    #[test]
    fn encodes_a_batch() {
        if skip_if_missing(Tool::Llvm) {
            return;
        }
        let lines = ["addi a0, a1, 1".to_owned(), "c.addi a0, 1".to_owned()];
        let encoded = encodings(&config("rv32ic"), &lines).unwrap();
        assert_eq!(encoded[0].text, "addi a0, a1, 1");
        assert_eq!(encoded[0].bytes, [0x13, 0x85, 0x15, 0x00]);
        assert_eq!(encoded[1].text, "c.addi a0, 1");
        assert_eq!(encoded[1].bytes, [0x05, 0x05]);
        assert!(encodings(&config("rv32i"), &["bogus".to_owned()]).is_err());
    }

    #[test]
    fn golden_matches_the_checked_in_file() {
        if skip_if_missing(Tool::Llvm) {
            return;
        }
        let fixture = fixtures(Corpus::Asm).into_iter().next().unwrap();
        assert_eq!(golden(&fixture).unwrap(), fixture.golden());
        let program = fixtures(Corpus::Programs).into_iter().next().unwrap();
        assert_eq!(
            golden(&program).unwrap().to_string(),
            program.golden().to_string()
        );
    }
}
