//! The back end: statements to a linked [`Program`]. Each statement is lowered
//! into items of its input section: `inst` and `operand` lower instructions,
//! `pseudo` is the pseudo-instruction table and `directive` the directive
//! registry. `layout` assigns offsets, relaxes branches to a fixpoint and
//! places output sections. `emit` resolves fixups into bytes, the listing and
//! the symbol table. `eval` is the one expression evaluator; the front end
//! uses it for `.rept` counts.

mod directive;
mod emit;
pub(crate) mod eval;
mod inst;
mod item;
mod layout;
mod li;
mod operand;
mod pseudo;
mod symbol;
mod vocabulary;

use std::collections::HashMap;

use riscv_isa::IsaConfig;

use crate::diagnostic::{Diagnostic, Diagnostics, ErrorKind};
use crate::program::{Attribute, Program, SectionKind};
use crate::span::Span;
use crate::syntax::ast::{Expr, ExprKind, MAX_EXPR_DEPTH, Statement, StatementKind};

use item::{Flags, InputSection, Item, ItemKind, Origin};
use symbol::{SymDef, SymbolTable};
pub use vocabulary::{SyntaxVocabulary, syntax_vocabulary};

/// Where output sections are placed. Layout happens during assembly because
/// the output is fully linked: absolute references such as `.word label` and
/// `lui %hi(sym)` are resolved to final addresses, so the bytes cannot be
/// moved afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    text_base: u64,
    data_base: u64,
}

impl Layout {
    /// The simulator layout of `docs/architecture.md`: `.text` at `0x0`, the
    /// data side from `0x1000_0000`.
    pub const DEFAULT: Layout = Layout {
        text_base: 0,
        data_base: 0x1000_0000,
    };

    /// For [`Program::to_elf`] executables run by Linux or qemu-user, which
    /// cannot map page zero: `.text` at `0x1_0000`, the data side unchanged
    /// from `0x1000_0000`. Both bases are page-aligned, so text and data never
    /// share a page.
    pub const LINUX: Layout = Layout {
        text_base: 0x1_0000,
        data_base: 0x1000_0000,
    };

    pub const fn text_base(self) -> u64 {
        self.text_base
    }

    /// Where the data side starts, unless `.text` already extends past it.
    pub const fn data_base(self) -> u64 {
        self.data_base
    }
}

impl Default for Layout {
    fn default() -> Self {
        Layout::DEFAULT
    }
}

/// Assembles `source` for `target` in [`Layout::DEFAULT`].
pub fn assemble(source: &str, target: &IsaConfig) -> Program {
    assemble_with(source, target, Layout::DEFAULT)
}

/// Assembles `source` for `target` into an image linked at `layout`.
/// Every problem is a diagnostic in [`Program::diagnostics`].
pub fn assemble_with(source: &str, target: &IsaConfig, layout: Layout) -> Program {
    let (statements, front) = crate::syntax::parse(source);
    let mut asm = Assembler::new(source, *target);
    for statement in &statements {
        if asm.statement(statement) == Flow::End {
            break;
        }
    }
    let mut program = asm.finish(layout);
    let mut diagnostics: Diagnostics = front.into_iter().chain(program.diagnostics).collect();
    diagnostics.sort();
    program.diagnostics = diagnostics;
    program
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continue,
    End,
}

/// The state `.option push`/`.option pop` save and restore.
#[derive(Debug, Clone, Copy)]
struct Options {
    cfg: IsaConfig,
}

#[derive(Debug, Clone, Copy)]
struct Condition {
    parent_active: bool,
    active: bool,
    taken: bool,
    in_else: bool,
    span: Span,
}

/// Upper bound on the nodes an expression may grow to when `.set` symbols are
/// substituted into it.
const MAX_REWRITTEN_NODES: usize = 100_000;

