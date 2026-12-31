use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use crate::asm::eval::{NoSymbols, eval};
use crate::diagnostic::{Diagnostic, Diagnostics, ErrorKind, Label};
use crate::span::Span;
use crate::syntax::ast::{MapSpans, Statement};
use crate::syntax::lexer::{is_ident_continue, lex};
use crate::syntax::parser::Parser;
use crate::syntax::token::{Token, TokenKind};

/// Nesting limit for macro, `.rept` and `.irp` expansions.
const MAX_EXPANSION_DEPTH: usize = 64;

/// Limit on the total bytes of text all expansions may produce.
const MAX_EXPANSION_BYTES: usize = 4 << 20;

/// Parses `source`, expanding `.macro`, `.rept`, `.irp` and `.irpc`.
pub(crate) fn expand(source: &str) -> (Vec<Statement>, Diagnostics) {
    let mut expander = Expander {
        macros: HashMap::new(),
        counter: 0,
        budget: MAX_EXPANSION_BYTES,
        budget_exhausted: false,
        context: Vec::new(),
        statements: Vec::new(),
        diags: Diagnostics::new(),
    };
    let _ = expander.process(&Fragment::root(source), 0, false);
    expander.diags.sort();
    (expander.statements, expander.diags)
}

/// A run of fragment text and the source span it came from. A verbatim
/// segment is a byte-for-byte copy of its origin; a synthetic one maps
/// every offset to the whole origin.
#[derive(Debug, Clone, Copy)]
struct Segment {
    local: usize,
    len: usize,
    origin: Span,
    verbatim: bool,
}

/// Text to parse plus a map from its byte offsets to original source spans.
/// The segments are sorted, contiguous and never empty.
#[derive(Debug, Clone)]
struct Fragment {
    text: String,
    segments: Vec<Segment>,
}

impl Fragment {
    fn root(source: &str) -> Self {
        Self {
            text: source.to_owned(),
            segments: vec![Segment {
                local: 0,
                len: source.len(),
                origin: Span::new(0, source.len()),
                verbatim: true,
            }],
        }
    }

    fn slice(&self, range: Range<usize>) -> Self {
        let anchor = self.map(Span::new(range.start, range.end));
        let mut builder = Builder::default();
        builder.push_slice(self, range);
        builder.finish(anchor)
    }

    fn map_point(&self, offset: usize, end: bool) -> usize {
        let index = if end {
            self.segments.partition_point(|s| s.local < offset)
        } else {
            self.segments.partition_point(|s| s.local <= offset)
        };
        let segment = self.segments[index.saturating_sub(1)];
        match (segment.verbatim, end) {
            (true, _) => {
                segment.origin.start + offset.saturating_sub(segment.local).min(segment.len)
            }
            (false, false) => segment.origin.start,
            (false, true) => segment.origin.end,
        }
    }

    /// Maps a span of this fragment's text to the original source.
    fn map(&self, span: Span) -> Span {
        let start = self.map_point(span.start, false);
        let end = if span.is_empty() {
            start
        } else {
            self.map_point(span.end, true)
        };
        Span::new(start, end.max(start))
    }
}

#[derive(Debug, Default)]
struct Builder {
    text: String,
    segments: Vec<Segment>,
}

impl Builder {
    fn push_slice(&mut self, from: &Fragment, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        let first = from
            .segments
            .partition_point(|s| s.local + s.len <= range.start);
        for segment in from.segments[first..]
            .iter()
            .take_while(|s| s.local < range.end)
        {
            let a = range.start.max(segment.local);
            let b = range.end.min(segment.local + segment.len);
            if a >= b {
                continue;
            }
            let origin = if segment.verbatim {
                let offset = segment.origin.start + (a - segment.local);
                Span::new(offset, offset + (b - a))
            } else {
                segment.origin
            };
            self.segments.push(Segment {
                local: self.text.len() + (a - range.start),
                len: b - a,
                origin,
                verbatim: segment.verbatim,
            });
        }
        self.text.push_str(&from.text[range]);
    }

    fn push_fragment(&mut self, from: &Fragment) {
        self.push_slice(from, 0..from.text.len());
    }

    fn push_synthetic(&mut self, text: &str, origin: Span) {
        if text.is_empty() {
            return;
        }
        self.segments.push(Segment {
            local: self.text.len(),
            len: text.len(),
            origin,
            verbatim: false,
        });
        self.text.push_str(text);
    }

