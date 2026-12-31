use std::fmt;
use std::str::FromStr;

use crate::error::ParseIsaError;
use crate::extension::{Extension, ExtensionSet};
use crate::xlen::Xlen;

/// A target: base width plus enabled extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IsaConfig {
    pub xlen: Xlen,
    pub extensions: ExtensionSet,
}

use Extension::{A, C, D, F, I, M, Zicsr, Zifencei};

const G: ExtensionSet = ExtensionSet::of(&[I, M, A, F, D, Zicsr, Zifencei]);

impl IsaConfig {
    pub const RV32I: IsaConfig = IsaConfig::new(Xlen::Rv32, ExtensionSet::of(&[I]));
    pub const RV32IM: IsaConfig = IsaConfig::new(Xlen::Rv32, ExtensionSet::of(&[I, M]));
    pub const RV32IMC: IsaConfig = IsaConfig::new(Xlen::Rv32, ExtensionSet::of(&[I, M, C]));
    pub const RV32IMAC: IsaConfig = IsaConfig::new(Xlen::Rv32, ExtensionSet::of(&[I, M, A, C]));
    pub const RV64I: IsaConfig = IsaConfig::new(Xlen::Rv64, ExtensionSet::of(&[I]));
    pub const RV64IM: IsaConfig = IsaConfig::new(Xlen::Rv64, ExtensionSet::of(&[I, M]));
    pub const RV64IMC: IsaConfig = IsaConfig::new(Xlen::Rv64, ExtensionSet::of(&[I, M, C]));
    pub const RV64GC: IsaConfig = IsaConfig::new(Xlen::Rv64, G.with(C));

    /// The presets in display order, paired with their lowercase ids.
    pub const PRESETS: [(&'static str, IsaConfig); 8] = [
        ("rv32i", IsaConfig::RV32I),
        ("rv32im", IsaConfig::RV32IM),
        ("rv32imc", IsaConfig::RV32IMC),
        ("rv32imac", IsaConfig::RV32IMAC),
        ("rv64i", IsaConfig::RV64I),
        ("rv64im", IsaConfig::RV64IM),
        ("rv64imc", IsaConfig::RV64IMC),
        ("rv64gc", IsaConfig::RV64GC),
    ];

    /// Builds a config, adding implied extensions.
    pub const fn new(xlen: Xlen, extensions: ExtensionSet) -> IsaConfig {
        IsaConfig {
            xlen,
            extensions: extensions.with_implied(),
        }
    }

    pub const fn supports(&self, ext: Extension) -> bool {
        self.extensions.contains(ext)
    }
}

impl FromStr for IsaConfig {
    type Err = ParseIsaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let lower = s.trim().to_ascii_lowercase();
        let (xlen, rest) = if let Some(rest) = lower.strip_prefix("rv32") {
            (Xlen::Rv32, rest)
        } else if let Some(rest) = lower.strip_prefix("rv64") {
            (Xlen::Rv64, rest)
        } else {
            return Err(ParseIsaError::MissingBase(s.to_owned()));
        };

        let mut parts = rest.split('_');
        let letters = parts.next().unwrap_or_default();
        let mut chars = letters.chars();
        let mut set = match chars.next() {
            Some('i') => ExtensionSet::of(&[I]),
            Some('g') => G,
            Some(other) => return Err(ParseIsaError::UnsupportedBase(other.to_string())),
            None => return Err(ParseIsaError::MissingBase(s.to_owned())),
        };
        for ch in chars {
            match ch {
                'g' => set = set.union(G),
                'b' => {
                    set = set.union(ExtensionSet::of(&[
                        Extension::Zba,
                        Extension::Zbb,
                        Extension::Zbs,
                    ]))
                }
                _ => match Extension::from_name(ch.encode_utf8(&mut [0; 4])) {
                    Some(ext) if ext.is_single_letter() => set.insert(ext),
                    _ => return Err(ParseIsaError::UnknownExtension(ch.to_string())),
                },
            }
        }
        for part in parts {
            match Extension::from_name(part) {
                Some(ext) if !ext.is_single_letter() => set.insert(ext),
                _ => return Err(ParseIsaError::UnknownExtension(part.to_owned())),
            }
        }
        Ok(IsaConfig::new(xlen, set))
    }
}

impl fmt::Display for IsaConfig {
    /// Canonical lowercase ISA string with G expanded.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rv{}", self.xlen.bits())?;
        for ext in self.extensions.iter().filter(|e| e.is_single_letter()) {
            f.write_str(ext.name())?;
        }
        for ext in self.extensions.iter().filter(|e| !e.is_single_letter()) {
            write!(f, "_{}", ext.name())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Extension::*;

    #[test]
    fn parses_isa_strings() {
        let cases: &[(&str, Xlen, &[Extension])] = &[
            ("rv32i", Xlen::Rv32, &[I]),
            ("RV32IMC", Xlen::Rv32, &[I, M, C]),
            ("rv64gc", Xlen::Rv64, &[I, M, A, F, D, C, Zicsr, Zifencei]),
            (
                "rv32imac_zicsr_zifencei",
                Xlen::Rv32,
                &[I, M, A, C, Zicsr, Zifencei],
            ),
            (
                "rv64imafdc_zba_zbb",
                Xlen::Rv64,
                &[I, M, A, F, D, C, Zicsr, Zba, Zbb],
            ),
            ("rv32id", Xlen::Rv32, &[I, F, D, Zicsr]),
            ("rv64ib", Xlen::Rv64, &[I, Zba, Zbb, Zbs]),
        ];
        for (text, xlen, exts) in cases {
            let cfg: IsaConfig = text.parse().unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(cfg.xlen, *xlen, "{text}");
            assert_eq!(cfg.extensions, ExtensionSet::of(exts), "{text}");
        }
    }

    #[test]
    fn rejects_bad_strings() {
        for text in [
            "", "rv32", "rv16i", "rv32e", "rv32iv", "rv32i_zk", "rv32i_m",
        ] {
            assert!(text.parse::<IsaConfig>().is_err(), "{text}");
        }
    }

    #[test]
    fn displays_canonically() {
        assert_eq!(IsaConfig::RV64GC.to_string(), "rv64imafdc_zicsr_zifencei");
        assert_eq!(IsaConfig::RV32IMC.to_string(), "rv32imc");
        let cfg: IsaConfig = "rv64ic_zbs_zba".parse().expect("valid");
        assert_eq!(cfg.to_string(), "rv64ic_zba_zbs");
        for (id, preset) in IsaConfig::PRESETS {
            assert_eq!(id.parse::<IsaConfig>().expect("preset"), preset);
            assert_eq!(
                preset.to_string().parse::<IsaConfig>().expect("roundtrip"),
                preset
            );
        }
    }
}
