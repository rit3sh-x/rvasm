use std::fmt;
use std::str::FromStr;

use crate::ParseError;

/// A `programs/<name>.expected` file: the exact stdout bytes, then a final `exit: N` line.
///
/// [`FromStr`] and [`Display`](fmt::Display) round-trip byte for byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramExpectation {
    pub stdout: String,
    pub exit_code: i32,
}

impl FromStr for ProgramExpectation {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let malformed = || {
            ParseError(format!(
                "line {}: expected a final `exit: N` line",
                s.lines().count().max(1)
            ))
        };
        let body = s.strip_suffix('\n').ok_or_else(malformed)?;
        let (stdout, last) = match body.rfind('\n') {
            Some(i) => (&body[..=i], &body[i + 1..]),
            None => ("", body),
        };
        let code = last.strip_prefix("exit: ").ok_or_else(malformed)?;
        let exit_code: i32 = code.parse().map_err(|_| malformed())?;
        if exit_code.to_string() != code {
            return Err(malformed());
        }
        Ok(ProgramExpectation {
            stdout: stdout.to_owned(),
            exit_code,
        })
    }
}

impl fmt::Display for ProgramExpectation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}exit: {}", self.stdout, self.exit_code)
    }
}

/// One line of an `errors/<name>.expected` file, `LINE:COL error KIND`.
///
/// [`FromStr`] parses one line without its newline and accepts exactly `^[0-9]+:[0-9]+ error [a-z-]+$`.
/// `kind` is not checked against [`error_kinds`] here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedError {
    pub line: u32,
    pub col: u32,
    pub kind: String,
}

fn number(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

impl FromStr for ExpectedError {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let malformed = || ParseError(format!("`{s}` is not `LINE:COL error KIND`"));
        let (line, rest) = s.split_once(':').ok_or_else(malformed)?;
        let (col, kind) = rest.split_once(" error ").ok_or_else(malformed)?;
        if kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
            return Err(malformed());
        }
        Ok(ExpectedError {
            line: number(line).ok_or_else(malformed)?,
            col: number(col).ok_or_else(malformed)?,
            kind: kind.to_owned(),
        })
    }
}

impl fmt::Display for ExpectedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{} error {}", self.line, self.col, self.kind)
    }
}

pub fn error_kinds() -> Vec<String> {
    let path = crate::Corpus::Errors.dir().join("README.md");
    let readme =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    readme
        .split('\n')
        .filter_map(|line| {
            let rest = line.strip_prefix("| `")?;
            let end = rest
                .find(|c: char| !(c.is_ascii_lowercase() || c == '-'))
                .unwrap_or(rest.len());
            rest[end..]
                .starts_with("` |")
                .then(|| rest[..end].to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Corpus, fixtures};

    #[test]
    fn every_program_expectation_round_trips() {
        for fixture in fixtures(Corpus::Programs) {
            let path = fixture.golden_path().with_extension("expected");
            let text = std::fs::read_to_string(&path).unwrap();
            let parsed: ProgramExpectation = text
                .parse()
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(parsed.to_string(), text, "{}", path.display());
            assert_eq!(fixture.program_expectation(), parsed);
        }
    }

    #[test]
    fn program_expectation_shape() {
        let parsed: ProgramExpectation = "hi\nexit: 3\n".parse().unwrap();
        assert_eq!(
            parsed,
            ProgramExpectation {
                stdout: "hi\n".into(),
                exit_code: 3
            }
        );
        assert_eq!(
            "exit: 0\n".parse::<ProgramExpectation>().unwrap().stdout,
            ""
        );
        for bad in ["hi\nexit: 3", "hi\n", "exit: 03\n", "exit: x\n", ""] {
            assert!(bad.parse::<ProgramExpectation>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn every_expected_error_round_trips() {
        let mut count = 0;
        for fixture in fixtures(Corpus::Errors) {
            let path = fixture.path.with_extension("expected");
            let text = std::fs::read_to_string(&path).unwrap();
            let parsed = fixture.expected_errors();
            let rendered: String = parsed.iter().map(|e| format!("{e}\n")).collect();
            assert_eq!(rendered, text, "{}", path.display());
            count += parsed.len();
        }
        assert!(count > 0);
    }

    #[test]
    fn expected_error_accepts_exactly_the_documented_shape() {
        assert_eq!(
            "3:13 error branch-out-of-range"
                .parse::<ExpectedError>()
                .unwrap(),
            ExpectedError {
                line: 3,
                col: 13,
                kind: "branch-out-of-range".into()
            }
        );
        for bad in [
            "3:13 error",
            "3:13 error Bad",
            "3 error x",
            ":1 error x",
            "1:1 error x ",
            "1:1  error x",
            "1:1 error x\r",
        ] {
            assert!(bad.parse::<ExpectedError>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn error_kinds_lists_the_readme_table() {
        let kinds = error_kinds();
        for kind in [
            "unknown-mnemonic",
            "undefined-symbol",
            "syntax-error",
            "xlen-mismatch",
        ] {
            assert!(kinds.iter().any(|k| k == kind), "{kind} in {kinds:?}");
        }
        assert!(!kinds.iter().any(|k| k == "Kind" || k.is_empty()));
    }
}