struct Assembler<'s> {
    source: &'s str,
    target: IsaConfig,
    options: Options,
    option_stack: Vec<Options>,
    sections: Vec<InputSection>,
    current: usize,
    previous: usize,
    section_stack: Vec<(usize, usize)>,
    symbols: SymbolTable,
    numeric_labels: HashMap<u64, u64>,
    conditions: Vec<Condition>,
    attributes: Vec<Attribute>,
    diags: Diagnostics,
    temporaries: usize,
    origin: Origin,
}

impl<'s> Assembler<'s> {
    fn new(source: &'s str, target: IsaConfig) -> Self {
        let mut asm = Assembler {
            source,
            target,
            options: Options { cfg: target },
            option_stack: Vec::new(),
            sections: Vec::new(),
            current: 0,
            previous: 0,
            section_stack: Vec::new(),
            symbols: SymbolTable::default(),
            numeric_labels: HashMap::new(),
            conditions: Vec::new(),
            attributes: Vec::new(),
            diags: Diagnostics::new(),
            temporaries: 0,
            origin: Origin {
                span: Span::default(),
                pseudo: false,
            },
        };
        let _ = asm.section_id(".text", None);
        asm
    }

    fn error(&mut self, diagnostic: Diagnostic) {
        self.diags.push(diagnostic);
    }

    fn statement(&mut self, statement: &Statement) -> Flow {
        self.origin = Origin {
            span: statement.span,
            pseudo: false,
        };
        if let StatementKind::Directive { name, args } = &statement.kind
            && let Some(flow) = self.conditional(name, args, statement.span)
        {
            return flow;
        }
        if !self.active() {
            return Flow::Continue;
        }
        match &statement.kind {
            StatementKind::Label(ident) => {
                self.define_label(&ident.name, ident.span, false);
                Flow::Continue
            }
            StatementKind::NumericLabel { number } => {
                let ordinal = self.numeric_labels.entry(*number).or_insert(0);
                let name = symbol::numeric_name(*number, *ordinal);
                *ordinal += 1;
                self.define_label(&name, statement.span, true);
                Flow::Continue
            }
            StatementKind::Instruction { mnemonic, operands } => {
                self.instruction(mnemonic, operands);
                Flow::Continue
            }
            StatementKind::Directive { name, args } => self.directive(name, args, statement.span),
        }
    }

    fn active(&self) -> bool {
        self.conditions.last().is_none_or(|c| c.active)
    }

    fn section(&mut self) -> &mut InputSection {
        &mut self.sections[self.current]
    }

    fn push_item(&mut self, kind: ItemKind) {
        let origin = self.origin;
        self.section().items.push(Item { kind, origin });
    }

    fn section_id(&mut self, name: &str, explicit: Option<(SectionKind, Flags)>) -> usize {
        if let Some(index) = self.sections.iter().position(|s| s.name == name) {
            return index;
        }
        let (kind, flags) = explicit.unwrap_or_else(|| default_section(name));
        self.sections.push(InputSection {
            name: name.to_owned(),
            kind,
            flags,
            items: Vec::new(),
            align: 1,
        });
        self.sections.len() - 1
    }

    fn switch_section(&mut self, index: usize) {
        if index != self.current {
            self.previous = self.current;
            self.current = index;
        }
    }

    fn define_label(&mut self, name: &str, span: Span, synthetic: bool) {
        let def = SymDef::Label {
            section: self.current,
            index: self.sections[self.current].items.len(),
        };
        if let Err(diagnostic) = self.symbols.define(name, def, span, false, synthetic) {
            self.error(diagnostic);
        }
    }

    /// A hidden label at the current location, for `.` and the `%pcrel_lo`
    /// half of pseudo-instruction expansions.
    fn temporary_label(&mut self, span: Span) -> String {
        let name = symbol::temporary_name(self.temporaries);
        self.temporaries += 1;
        self.define_label(&name, span, true);
        name
    }

