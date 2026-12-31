use crate::diagnostic::{Diagnostic, Diagnostics, ErrorKind};
use crate::span::Span;
use crate::syntax::token::{Direction, ModifierKind, Token, TokenKind};

/// Splits `source` into tokens. The last token is always [`TokenKind::Eof`].
pub(crate) fn lex(source: &str) -> (Vec<Token>, Diagnostics) {
    let mut lexer = Lexer {
        src: source,
        bytes: source.as_bytes(),
        pos: 0,
        tokens: Vec::new(),
        diags: Diagnostics::new(),
    };
    lexer.run();
    (lexer.tokens, lexer.diags)
}

/// Decodes the body of a string literal into bytes. Invalid escapes decode
/// leniently.
pub(crate) fn unescape(body: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    while i < body.len() {
        let (unit, next) = next_unit(body, i, None);
        unit.push_to(&mut out);
        i = next;
    }
    out
}

pub(crate) fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || matches!(c, b'_' | b'.' | b'$')
}

pub(crate) fn is_ident_continue(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'$')
}

fn is_suffix_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$')
}

#[derive(Debug, Clone, Copy)]
enum Unit {
    Byte(u8),
    Char(char),
}

impl Unit {
    fn push_to(self, out: &mut Vec<u8>) {
        match self {
            Unit::Byte(b) => out.push(b),
            Unit::Char(c) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }

    fn value(self) -> u64 {
        match self {
            Unit::Byte(b) => u64::from(b),
            Unit::Char(c) => u64::from(u32::from(c)),
        }
    }
}

/// Decodes one character or escape sequence of a string or character
/// literal starting at byte `i` of `text`, which must not be at the end.
fn next_unit(text: &str, i: usize, mut diags: Option<&mut Diagnostics>) -> (Unit, usize) {
    let bytes = text.as_bytes();
    let Some(c) = text[i..].chars().next() else {
        return (Unit::Byte(0), text.len());
    };
    if c != '\\' {
        return (Unit::Char(c), i + c.len_utf8());
    }
    let Some(e) = text[i + 1..].chars().next() else {
        return (Unit::Char('\\'), i + 1);
    };
    let after = i + 1 + e.len_utf8();
    let simple = match e {
        'n' => Some(b'\n'),
        't' => Some(b'\t'),
        'r' => Some(b'\r'),
        '\\' => Some(b'\\'),
        '"' => Some(b'"'),
        '\'' => Some(b'\''),
        'a' => Some(0x07),
        'b' => Some(0x08),
        'f' => Some(0x0c),
        'v' => Some(0x0b),
        _ => None,
    };
    if let Some(byte) = simple {
        return (Unit::Byte(byte), after);
    }
    match e {
        '0'..='7' => {
            let mut end = i + 1;
            let mut value: u32 = 0;
            while end < bytes.len() && end < i + 4 && matches!(bytes[end], b'0'..=b'7') {
                value = value * 8 + u32::from(bytes[end] - b'0');
                end += 1;
            }
            if value > 0xff
                && let Some(diags) = diags.as_deref_mut()
            {
                diags.push(
                    Diagnostic::error(
                        Span::new(i, end),
                        format!("octal escape `{}` is out of range", &text[i..end]),
                    )
                    .with_kind(ErrorKind::SyntaxError),
                );
            }
            (Unit::Byte((value & 0xff) as u8), end)
        }
        'x' => {
            let mut end = after;
            let mut value: u8 = 0;
            while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
                value = value.wrapping_mul(16).wrapping_add(hex_value(bytes[end]));
                end += 1;
            }
            if end == after
                && let Some(diags) = diags.as_deref_mut()
            {
                diags.push(
                    Diagnostic::error(Span::new(i, after), "missing hex digits in `\\x` escape")
                        .with_kind(ErrorKind::SyntaxError),
                );
            }
            (Unit::Byte(value), end)
        }
        _ => {
            if let Some(diags) = diags {
                diags.push(
                    Diagnostic::error(
                        Span::new(i, after),
                        format!("unknown escape sequence `\\{e}`"),
                    )
                    .with_kind(ErrorKind::SyntaxError)
                    .with_help(
                        "supported escapes are \\n \\t \\r \\\\ \\\" \\' \\0 \\a \\b \\f \\v \\xHH and \\NNN",
                    ),
                );
            }
            (Unit::Char(e), after)
        }
    }
}

