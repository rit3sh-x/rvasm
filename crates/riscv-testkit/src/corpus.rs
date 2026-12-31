use std::path::{Path, PathBuf};

use riscv_isa::IsaConfig;

use crate::{ExpectedError, Golden, ParseError, ProgramExpectation};

/// The workspace root, which holds `fixtures/`.
pub fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the crate lives at <root>/crates/riscv-testkit")
}

/// A fixture directory under `fixtures/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Corpus {
    Asm,
    Programs,
    Errors,
}

impl Corpus {
    pub const ALL: [Corpus; 3] = [Corpus::Asm, Corpus::Programs, Corpus::Errors];

    /// The directory name: `asm`, `programs` or `errors`.
    pub const fn name(self) -> &'static str {
        match self {
            Corpus::Asm => "asm",
            Corpus::Programs => "programs",
            Corpus::Errors => "errors",
        }
    }

    pub fn dir(self) -> PathBuf {
        workspace_root().join("fixtures").join(self.name())
    }

    /// The extension of the LLVM-generated image: `expected` for asm, `golden` for programs, none for errors.
    pub const fn golden_extension(self) -> Option<&'static str> {
        match self {
            Corpus::Asm => Some("expected"),
            Corpus::Programs => Some("golden"),
            Corpus::Errors => None,
        }
    }
}

/// One `<name>.s` source with its target parsed from the header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixture {
    pub corpus: Corpus,
    /// The file stem, `rv32i_branches` for `rv32i_branches.s`.
    pub name: String,
    pub path: PathBuf,
    pub source: String,
    pub target: IsaConfig,
    /// The target as the header writes it, lowercased.
    pub target_name: String,
}

/// Every `<name>.s` in `corpus`, sorted by name.
pub fn fixtures(corpus: Corpus) -> Vec<Fixture> {
    let dir = corpus.dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| {
            let entry = entry.unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
            entry
                .file_name()
                .into_string()
                .unwrap_or_else(|name| panic!("{}: non-UTF-8 file name {name:?}", dir.display()))
        })
        .filter(|name| !name.starts_with('.') && name.ends_with(".s"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|file| {
            let path = dir.join(&file);
            let source = read(&path);
            let (target_name, target) =
                parse_target(&source).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            Fixture {
                corpus,
                name: file.strip_suffix(".s").unwrap_or(&file).to_owned(),
                path,
                source,
                target,
                target_name,
            }
        })
        .collect()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

impl Fixture {
    /// `asm/<name>.expected` or `programs/<name>.golden`. Panics for an error fixture.
    pub fn golden_path(&self) -> PathBuf {
        let ext = self
            .corpus
            .golden_extension()
            .unwrap_or_else(|| panic!("{}: error fixtures have no golden", self.path.display()));
        self.path.with_file_name(format!("{}.{ext}", self.name))
    }

    /// The checked-in golden image. Panics for an error fixture or a missing or malformed file.
    pub fn golden(&self) -> Golden {
        let path = self.golden_path();
        read(&path)
            .parse()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The checked-in `programs/<name>.expected`. Panics for any other corpus or a missing or malformed file.
    pub fn program_expectation(&self) -> ProgramExpectation {
        assert_eq!(
            self.corpus,
            Corpus::Programs,
            "{}: not a program",
            self.path.display()
        );
        let path = self.path.with_file_name(format!("{}.expected", self.name));
        read(&path)
            .parse()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The checked-in `errors/<name>.expected`. Panics for any other corpus or a missing or malformed file.
    pub fn expected_errors(&self) -> Vec<ExpectedError> {
        assert_eq!(
            self.corpus,
            Corpus::Errors,
            "{}: not an error fixture",
            self.path.display()
        );
        let path = self.path.with_file_name(format!("{}.expected", self.name));
        let text = read(&path);
        let body = text
            .strip_suffix('\n')
            .unwrap_or_else(|| panic!("{}: the file must end with a newline", path.display()));
        (1..)
            .zip(body.split('\n'))
            .map(|(n, line)| {
                line.parse()
                    .unwrap_or_else(|e| panic!("{}: line {n}: {e}", path.display()))
            })
            .collect()
    }
}

const HEADER_LINES: usize = 5;

/// The target named in the first five lines of `source`, as written (lowercased) and parsed.
pub fn parse_target(source: &str) -> Result<(String, IsaConfig), ParseError> {
    let target = source
        .split('\n')
        .take(HEADER_LINES)
        .find_map(header_target)
        .filter(|t| !t.is_empty())
        .ok_or_else(|| {
            ParseError(format!(
                "no '# target:' header in the first {HEADER_LINES} lines"
            ))
        })?
        .to_ascii_lowercase();
    let config = target
        .parse()
        .map_err(|e| ParseError(format!("invalid target '{target}': {e}")))?;
    Ok((target, config))
}

/// The `[[:space:]]` class of the POSIX locale.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

fn header_target(line: &str) -> Option<&str> {
    let rest = line.strip_prefix(['#', ';'])?;
    let rest = rest.trim_start_matches(is_space).strip_prefix("target:")?;
    let rest = rest.trim_start_matches(is_space);
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(source: &str) -> Result<String, ParseError> {
        parse_target(source).map(|(name, _)| name)
    }

    #[test]
    fn parse_target_follows_the_header_rule() {
        assert_eq!(target("# target: rv32imc\n").unwrap(), "rv32imc");
        assert_eq!(target("; target: rv64gc\n").unwrap(), "rv64gc");
        assert_eq!(target("#target:rv32i").unwrap(), "rv32i");
        assert_eq!(
            target("# \t target:\trv32im extra words\n").unwrap(),
            "rv32im"
        );
        assert_eq!(target("# target: rv32i, with M later\n").unwrap(), "rv32i");
        assert_eq!(target("# target: RV64GC\n").unwrap(), "rv64gc");
        assert_eq!(
            target("# title\n# target: rv32i\n# target: rv64gc\n").unwrap(),
            "rv32i"
        );
        assert_eq!(target("\n\n\n\n# target: rv64i\n").unwrap(), "rv64i");
        assert!(target("\n\n\n\n\n# target: rv64i\n").is_err());
        assert!(target("  # target: rv64i\n").is_err());
        assert!(target("nop\n").is_err());
        assert!(target("# target: \n# target: rv32i\n").is_err());
        assert!(target("# target: rv32q\n").unwrap_err().0.contains("rv32q"));
        let (_, config) = parse_target("# target: rv64gc").unwrap();
        assert_eq!(config, IsaConfig::RV64GC);
    }

    #[test]
    fn fixtures_are_sorted_and_named() {
        for corpus in Corpus::ALL {
            let list = fixtures(corpus);
            assert!(!list.is_empty(), "{corpus:?}");
            let files: Vec<_> = list.iter().map(|f| format!("{}.s", f.name)).collect();
            let mut sorted = files.clone();
            sorted.sort();
            assert_eq!(files, sorted);
            for fixture in &list {
                assert_eq!(
                    fixture.path,
                    corpus.dir().join(format!("{}.s", fixture.name))
                );
            }
        }
        assert!(
            !workspace_root()
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        );
    }
}