    /// Resolves numeric local references and `.` to concrete symbol names and
    /// substitutes the current value of every `.set`/`.equ` symbol, so the
    /// result can be evaluated later with the final symbol table.
    /// Substitution can deepen the tree, so the result is checked against
    /// [`MAX_EXPR_DEPTH`] again.
    fn rewrite(&mut self, expr: &Expr) -> Result<Expr, Diagnostic> {
        let mut budget = MAX_REWRITTEN_NODES;
        let rewritten = self.rewrite_inner(expr, &mut budget)?;
        if rewritten.depth() > MAX_EXPR_DEPTH {
            return Err(Diagnostic::error(
                expr.span,
                format!(
                    "expression is nested too deeply after symbol substitution (limit {MAX_EXPR_DEPTH})"
                ),
            )
            .with_kind(ErrorKind::InvalidExpression));
        }
        Ok(rewritten)
    }

    fn rewrite_inner(&mut self, expr: &Expr, budget: &mut usize) -> Result<Expr, Diagnostic> {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| too_complex(expr.span))?;
        let kind = match &expr.kind {
            ExprKind::Unary { op, operand } => ExprKind::Unary {
                op: *op,
                operand: Box::new(self.rewrite_inner(operand, budget)?),
            },
            ExprKind::Binary { op, lhs, rhs } => ExprKind::Binary {
                op: *op,
                lhs: Box::new(self.rewrite_inner(lhs, budget)?),
                rhs: Box::new(self.rewrite_inner(rhs, budget)?),
            },
            ExprKind::Modifier { kind, expr: inner } => ExprKind::Modifier {
                kind: *kind,
                expr: Box::new(self.rewrite_inner(inner, budget)?),
            },
            _ => return self.rewrite_leaf(expr, budget),
        };
        Ok(Expr {
            kind,
            span: expr.span,
        })
    }

    fn rewrite_leaf(&mut self, expr: &Expr, budget: &mut usize) -> Result<Expr, Diagnostic> {
        let span = expr.span;
        let kind = match &expr.kind {
            ExprKind::Symbol(name) => match self.symbols.get(name).and_then(|s| s.def.as_ref()) {
                Some(SymDef::Const(value)) => ExprKind::Integer(*value as u64),
                Some(SymDef::Value(value)) => {
                    *budget = budget
                        .checked_sub(node_count(value))
                        .ok_or_else(|| too_complex(span))?;
                    value.kind.clone()
                }
                _ => ExprKind::Symbol(name.clone()),
            },
            ExprKind::CurrentLocation => ExprKind::Symbol(self.temporary_label(span)),
            ExprKind::LocalRef { number, direction } => {
                let defined = self.numeric_labels.get(number).copied().unwrap_or(0);
                let ordinal = match direction {
                    crate::syntax::ast::Direction::Forward => defined,
                    crate::syntax::ast::Direction::Backward => {
                        defined.checked_sub(1).ok_or_else(|| {
                            Diagnostic::error(
                                span,
                                format!(
                                    "no local label `{number}:` before this reference `{number}b`"
                                ),
                            )
                            .with_kind(ErrorKind::UndefinedSymbol)
                        })?
                    }
                };
                ExprKind::Symbol(symbol::numeric_name(*number, ordinal))
            }
            _ => return Ok(expr.clone()),
        };
        Ok(Expr { kind, span })
    }

    /// Rewrites and evaluates an expression that must be constant now.
    fn constant(&mut self, expr: &Expr) -> Result<i64, Diagnostic> {
        let rewritten = self.rewrite(expr)?;
        if let Some(name) = rewritten.symbols().first() {
            return Err(Diagnostic::error(
                expr.span,
                format!(
                    "expression must be constant here, but `{}` is not",
                    display_name(name)
                ),
            )
            .with_kind(ErrorKind::NonConstantExpression));
        }
        eval::eval(&rewritten, &eval::NoSymbols)
    }

    fn conditional(
        &mut self,
        name: &crate::syntax::ast::Ident,
        args: &[crate::syntax::ast::DirectiveArg],
        span: Span,
    ) -> Option<Flow> {
        let lower = name.name.to_ascii_lowercase();
        let active = self.active();
        match lower.as_str() {
            ".endif" => {
                if self.conditions.pop().is_none() {
                    self.error(
                        Diagnostic::error(name.span, "`.endif` without a matching `.if`")
                            .with_kind(ErrorKind::InvalidDirective),
                    );
                }
            }
            ".else" | ".elseif" => {
                let Some(top) = self.conditions.last().copied() else {
                    self.error(
                        Diagnostic::error(name.span, format!("`{lower}` without a matching `.if`"))
                            .with_kind(ErrorKind::InvalidDirective),
                    );
                    return Some(Flow::Continue);
                };
                if top.in_else {
                    self.error(
                        Diagnostic::error(name.span, format!("`{lower}` after `.else`"))
                            .with_kind(ErrorKind::InvalidDirective)
                            .with_label(top.span, "the `.if` this belongs to"),
                    );
                }
                let take = !top.taken
                    && top.parent_active
                    && (lower == ".else"
                        || self.evaluate_condition(
                            directive::ConditionKind::Compare(directive::Compare::Ne),
                            args,
                            span,
                        ));
                if let Some(frame) = self.conditions.last_mut() {
                    frame.active = take;
                    frame.taken |= take;
                    frame.in_else = lower == ".else";
                }
            }
            _ => {
                let kind = directive::condition_kind(&lower)?;
                let value = active && self.evaluate_condition(kind, args, span);
                self.conditions.push(Condition {
                    parent_active: active,
                    active: value,
                    taken: value,
                    in_else: false,
                    span: name.span,
                });
            }
        }
        Some(Flow::Continue)
    }

    fn finish(mut self, bases: Layout) -> Program {
        for condition in std::mem::take(&mut self.conditions) {
            self.error(
                Diagnostic::error(condition.span, "`.if` is never closed with `.endif`")
                    .with_kind(ErrorKind::InvalidDirective),
            );
        }
        let placement = layout::layout(&mut self.sections, &self.symbols, bases);
        emit::emit(self, placement)
    }
}