    fn finish(mut self, anchor: Span) -> Fragment {
        if self.segments.is_empty() {
            self.segments.push(Segment {
                local: 0,
                len: 0,
                origin: anchor,
                verbatim: false,
            });
        }
        Fragment {
            text: self.text,
            segments: self.segments,
        }
    }
}

#[derive(Debug)]
struct Param {
    name: String,
    default: Option<Fragment>,
    required: bool,
    vararg: bool,
}

#[derive(Debug)]
struct Macro {
    params: Vec<Param>,
    body: Fragment,
    definition: Span,
}

struct RawArg {
    keyword: Option<(String, Span)>,
    value: Range<usize>,
    span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continue,
    ExitMacro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Repeat {
    Rept,
    Irp,
    Irpc,
}

impl Repeat {
    fn directive(self) -> &'static str {
        match self {
            Repeat::Rept => ".rept",
            Repeat::Irp => ".irp",
            Repeat::Irpc => ".irpc",
        }
    }
}

const REPEAT_OPENERS: &[&str] = &[".rept", ".irp", ".irpc"];
const MACRO_OPENERS: &[&str] = &[".macro"];

struct Expander {
    macros: HashMap<String, Rc<Macro>>,
    counter: u64,
    budget: usize,
    budget_exhausted: bool,
    /// Enclosing expansions, outermost first: label text and call-site span.
    context: Vec<(String, Span)>,
    statements: Vec<Statement>,
    diags: Diagnostics,
}

impl Expander {
    fn emit_statement(&mut self, fragment: &Fragment, mut statement: Statement) {
        statement.map_spans(&|span| fragment.map(span));
        self.statements.push(statement);
    }

    fn emit_diag(&mut self, fragment: &Fragment, mut diagnostic: Diagnostic) {
        diagnostic.map_spans(&|span| fragment.map(span));
        self.emit_original(diagnostic);
    }

    /// Records a diagnostic whose spans are already in source coordinates.
    fn emit_original(&mut self, mut diagnostic: Diagnostic) {
        diagnostic
            .labels
            .extend(self.context.iter().rev().map(|(message, span)| Label {
                span: *span,
                message: message.clone(),
            }));
        self.diags.push(diagnostic);
    }

    fn process(&mut self, fragment: &Fragment, depth: usize, in_macro: bool) -> Flow {
        let (tokens, lex_diags) = lex(&fragment.text);
        let mut parser = Parser::new(&fragment.text, &tokens);
        let mut bodies: Vec<Range<usize>> = Vec::new();
        let mut flow = Flow::Continue;
        loop {
            parser.skip_separators();
            if parser.at_eof() {
                break;
            }
            let mut labels = Vec::new();
            parser.parse_labels(&mut labels);
            for label in labels {
                self.emit_statement(fragment, label);
            }
            if parser.at_separator() {
                continue;
            }
            let head = parser.head().unwrap_or_default();
            let directive = head.to_ascii_lowercase();
            let step = match directive.as_str() {
                ".macro" => {
                    self.define(&mut parser, fragment, &mut bodies);
                    Flow::Continue
                }
                ".rept" => self.repeat(
                    &mut parser,
                    fragment,
                    depth,
                    in_macro,
                    Repeat::Rept,
                    &mut bodies,
                ),
                ".irp" => self.repeat(
                    &mut parser,
                    fragment,
                    depth,
                    in_macro,
                    Repeat::Irp,
                    &mut bodies,
                ),
                ".irpc" => self.repeat(
                    &mut parser,
                    fragment,
                    depth,
                    in_macro,
                    Repeat::Irpc,
                    &mut bodies,
                ),
                ".endm" | ".endr" => {
                    let token = parser.bump();
                    let opener = if directive == ".endm" {
                        ".macro"
                    } else {
                        ".rept`, `.irp` or `.irpc"
                    };
                    parser.diags.push(directive_error(
                        token.span,
                        format!("`{directive}` without a matching `{opener}`"),
                    ));
                    parser.recover();
                    Flow::Continue
                }
                ".exitm" if in_macro => Flow::ExitMacro,
                ".exitm" => {
                    let token = parser.bump();
                    parser
                        .diags
                        .push(directive_error(token.span, "`.exitm` outside of a macro"));
                    parser.recover();
                    Flow::Continue
                }
                ".purgem" => {
                    self.purge(&mut parser);
                    Flow::Continue
                }
                _ if self.macros.contains_key(head) && parser.peek(1).kind != TokenKind::Eq => {
                    self.invoke(&mut parser, fragment, depth);
                    Flow::Continue
                }
                _ => {
                    if let Some(statement) = parser.parse_statement() {
                        self.emit_statement(fragment, statement);
                    }
                    Flow::Continue
                }
            };
            if step == Flow::ExitMacro {
                flow = Flow::ExitMacro;
                break;
            }
        }
        let parse_diags = std::mem::take(&mut parser.diags);
        for diagnostic in parse_diags {
            self.emit_diag(fragment, diagnostic);
        }
        for diagnostic in lex_diags {
            if !bodies
                .iter()
                .any(|body| body.contains(&diagnostic.span.start))
            {
                self.emit_diag(fragment, diagnostic);
            }
        }
        flow
    }

