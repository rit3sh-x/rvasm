use std::fmt;

/// An ISA extension this crate can encode and decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Extension {
    I,
    M,
    A,
    F,
    D,
    C,
    Zicsr,
    Zifencei,
    Zba,
    Zbb,
    Zbs,
}

impl Extension {
    /// Every extension, in canonical ISA-string order.
    pub const ALL: [Extension; 11] = [
        Extension::I,
        Extension::M,
        Extension::A,
        Extension::F,
        Extension::D,
        Extension::C,
        Extension::Zicsr,
        Extension::Zifencei,
        Extension::Zba,
        Extension::Zbb,
        Extension::Zbs,
    ];

    /// Lowercase name as written in an ISA string.
    pub const fn name(self) -> &'static str {
        match self {
            Extension::I => "i",
            Extension::M => "m",
            Extension::A => "a",
            Extension::F => "f",
            Extension::D => "d",
            Extension::C => "c",
            Extension::Zicsr => "zicsr",
            Extension::Zifencei => "zifencei",
            Extension::Zba => "zba",
            Extension::Zbb => "zbb",
            Extension::Zbs => "zbs",
        }
    }

    pub const fn is_single_letter(self) -> bool {
        (self as u8) <= (Extension::C as u8)
    }

    pub fn from_name(name: &str) -> Option<Extension> {
        Extension::ALL
            .into_iter()
            .find(|e| e.name().eq_ignore_ascii_case(name))
    }

    const fn bit(self) -> u16 {
        1 << (self as u8)
    }
}

impl fmt::Display for Extension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A set of extensions. Iterates in canonical order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ExtensionSet(u16);

impl ExtensionSet {
    pub const EMPTY: ExtensionSet = ExtensionSet(0);

    pub const fn of(exts: &[Extension]) -> ExtensionSet {
        let mut bits = 0;
        let mut i = 0;
        while i < exts.len() {
            bits |= exts[i].bit();
            i += 1;
        }
        ExtensionSet(bits)
    }

    pub const fn contains(self, ext: Extension) -> bool {
        self.0 & ext.bit() != 0
    }

    pub const fn with(self, ext: Extension) -> ExtensionSet {
        ExtensionSet(self.0 | ext.bit())
    }

    pub const fn union(self, other: ExtensionSet) -> ExtensionSet {
        ExtensionSet(self.0 | other.0)
    }

    pub fn insert(&mut self, ext: Extension) {
        self.0 |= ext.bit();
    }

    pub fn remove(&mut self, ext: Extension) {
        self.0 &= !ext.bit();
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    pub fn iter(self) -> impl Iterator<Item = Extension> {
        Extension::ALL
            .into_iter()
            .filter(move |e| self.contains(*e))
    }

    /// Adds the extensions implied by those present: D implies F, F implies Zicsr.
    pub const fn with_implied(self) -> ExtensionSet {
        let mut set = self;
        if set.contains(Extension::D) {
            set = set.with(Extension::F);
        }
        if set.contains(Extension::F) {
            set = set.with(Extension::Zicsr);
        }
        set
    }
}

impl FromIterator<Extension> for ExtensionSet {
    fn from_iter<T: IntoIterator<Item = Extension>>(iter: T) -> Self {
        let mut set = ExtensionSet::EMPTY;
        for ext in iter {
            set.insert(ext);
        }
        set
    }
}
