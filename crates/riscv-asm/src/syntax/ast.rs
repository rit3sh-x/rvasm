use std::fmt;

use crate::span::Span;
pub(crate) use crate::syntax::token::{Direction, ModifierKind};

/// A name with its location. Names are owned because macro expansion can
/// build names that never appear verbatim in the source (`loop\@`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StatementKind {
    /// `name:`
    Label(Ident),
    /// `1:`, the target of `1f` / `1b`.
    NumericLabel { number: u64 },
    Instruction {
        mnemonic: Ident,
        operands: Vec<Operand>,
    },
    /// `.name args`. `sym = expr` is parsed as `.set sym, expr` with `name`
    /// spanning the `=`.
    Directive {
        name: Ident,
        args: Vec<DirectiveArg>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Operand {
    /// Registers, CSR names, fence sets (`rw`) and rounding modes (`rtz`)
    /// are plain [`ExprKind::Symbol`]s here.
    Expr(Expr),
    /// `offset(base)` or `(base)`. A parenthesized name followed by `,` or
    /// the end of the statement is always this form, so `li a0, (x)` reaches
    /// the back end as a `Memory` without an offset that must also be read
    /// as the expression `x`.
    Memory {
        offset: Option<Expr>,
        base: Ident,
        span: Span,
    },
}

impl Operand {
    pub fn span(&self) -> Span {
        match self {
            Operand::Expr(expr) => expr.span,
            Operand::Memory { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DirectiveArg {
    pub kind: DirectiveArgKind,
    pub span: Span,
    /// The argument's text after macro substitution, for directives whose
    /// arguments are not expressions (`.option arch, +zba`).
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum DirectiveArgKind {
    Expr(Expr),
    /// A string literal, decoded to bytes.
    String(Vec<u8>),
    /// `@progbits`, `%nobits`, `@function`.
    Type(Ident),
    /// Nothing between two commas: `.p2align 2,,8`.
    Empty,
}

/// Bound on [`Expr::depth`] for every expression the assembler holds, parsed
/// or rewritten. Every tree walk recurses once per level, so this bound is
/// what keeps them inside the 1 MiB stack of a WASM build.
pub(crate) const MAX_EXPR_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExprKind {
    /// Integer or character literal.
    Integer(u64),
    Float(f64),
    Symbol(String),
    /// `.`
    CurrentLocation,
    /// `1f` / `1b`.
    LocalRef {
        number: u64,
        direction: Direction,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// `%hi(expr)`; the span covers the modifier and the parentheses.
    Modifier {
        kind: ModifierKind,
        expr: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UnaryOp {
    Plus,
    Neg,
    BitNot,
    LogicalNot,
}

impl UnaryOp {
    pub const fn symbol(self) -> &'static str {
        match self {
            UnaryOp::Plus => "+",
            UnaryOp::Neg => "-",
            UnaryOp::BitNot => "~",
            UnaryOp::LogicalNot => "!",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BinaryOp {
    Mul,
    Div,
    Rem,
    Add,
    Sub,
    Shl,
    Shr,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    BitAnd,
    BitXor,
    BitOr,
    LogicalAnd,
    LogicalOr,
}

impl BinaryOp {
    pub const fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Rem => "%",
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Shl => "<<",
            BinaryOp::Shr => ">>",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitXor => "^",
            BinaryOp::BitOr => "|",
            BinaryOp::LogicalAnd => "&&",
            BinaryOp::LogicalOr => "||",
        }
    }

    /// C precedence; higher binds tighter. All operators are left-associative.
    pub const fn precedence(self) -> u8 {
        match self {
            BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => 10,
            BinaryOp::Add | BinaryOp::Sub => 9,
            BinaryOp::Shl | BinaryOp::Shr => 8,
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => 7,
            BinaryOp::Eq | BinaryOp::Ne => 6,
            BinaryOp::BitAnd => 5,
            BinaryOp::BitXor => 4,
            BinaryOp::BitOr => 3,
            BinaryOp::LogicalAnd => 2,
            BinaryOp::LogicalOr => 1,
        }
    }
}

impl Expr {
    /// Calls `f` on this node and every descendant, parents first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Expr)) {
        f(self);
        match &self.kind {
            ExprKind::Unary { operand, .. } => operand.walk(f),
            ExprKind::Binary { lhs, rhs, .. } => {
                lhs.walk(f);
                rhs.walk(f);
            }
            ExprKind::Modifier { expr, .. } => expr.walk(f),
            ExprKind::Integer(_)
            | ExprKind::Float(_)
            | ExprKind::Symbol(_)
            | ExprKind::CurrentLocation
            | ExprKind::LocalRef { .. } => {}
        }
    }

    /// Nodes on the longest path from this node to a leaf; a leaf is 1.
    pub fn depth(&self) -> usize {
        1 + match &self.kind {
            ExprKind::Unary { operand, .. } => operand.depth(),
            ExprKind::Binary { lhs, rhs, .. } => lhs.depth().max(rhs.depth()),
            ExprKind::Modifier { expr, .. } => expr.depth(),
            ExprKind::Integer(_)
            | ExprKind::Float(_)
            | ExprKind::Symbol(_)
            | ExprKind::CurrentLocation
            | ExprKind::LocalRef { .. } => 0,
        }
    }

    /// The names of all symbols the expression refers to, in source order.
    pub fn symbols(&self) -> Vec<&str> {
        let mut names = Vec::new();
        self.walk(&mut |e| {
            if let ExprKind::Symbol(name) = &e.kind {
                names.push(name.as_str());
            }
        });
        names
    }
}

/// Prints the expression fully parenthesized, e.g. `(1 + (2 * 3))`.
impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExprKind::Integer(value) => write!(f, "{value}"),
            ExprKind::Float(value) => write!(f, "{value:?}"),
            ExprKind::Symbol(name) => f.write_str(name),
            ExprKind::CurrentLocation => f.write_str("."),
            ExprKind::LocalRef { number, direction } => {
                let suffix = match direction {
                    Direction::Forward => 'f',
                    Direction::Backward => 'b',
                };
                write!(f, "{number}{suffix}")
            }
            ExprKind::Unary { op, operand } => write!(f, "{}{operand}", op.symbol()),
            ExprKind::Binary { op, lhs, rhs } => write!(f, "({lhs} {} {rhs})", op.symbol()),
            ExprKind::Modifier { kind, expr } => write!(f, "{kind}({expr})"),
        }
    }
}

pub(crate) trait MapSpans {
    fn map_spans(&mut self, f: &impl Fn(Span) -> Span);
}

impl MapSpans for Ident {
    fn map_spans(&mut self, f: &impl Fn(Span) -> Span) {
        self.span = f(self.span);
    }
}

impl MapSpans for Expr {
    fn map_spans(&mut self, f: &impl Fn(Span) -> Span) {
        self.span = f(self.span);
        match &mut self.kind {
            ExprKind::Unary { operand, .. } => operand.map_spans(f),
            ExprKind::Binary { lhs, rhs, .. } => {
                lhs.map_spans(f);
                rhs.map_spans(f);
            }
            ExprKind::Modifier { expr, .. } => expr.map_spans(f),
            ExprKind::Integer(_)
            | ExprKind::Float(_)
            | ExprKind::Symbol(_)
            | ExprKind::CurrentLocation
            | ExprKind::LocalRef { .. } => {}
        }
    }
}

impl MapSpans for Operand {
    fn map_spans(&mut self, f: &impl Fn(Span) -> Span) {
        match self {
            Operand::Expr(expr) => expr.map_spans(f),
            Operand::Memory { offset, base, span } => {
                if let Some(offset) = offset {
                    offset.map_spans(f);
                }
                base.map_spans(f);
                *span = f(*span);
            }
        }
    }
}

impl MapSpans for DirectiveArg {
    fn map_spans(&mut self, f: &impl Fn(Span) -> Span) {
        self.span = f(self.span);
        match &mut self.kind {
            DirectiveArgKind::Expr(expr) => expr.map_spans(f),
            DirectiveArgKind::Type(ident) => ident.map_spans(f),
            DirectiveArgKind::String(_) | DirectiveArgKind::Empty => {}
        }
    }
}

impl MapSpans for Statement {
    fn map_spans(&mut self, f: &impl Fn(Span) -> Span) {
        self.span = f(self.span);
        match &mut self.kind {
            StatementKind::Label(ident) => ident.map_spans(f),
            StatementKind::NumericLabel { .. } => {}
            StatementKind::Instruction { mnemonic, operands } => {
                mnemonic.map_spans(f);
                operands.iter_mut().for_each(|o| o.map_spans(f));
            }
            StatementKind::Directive { name, args } => {
                name.map_spans(f);
                args.iter_mut().for_each(|a| a.map_spans(f));
            }
        }
    }
}