    /// Consumes tokens up to and including the line holding the matching
    /// closing directive. Returns the body's byte range, or `None` when
    /// the input ends first.
    fn capture_body(
        &mut self,
        parser: &mut Parser<'_>,
        opener: Token,
        openers: &[&str],
        closer: &str,
        bodies: &mut Vec<Range<usize>>,
    ) -> Option<Range<usize>> {
        if !parser.at_separator() && parser.expect_end().is_err() {
            parser.recover();
        }
        let body_start = parser.peek(0).span.end;
        let mut nesting = 0usize;
        let mut at_start = true;
        loop {
            let token = parser.peek(0);
            match token.kind {
                TokenKind::Eof => {
                    let opener_name = parser.text_of(opener).to_owned();
                    parser.diags.push(
                        directive_error(opener.span, format!("`{opener_name}` is never closed"))
                            .with_help(format!("add `{closer}` after the body")),
                    );
                    bodies.push(body_start.min(token.span.start)..token.span.start);
                    return None;
                }
                TokenKind::Newline | TokenKind::Semicolon => at_start = true,
                TokenKind::Ident | TokenKind::Integer(_)
                    if at_start && parser.peek(1).kind == TokenKind::Colon =>
                {
                    let _ = parser.bump();
                }
                TokenKind::Ident if at_start => {
                    at_start = false;
                    let name = parser.text_of(token).to_ascii_lowercase();
                    if openers.contains(&name.as_str()) {
                        nesting += 1;
                    } else if name == closer {
                        if nesting == 0 {
                            let _ = parser.bump();
                            if !parser.at_separator() {
                                let _ = parser.expect_end();
                                parser.recover();
                            }
                            let range = body_start..token.span.start;
                            bodies.push(range.clone());
                            return Some(range);
                        }
                        nesting -= 1;
                    }
                }
                _ => at_start = false,
            }
            let _ = parser.bump();
        }
    }

    fn define(
        &mut self,
        parser: &mut Parser<'_>,
        fragment: &Fragment,
        bodies: &mut Vec<Range<usize>>,
    ) {
        let opener = parser.bump();
        let header = self.macro_header(parser, fragment);
        let Some(body) = self.capture_body(parser, opener, MACRO_OPENERS, ".endm", bodies) else {
            return;
        };
        let Some((name, name_span, params)) = header else {
            return;
        };
        let definition = fragment.map(name_span);
        if let Some(previous) = self.macros.get(&name) {
            let diagnostic =
                directive_error(definition, format!("macro `{name}` is already defined"))
                    .with_label(previous.definition, "previous definition here");
            self.emit_original(diagnostic);
            return;
        }
        let _ = self.macros.insert(
            name,
            Rc::new(Macro {
                params,
                body: fragment.slice(body),
                definition,
            }),
        );
    }

