use riscv_isa::{FReg, FenceSet, OperandKind, Reg, RoundingMode, csr};

use super::Assembler;
use super::eval;
use crate::diagnostic::{Diagnostic, ErrorKind};
use crate::span::Span;
use crate::syntax::ast::{self, Expr, ExprKind, ModifierKind};

/// An immediate: known now, or an expression resolved after layout.
#[derive(Debug, Clone)]
pub(crate) enum Imm {
    Const(i64),
    Deferred {
        expr: Expr,
        modifier: Option<ModifierKind>,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum Arg {
    Reg(Reg),
    FReg(FReg),
    Csr(u16),
    Fence(FenceSet),
    Rm(RoundingMode),
    Imm(Imm),
    Mem {
        offset: Imm,
        offset_span: Span,
        base: Reg,
        base_span: Span,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct Lowered {
    pub arg: Arg,
    pub span: Span,
}

/// The operand classes source operands are parsed into, shared by real
/// instructions and pseudo-instruction patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    X,
    F,
    Imm,
    /// A symbol-valued address (`la`, `call`, load/store to a symbol).
    Symbol,
    Mem,
    MemNoOffset,
    Csr,
    Fence,
    Rm,
}

impl Class {
    pub fn of(kind: OperandKind) -> Class {
        match kind {
            OperandKind::Rd | OperandKind::Rs1 | OperandKind::Rs2 => Class::X,
            OperandKind::FRd | OperandKind::FRs1 | OperandKind::FRs2 | OperandKind::FRs3 => {
                Class::F
            }
            OperandKind::MemOffset => Class::Mem,
            OperandKind::MemNoOffset => Class::MemNoOffset,
            OperandKind::Csr => Class::Csr,
            OperandKind::FencePred | OperandKind::FenceSucc => Class::Fence,
            OperandKind::OptionalRoundingMode | OperandKind::OptionalRoundingModeRne => Class::Rm,
            _ => Class::Imm,
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Class::X => "rd",
            Class::F => "fd",
            Class::Imm => "imm",
            Class::Symbol => "symbol",
            Class::Mem => "offset(rs1)",
            Class::MemNoOffset => "(rs1)",
            Class::Csr => "csr",
            Class::Fence => "pred",
            Class::Rm => "rm",
        }
    }
}

fn invalid(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic::error(span, message).with_kind(ErrorKind::InvalidOperand)
}

fn symbol_name(operand: &ast::Operand) -> Option<&str> {
    match operand {
        ast::Operand::Expr(Expr {
            kind: ExprKind::Symbol(name),
            ..
        }) => Some(name),
        _ => None,
    }
}

fn is_register_name(name: &str) -> bool {
    name.parse::<Reg>().is_ok() || name.parse::<FReg>().is_ok()
}

impl Assembler<'_> {
    pub(super) fn lower(
        &mut self,
        class: Class,
        operand: &ast::Operand,
    ) -> Result<Lowered, Diagnostic> {
        let span = operand.span();
        let arg = match class {
            Class::X => Arg::Reg(int_reg(operand)?),
            Class::F => Arg::FReg(float_reg(operand)?),
            Class::Imm => Arg::Imm(self.immediate(operand)?),
            Class::Symbol => match self.immediate(operand)? {
                Imm::Const(_) => {
                    return Err(invalid(span, "expected a symbol, found a constant"));
                }
                Imm::Deferred {
                    modifier: Some(_), ..
                } => {
                    return Err(invalid(
                        span,
                        "expected a bare symbol, found a relocation modifier",
                    )
                    .with_kind(ErrorKind::InvalidRelocation)
                    .with_help("this pseudo-instruction applies its own relocations"));
                }
                imm => Arg::Imm(imm),
            },
            Class::Mem | Class::MemNoOffset => self.memory(class, operand)?,
            Class::Csr => Arg::Csr(self.csr(operand)?),
            Class::Fence => {
                let set = match operand {
                    ast::Operand::Expr(Expr {
                        kind: ExprKind::Symbol(name),
                        ..
                    }) => name.parse::<FenceSet>().ok(),
                    ast::Operand::Expr(Expr {
                        kind: ExprKind::Integer(0),
                        ..
                    }) => FenceSet::new(0),
                    _ => None,
                };
                Arg::Fence(set.ok_or_else(|| {
                    invalid(
                        span,
                        "expected a fence set: `0` or letters of `iorw` in order",
                    )
                })?)
            }
            Class::Rm => Arg::Rm(
                symbol_name(operand)
                    .and_then(|name| name.parse::<RoundingMode>().ok())
                    .ok_or_else(|| {
                        invalid(span, "expected a rounding mode")
                            .with_help("rounding modes are rne, rtz, rdn, rup, rmm and dyn")
                    })?,
            ),
        };
        Ok(Lowered { arg, span })
    }

    pub(super) fn immediate(&mut self, operand: &ast::Operand) -> Result<Imm, Diagnostic> {
        let expr = match operand {
            ast::Operand::Expr(expr) => expr.clone(),
            ast::Operand::Memory {
                offset: None, base, ..
            } => Expr {
                kind: ExprKind::Symbol(base.name.clone()),
                span: base.span,
            },
            ast::Operand::Memory { span, .. } => {
                return Err(invalid(
                    *span,
                    "expected an immediate, found a memory operand",
                ));
            }
        };
        if let ExprKind::Symbol(name) = &expr.kind
            && is_register_name(name)
            && self.symbols.get(name).is_none_or(|s| s.def.is_none())
        {
            return Err(invalid(
                expr.span,
                format!("expected an immediate, found register `{name}`"),
            ));
        }
        if let ExprKind::Modifier { kind, expr: inner } = &expr.kind {
            if !kind.links() {
                return Err(Diagnostic::error(
                    expr.span,
                    format!("relocation operator `{kind}` is not supported in a linked image"),
                )
                .with_kind(ErrorKind::Unsupported));
            }
            let inner = self.rewrite(inner)?;
            return Ok(Imm::Deferred {
                expr: Expr {
                    kind: inner.kind,
                    span: expr.span,
                },
                modifier: Some(*kind),
            });
        }
        let rewritten = self.rewrite(&expr)?;
        if eval::is_constant(&rewritten) {
            Ok(Imm::Const(eval::eval(&rewritten, &eval::NoSymbols)?))
        } else {
            Ok(Imm::Deferred {
                expr: rewritten,
                modifier: None,
            })
        }
    }

    fn memory(&mut self, class: Class, operand: &ast::Operand) -> Result<Arg, Diagnostic> {
        let ast::Operand::Memory { offset, base, span } = operand else {
            return Err(invalid(
                operand.span(),
                "expected a memory operand such as `0(a0)`",
            ));
        };
        let base_reg = int_reg_named(&base.name, base.span)?;
        let (offset, offset_span) = match offset {
            None => (Imm::Const(0), *span),
            Some(expr) => (
                self.immediate(&ast::Operand::Expr(expr.clone()))?,
                expr.span,
            ),
        };
        if class == Class::MemNoOffset && !matches!(offset, Imm::Const(0)) {
            return Err(invalid(
                offset_span,
                "this instruction takes `(rs1)` with no offset",
            ));
        }
        Ok(Arg::Mem {
            offset,
            offset_span,
            base: base_reg,
            base_span: base.span,
        })
    }

    fn csr(&mut self, operand: &ast::Operand) -> Result<u16, Diagnostic> {
        let span = operand.span();
        let xlen = self.options.cfg.xlen;
        let unknown = |message: String| {
            Diagnostic::error(span, message)
                .with_kind(ErrorKind::UnknownCsr)
                .with_help("a CSR is a name such as `mstatus` or an integer in [0, 4095]")
        };
        if let Some(name) = symbol_name(operand) {
            if let Some(address) = csr::lookup_for(name, xlen) {
                return Ok(address);
            }
            if csr::lookup(name).is_some() {
                return Err(unknown(format!("CSR `{name}` is only available on RV32")));
            }
            if self.symbols.get(name).is_none_or(|s| s.def.is_none()) {
                return Err(unknown(format!("unknown CSR `{name}`")));
            }
        }
        let ast::Operand::Expr(expr) = operand else {
            return Err(unknown("expected a CSR, found a memory operand".to_owned()));
        };
        match self.constant(expr) {
            Ok(value) if (0..=4095).contains(&value) => Ok(value as u16),
            Ok(value) => Err(unknown(format!("CSR number {value} is out of range"))),
            Err(_) => Err(unknown(format!("`{expr}` is not a CSR"))),
        }
    }
}

fn int_reg(operand: &ast::Operand) -> Result<Reg, Diagnostic> {
    match symbol_name(operand) {
        Some(name) => int_reg_named(name, operand.span()),
        None => Err(invalid(operand.span(), "expected an integer register")),
    }
}

fn int_reg_named(name: &str, span: Span) -> Result<Reg, Diagnostic> {
    name.parse::<Reg>().map_err(|_| {
        if name.parse::<FReg>().is_ok() {
            invalid(
                span,
                format!("`{name}` is a floating-point register, expected an integer register"),
            )
        } else {
            Diagnostic::error(span, format!("unknown register `{name}`"))
                .with_kind(ErrorKind::UnknownRegister)
                .with_help(
                    "integer registers are x0..x31 or their ABI names (zero, ra, sp, a0, ...)",
                )
        }
    })
}

fn float_reg(operand: &ast::Operand) -> Result<FReg, Diagnostic> {
    let span = operand.span();
    let Some(name) = symbol_name(operand) else {
        return Err(invalid(span, "expected a floating-point register"));
    };
    name.parse::<FReg>().map_err(|_| {
        if name.parse::<Reg>().is_ok() {
            invalid(
                span,
                format!("`{name}` is an integer register, expected a floating-point register"),
            )
        } else {
            Diagnostic::error(span, format!("unknown floating-point register `{name}`"))
                .with_kind(ErrorKind::UnknownRegister)
                .with_help(
                    "floating-point registers are f0..f31 or their ABI names (ft0, fa0, fs0, ...)",
                )
        }
    })
}
