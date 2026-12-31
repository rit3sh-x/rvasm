use riscv_isa::IsaConfig;

use crate::diagnostic::Diagnostics;

/// The result of [`crate::assemble`]: a flat, fully linked image plus
/// everything a UI or CLI needs to show it.
#[derive(Debug, Clone)]
pub struct Program {
    pub target: IsaConfig,
    /// Output sections in address order. Empty sections are omitted.
    pub sections: Vec<Section>,
    /// Labels and constants in definition order. Assembler-internal names
    /// are not listed.
    pub symbols: Vec<Symbol>,
    /// One row per emitted instruction or data directive, in address order
    /// within each section, sections in address order.
    pub listing: Vec<ListingLine>,
    /// The address of `_start` when defined, otherwise the start of `.text`.
    pub entry: u64,
    pub stats: Stats,
    /// `.attribute` records, in source order. They do not affect the output.
    pub attributes: Vec<Attribute>,
    /// Front-end and back-end diagnostics, sorted by source position.
    pub diagnostics: Diagnostics,
}

impl Program {
    pub fn is_ok(&self) -> bool {
        !self.diagnostics.has_errors()
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn symbol(&self, name: &str) -> Option<&Symbol> {
        self.symbols.iter().find(|s| s.name == name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionKind {
    Text,
    Data,
    Bss,
    TData,
    TBss,
    Other,
}

impl SectionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            SectionKind::Text => "text",
            SectionKind::Data => "data",
            SectionKind::Bss => "bss",
            SectionKind::TData => "tdata",
            SectionKind::TBss => "tbss",
            SectionKind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub kind: SectionKind,
    pub address: u64,
    pub size: u64,
    /// Section contents, `size` bytes long; empty for `nobits` sections.
    pub bytes: Vec<u8>,
    /// True for sections that occupy memory but have no file contents.
    pub nobits: bool,
    pub executable: bool,
    pub writable: bool,
    /// The largest alignment of its inputs.
    pub align: u64,
}

impl Section {
    pub fn end(&self) -> u64 {
        self.address + self.size
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Binding {
    Local,
    Global,
    Weak,
}

impl Binding {
    pub const fn as_str(self) -> &'static str {
        match self {
            Binding::Local => "local",
            Binding::Global => "global",
            Binding::Weak => "weak",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Visibility {
    Default,
    Hidden,
}

impl Visibility {
    pub const fn as_str(self) -> &'static str {
        match self {
            Visibility::Default => "default",
            Visibility::Hidden => "hidden",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Label,
    Constant,
}

impl SymbolKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            SymbolKind::Label => "label",
            SymbolKind::Constant => "constant",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    /// Address of a label; two's-complement bits of a constant.
    pub value: u64,
    /// Output section of a label; `None` for constants.
    pub section: Option<String>,
    pub binding: Binding,
    pub visibility: Visibility,
    pub kind: SymbolKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingLine {
    pub address: u64,
    pub section: String,
    /// 2 or 4 for an instruction, the byte count for data and padding.
    pub size: u64,
    /// The instruction word in normal order, or data bytes in memory order
    /// separated by spaces, at most 16 of them followed by ` ...`.
    pub hex: String,
    /// Canonical disassembly for instructions; empty for data.
    pub disasm: String,
    /// 1-based source line of the statement that produced the row.
    pub line: u32,
    /// That source line, trimmed.
    pub source: String,
    /// Produced by a pseudo-instruction or alias expansion.
    pub pseudo: bool,
    pub kind: LineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineKind {
    Instruction,
    Data,
    /// Alignment or `.org` filler; nops in code count here.
    Padding,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Instructions written by the program (not alignment nops).
    pub instructions: u64,
    /// How many of those are 16-bit.
    pub compressed: u64,
    /// Size of executable sections.
    pub text_bytes: u64,
    /// Size of every other section, `nobits` included.
    pub data_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    pub tag: String,
    pub value: String,
}