    /// Parses `name [param[:req|:vararg][=default]][,] ...` up to the end
    /// of the `.macro` line.
    fn macro_header(
        &mut self,
        parser: &mut Parser<'_>,
        fragment: &Fragment,
    ) -> Option<(String, Span, Vec<Param>)> {
        let Some(name) = parser.head() else {
            let _ = parser.unexpected("a macro name after `.macro`");
            parser.recover();
            return None;
        };
        let name_span = parser.bump().span;
        let mut params: Vec<Param> = Vec::new();
        if parser.at(TokenKind::Comma) {
            let _ = parser.bump();
        }
        while !parser.at_separator() {
            let Some(param) = parser.head() else {
                let _ = parser.unexpected("a parameter name");
                parser.recover();
                return None;
            };
            let param_token = parser.bump();
            let mut required = false;
            let mut vararg = false;
            if parser.at(TokenKind::Colon) {
                let _ = parser.bump();
                match parser.head() {
                    Some("req") => required = true,
                    Some("vararg") => vararg = true,
                    _ => {
                        let _ = parser.unexpected("`req` or `vararg`");
                        parser.recover();
                        return None;
                    }
                }
                let _ = parser.bump();
            }
            let mut default = None;
            if parser.at(TokenKind::Eq) {
                let _ = parser.bump();
                let start = parser.peek(0).span.start;
                let mut end = start;
                while !parser.at_separator() && !parser.at(TokenKind::Comma) {
                    end = parser.bump().span.end;
                }
                default = Some(fragment.slice(start..end));
            }
            if params.iter().any(|p| p.name == param) {
                parser.diags.push(directive_error(
                    param_token.span,
                    format!("duplicate parameter `{param}` in macro `{name}`"),
                ));
            }
            params.push(Param {
                name: param.to_owned(),
                default,
                required,
                vararg,
            });
            if parser.at(TokenKind::Comma) {
                let _ = parser.bump();
            }
        }
        Some((name.to_owned(), name_span, params))
    }

    fn purge(&mut self, parser: &mut Parser<'_>) {
        let _ = parser.bump();
        match parser.head() {
            Some(name) => {
                let token = parser.bump();
                if self.macros.remove(name).is_none() {
                    parser.diags.push(directive_error(
                        token.span,
                        format!("macro `{name}` is not defined"),
                    ));
                }
                if parser.expect_end().is_err() {
                    parser.recover();
                }
            }
            None => {
                let _ = parser.unexpected("a macro name after `.purgem`");
                parser.recover();
            }
        }
    }

    /// Splits the rest of the statement at top-level commas.
    fn raw_args(parser: &mut Parser<'_>) -> Vec<RawArg> {
        let mut args = Vec::new();
        if parser.at_separator() {
            return args;
        }
        loop {
            let first = parser.peek(0);
            let keyword = (first.kind == TokenKind::Ident && parser.peek(1).kind == TokenKind::Eq)
                .then(|| {
                    let _ = parser.bump();
                    let _ = parser.bump();
                    (parser.text_of(first).to_owned(), first.span)
                });
            let start = parser.peek(0).span.start;
            let mut end = start;
            let mut parens = 0usize;
            while !parser.at_separator() && !(parens == 0 && parser.at(TokenKind::Comma)) {
                let token = parser.bump();
                match token.kind {
                    TokenKind::LParen => parens += 1,
                    TokenKind::RParen => parens = parens.saturating_sub(1),
                    _ => {}
                }
                end = token.span.end;
            }
            args.push(RawArg {
                keyword,
                value: start..end,
                span: Span::new(first.span.start.min(start), end),
            });
            if parser.at(TokenKind::Comma) {
                let _ = parser.bump();
            } else {
                return args;
            }
        }
    }

    fn reserve(&mut self, bytes: usize, span: Span, parser: &mut Parser<'_>) -> bool {
        if bytes <= self.budget {
            self.budget -= bytes;
            return true;
        }
        if !self.budget_exhausted {
            self.budget_exhausted = true;
            parser.diags.push(directive_error(
                span,
                format!("expansion exceeds the limit of {MAX_EXPANSION_BYTES} bytes"),
            ));
        }
        false
    }

    fn too_deep(&mut self, depth: usize, span: Span, parser: &mut Parser<'_>) -> bool {
        if depth < MAX_EXPANSION_DEPTH {
            return false;
        }
        parser.diags.push(
            directive_error(
                span,
                format!("expansion nested too deeply (limit {MAX_EXPANSION_DEPTH})"),
            )
            .with_help("a macro probably invokes itself without a terminating condition"),
        );
        true
    }

