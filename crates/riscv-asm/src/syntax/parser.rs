use crate::diagnostic::{Diagnostic, Diagnostics, ErrorKind};
use crate::span::Span;
use crate::syntax::ast::{
    BinaryOp, DirectiveArg, DirectiveArgKind, Expr, ExprKind, Ident, MAX_EXPR_DEPTH, Operand,
    Statement, StatementKind, UnaryOp,
};
use crate::syntax::lexer::unescape;
use crate::syntax::token::{ModifierKind, Token, TokenKind};

/// Directives whose arguments may be separated by whitespace instead of commas.
const JUXTAPOSED_ARG_DIRECTIVES: &[&str] = &[".file", ".loc", ".insn"];

/// Upper bound on operands, parenthesized groups, unary operators and
/// modifiers in one expression, which bounds the size of its tree. Its depth
/// is bounded separately by [`MAX_EXPR_DEPTH`].
const MAX_EXPR_TERMS: usize = 1000;

/// An expression with its [`Expr::depth`].
type Tree = (Expr, usize);

/// Marker for "a diagnostic has been recorded", the caller recovers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reported;

pub(crate) type PResult<T> = Result<T, Reported>;

pub(crate) struct Parser<'a> {
    pub(crate) text: &'a str,
    pub(crate) tokens: &'a [Token],
    pub(crate) pos: usize,
    pub(crate) diags: Diagnostics,
    pub(crate) prev_end: usize,
    expr_terms: usize,
    /// Active [`Parser::prefix`] calls. It bounds this parser's recursion,
    /// which parentheses deepen without deepening the tree.
    expr_nesting: usize,
}

impl<'a> Parser<'a> {
    /// `tokens` must end with [`TokenKind::Eof`], as [`crate::syntax::lexer::lex`]
    /// guarantees.
    pub(crate) fn new(text: &'a str, tokens: &'a [Token]) -> Self {
        Self {
            text,
            tokens,
            pos: 0,
            diags: Diagnostics::new(),
            prev_end: 0,
            expr_terms: 0,
            expr_nesting: 0,
        }
    }

    pub(crate) fn peek(&self, ahead: usize) -> Token {
        let last = self.tokens.len().saturating_sub(1);
        self.tokens
            .get((self.pos + ahead).min(last))
            .copied()
            .unwrap_or(Token {
                kind: TokenKind::Eof,
                span: Span::empty(self.text.len()),
            })
    }

    pub(crate) fn bump(&mut self) -> Token {
        let token = self.peek(0);
        if token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        self.prev_end = token.span.end;
        token
    }

