use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use riscv_asm::{Program, SourceMap, assemble};
use riscv_isa::IsaConfig;

pub const DEFAULT_TARGET: IsaConfig = IsaConfig::RV32IMC;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOrigin {
    Flag,
    Header,
    Default,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub path: PathBuf,
    pub source: SourceMap,
    pub target: IsaConfig,
    pub origin: TargetOrigin,
    pub program: Program,
}

pub fn header_target(text: &str) -> Option<IsaConfig> {
    text.lines().take(8).find_map(|line| {
        let rest = line
            .trim()
            .strip_prefix('#')?
            .trim()
            .strip_prefix("target:")?;
        rest.trim().parse().ok()
    })
}

impl Session {
    pub fn load(path: &Path, target: Option<IsaConfig>) -> io::Result<Session> {
        let text = fs::read_to_string(path)?;
        Ok(Session::from_text(path, text, target))
    }

    pub fn from_text(path: &Path, text: String, target: Option<IsaConfig>) -> Session {
        let (target, origin) = match (target, header_target(&text)) {
            (Some(t), _) => (t, TargetOrigin::Flag),
            (None, Some(t)) => (t, TargetOrigin::Header),
            (None, None) => (DEFAULT_TARGET, TargetOrigin::Default),
        };
        let program = assemble(&text, &target);
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        Session {
            path: path.to_path_buf(),
            source: SourceMap::new(name, text),
            target,
            origin,
            program,
        }
    }

    pub fn retargeted(&self, target: IsaConfig) -> Session {
        Session::from_text(&self.path, self.source.text().to_owned(), Some(target))
    }

    pub fn target_override(&self) -> Option<IsaConfig> {
        (self.origin == TargetOrigin::Flag).then_some(self.target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_picks_target() {
        assert_eq!(
            header_target("# target: rv64gc\nnop\n"),
            Some(IsaConfig::RV64GC)
        );
        assert_eq!(header_target("nop\n"), None);
    }

    #[test]
    fn flag_beats_header() {
        let s = Session::from_text(
            Path::new("a.s"),
            "# target: rv64gc\nnop\n".into(),
            Some(IsaConfig::RV32I),
        );
        assert_eq!((s.target, s.origin), (IsaConfig::RV32I, TargetOrigin::Flag));
    }
}