    fn invoke(&mut self, parser: &mut Parser<'_>, fragment: &Fragment, depth: usize) {
        let name_token = parser.bump();
        let name = parser.text_of(name_token).to_owned();
        let Some(definition) = self.macros.get(&name).cloned() else {
            return;
        };
        let args = Self::raw_args(parser);
        let call = Span::new(
            name_token.span.start,
            parser.prev_end.max(name_token.span.end),
        );
        let Some(values) = self.bind(&name, &definition, &args, fragment, call, parser) else {
            return;
        };
        if self.too_deep(depth, call, parser) {
            return;
        }
        let bindings: Vec<(&str, &Fragment)> = definition
            .params
            .iter()
            .map(|p| p.name.as_str())
            .zip(values.iter())
            .collect();
        let mut builder = Builder::default();
        substitute(&definition.body, &bindings, self.counter, &mut builder);
        self.counter += 1;
        if !self.reserve(builder.text.len(), call, parser) {
            return;
        }
        let expansion = builder.finish(fragment.map(call));
        self.context.push((
            format!("in expansion of macro `{name}`"),
            fragment.map(call),
        ));
        let _ = self.process(&expansion, depth + 1, true);
        let _ = self.context.pop();
    }

    /// Matches call-site arguments to parameters, reporting mismatches.
    fn bind(
        &mut self,
        name: &str,
        definition: &Macro,
        args: &[RawArg],
        fragment: &Fragment,
        call: Span,
        parser: &mut Parser<'_>,
    ) -> Option<Vec<Fragment>> {
        let params = &definition.params;
        let mut values: Vec<Option<Fragment>> = vec![None; params.len()];
        let mut ok = true;
        let mut next = 0;
        for (index, arg) in args.iter().enumerate() {
            let slot = match &arg.keyword {
                Some((keyword, span)) => match params.iter().position(|p| &p.name == keyword) {
                    Some(slot) => slot,
                    None => {
                        parser.diags.push(directive_error(
                            *span,
                            format!("macro `{name}` has no parameter named `{keyword}`"),
                        ));
                        ok = false;
                        continue;
                    }
                },
                None if next < params.len() && params[next].vararg => {
                    let mut builder = Builder::default();
                    for (i, rest) in args[index..].iter().enumerate() {
                        if i > 0 {
                            builder.push_synthetic(", ", call);
                        }
                        builder.push_slice(fragment, rest.value.clone());
                    }
                    values[next] = Some(builder.finish(fragment.map(arg.span)));
                    break;
                }
                None if next < params.len() => {
                    next += 1;
                    next - 1
                }
                None => {
                    parser.diags.push(directive_error(
                        arg.span,
                        format!(
                            "too many arguments to macro `{name}` (expected {}, found {})",
                            params.len(),
                            args.len()
                        ),
                    ));
                    ok = false;
                    break;
                }
            };
            if !arg.value.is_empty() {
                values[slot] = Some(fragment.slice(arg.value.clone()));
            }
            next = next.max(slot + 1);
        }
        let mut bound = Vec::with_capacity(params.len());
        for (param, value) in params.iter().zip(values) {
            match value.or_else(|| param.default.clone()) {
                Some(value) => bound.push(value),
                None if param.required => {
                    parser.diags.push(directive_error(
                        call,
                        format!(
                            "missing value for required parameter `{}` of macro `{name}`",
                            param.name
                        ),
                    ));
                    ok = false;
                }
                None => bound.push(Builder::default().finish(fragment.map(call))),
            }
        }
        ok.then_some(bound)
    }

    fn repeat(
        &mut self,
        parser: &mut Parser<'_>,
        fragment: &Fragment,
        depth: usize,
        in_macro: bool,
        kind: Repeat,
        bodies: &mut Vec<Range<usize>>,
    ) -> Flow {
        let opener = parser.bump();
        let iterations = match kind {
            Repeat::Rept => self.rept_count(parser),
            Repeat::Irp | Repeat::Irpc => self.irp_values(parser, fragment, kind, opener.span),
        };
        let Some(body) = self.capture_body(parser, opener, REPEAT_OPENERS, ".endr", bodies) else {
            return Flow::Continue;
        };
        let Some(iterations) = iterations else {
            return Flow::Continue;
        };
        let call = Span::new(opener.span.start, opener.span.end);
        if iterations.count == 0 || body.is_empty() || self.too_deep(depth, call, parser) {
            return Flow::Continue;
        }
        let body = fragment.slice(body);
        let estimate = body.text.len().saturating_mul(iterations.count);
        if !self.reserve(estimate, call, parser) {
            return Flow::Continue;
        }
        let mut builder = Builder::default();
        for i in 0..iterations.count {
            let value = iterations.values.get(i);
            let bindings: Vec<(&str, &Fragment)> =
                iterations.param.as_deref().zip(value).into_iter().collect();
            substitute(&body, &bindings, self.counter, &mut builder);
        }
        if builder.text.len() > estimate
            && !self.reserve(builder.text.len() - estimate, call, parser)
        {
            return Flow::Continue;
        }
        let expansion = builder.finish(fragment.map(call));
        self.context.push((
            format!("in expansion of `{}`", kind.directive()),
            fragment.map(call),
        ));
        let flow = self.process(&expansion, depth + 1, in_macro);
        let _ = self.context.pop();
        flow
    }

