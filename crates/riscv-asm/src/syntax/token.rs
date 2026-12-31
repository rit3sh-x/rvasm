use std::fmt;

use crate::span::Span;

/// Direction of a numeric local label reference: `1f` looks forward, `1b`
/// looks backward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Direction {
    Forward,
    Backward,
}

/// A `%name(...)` relocation modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ModifierKind {
    Hi,
    Lo,
    PcrelHi,
    PcrelLo,
    TprelHi,
    TprelLo,
    TprelAdd,
    GotPcrelHi,
}

impl ModifierKind {
    pub const ALL: [ModifierKind; 8] = [
        ModifierKind::Hi,
        ModifierKind::Lo,
        ModifierKind::PcrelHi,
        ModifierKind::PcrelLo,
        ModifierKind::TprelHi,
        ModifierKind::TprelLo,
        ModifierKind::TprelAdd,
        ModifierKind::GotPcrelHi,
    ];

    /// The name without the leading `%`.
    pub const fn name(self) -> &'static str {
        match self {
            ModifierKind::Hi => "hi",
            ModifierKind::Lo => "lo",
            ModifierKind::PcrelHi => "pcrel_hi",
            ModifierKind::PcrelLo => "pcrel_lo",
            ModifierKind::TprelHi => "tprel_hi",
            ModifierKind::TprelLo => "tprel_lo",
            ModifierKind::TprelAdd => "tprel_add",
            ModifierKind::GotPcrelHi => "got_pcrel_hi",
        }
    }

    pub const fn links(self) -> bool {
        matches!(
            self,
            ModifierKind::Hi | ModifierKind::Lo | ModifierKind::PcrelHi | ModifierKind::PcrelLo
        )
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

impl fmt::Display for ModifierKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "%{}", self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TokenKind {
    /// A name: mnemonics, registers, symbols, and directive names. Names may
    /// contain `.`, `_` and `$`; a leading `.` marks a directive or a local
    /// symbol such as `.L1`, which the parser tells apart by position.
    Ident,
    /// Integer and character literals, already decoded.
    Integer(u64),
    Float(f64),
    /// A string literal that decode its body with [`crate::syntax::lexer::unescape`].
    String,
    /// `1f` / `1b`.
    LocalRef {
        number: u64,
        direction: Direction,
    },
    Modifier(ModifierKind),
    Dot,
    Comma,
    LParen,
    RParen,
    Colon,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Shl,
    Shr,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Bang,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Eq,
    At,
    Backslash,
    Newline,
    Semicolon,
    Error,
    Eof,
}

impl TokenKind {
    pub fn is_separator(self) -> bool {
        matches!(
            self,
            TokenKind::Newline | TokenKind::Semicolon | TokenKind::Eof
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn text(self, source: &str) -> &str {
        &source[self.span.range()]
    }

    pub fn describe(self, source: &str) -> String {
        match self.kind {
            TokenKind::Newline => "end of line".to_owned(),
            TokenKind::Eof => "end of file".to_owned(),
            TokenKind::String => "string literal".to_owned(),
            _ => format!("`{}`", self.text(source)),
        }
    }
}
