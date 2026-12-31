use std::fmt::{self, Write as _};

use crate::source::SourceMap;
use crate::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The stable, machine-readable class of an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ErrorKind {
    UnknownMnemonic,
    UnknownRegister,
    InvalidOperand,
    WrongOperandCount,
    ImmediateOutOfRange,
    MisalignedOffset,
    BranchOutOfRange,
    UndefinedSymbol,
    DuplicateSymbol,
    ExtensionNotEnabled,
    XlenMismatch,
    UnknownCsr,
    NonConstantExpression,
    InvalidRelocation,
    UnterminatedString,
    InvalidNumber,
    UnknownDirective,
    SyntaxError,
    InvalidDirective,
    InvalidExpression,
    Unsupported,
}

impl ErrorKind {
    pub const ALL: [ErrorKind; 21] = [
        ErrorKind::UnknownMnemonic,
        ErrorKind::UnknownRegister,
        ErrorKind::InvalidOperand,
        ErrorKind::WrongOperandCount,
        ErrorKind::ImmediateOutOfRange,
        ErrorKind::MisalignedOffset,
        ErrorKind::BranchOutOfRange,
        ErrorKind::UndefinedSymbol,
        ErrorKind::DuplicateSymbol,
        ErrorKind::ExtensionNotEnabled,
        ErrorKind::XlenMismatch,
        ErrorKind::UnknownCsr,
        ErrorKind::NonConstantExpression,
        ErrorKind::InvalidRelocation,
        ErrorKind::UnterminatedString,
        ErrorKind::InvalidNumber,
        ErrorKind::UnknownDirective,
        ErrorKind::SyntaxError,
        ErrorKind::InvalidDirective,
        ErrorKind::InvalidExpression,
        ErrorKind::Unsupported,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            ErrorKind::UnknownMnemonic => "unknown-mnemonic",
            ErrorKind::UnknownRegister => "unknown-register",
            ErrorKind::InvalidOperand => "invalid-operand",
            ErrorKind::WrongOperandCount => "wrong-operand-count",
            ErrorKind::ImmediateOutOfRange => "immediate-out-of-range",
            ErrorKind::MisalignedOffset => "misaligned-offset",
            ErrorKind::BranchOutOfRange => "branch-out-of-range",
            ErrorKind::UndefinedSymbol => "undefined-symbol",
            ErrorKind::DuplicateSymbol => "duplicate-symbol",
            ErrorKind::ExtensionNotEnabled => "extension-not-enabled",
            ErrorKind::XlenMismatch => "xlen-mismatch",
            ErrorKind::UnknownCsr => "unknown-csr",
            ErrorKind::NonConstantExpression => "non-constant-expression",
            ErrorKind::InvalidRelocation => "invalid-relocation",
            ErrorKind::UnterminatedString => "unterminated-string",
            ErrorKind::InvalidNumber => "invalid-number",
            ErrorKind::UnknownDirective => "unknown-directive",
            ErrorKind::SyntaxError => "syntax-error",
            ErrorKind::InvalidDirective => "invalid-directive",
            ErrorKind::InvalidExpression => "invalid-expression",
            ErrorKind::Unsupported => "unsupported",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// A secondary annotation attached to a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    /// The primary location. Rendered with `^` carets.
    pub span: Span,
    /// Secondary locations, rendered with `-` underlines and their message.
    pub labels: Vec<Label>,
    pub help: Option<String>,
    /// Set on every error the assembler reports; `None` on warnings and notes.
    pub kind: Option<ErrorKind>,
}

impl Diagnostic {
    pub fn new(severity: Severity, span: Span, message: impl Into<String>) -> Self {
        Self {
            severity,
            message: message.into(),
            span,
            labels: Vec::new(),
            help: None,
            kind: None,
        }
    }

    pub fn error(span: Span, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, span, message)
    }

    pub fn warning(span: Span, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, span, message)
    }

    pub fn note(span: Span, message: impl Into<String>) -> Self {
        Self::new(Severity::Note, span, message)
    }

    pub fn with_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
        });
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn with_kind(mut self, kind: ErrorKind) -> Self {
        self.kind = Some(kind);
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub(crate) fn map_spans(&mut self, f: &impl Fn(Span) -> Span) {
        self.span = f(self.span);
        for label in &mut self.labels {
            label.span = f(label.span);
        }
    }
}

/// An ordered collection of diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.items.push(diagnostic);
    }

    pub fn has_errors(&self) -> bool {
        self.items.iter().any(Diagnostic::is_error)
    }

    pub fn error_count(&self) -> usize {
        self.items.iter().filter(|d| d.is_error()).count()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Diagnostic> {
        self.items.iter()
    }

    pub fn as_slice(&self) -> &[Diagnostic] {
        &self.items
    }

    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.items
    }

    /// Stable sort by primary span start, keeping emission order for ties.
    pub fn sort(&mut self) {
        self.items.sort_by_key(|d| d.span.start);
    }
}

impl Extend<Diagnostic> for Diagnostics {
    fn extend<I: IntoIterator<Item = Diagnostic>>(&mut self, iter: I) {
        self.items.extend(iter);
    }
}