fn too_complex(span: Span) -> Diagnostic {
    Diagnostic::error(span, "expression is too complex after symbol substitution")
        .with_kind(ErrorKind::InvalidExpression)
}

fn node_count(expr: &Expr) -> usize {
    let mut count = 0;
    expr.walk(&mut |_| count += 1);
    count
}

/// How a symbol name reads in a message: numeric local labels as `1`.
fn display_name(name: &str) -> String {
    symbol::describe(name)
}

/// The input section `.comm` symbols are allocated in, placed after every
/// `.bss` input as `crates/riscv-testkit/link.ld` places `COMMON`.
const COMMON: &str = "COMMON";

/// Kind and flags `llvm-mc` gives a section named without explicit flags.
fn default_section(name: &str) -> (SectionKind, Flags) {
    let under = |prefix: &str| name == prefix || name.starts_with(&format!("{prefix}."));
    let flags = |write, exec, tls, nobits| Flags {
        alloc: true,
        write,
        exec,
        tls,
        nobits,
    };
    if under(".text") || name == ".init" || name == ".fini" {
        (SectionKind::Text, flags(false, true, false, false))
    } else if under(".bss") || name == COMMON {
        (SectionKind::Bss, flags(true, false, false, true))
    } else if under(".tbss") {
        (SectionKind::TBss, flags(true, false, true, true))
    } else if under(".tdata") {
        (SectionKind::TData, flags(true, false, true, false))
    } else if under(".rodata") || name == ".rodata1" {
        (SectionKind::Data, flags(false, false, false, false))
    } else if under(".data")
        || name == ".data1"
        || under(".init_array")
        || under(".fini_array")
        || under(".preinit_array")
    {
        (SectionKind::Data, flags(true, false, false, false))
    } else {
        (
            SectionKind::Other,
            Flags {
                alloc: false,
                write: false,
                exec: false,
                tls: false,
                nobits: false,
            },
        )
    }
}