    fn rept_count(&mut self, parser: &mut Parser<'_>) -> Option<Iterations> {
        let expr = match parser.parse_expr() {
            Ok(expr) => expr,
            Err(_) => {
                parser.recover();
                return None;
            }
        };
        match eval(&expr, &NoSymbols) {
            Ok(count) if count >= 0 => Some(Iterations {
                count: usize::try_from(count).unwrap_or(usize::MAX),
                param: None,
                values: Vec::new(),
            }),
            Ok(count) => {
                parser.diags.push(directive_error(
                    expr.span,
                    format!("`.rept` count must not be negative (found {count})"),
                ));
                None
            }
            Err(error) if error.kind == Some(ErrorKind::NonConstantExpression) => {
                parser.diags.push(
                    directive_error(expr.span, "`.rept` count must be a constant expression")
                        .with_help("`.rept` is expanded before symbols are defined; use literals and operators only"),
                );
                None
            }
            Err(error) => {
                parser.diags.push(error);
                None
            }
        }
    }

    fn irp_values(
        &mut self,
        parser: &mut Parser<'_>,
        fragment: &Fragment,
        kind: Repeat,
        directive: Span,
    ) -> Option<Iterations> {
        let Some(param) = parser.head() else {
            let _ = parser.unexpected(&format!("a parameter name after `{}`", kind.directive()));
            parser.recover();
            return None;
        };
        let _ = parser.bump();
        if parser.at(TokenKind::Comma) {
            let _ = parser.bump();
        }
        let args = Self::raw_args(parser);
        let values: Vec<Fragment> = match kind {
            Repeat::Irpc => args
                .iter()
                .flat_map(|arg| {
                    let text = &fragment.text[arg.value.clone()];
                    text.char_indices()
                        .map(|(i, c)| {
                            let start = arg.value.start + i;
                            fragment.slice(start..start + c.len_utf8())
                        })
                        .collect::<Vec<_>>()
                })
                .collect(),
            _ => args
                .iter()
                .map(|arg| fragment.slice(arg.value.clone()))
                .collect(),
        };
        let count = values.len().max(1);
        let mut values = values;
        if values.is_empty() {
            values.push(Builder::default().finish(fragment.map(directive)));
        }
        Some(Iterations {
            count,
            param: Some(param.to_owned()),
            values,
        })
    }
}

struct Iterations {
    count: usize,
    param: Option<String>,
    values: Vec<Fragment>,
}

/// Copies `body` into `out`, replacing `\param` with its value, `\@` with
/// `counter` and `\()` with nothing.
fn substitute(body: &Fragment, bindings: &[(&str, &Fragment)], counter: u64, out: &mut Builder) {
    let text = body.text.as_str();
    let bytes = text.as_bytes();
    let mut copied = 0;
    let mut i = 0;
    while let Some(offset) = text[i..].find('\\') {
        let at = i + offset;
        if bytes.get(at + 1) == Some(&b'@') {
            out.push_slice(body, copied..at);
            out.push_synthetic(&counter.to_string(), body.map(Span::new(at, at + 2)));
            copied = at + 2;
            i = copied;
            continue;
        }
        if text[at + 1..].starts_with("()") {
            out.push_slice(body, copied..at);
            copied = at + 3;
            i = copied;
            continue;
        }
        let name_end = at
            + 1
            + bytes[at + 1..]
                .iter()
                .take_while(|&&c| is_ident_continue(c))
                .count();
        let name = &text[at + 1..name_end];
        match bindings.iter().find(|(param, _)| *param == name) {
            Some((_, value)) if !name.is_empty() => {
                out.push_slice(body, copied..at);
                out.push_fragment(value);
                copied = name_end;
                i = copied;
            }
            _ => i = (at + 1 + usize::from(bytes.get(at + 1) == Some(&b'\\'))).min(text.len()),
        }
    }
    out.push_slice(body, copied..text.len());
}

fn directive_error(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic::error(span, message).with_kind(ErrorKind::InvalidDirective)
}