impl FromIterator<Diagnostic> for Diagnostics {
    fn from_iter<I: IntoIterator<Item = Diagnostic>>(iter: I) -> Self {
        Self {
            items: iter.into_iter().collect(),
        }
    }
}

impl IntoIterator for Diagnostics {
    type Item = Diagnostic;
    type IntoIter = std::vec::IntoIter<Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a> IntoIterator for &'a Diagnostics {
    type Item = &'a Diagnostic;
    type IntoIter = std::slice::Iter<'a, Diagnostic>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

/// Renders diagnostics in the rustc style, against one source file.
#[derive(Debug, Clone, Copy)]
pub struct Renderer<'a> {
    source: &'a SourceMap,
    color: bool,
}

const TAB_WIDTH: usize = 4;
const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const GUTTER: &str = "\x1b[1;34m";

struct Annotation<'a> {
    line: usize,
    start_col: usize,
    end_col: usize,
    message: &'a str,
    primary: bool,
}

impl<'a> Renderer<'a> {
    pub fn new(source: &'a SourceMap) -> Self {
        Self {
            source,
            color: false,
        }
    }

    pub fn with_color(mut self, color: bool) -> Self {
        self.color = color;
        self
    }

    pub fn render_all(&self, diagnostics: &Diagnostics) -> String {
        diagnostics.iter().map(|d| self.render(d)).collect()
    }

    /// Renders one diagnostic, ending with a blank line.
    pub fn render(&self, diagnostic: &Diagnostic) -> String {
        let mut annotations = vec![self.annotate(diagnostic.span, "", true)];
        annotations.extend(
            diagnostic
                .labels
                .iter()
                .map(|label| self.annotate(label.span, &label.message, false)),
        );
        let mut lines: Vec<usize> = annotations.iter().map(|a| a.line).collect();
        lines.sort_unstable();
        lines.dedup();

        let width = lines.last().map_or(1, |line| line.to_string().len());
        let pad = " ".repeat(width);
        let start = self.source.position(diagnostic.span.start);
        let mut out = String::new();

        let severity_color = match diagnostic.severity {
            Severity::Error => "\x1b[1;31m",
            Severity::Warning => "\x1b[1;33m",
            Severity::Note => "\x1b[1;36m",
        };
        let _ = writeln!(
            out,
            "{}{}: {}{}",
            self.paint(severity_color, diagnostic.severity.as_str()),
            self.code(BOLD),
            diagnostic.message,
            self.code(RESET)
        );
        let _ = writeln!(
            out,
            "{pad}{} {}:{}:{}",
            self.paint(GUTTER, "-->"),
            self.source.name(),
            start.line,
            start.char_column
        );
        let _ = writeln!(out, "{pad} {}", self.paint(GUTTER, "|"));

        let mut previous = None;
        for &line in &lines {
            if previous.is_some_and(|p: usize| line > p + 1) {
                let _ = writeln!(out, "{}", self.paint(GUTTER, "..."));
            }
            previous = Some(line);
            let text = expand_tabs(self.source.line_text(line));
            let _ = writeln!(
                out,
                "{} {} {}",
                self.paint(GUTTER, &format!("{line:>width$}")),
                self.paint(GUTTER, "|"),
                text
            );
            for annotation in annotations.iter().filter(|a| a.line == line) {
                let (mark, color) = if annotation.primary {
                    ('^', severity_color)
                } else {
                    ('-', GUTTER)
                };
                let underline: String = std::iter::repeat_n(
                    mark,
                    annotation
                        .end_col
                        .saturating_sub(annotation.start_col)
                        .max(1),
                )
                .collect();
                let mut marker = format!(
                    "{}{underline}",
                    " ".repeat(annotation.start_col.saturating_sub(1))
                );
                if !annotation.message.is_empty() {
                    marker.push(' ');
                    marker.push_str(annotation.message);
                }
                let _ = writeln!(
                    out,
                    "{pad} {} {}",
                    self.paint(GUTTER, "|"),
                    self.paint(color, &marker)
                );
            }
        }
        if let Some(help) = &diagnostic.help {
            let _ = writeln!(out, "{pad} {}", self.paint(GUTTER, "|"));
            let _ = writeln!(out, "{pad} {} help: {help}", self.paint(GUTTER, "="));
        }
        out.push('\n');
        out
    }

    fn annotate<'m>(&self, span: Span, message: &'m str, primary: bool) -> Annotation<'m> {
        let line = self.source.position(span.start).line;
        let line_span = self.source.line_span(line);
        let start = self.source.clamp(span.start).min(line_span.end);
        let end = self.source.clamp(span.end).clamp(start, line_span.end);
        let text = self.source.text();
        Annotation {
            line,
            start_col: display_width(&text[line_span.start..start]) + 1,
            end_col: display_width(&text[line_span.start..end]) + 1,
            message,
            primary,
        }
    }

    fn code(&self, code: &'static str) -> &'static str {
        if self.color { code } else { "" }
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color {
            format!("{code}{text}{RESET}")
        } else {
            text.to_owned()
        }
    }
}

fn display_width(text: &str) -> usize {
    text.chars()
        .map(|c| if c == '\t' { TAB_WIDTH } else { 1 })
        .sum()
}

fn expand_tabs(text: &str) -> String {
    text.replace('\t', &" ".repeat(TAB_WIDTH))
}
