use crate::diagnostic::{Diagnostic, ErrorKind};
use crate::span::Span;
use crate::syntax::ast::{BinaryOp, Expr, ExprKind, UnaryOp};

/// Supplies symbol values to [`eval`].
pub(crate) trait Env {
    fn symbol(&self, name: &str, span: Span) -> Result<i64, Diagnostic>;
}

/// Resolves nothing: any symbol is a non-constant expression.
pub(crate) struct NoSymbols;

impl Env for NoSymbols {
    fn symbol(&self, name: &str, span: Span) -> Result<i64, Diagnostic> {
        Err(
            Diagnostic::error(span, format!("`{name}` is not a constant"))
                .with_kind(ErrorKind::NonConstantExpression),
        )
    }
}

/// Evaluates with LLVM MC semantics: 64-bit wrapping arithmetic, `>>` is a
/// logical shift, comparisons yield -1 for true, `!`, `&&` and `||` yield 1.
pub(crate) fn eval(expr: &Expr, env: &impl Env) -> Result<i64, Diagnostic> {
    match &expr.kind {
        ExprKind::Integer(value) => Ok(*value as i64),
        ExprKind::Float(_) => Err(Diagnostic::error(
            expr.span,
            "floating-point literal in an integer expression",
        )
        .with_kind(ErrorKind::InvalidExpression)),
        ExprKind::Symbol(name) => env.symbol(name, expr.span),
        ExprKind::CurrentLocation | ExprKind::LocalRef { .. } => Err(Diagnostic::error(
            expr.span,
            "location reference is not allowed here",
        )
        .with_kind(ErrorKind::NonConstantExpression)),
        ExprKind::Modifier { kind, .. } => Err(Diagnostic::error(
            expr.span,
            format!("relocation operator `{kind}` must be the whole operand"),
        )
        .with_kind(ErrorKind::InvalidRelocation)),
        ExprKind::Unary { op, operand } => {
            let value = eval(operand, env)?;
            Ok(match op {
                UnaryOp::Plus => value,
                UnaryOp::Neg => value.wrapping_neg(),
                UnaryOp::BitNot => !value,
                UnaryOp::LogicalNot => i64::from(value == 0),
            })
        }
        ExprKind::Binary { op, lhs, rhs } => {
            let l = eval(lhs, env)?;
            let r = eval(rhs, env)?;
            binary(*op, l, r).ok_or_else(|| {
                Diagnostic::error(rhs.span, "division by zero")
                    .with_kind(ErrorKind::InvalidExpression)
            })
        }
    }
}

fn binary(op: BinaryOp, l: i64, r: i64) -> Option<i64> {
    let truth = |b: bool| if b { -1 } else { 0 };
    let shift = (r & 63) as u32;
    Some(match op {
        BinaryOp::Mul => l.wrapping_mul(r),
        BinaryOp::Div if r == 0 => return None,
        BinaryOp::Div => l.wrapping_div(r),
        BinaryOp::Rem if r == 0 => return None,
        BinaryOp::Rem => l.wrapping_rem(r),
        BinaryOp::Add => l.wrapping_add(r),
        BinaryOp::Sub => l.wrapping_sub(r),
        BinaryOp::Shl => l.wrapping_shl(shift),
        BinaryOp::Shr => ((l as u64) >> shift) as i64,
        BinaryOp::Lt => truth(l < r),
        BinaryOp::Le => truth(l <= r),
        BinaryOp::Gt => truth(l > r),
        BinaryOp::Ge => truth(l >= r),
        BinaryOp::Eq => truth(l == r),
        BinaryOp::Ne => truth(l != r),
        BinaryOp::BitAnd => l & r,
        BinaryOp::BitXor => l ^ r,
        BinaryOp::BitOr => l | r,
        BinaryOp::LogicalAnd => i64::from(l != 0 && r != 0),
        BinaryOp::LogicalOr => i64::from(l != 0 || r != 0),
    })
}

/// True when the expression references no symbol, location or modifier.
pub(crate) fn is_constant(expr: &Expr) -> bool {
    let mut constant = true;
    expr.walk(&mut |e| {
        if matches!(
            e.kind,
            ExprKind::Symbol(_)
                | ExprKind::CurrentLocation
                | ExprKind::LocalRef { .. }
                | ExprKind::Modifier { .. }
        ) {
            constant = false;
        }
    });
    constant
}

/// The symbols of an expression of the form `A - B + constant`, as LLVM's
/// `MCValue` sees it. `None` when a symbol sits under any other operator.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Linear<'a> {
    pub plus: Vec<&'a str>,
    pub minus: Vec<&'a str>,
}

pub(crate) fn linear(expr: &Expr) -> Option<Linear<'_>> {
    let mut out = Linear::default();
    collect(expr, true, &mut out).then_some(out)
}

fn collect<'a>(expr: &'a Expr, positive: bool, out: &mut Linear<'a>) -> bool {
    match &expr.kind {
        ExprKind::Symbol(name) => {
            if positive {
                out.plus.push(name);
            } else {
                out.minus.push(name);
            }
            true
        }
        ExprKind::Unary {
            op: UnaryOp::Plus,
            operand,
        } => collect(operand, positive, out),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => collect(operand, !positive, out),
        ExprKind::Binary {
            op: BinaryOp::Add,
            lhs,
            rhs,
        } => collect(lhs, positive, out) && collect(rhs, positive, out),
        ExprKind::Binary {
            op: BinaryOp::Sub,
            lhs,
            rhs,
        } => collect(lhs, positive, out) && collect(rhs, !positive, out),
        _ => is_constant(expr),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::ast::{Statement, StatementKind};

    fn expr(text: &str) -> Expr {
        let (statements, diags) = crate::syntax::parse(&format!(".word {text}"));
        assert!(!diags.has_errors(), "{text}");
        match statements.into_iter().next().map(|s: Statement| s.kind) {
            Some(StatementKind::Directive { mut args, .. }) => match args.remove(0).kind {
                crate::syntax::ast::DirectiveArgKind::Expr(e) => e,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn linear_forms() {
        let e = expr("end - start + 4");
        let l = linear(&e).unwrap();
        assert_eq!((l.plus, l.minus), (vec!["end"], vec!["start"]));
        assert!(linear(&expr("end * 2")).is_none());
        assert_eq!(linear(&expr("-(a - b)")).unwrap().plus, vec!["b"]);
    }
}