    pub(crate) fn text_of(&self, token: Token) -> &'a str {
        &self.text[token.span.range()]
    }

    fn describe(&self, token: Token) -> String {
        token.describe(self.text)
    }

    pub(crate) fn at(&self, kind: TokenKind) -> bool {
        self.peek(0).kind == kind
    }

    pub(crate) fn at_separator(&self) -> bool {
        self.peek(0).kind.is_separator()
    }

    pub(crate) fn at_eof(&self) -> bool {
        self.at(TokenKind::Eof)
    }

    pub(crate) fn skip_separators(&mut self) {
        while matches!(self.peek(0).kind, TokenKind::Newline | TokenKind::Semicolon) {
            let _ = self.bump();
        }
    }

    /// Skips the rest of the current statement, leaving the separator.
    pub(crate) fn recover(&mut self) {
        while !self.at_separator() {
            let _ = self.bump();
        }
    }

    fn error(&mut self, mut diagnostic: Diagnostic) -> Reported {
        let _ = diagnostic.kind.get_or_insert(ErrorKind::SyntaxError);
        self.diags.push(diagnostic);
        Reported
    }

    pub(crate) fn unexpected(&mut self, expected: &str) -> Reported {
        let token = self.peek(0);
        if token.kind == TokenKind::Error {
            return Reported;
        }
        let message = format!("expected {expected}, found {}", self.describe(token));
        self.error(Diagnostic::error(token.span, message))
    }

    /// The text of the identifier starting the statement, if any.
    pub(crate) fn head(&self) -> Option<&'a str> {
        let token = self.peek(0);
        (token.kind == TokenKind::Ident).then(|| self.text_of(token))
    }

    pub(crate) fn expect_end(&mut self) -> PResult<()> {
        if self.at_separator() {
            Ok(())
        } else {
            Err(self.unexpected("end of line"))
        }
    }

    /// Parses leading `name:` and `1:` labels.
    pub(crate) fn parse_labels(&mut self, out: &mut Vec<Statement>) {
        loop {
            let token = self.peek(0);
            if self.peek(1).kind != TokenKind::Colon {
                return;
            }
            let kind = match token.kind {
                TokenKind::Ident => StatementKind::Label(Ident {
                    name: self.text_of(token).to_owned(),
                    span: token.span,
                }),
                TokenKind::Integer(number)
                    if self
                        .text_of(token)
                        .starts_with(|c: char| c.is_ascii_digit()) =>
                {
                    StatementKind::NumericLabel { number }
                }
                _ => return,
            };
            let _ = self.bump();
            let colon = self.bump();
            out.push(Statement {
                kind,
                span: token.span.to(colon.span),
            });
        }
    }

    /// Parses one instruction, directive or assignment. On error, records a
    /// diagnostic, skips to the end of the statement and returns `None`.
    pub(crate) fn parse_statement(&mut self) -> Option<Statement> {
        match self.statement() {
            Ok(statement) => Some(statement),
            Err(Reported) => {
                self.recover();
                None
            }
        }
    }

    fn statement(&mut self) -> PResult<Statement> {
        let first = self.peek(0);
        match first.kind {
            TokenKind::Ident if self.peek(1).kind == TokenKind::Eq => self.assignment(),
            TokenKind::Ident if self.text_of(first).starts_with('.') => self.directive(),
            TokenKind::Ident => self.instruction(),
            TokenKind::Backslash => Err(self.error(
                Diagnostic::error(first.span, "unexpected `\\` outside of a macro body")
                    .with_help("`\\name` substitutes a parameter only inside `.macro` ... `.endm`"),
            )),
            _ => Err(self.unexpected("an instruction, directive or label")),
        }
    }

    fn ident(&mut self) -> Ident {
        let token = self.bump();
        Ident {
            name: self.text_of(token).to_owned(),
            span: token.span,
        }
    }

    fn assignment(&mut self) -> PResult<Statement> {
        let symbol = self.ident();
        let eq = self.bump();
        let value = self.parse_expr()?;
        self.expect_end()?;
        let span = symbol.span.to(value.span);
        let args = vec![
            self.expr_arg(Expr {
                kind: ExprKind::Symbol(symbol.name.clone()),
                span: symbol.span,
            }),
            self.expr_arg(value),
        ];
        Ok(Statement {
            kind: StatementKind::Directive {
                name: Ident {
                    name: ".set".to_owned(),
                    span: eq.span,
                },
                args,
            },
            span,
        })
    }

    fn instruction(&mut self) -> PResult<Statement> {
        let mnemonic = self.ident();
        let mut operands = Vec::new();
        if !self.at_separator() {
            loop {
                operands.push(self.operand()?);
                if self.at(TokenKind::Comma) {
                    let _ = self.bump();
                } else if self.at_separator() {
                    break;
                } else {
                    return Err(self.unexpected("`,` or end of line"));
                }
            }
        }
        let span = Span::new(mnemonic.span.start, self.prev_end);
        Ok(Statement {
            kind: StatementKind::Instruction { mnemonic, operands },
            span,
        })
    }

    fn operand(&mut self) -> PResult<Operand> {
        let start = self.peek(0).span.start;
        if self.at(TokenKind::LParen)
            && self.peek(1).kind == TokenKind::Ident
            && self.peek(2).kind == TokenKind::RParen
            && matches!(
                self.peek(3).kind,
                TokenKind::Comma | TokenKind::Newline | TokenKind::Semicolon | TokenKind::Eof
            )
        {
            let _ = self.bump();
            let base = self.ident();
            let close = self.bump();
            return Ok(Operand::Memory {
                offset: None,
                base,
                span: Span::new(start, close.span.end),
            });
        }
        if self.at_separator() || self.at(TokenKind::Comma) {
            return Err(self.unexpected("an operand"));
        }
        let offset = self.parse_expr()?;
        if !self.at(TokenKind::LParen) {
            return Ok(Operand::Expr(offset));
        }
        let open = self.bump();
        if !self.at(TokenKind::Ident) {
            return Err(self.unexpected("a base register"));
        }
        let base = self.ident();
        let close = self.expect_close(open)?;
        Ok(Operand::Memory {
            offset: Some(offset),
            base,
            span: Span::new(start, close.span.end),
        })
    }

    fn expect_close(&mut self, open: Token) -> PResult<Token> {
        if self.at(TokenKind::RParen) {
            return Ok(self.bump());
        }
        let token = self.peek(0);
        if token.kind == TokenKind::Error {
            return Err(Reported);
        }
        let message = format!("expected `)`, found {}", self.describe(token));
        Err(self
            .error(Diagnostic::error(token.span, message).with_label(open.span, "unclosed `(`")))
    }

    fn directive(&mut self) -> PResult<Statement> {
        let name = self.ident();
        let juxtaposed = JUXTAPOSED_ARG_DIRECTIVES
            .iter()
            .any(|d| d.eq_ignore_ascii_case(&name.name));
        let args = self.directive_args(juxtaposed)?;
        let span = Span::new(name.span.start, self.prev_end.max(name.span.end));
        Ok(Statement {
            kind: StatementKind::Directive { name, args },
            span,
        })
    }

    /// Parses a comma-separated list of directive arguments up to the end
    /// of the statement.
    pub(crate) fn directive_args(&mut self, juxtaposed: bool) -> PResult<Vec<DirectiveArg>> {
        let mut args = Vec::new();
        if self.at_separator() {
            return Ok(args);
        }
        loop {
            if self.at(TokenKind::Comma) || self.at_separator() {
                let at = self.peek(0).span.start;
                args.push(DirectiveArg {
                    kind: DirectiveArgKind::Empty,
                    span: Span::empty(at),
                    text: String::new(),
                });
            } else {
                let arg = self.directive_arg()?;
                args.push(arg);
            }
            if self.at(TokenKind::Comma) {
                let _ = self.bump();
            } else if self.at_separator() {
                return Ok(args);
            } else if !juxtaposed {
                return Err(self.unexpected("`,` or end of line"));
            }
        }
    }

    fn directive_arg(&mut self) -> PResult<DirectiveArg> {
        let token = self.peek(0);
        let kind = match token.kind {
            TokenKind::String => {
                let _ = self.bump();
                let raw = self.text_of(token);
                DirectiveArgKind::String(unescape(&raw[1..raw.len() - 1]))
            }
            TokenKind::At | TokenKind::Percent if self.peek(1).kind == TokenKind::Ident => {
                let _ = self.bump();
                DirectiveArgKind::Type(self.ident())
            }
            _ => DirectiveArgKind::Expr(self.parse_expr()?),
        };
        let span = Span::new(token.span.start, self.prev_end);
        Ok(DirectiveArg {
            kind,
            span,
            text: self.text[span.range()].to_owned(),
        })
    }

    fn expr_arg(&self, expr: Expr) -> DirectiveArg {
        DirectiveArg {
            span: expr.span,
            text: self.text[expr.span.range()].to_owned(),
            kind: DirectiveArgKind::Expr(expr),
        }
    }

    /// Parses an expression no deeper than [`MAX_EXPR_DEPTH`].
    pub(crate) fn parse_expr(&mut self) -> PResult<Expr> {
        self.expr_terms = 0;
        self.expr_nesting = 0;
        Ok(self.expr_bp(0)?.0)
    }

    /// Builds an inner node whose deepest child has depth `child_depth`,
    /// reporting at `at` when it would exceed [`MAX_EXPR_DEPTH`].
    fn node(&mut self, kind: ExprKind, span: Span, child_depth: usize, at: Span) -> PResult<Tree> {
        let depth = child_depth + 1;
        if depth > MAX_EXPR_DEPTH {
            return Err(self.too_deep(at));
        }
        Ok((Expr { kind, span }, depth))
    }

    fn too_deep(&mut self, at: Span) -> Reported {
        self.error(
            Diagnostic::error(
                at,
                format!("expression is nested too deeply (limit {MAX_EXPR_DEPTH})"),
            )
            .with_kind(ErrorKind::InvalidExpression),
        )
    }

    fn expr_bp(&mut self, min_precedence: u8) -> PResult<Tree> {
        let (mut lhs, mut lhs_depth) = self.prefix()?;
        while let Some(op) = binary_op(self.peek(0).kind) {
            let precedence = op.precedence();
            if precedence < min_precedence {
                break;
            }
            let operator = self.bump();
            let (rhs, rhs_depth) = self.expr_bp(precedence + 1)?;
            let span = lhs.span.to(rhs.span);
            let kind = ExprKind::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
            (lhs, lhs_depth) = self.node(kind, span, lhs_depth.max(rhs_depth), operator.span)?;
        }
        Ok((lhs, lhs_depth))
    }

    fn prefix(&mut self) -> PResult<Tree> {
        if self.expr_nesting >= MAX_EXPR_DEPTH {
            let span = self.peek(0).span;
            return Err(self.too_deep(span));
        }
        self.expr_nesting += 1;
        let result = self.prefix_inner();
        self.expr_nesting -= 1;
        result
    }

    fn prefix_inner(&mut self) -> PResult<Tree> {
        self.expr_terms += 1;
        let token = self.peek(0);
        if self.expr_terms > MAX_EXPR_TERMS {
            return Err(self.too_complex(token.span));
        }
        if let Some(kind) = self.leaf(token) {
            let _ = self.bump();
            let span = token.span;
            return Ok((Expr { kind, span }, 1));
        }
        let unary = match token.kind {
            TokenKind::LParen => {
                let open = self.bump();
                let (inner, depth) = self.expr_bp(0)?;
                let close = self.expect_close(open)?;
                return Ok((
                    Expr {
                        kind: inner.kind,
                        span: open.span.to(close.span),
                    },
                    depth,
                ));
            }
            TokenKind::Modifier(kind) => return self.modifier(token, kind),
            TokenKind::Percent if self.peek(1).kind == TokenKind::Ident => {
                return Err(self.unknown_modifier(token));
            }
            TokenKind::Plus => UnaryOp::Plus,
            TokenKind::Minus => UnaryOp::Neg,
            TokenKind::Tilde => UnaryOp::BitNot,
            TokenKind::Bang => UnaryOp::LogicalNot,
            _ => return Err(self.unexpected("an expression")),
        };
        let _ = self.bump();
        let (operand, depth) = self.prefix()?;
        let span = token.span.to(operand.span);
        let kind = ExprKind::Unary {
            op: unary,
            operand: Box::new(operand),
        };
        self.node(kind, span, depth, token.span)
    }

    fn leaf(&self, token: Token) -> Option<ExprKind> {
        Some(match token.kind {
            TokenKind::Integer(value) => ExprKind::Integer(value),
            TokenKind::Float(value) => ExprKind::Float(value),
            TokenKind::Ident => ExprKind::Symbol(self.text_of(token).to_owned()),
            TokenKind::Dot => ExprKind::CurrentLocation,
            TokenKind::LocalRef { number, direction } => ExprKind::LocalRef { number, direction },
            _ => return None,
        })
    }

    fn too_complex(&mut self, at: Span) -> Reported {
        self.error(
            Diagnostic::error(
                at,
                format!("expression is too complex (more than {MAX_EXPR_TERMS} terms)"),
            )
            .with_kind(ErrorKind::InvalidExpression),
        )
    }

    fn unknown_modifier(&mut self, percent: Token) -> Reported {
        let span = percent.span.to(self.peek(1).span);
        let message = format!("unknown relocation modifier `{}`", &self.text[span.range()]);
        let expected = ModifierKind::ALL
            .iter()
            .map(ModifierKind::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        self.error(
            Diagnostic::error(span, message)
                .with_kind(ErrorKind::InvalidRelocation)
                .with_help(format!("known modifiers: {expected}")),
        )
    }

    fn modifier(&mut self, token: Token, kind: ModifierKind) -> PResult<Tree> {
        let _ = self.bump();
        if !self.at(TokenKind::LParen) {
            return Err(self.unexpected(&format!("`(` after `{kind}`")));
        }
        let open = self.bump();
        let (inner, depth) = self.expr_bp(0)?;
        let close = self.expect_close(open)?;
        let node = ExprKind::Modifier {
            kind,
            expr: Box::new(inner),
        };
        self.node(node, token.span.to(close.span), depth, token.span)
    }
}

fn binary_op(kind: TokenKind) -> Option<BinaryOp> {
    Some(match kind {
        TokenKind::Star => BinaryOp::Mul,
        TokenKind::Slash => BinaryOp::Div,
        TokenKind::Percent => BinaryOp::Rem,
        TokenKind::Plus => BinaryOp::Add,
        TokenKind::Minus => BinaryOp::Sub,
        TokenKind::Shl => BinaryOp::Shl,
        TokenKind::Shr => BinaryOp::Shr,
        TokenKind::Lt => BinaryOp::Lt,
        TokenKind::Le => BinaryOp::Le,
        TokenKind::Gt => BinaryOp::Gt,
        TokenKind::Ge => BinaryOp::Ge,
        TokenKind::EqEq => BinaryOp::Eq,
        TokenKind::NotEq => BinaryOp::Ne,
        TokenKind::Amp => BinaryOp::BitAnd,
        TokenKind::Caret => BinaryOp::BitXor,
        TokenKind::Pipe => BinaryOp::BitOr,
        TokenKind::AndAnd => BinaryOp::LogicalAnd,
        TokenKind::OrOr => BinaryOp::LogicalOr,
        _ => return None,
    })
}