fn hex_value(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
    diags: Diagnostics,
}

impl<'a> Lexer<'a> {
    fn peek(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.pos + ahead).copied()
    }

    fn push(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::new(start, self.pos),
        });
    }

    fn error(&mut self, kind: ErrorKind, span: Span, message: impl Into<String>) {
        self.diags
            .push(Diagnostic::error(span, message).with_kind(kind));
    }

    fn run(&mut self) {
        loop {
            while matches!(self.peek(0), Some(b' ' | b'\t' | b'\r' | 0x0b | 0x0c)) {
                self.pos += 1;
            }
            let start = self.pos;
            let Some(c) = self.peek(0) else {
                self.push(TokenKind::Eof, start);
                return;
            };
            match c {
                b'\n' => self.single(TokenKind::Newline),
                b';' => self.single(TokenKind::Semicolon),
                b'#' => self.skip_line(),
                b'/' if self.peek(1) == Some(b'/') => self.skip_line(),
                b'/' if self.peek(1) == Some(b'*') => self.block_comment(),
                b'"' => self.string(),
                b'\'' => self.char_literal(),
                b'0'..=b'9' => self.number(),
                b'%' => self.percent(),
                b'.' if !self.peek(1).is_some_and(is_ident_continue) => {
                    self.single(TokenKind::Dot);
                }
                c if is_ident_start(c) => {
                    self.eat_while(is_ident_continue);
                    self.push(TokenKind::Ident, start);
                }
                _ => self.punct(),
            }
        }
    }

    fn single(&mut self, kind: TokenKind) {
        let start = self.pos;
        self.pos += 1;
        self.push(kind, start);
    }

    fn eat_while(&mut self, pred: impl Fn(u8) -> bool) {
        while self.peek(0).is_some_and(&pred) {
            self.pos += 1;
        }
    }

    fn skip_line(&mut self) {
        self.eat_while(|c| c != b'\n');
    }

    fn block_comment(&mut self) {
        let start = self.pos;
        match self.src[start + 2..].find("*/") {
            Some(offset) => {
                self.pos = start + 2 + offset + 2;
                if self.src[start..self.pos].contains('\n') {
                    self.push(TokenKind::Newline, start);
                }
            }
            None => {
                self.pos = self.src.len();
                self.error(
                    ErrorKind::SyntaxError,
                    Span::new(start, start + 2),
                    "unterminated block comment",
                );
            }
        }
    }

    fn punct(&mut self) {
        let start = self.pos;
        let two = |a: u8, b: u8| self.peek(0) == Some(a) && self.peek(1) == Some(b);
        let pair = [
            (b'<', b'<', TokenKind::Shl),
            (b'>', b'>', TokenKind::Shr),
            (b'<', b'=', TokenKind::Le),
            (b'>', b'=', TokenKind::Ge),
            (b'=', b'=', TokenKind::EqEq),
            (b'!', b'=', TokenKind::NotEq),
            (b'&', b'&', TokenKind::AndAnd),
            (b'|', b'|', TokenKind::OrOr),
        ]
        .into_iter()
        .find(|&(a, b, _)| two(a, b));
        if let Some((_, _, kind)) = pair {
            self.pos += 2;
            self.push(kind, start);
            return;
        }
        let kind = match self.bytes[start] {
            b',' => TokenKind::Comma,
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b':' => TokenKind::Colon,
            b'+' => TokenKind::Plus,
            b'-' => TokenKind::Minus,
            b'*' => TokenKind::Star,
            b'/' => TokenKind::Slash,
            b'<' => TokenKind::Lt,
            b'>' => TokenKind::Gt,
            b'&' => TokenKind::Amp,
            b'|' => TokenKind::Pipe,
            b'^' => TokenKind::Caret,
            b'~' => TokenKind::Tilde,
            b'!' => TokenKind::Bang,
            b'=' => TokenKind::Eq,
            b'@' => TokenKind::At,
            b'\\' => TokenKind::Backslash,
            _ => {
                let c = self.src[start..].chars().next().unwrap_or('\u{fffd}');
                self.pos += c.len_utf8().max(1);
                let shown = if c.is_control() {
                    c.escape_default().to_string()
                } else {
                    c.to_string()
                };
                self.error(
                    ErrorKind::SyntaxError,
                    Span::new(start, self.pos),
                    format!("unexpected character `{shown}`"),
                );
                self.push(TokenKind::Error, start);
                return;
            }
        };
        self.single(kind);
    }

    fn percent(&mut self) {
        let start = self.pos;
        if self
            .peek(1)
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        {
            let name_start = start + 1;
            let mut end = name_start;
            while self.bytes.get(end).copied().is_some_and(is_ident_continue) {
                end += 1;
            }
            if let Some(kind) = ModifierKind::from_name(&self.src[name_start..end]) {
                self.pos = end;
                self.push(TokenKind::Modifier(kind), start);
                return;
            }
        }
        self.single(TokenKind::Percent);
    }

    fn string(&mut self) {
        let start = self.pos;
        self.pos += 1;
        loop {
            match self.peek(0) {
                None | Some(b'\n') => {
                    self.error(
                        ErrorKind::UnterminatedString,
                        Span::new(start, self.pos),
                        "unterminated string literal",
                    );
                    self.push(TokenKind::Error, start);
                    return;
                }
                Some(b'"') => break,
                Some(b'\\') if matches!(self.peek(1), Some(c) if c != b'\n') => {
                    self.pos += 1;
                    self.pos += self.src[self.pos..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                }
                Some(_) => {
                    self.pos += self.src[self.pos..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                }
            }
        }
        let body_end = self.pos;
        self.pos += 1;
        let mut i = start + 1;
        while i < body_end {
            let (_, next) = next_unit(&self.src[..body_end], i, Some(&mut self.diags));
            i = next;
        }
        self.push(TokenKind::String, start);
    }

    fn char_literal(&mut self) {
        let start = self.pos;
        self.pos += 1;
        match self.peek(0) {
            None | Some(b'\n') => {
                self.error(
                    ErrorKind::SyntaxError,
                    Span::new(start, self.pos),
                    "unterminated character literal",
                );
                self.push(TokenKind::Error, start);
                return;
            }
            Some(b'\'') => {
                self.pos += 1;
                self.error(
                    ErrorKind::SyntaxError,
                    Span::new(start, self.pos),
                    "empty character literal",
                );
                self.push(TokenKind::Error, start);
                return;
            }
            Some(_) => {}
        }
        let line_end = self.src[self.pos..]
            .find('\n')
            .map_or(self.src.len(), |i| self.pos + i);
        let (unit, next) = next_unit(&self.src[..line_end], self.pos, Some(&mut self.diags));
        self.pos = next;
        if self.peek(0) == Some(b'\'') {
            self.pos += 1;
            self.push(TokenKind::Integer(unit.value()), start);
            return;
        }
        match self.src[self.pos..line_end].find('\'') {
            Some(offset) => {
                self.pos += offset + 1;
                self.error(
                    ErrorKind::SyntaxError,
                    Span::new(start, self.pos),
                    "character literal may only contain one character",
                );
                self.push(TokenKind::Error, start);
            }
            None => {
                self.error(
                    ErrorKind::SyntaxError,
                    Span::new(start, self.pos),
                    "unterminated character literal",
                );
                self.push(TokenKind::Error, start);
            }
        }
    }

    fn number(&mut self) {
        let start = self.pos;
        let prefix = self.peek(1).map(|c| c.to_ascii_lowercase());
        let kind = match (self.bytes[start], prefix) {
            (b'0', Some(b'x')) => {
                self.pos += 2;
                self.hex_number(start)
            }
            (b'0', Some(b'b')) if self.peek(2).is_some_and(|c| c.is_ascii_digit()) => {
                self.pos += 2;
                self.radix_digits(start, 2, "binary")
            }
            (b'0', Some(b'o')) => {
                self.pos += 2;
                self.radix_digits(start, 8, "octal")
            }
            _ => self.decimal_number(start),
        };
        if self.peek(0).is_some_and(is_suffix_char) {
            let src: &'a str = self.src;
            let suffix_start = self.pos;
            self.eat_while(is_suffix_char);
            self.diags.push(
                Diagnostic::error(
                    Span::new(start, self.pos),
                    format!(
                        "invalid suffix `{}` on numeric literal",
                        &src[suffix_start..self.pos]
                    ),
                )
                .with_kind(ErrorKind::InvalidNumber)
                .with_label(Span::new(suffix_start, self.pos), "unexpected suffix"),
            );
        }
        self.push(kind, start);
    }

    /// Scans `[0-9a-zA-Z_]*` digits after a radix prefix and reports the first
    /// digit outside the radix.
    fn radix_digits(&mut self, start: usize, radix: u32, name: &str) -> TokenKind {
        let src: &'a str = self.src;
        let digits_start = self.pos;
        let valid = |c: u8| (c as char).is_digit(radix) || c == b'_';
        let scan = |c: u8| {
            if radix == 16 {
                c.is_ascii_hexdigit() || c == b'_'
            } else {
                c.is_ascii_digit() || c == b'_'
            }
        };
        self.eat_while(scan);
        let digits = &src[digits_start..self.pos];
        if !digits.bytes().any(|c| c != b'_') {
            self.eat_while(is_suffix_char);
            self.error(
                ErrorKind::InvalidNumber,
                Span::new(start, self.pos),
                format!("missing digits after `{}`", &src[start..digits_start]),
            );
            return TokenKind::Integer(0);
        }
        if let Some(offset) = digits.bytes().position(|c| !valid(c)) {
            let at = digits_start + offset;
            self.eat_while(is_suffix_char);
            self.diags.push(
                Diagnostic::error(
                    Span::new(start, self.pos),
                    format!("invalid digit `{}` in {name} literal", &src[at..at + 1]),
                )
                .with_kind(ErrorKind::InvalidNumber)
                .with_label(Span::new(at, at + 1), format!("not a {name} digit")),
            );
            return TokenKind::Integer(0);
        }
        self.integer_value(start, digits, radix)
    }

    fn integer_value(&mut self, start: usize, digits: &str, radix: u32) -> TokenKind {
        let value = digits
            .bytes()
            .filter(|&c| c != b'_')
            .try_fold(0u64, |acc, c| {
                acc.checked_mul(u64::from(radix))?
                    .checked_add(u64::from((c as char).to_digit(radix)?))
            });
        match value {
            Some(value) => TokenKind::Integer(value),
            None => {
                self.error(
                    ErrorKind::InvalidNumber,
                    Span::new(start, self.pos),
                    "integer literal does not fit in 64 bits",
                );
                TokenKind::Integer(u64::MAX)
            }
        }
    }

    fn hex_number(&mut self, start: usize) -> TokenKind {
        let int_start = self.pos;
        self.eat_while(|c| c.is_ascii_hexdigit() || c == b'_');
        let is_float = matches!(self.peek(0), Some(b'p' | b'P'))
            || (self.peek(0) == Some(b'.')
                && self
                    .peek(1)
                    .is_some_and(|c| c.is_ascii_hexdigit() || c == b'p' || c == b'P'));
        if !is_float {
            self.pos = int_start;
            return self.radix_digits(start, 16, "hexadecimal");
        }
        let mut mantissa = 0f64;
        let mut fraction_digits = 0i32;
        let mut any_digit = false;
        let mut in_fraction = false;
        let bytes: &'a [u8] = self.bytes;
        self.pos = int_start;
        for &c in &bytes[int_start..] {
            match c {
                b'.' if !in_fraction => in_fraction = true,
                b'_' => {}
                c if c.is_ascii_hexdigit() => {
                    any_digit = true;
                    mantissa = mantissa * 16.0 + f64::from(hex_value(c));
                    if in_fraction {
                        fraction_digits += 1;
                    }
                }
                _ => break,
            }
            self.pos += 1;
        }
        if !matches!(self.peek(0), Some(b'p' | b'P')) {
            self.error(
                ErrorKind::InvalidNumber,
                Span::new(start, self.pos),
                "hexadecimal floating-point literal requires a `p` exponent",
            );
            return TokenKind::Float(0.0);
        }
        self.pos += 1;
        let exponent = self.decimal_exponent(start);
        if !any_digit {
            self.error(
                ErrorKind::InvalidNumber,
                Span::new(start, self.pos),
                "missing digits after `0x`",
            );
        }
        let scale = exponent.saturating_sub(fraction_digits.saturating_mul(4));
        TokenKind::Float(mantissa * 2f64.powi(scale))
    }

    fn decimal_exponent(&mut self, start: usize) -> i32 {
        let negative = match self.peek(0) {
            Some(b'-') => {
                self.pos += 1;
                true
            }
            Some(b'+') => {
                self.pos += 1;
                false
            }
            _ => false,
        };
        let src: &'a str = self.src;
        let digits_start = self.pos;
        self.eat_while(|c| c.is_ascii_digit() || c == b'_');
        let digits = &src[digits_start..self.pos];
        if !digits.bytes().any(|c| c.is_ascii_digit()) {
            self.error(
                ErrorKind::InvalidNumber,
                Span::new(start, self.pos),
                "missing digits in floating-point exponent",
            );
            return 0;
        }
        let magnitude = digits
            .bytes()
            .filter(u8::is_ascii_digit)
            .fold(0i32, |acc, c| {
                acc.saturating_mul(10).saturating_add(i32::from(c - b'0'))
            });
        if negative { -magnitude } else { magnitude }
    }

    fn decimal_number(&mut self, start: usize) -> TokenKind {
        let src: &'a str = self.src;
        self.eat_while(|c| c.is_ascii_digit() || c == b'_');
        let digits_end = self.pos;
        if let Some(direction) = match self.peek(0) {
            Some(b'f') => Some(Direction::Forward),
            Some(b'b') => Some(Direction::Backward),
            _ => None,
        } && !self.peek(1).is_some_and(is_suffix_char)
        {
            self.pos += 1;
            let TokenKind::Integer(number) = self.integer_value(start, &src[start..digits_end], 10)
            else {
                return TokenKind::Error;
            };
            return TokenKind::LocalRef { number, direction };
        }
        let fraction =
            self.peek(0) == Some(b'.') && self.peek(1).is_some_and(|c| c.is_ascii_digit());
        let exponent_at = |lexer: &Self, at: usize| {
            matches!(lexer.bytes.get(at), Some(b'e' | b'E'))
                && match lexer.bytes.get(at + 1) {
                    Some(b'+' | b'-') => lexer.bytes.get(at + 2).is_some_and(u8::is_ascii_digit),
                    Some(c) => c.is_ascii_digit(),
                    None => false,
                }
        };
        if fraction || exponent_at(self, self.pos) {
            if fraction {
                self.pos += 1;
                self.eat_while(|c| c.is_ascii_digit() || c == b'_');
            }
            if exponent_at(self, self.pos) {
                self.pos += 2;
                self.eat_while(|c| c.is_ascii_digit() || c == b'_');
            }
            let text: String = src[start..self.pos].chars().filter(|&c| c != '_').collect();
            return match text.parse::<f64>() {
                Ok(value) => TokenKind::Float(value),
                Err(_) => {
                    self.error(
                        ErrorKind::InvalidNumber,
                        Span::new(start, self.pos),
                        "invalid floating-point literal",
                    );
                    TokenKind::Float(0.0)
                }
            };
        }
        let digits = &src[start..digits_end];
        if digits.len() > 1 && digits.starts_with('0') {
            self.pos = start + 1;
            return self.radix_digits(start, 8, "octal");
        }
        self.integer_value(start, digits, 10)
    }
}
