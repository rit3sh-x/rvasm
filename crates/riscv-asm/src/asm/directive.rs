//! The directive registry. Every directive is one row of [`DIRECTIVES`].

use riscv_isa::{Extension, FReg, IsaConfig, Reg};

use super::eval::{self, NoSymbols};
use super::item::{
    AlignFill, AlignItem, DataFixup, DataItem, Flags, ItemKind, OrgItem, RawFixup, RawItem,
};
use super::symbol::SymDef;
use super::{Assembler, Flow};
use crate::diagnostic::{Diagnostic, ErrorKind};
use crate::program::{Attribute, Binding, SectionKind, Visibility};
use crate::span::Span;
use crate::syntax::ast::{DirectiveArg, DirectiveArgKind, Expr, ExprKind, Ident, UnaryOp};

pub(super) struct Directive<'a> {
    pub name: &'a Ident,
    pub lower: String,
    pub args: &'a [DirectiveArg],
    pub span: Span,
}

type Handler = fn(&mut Assembler<'_>, &Directive<'_>) -> Result<(), Diagnostic>;

const DIRECTIVES: &[(&str, Handler)] = &[
    (".text", |a, d| a.named_section(d)),
    (".data", |a, d| a.named_section(d)),
    (".bss", |a, d| a.named_section(d)),
    (".rodata", |a, d| a.named_section(d)),
    (".sdata", |a, d| a.named_section(d)),
    (".sbss", |a, d| a.named_section(d)),
    (".tdata", |a, d| a.named_section(d)),
    (".tbss", |a, d| a.named_section(d)),
    (".section", |a, d| a.section_directive(d)),
    (".pushsection", |a, d| a.section_directive(d)),
    (".popsection", |a, d| a.pop_section(d)),
    (".previous", |a, d| a.previous_section(d)),
    (".globl", |a, d| a.binding(d)),
    (".global", |a, d| a.binding(d)),
    (".local", |a, d| a.binding(d)),
    (".weak", |a, d| a.binding(d)),
    (".hidden", |a, d| a.visibility(d)),
    (".internal", |a, d| a.visibility(d)),
    (".protected", |a, d| a.visibility(d)),
    (".type", |a, d| a.symbol_attribute(d)),
    (".size", |a, d| a.symbol_attribute(d)),
    (".byte", |a, d| a.data(d)),
    (".half", |a, d| a.data(d)),
    (".2byte", |a, d| a.data(d)),
    (".short", |a, d| a.data(d)),
    (".word", |a, d| a.data(d)),
    (".4byte", |a, d| a.data(d)),
    (".long", |a, d| a.data(d)),
    (".dword", |a, d| a.data(d)),
    (".8byte", |a, d| a.data(d)),
    (".quad", |a, d| a.data(d)),
    (".float", |a, d| a.float(d)),
    (".single", |a, d| a.float(d)),
    (".double", |a, d| a.float(d)),
    (".ascii", |a, d| a.string(d)),
    (".asciz", |a, d| a.string(d)),
    (".string", |a, d| a.string(d)),
    (".zero", |a, d| a.space(d)),
    (".space", |a, d| a.space(d)),
    (".skip", |a, d| a.space(d)),
    (".fill", |a, d| a.fill(d)),
    (".uleb128", |a, d| a.leb128(d)),
    (".sleb128", |a, d| a.leb128(d)),
    (".align", |a, d| a.align(d)),
    (".p2align", |a, d| a.align(d)),
    (".p2alignw", |a, d| a.align(d)),
    (".p2alignl", |a, d| a.align(d)),
    (".balign", |a, d| a.align(d)),
    (".balignw", |a, d| a.align(d)),
    (".balignl", |a, d| a.align(d)),
    (".org", |a, d| a.org(d)),
    (".equ", |a, d| a.assign(d)),
    (".set", |a, d| a.assign(d)),
    (".equiv", |a, d| a.assign(d)),
    (".comm", |a, d| a.common(d)),
    (".lcomm", |a, d| a.common(d)),
    (".option", |a, d| a.option(d)),
    (".attribute", |a, d| a.attribute(d)),
    (".insn", |a, d| a.insn(d)),
    (".error", |a, d| a.message(d)),
    (".warning", |a, d| a.message(d)),
    (".print", |a, d| a.message(d)),
];

/// Recognized but deliberately not implemented: the assembler reads one source text.
const UNSUPPORTED: &[&str] = &[".include", ".incbin"];

/// Debug and toolchain bookkeeping accepted without effect.
const IGNORED: &[&str] = &[
    ".file",
    ".loc",
    ".ident",
    ".addrsig",
    ".addrsig_sym",
    ".loc_mark_labels",
    ".gnu_attribute",
];

/// Every `.option` argument [`Assembler::option`] accepts.
pub(super) const OPTIONS: &[&str] = &[
    "rvc", "norvc", "push", "pop", "arch", "relax", "norelax", "pic", "nopic",
];

/// The directives that assemble, in registry order.
pub(super) fn names() -> impl Iterator<Item = &'static str> {
    DIRECTIVES
        .iter()
        .map(|(name, _)| *name)
        .chain(IGNORED.iter().copied())
}

const MAX_FILL: u64 = 1 << 28;

#[derive(Debug, Clone, Copy)]
pub(super) enum Compare {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum ConditionKind {
    Compare(Compare),
    Defined(bool),
    Same(bool),
    Blank(bool),
}

pub(super) fn condition_kind(lower: &str) -> Option<ConditionKind> {
    Some(match lower {
        ".if" | ".ifne" => ConditionKind::Compare(Compare::Ne),
        ".ifeq" => ConditionKind::Compare(Compare::Eq),
        ".ifgt" => ConditionKind::Compare(Compare::Gt),
        ".ifge" => ConditionKind::Compare(Compare::Ge),
        ".iflt" => ConditionKind::Compare(Compare::Lt),
        ".ifle" => ConditionKind::Compare(Compare::Le),
        ".ifdef" => ConditionKind::Defined(true),
        ".ifndef" | ".ifnotdef" => ConditionKind::Defined(false),
        ".ifc" => ConditionKind::Same(true),
        ".ifnc" => ConditionKind::Same(false),
        ".ifb" => ConditionKind::Blank(true),
        ".ifnb" => ConditionKind::Blank(false),
        _ => return None,
    })
}

fn invalid(span: Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic::error(span, message).with_kind(ErrorKind::InvalidDirective)
}

impl Directive<'_> {
    fn count(&self, min: usize, max: usize) -> Result<(), Diagnostic> {
        let n = self.args.len();
        if n < min {
            return Err(invalid(
                self.name.span,
                format!(
                    "`{}` expects at least {min} argument{}, found {n}",
                    self.lower,
                    if min == 1 { "" } else { "s" }
                ),
            ));
        }
        if n > max {
            return Err(invalid(
                self.args[max].span,
                format!(
                    "`{}` expects at most {max} argument{}",
                    self.lower,
                    if max == 1 { "" } else { "s" }
                ),
            ));
        }
        Ok(())
    }

    fn expr(&self, index: usize) -> Result<&Expr, Diagnostic> {
        let arg = &self.args[index];
        match &arg.kind {
            DirectiveArgKind::Expr(expr) => Ok(expr),
            _ => Err(invalid(
                arg.span,
                format!("`{}` expects an expression here", self.lower),
            )),
        }
    }

    fn optional_expr(&self, index: usize) -> Option<&Expr> {
        match self.args.get(index).map(|a| &a.kind) {
            Some(DirectiveArgKind::Expr(expr)) => Some(expr),
            _ => None,
        }
    }

    fn ident(&self, index: usize) -> Result<(&str, Span), Diagnostic> {
        let arg = &self.args[index];
        match &arg.kind {
            DirectiveArgKind::Expr(Expr {
                kind: ExprKind::Symbol(name),
                span,
            }) => Ok((name, *span)),
            _ => Err(invalid(
                arg.span,
                format!("`{}` expects a symbol name here", self.lower),
            )),
        }
    }
}

impl Assembler<'_> {
    pub(super) fn directive(&mut self, name: &Ident, args: &[DirectiveArg], span: Span) -> Flow {
        let lower = name.name.to_ascii_lowercase();
        if lower == ".end" {
            return Flow::End;
        }
        if lower.starts_with(".cfi_") || IGNORED.contains(&lower.as_str()) {
            return Flow::Continue;
        }
        if UNSUPPORTED.contains(&lower.as_str()) {
            self.error(
                Diagnostic::error(name.span, format!("`{lower}` is not supported"))
                    .with_kind(ErrorKind::Unsupported)
                    .with_help(
                        "the assembler reads a single source text; paste the contents in place",
                    ),
            );
            return Flow::Continue;
        }
        let Some((_, handler)) = DIRECTIVES.iter().find(|(n, _)| *n == lower) else {
            self.error(unknown_directive(name));
            return Flow::Continue;
        };
        let directive = Directive {
            name,
            lower,
            args,
            span,
        };
        if let Err(diagnostic) = handler(self, &directive) {
            self.error(diagnostic);
        }
        Flow::Continue
    }

    pub(super) fn evaluate_condition(
        &mut self,
        kind: ConditionKind,
        args: &[DirectiveArg],
        span: Span,
    ) -> bool {
        let first = args.first();
        let result = match kind {
            ConditionKind::Compare(compare) => {
                let value = match first.map(|a| &a.kind) {
                    Some(DirectiveArgKind::Expr(expr)) => self.constant(expr),
                    _ => Err(invalid(span, "expected a condition expression")),
                };
                value.map(|v| match compare {
                    Compare::Eq => v == 0,
                    Compare::Ne => v != 0,
                    Compare::Gt => v > 0,
                    Compare::Ge => v >= 0,
                    Compare::Lt => v < 0,
                    Compare::Le => v <= 0,
                })
            }
            ConditionKind::Defined(want) => match first.map(|a| &a.kind) {
                Some(DirectiveArgKind::Expr(Expr {
                    kind: ExprKind::Symbol(name),
                    ..
                })) => Ok(self.symbols.get(name).is_some_and(|s| s.def.is_some()) == want),
                _ => Err(invalid(span, "expected a symbol name")),
            },
            ConditionKind::Same(want) => match args {
                [a, b] => Ok((unquote(&a.text) == unquote(&b.text)) == want),
                _ => Err(invalid(span, "expected two strings to compare")),
            },
            ConditionKind::Blank(want) => {
                let blank = first.is_none_or(|a| a.text.trim().is_empty());
                Ok(blank == want)
            }
        };
        result.unwrap_or_else(|diagnostic| {
            self.error(diagnostic);
            false
        })
    }

    fn named_section(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(0, 1)?;
        if let Some(arg) = d.args.first() {
            return Err(invalid(
                arg.span,
                format!("`{}` takes no arguments", d.lower),
            ));
        }
        let index = self.section_id(&d.lower, None);
        self.switch_section(index);
        Ok(())
    }

    fn section_directive(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 5)?;
        let name = section_name(&d.args[0])?;
        let mut explicit = None;
        if let Some(arg) = d.args.get(1) {
            let DirectiveArgKind::String(flags) = &arg.kind else {
                return Err(invalid(
                    arg.span,
                    "expected section flags as a string such as \"ax\"",
                ));
            };
            let flags = String::from_utf8_lossy(flags).to_string();
            if let Some(bad) = flags.chars().find(|c| !"awxMSGTRoe?".contains(*c)) {
                return Err(invalid(arg.span, format!("unknown section flag `{bad}`")));
            }
            let (kind, _) = super::default_section(&name);
            let nobits = match d.args.get(2).map(|a| &a.kind) {
                Some(DirectiveArgKind::Type(t)) => match t.name.as_str() {
                    "nobits" => true,
                    "progbits" | "init_array" | "fini_array" | "preinit_array" | "note" => false,
                    other => {
                        return Err(invalid(t.span, format!("unknown section type `@{other}`")));
                    }
                },
                Some(DirectiveArgKind::Empty) | None => {
                    matches!(kind, SectionKind::Bss | SectionKind::TBss)
                }
                Some(_) => {
                    return Err(invalid(
                        d.args[2].span,
                        "expected a section type such as @progbits",
                    ));
                }
            };
            explicit = Some((
                kind,
                Flags {
                    alloc: flags.contains('a'),
                    write: flags.contains('w'),
                    exec: flags.contains('x'),
                    tls: flags.contains('T'),
                    nobits,
                },
            ));
        }
        let known = self.sections.iter().any(|s| s.name == name);
        let index = self.section_id(&name, explicit);
        if !known && !self.sections[index].flags.alloc {
            self.error(
                Diagnostic::warning(
                    d.args[0].span,
                    format!("section `{name}` is not allocated, so its contents are not part of the image"),
                )
                .with_help(format!("give it flags to load it, e.g. `.section {name}, \"aw\"`")),
            );
        }
        if d.lower == ".pushsection" {
            self.section_stack.push((self.current, self.previous));
        }
        self.switch_section(index);
        Ok(())
    }

    fn pop_section(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(0, 0)?;
        let (current, previous) = self.section_stack.pop().ok_or_else(|| {
            invalid(
                d.name.span,
                "`.popsection` without a matching `.pushsection`",
            )
        })?;
        self.current = current;
        self.previous = previous;
        Ok(())
    }

    fn previous_section(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(0, 0)?;
        std::mem::swap(&mut self.current, &mut self.previous);
        Ok(())
    }

    fn binding(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, usize::MAX)?;
        let binding = match d.lower.as_str() {
            ".local" => Binding::Local,
            ".weak" => Binding::Weak,
            _ => Binding::Global,
        };
        for index in 0..d.args.len() {
            let (name, _) = d.ident(index)?;
            self.symbols.entry(name).binding = binding;
        }
        Ok(())
    }

    fn visibility(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, usize::MAX)?;
        let visibility = match d.lower.as_str() {
            ".protected" => Visibility::Default,
            _ => Visibility::Hidden,
        };
        for index in 0..d.args.len() {
            let (name, _) = d.ident(index)?;
            self.symbols.entry(name).visibility = visibility;
        }
        Ok(())
    }

    fn symbol_attribute(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(2, 2)?;
        let _ = d.ident(0)?;
        Ok(())
    }

    fn push_data(&mut self, item: DataItem, span: Span) -> Result<(), Diagnostic> {
        if self.sections[self.current].flags.nobits {
            if item.fixups.is_empty() && item.bytes.iter().all(|b| *b == 0) {
                self.push_item(ItemKind::Zeros(item.bytes.len() as u64));
                return Ok(());
            }
            return Err(invalid(
                span,
                format!(
                    "cannot store non-zero data in the nobits section `{}`",
                    self.sections[self.current].name
                ),
            ));
        }
        self.push_item(ItemKind::Data(item));
        Ok(())
    }

    fn data(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        let width: u8 = match d.lower.as_str() {
            ".byte" => 1,
            ".half" | ".2byte" | ".short" => 2,
            ".word" | ".4byte" | ".long" => 4,
            _ => 8,
        };
        let mut item = DataItem::default();
        for index in 0..d.args.len() {
            let expr = d.expr(index)?;
            let rewritten = self.rewrite(expr)?;
            if eval::is_constant(&rewritten) {
                let value = eval::eval(&rewritten, &NoSymbols)?;
                check_data_range(value, width, expr.span)?;
                item.bytes
                    .extend_from_slice(&value.to_le_bytes()[..usize::from(width)]);
            } else {
                item.fixups.push(DataFixup {
                    offset: item.bytes.len(),
                    width,
                    expr: rewritten,
                    span: expr.span,
                });
                item.bytes
                    .extend(std::iter::repeat_n(0, usize::from(width)));
            }
        }
        self.push_data(item, d.span)
    }

    fn float(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        let double = d.lower == ".double";
        let mut item = DataItem::default();
        for arg in d.args {
            let value = float_value(arg)
                .ok_or_else(|| invalid(arg.span, "expected a floating-point number"))?;
            if double {
                item.bytes.extend_from_slice(&value.to_bits().to_le_bytes());
            } else {
                item.bytes
                    .extend_from_slice(&(value as f32).to_bits().to_le_bytes());
            }
        }
        self.push_data(item, d.span)
    }

    fn string(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        let terminate = d.lower != ".ascii";
        let mut item = DataItem::default();
        for arg in d.args {
            let DirectiveArgKind::String(bytes) = &arg.kind else {
                return Err(invalid(arg.span, "expected a string literal"));
            };
            item.bytes.extend_from_slice(bytes);
            if terminate {
                item.bytes.push(0);
            }
        }
        self.push_data(item, d.span)
    }

    fn fill_count(&mut self, expr: &Expr) -> Result<u64, Diagnostic> {
        let value = self.constant(expr)?;
        u64::try_from(value)
            .ok()
            .filter(|v| *v <= MAX_FILL)
            .ok_or_else(|| {
                invalid(
                    expr.span,
                    format!("size {value} must be in [0, {MAX_FILL}]"),
                )
            })
    }

    fn space(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 2)?;
        let count = self.fill_count(d.expr(0)?)?;
        let fill = match d.optional_expr(1) {
            Some(expr) => self.constant(expr)? as u8,
            None => 0,
        };
        if fill == 0 {
            self.push_item(ItemKind::Zeros(count));
            return Ok(());
        }
        self.push_data(
            DataItem {
                bytes: vec![fill; count as usize],
                fixups: Vec::new(),
            },
            d.span,
        )
    }

    fn fill(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 3)?;
        let repeat = self.fill_count(d.expr(0)?)?;
        let size = match d.optional_expr(1) {
            Some(expr) => self.constant(expr)?,
            None => 1,
        };
        if !(0..=8).contains(&size) {
            return Err(invalid(d.args[1].span, "`.fill` size must be in [0, 8]"));
        }
        let value = match d.optional_expr(2) {
            Some(expr) => self.constant(expr)?,
            None => 0,
        };
        let size = size as usize;
        let low = size.min(4);
        let mut unit = value.to_le_bytes()[..low].to_vec();
        unit.resize(size, 0);
        if repeat * size as u64 > MAX_FILL {
            return Err(invalid(d.span, "`.fill` is too large"));
        }
        let bytes = unit.repeat(repeat as usize);
        self.push_data(
            DataItem {
                bytes,
                fixups: Vec::new(),
            },
            d.span,
        )
    }

    fn leb128(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        let signed = d.lower == ".sleb128";
        let mut item = DataItem::default();
        for index in 0..d.args.len() {
            let value = self.constant(d.expr(index)?)?;
            leb128(&mut item.bytes, value, signed);
        }
        self.push_data(item, d.span)
    }

    fn align(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 3)?;
        let amount = self.constant(d.expr(0)?)?;
        let power_of_two = d.lower.starts_with(".balign");
        let align = if power_of_two {
            u64::try_from(amount)
                .ok()
                .filter(|a| a.is_power_of_two() && *a <= 1 << 30)
                .ok_or_else(|| {
                    invalid(
                        d.args[0].span,
                        "alignment must be a power of two up to 2^30",
                    )
                })?
        } else {
            u32::try_from(amount)
                .ok()
                .filter(|a| *a <= 30)
                .map(|a| 1u64 << a)
                .ok_or_else(|| invalid(d.args[0].span, "alignment exponent must be in [0, 30]"))?
        };
        let size = match d.lower.chars().last() {
            Some('w') => 2,
            Some('l') => 4,
            _ => 1,
        };
        let fill = match d.optional_expr(1) {
            Some(expr) => Some(self.constant(expr)? as u64),
            None => None,
        };
        let max_skip = match d.optional_expr(2) {
            Some(expr) => Some(self.constant(expr)?.max(0) as u64),
            None => None,
        };
        let section = &self.sections[self.current];
        let fill = match fill {
            None if section.flags.exec => AlignFill::Nops {
                compressed: self.options.cfg.supports(Extension::C),
            },
            value => AlignFill::Value {
                value: value.unwrap_or(0),
                size,
            },
        };
        self.section().align = self.section().align.max(align);
        self.push_item(ItemKind::Align(AlignItem {
            align,
            fill,
            max_skip,
        }));
        Ok(())
    }

    fn org(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 2)?;
        let target = self.fill_count(d.expr(0)?)?;
        let fill = match d.optional_expr(1) {
            Some(expr) => self.constant(expr)? as u8,
            None => 0,
        };
        self.push_item(ItemKind::Org(OrgItem {
            target,
            fill,
            span: d.args[0].span,
        }));
        Ok(())
    }

    fn assign(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(2, 2)?;
        let (name, span) = d.ident(0)?;
        let expr = d.expr(1)?;
        let rewritten = self.rewrite(expr)?;
        let def = if eval::is_constant(&rewritten) {
            SymDef::Const(eval::eval(&rewritten, &NoSymbols)?)
        } else {
            SymDef::Value(rewritten)
        };
        let redefinable = d.lower != ".equiv";
        self.symbols.define(name, def, span, redefinable, false)
    }

    fn common(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(2, 3)?;
        let (name, span) = d.ident(0)?;
        let size = self.fill_count(d.expr(1)?)?;
        let align = match d.optional_expr(2) {
            Some(expr) => self.fill_count(expr)?.max(1),
            None => 1,
        };
        if !align.is_power_of_two() {
            return Err(invalid(d.args[2].span, "alignment must be a power of two"));
        }
        let saved = (self.current, self.previous);
        let home = if d.lower == ".comm" {
            super::COMMON
        } else {
            ".bss"
        };
        self.current = self.section_id(home, None);
        self.section().align = self.section().align.max(align);
        self.push_item(ItemKind::Align(AlignItem {
            align,
            fill: AlignFill::Value { value: 0, size: 1 },
            max_skip: None,
        }));
        self.define_label(name, span, false);
        self.push_item(ItemKind::Zeros(size));
        (self.current, self.previous) = saved;
        if d.lower == ".comm" {
            self.symbols.entry(name).binding = Binding::Global;
        }
        Ok(())
    }

    fn option(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, usize::MAX)?;
        let (option, span) = d.ident(0)?;
        let only = |d: &Directive<'_>| d.count(1, 1);
        match option.to_ascii_lowercase().as_str() {
            "rvc" => {
                only(d)?;
                self.options.cfg = IsaConfig::new(
                    self.options.cfg.xlen,
                    self.options.cfg.extensions.with(Extension::C),
                );
            }
            "norvc" => {
                only(d)?;
                let mut extensions = self.options.cfg.extensions;
                extensions.remove(Extension::C);
                self.options.cfg.extensions = extensions;
            }
            "push" => {
                only(d)?;
                self.option_stack.push(self.options);
            }
            "pop" => {
                only(d)?;
                self.options = self.option_stack.pop().ok_or_else(|| {
                    invalid(span, "`.option pop` without a matching `.option push`")
                })?;
            }
            "relax" | "norelax" | "pic" | "nopic" => only(d)?,
            "arch" => {
                d.count(2, usize::MAX)?;
                for arg in &d.args[1..] {
                    self.option_arch(arg)?;
                }
            }
            other => {
                return Err(invalid(span, format!("unknown option `{other}`"))
                    .with_help(format!("supported options: {}", OPTIONS.join(", "))));
            }
        }
        Ok(())
    }

    fn option_arch(&mut self, arg: &DirectiveArg) -> Result<(), Diagnostic> {
        let text = arg.text.trim();
        let cfg = &mut self.options.cfg;
        if let Some(rest) = text.strip_prefix('+').or_else(|| text.strip_prefix('-')) {
            let add = text.starts_with('+');
            for name in rest.split('_').filter(|n| !n.is_empty()) {
                let extension = Extension::from_name(name)
                    .ok_or_else(|| invalid(arg.span, format!("unknown extension `{name}`")))?;
                if add {
                    *cfg = IsaConfig::new(cfg.xlen, cfg.extensions.with(extension));
                } else {
                    cfg.extensions.remove(extension);
                }
            }
            return Ok(());
        }
        let parsed: IsaConfig = text
            .parse()
            .map_err(|e| invalid(arg.span, format!("invalid ISA string `{text}`: {e}")))?;
        if parsed.xlen != cfg.xlen {
            return Err(invalid(
                arg.span,
                format!(
                    "`.option arch` cannot change {} to {}",
                    cfg.xlen, parsed.xlen
                ),
            ));
        }
        *cfg = parsed;
        Ok(())
    }

    fn attribute(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(2, 2)?;
        let tag = d.args[0].text.trim().to_owned();
        let value = match &d.args[1].kind {
            DirectiveArgKind::String(bytes) => String::from_utf8_lossy(bytes).into_owned(),
            DirectiveArgKind::Expr(expr) => self.constant(expr)?.to_string(),
            _ => {
                return Err(invalid(
                    d.args[1].span,
                    "expected a string or integer attribute value",
                ));
            }
        };
        self.attributes.push(Attribute { tag, value });
        Ok(())
    }

    fn message(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(0, 1)?;
        let text = match d.args.first().map(|a| &a.kind) {
            Some(DirectiveArgKind::String(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
            Some(_) => d.args[0].text.clone(),
            None => format!("`{}` directive", d.lower),
        };
        match d.lower.as_str() {
            ".error" => return Err(invalid(d.span, text)),
            ".warning" => self.error(Diagnostic::warning(d.span, text)),
            _ => self.error(Diagnostic::note(d.span, text)),
        }
        Ok(())
    }

    fn insn(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 8)?;
        if let DirectiveArgKind::Expr(expr) = &d.args[0].kind
            && !matches!(expr.kind, ExprKind::Symbol(_))
        {
            return self.raw_insn(d);
        }
        let format = d.args[0].text.trim().to_ascii_lowercase();
        let spec: &[Field] = match format.as_str() {
            "r" => &[
                Field::Opcode,
                Field::Funct3,
                Field::Funct7,
                Field::Rd,
                Field::Rs1,
                Field::Rs2,
            ],
            "r4" => &[
                Field::Opcode,
                Field::Funct3,
                Field::Funct2,
                Field::Rd,
                Field::Rs1,
                Field::Rs2,
                Field::Rs3,
            ],
            "i" => &[
                Field::Opcode,
                Field::Funct3,
                Field::Rd,
                Field::Rs1,
                Field::ImmI,
            ],
            "s" => &[
                Field::Opcode,
                Field::Funct3,
                Field::Rs2,
                Field::Rs1,
                Field::ImmS,
            ],
            "b" | "sb" => &[
                Field::Opcode,
                Field::Funct3,
                Field::Rs1,
                Field::Rs2,
                Field::Branch,
            ],
            "u" => &[Field::Opcode, Field::Rd, Field::ImmU],
            "j" | "uj" => &[Field::Opcode, Field::Rd, Field::Jump],
            other => {
                return Err(
                    invalid(d.args[0].span, format!("unknown `.insn` format `{other}`")).with_help(
                        "formats: r, r4, i, s, b, u, j, or a raw value `.insn [length,] value`",
                    ),
                );
            }
        };
        let operands = &d.args[1..];
        if operands.len() != spec.len() {
            return Err(Diagnostic::error(
                d.name.span,
                format!(
                    "`.insn {format}` expects {} operands, found {}",
                    spec.len(),
                    operands.len()
                ),
            )
            .with_kind(ErrorKind::WrongOperandCount));
        }
        let mut bits = 0u32;
        let mut fixup = None;
        for (field, arg) in spec.iter().zip(operands) {
            let value = match field {
                Field::Rd | Field::Rs1 | Field::Rs2 | Field::Rs3 => insn_reg(arg)?,
                Field::Opcode => opcode(self, arg)?,
                Field::Branch | Field::Jump => {
                    let expr = expect_expr(arg)?;
                    let rewritten = self.rewrite(expr)?;
                    if eval::is_constant(&rewritten) {
                        eval::eval(&rewritten, &NoSymbols)?
                    } else {
                        fixup = Some(RawFixup {
                            expr: rewritten,
                            span: arg.span,
                            jump: *field == Field::Jump,
                        });
                        0
                    }
                }
                _ => self.constant(expect_expr(arg)?)?,
            };
            bits |= field.place(value, arg.span)?;
        }
        self.push_item(ItemKind::Raw(RawItem {
            bits,
            size: 4,
            text: String::new(),
            fixup,
        }));
        Ok(())
    }

    fn raw_insn(&mut self, d: &Directive<'_>) -> Result<(), Diagnostic> {
        d.count(1, 2)?;
        let value_index = d.args.len() - 1;
        let value = self.constant(d.expr(value_index)?)? as u64;
        let natural = if value & 3 == 3 { 4 } else { 2 };
        let length = match d.args.len() {
            2 => self.constant(d.expr(0)?)? as u64,
            _ => natural,
        };
        if length != natural || value >> (length * 8) != 0 {
            return Err(Diagnostic::error(
                d.args[value_index].span,
                format!("`{value:#x}` is not a {length}-byte instruction"),
            )
            .with_kind(ErrorKind::ImmediateOutOfRange)
            .with_help("a 32-bit instruction has its low two bits set; a 16-bit one does not"));
        }
        self.push_item(ItemKind::Raw(RawItem {
            bits: value as u32,
            size: length,
            text: String::new(),
            fixup: None,
        }));
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Opcode,
    Funct2,
    Funct3,
    Funct7,
    Rd,
    Rs1,
    Rs2,
    Rs3,
    ImmI,
    ImmS,
    ImmU,
    Branch,
    Jump,
}

impl Field {
    fn place(self, value: i64, span: Span) -> Result<u32, Diagnostic> {
        let range = |lo: i64, hi: i64, what: &str| {
            if (lo..=hi).contains(&value) {
                Ok(value as u32)
            } else {
                Err(
                    Diagnostic::error(span, format!("{what} {value} is out of range"))
                        .with_kind(ErrorKind::ImmediateOutOfRange)
                        .with_help(format!("expected an integer in [{lo}, {hi}]")),
                )
            }
        };
        Ok(match self {
            Field::Opcode => range(0, 127, "opcode")?,
            Field::Funct2 => range(0, 3, "funct2")? << 25,
            Field::Funct3 => range(0, 7, "funct3")? << 12,
            Field::Funct7 => range(0, 127, "funct7")? << 25,
            Field::Rd => (value as u32) << 7,
            Field::Rs1 => (value as u32) << 15,
            Field::Rs2 => (value as u32) << 20,
            Field::Rs3 => (value as u32) << 27,
            Field::ImmI => (range(-2048, 2047, "immediate")? & 0xfff) << 20,
            Field::ImmS => {
                let v = range(-2048, 2047, "immediate")?;
                ((v & 0x1f) << 7) | (((v >> 5) & 0x7f) << 25)
            }
            Field::ImmU => range(0, 0xfffff, "immediate")? << 12,
            Field::Branch => {
                let _ = range(-4096, 4094, "branch offset")?;
                b_immediate(value)
            }
            Field::Jump => {
                let _ = range(-(1 << 20), (1 << 20) - 2, "jump offset")?;
                j_immediate(value)
            }
        })
    }
}

pub(super) fn b_immediate(offset: i64) -> u32 {
    let v = offset as u32;
    ((v >> 12) & 1) << 31 | ((v >> 5) & 0x3f) << 25 | ((v >> 1) & 0xf) << 8 | ((v >> 11) & 1) << 7
}

pub(super) fn j_immediate(offset: i64) -> u32 {
    let v = offset as u32;
    ((v >> 20) & 1) << 31
        | ((v >> 1) & 0x3ff) << 21
        | ((v >> 11) & 1) << 20
        | ((v >> 12) & 0xff) << 12
}

const OPCODES: &[(&str, i64)] = &[
    ("LOAD", 0x03),
    ("LOAD_FP", 0x07),
    ("CUSTOM_0", 0x0b),
    ("MISC_MEM", 0x0f),
    ("OP_IMM", 0x13),
    ("AUIPC", 0x17),
    ("OP_IMM_32", 0x1b),
    ("STORE", 0x23),
    ("STORE_FP", 0x27),
    ("CUSTOM_1", 0x2b),
    ("AMO", 0x2f),
    ("OP", 0x33),
    ("LUI", 0x37),
    ("OP_32", 0x3b),
    ("MADD", 0x43),
    ("MSUB", 0x47),
    ("NMSUB", 0x4b),
    ("NMADD", 0x4f),
    ("OP_FP", 0x53),
    ("CUSTOM_2", 0x5b),
    ("BRANCH", 0x63),
    ("JALR", 0x67),
    ("JAL", 0x6f),
    ("SYSTEM", 0x73),
    ("CUSTOM_3", 0x7b),
];

fn opcode(asm: &mut Assembler<'_>, arg: &DirectiveArg) -> Result<i64, Diagnostic> {
    let expr = expect_expr(arg)?;
    if let ExprKind::Symbol(name) = &expr.kind
        && let Some((_, value)) = OPCODES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))
    {
        return Ok(*value);
    }
    let value = asm.constant(expr)?;
    if value & 3 != 3 {
        return Err(invalid(
            arg.span,
            format!("opcode {value:#x} is not a 32-bit major opcode"),
        )
        .with_help("32-bit opcodes have their low two bits set"));
    }
    Ok(value)
}

fn insn_reg(arg: &DirectiveArg) -> Result<i64, Diagnostic> {
    let expr = expect_expr(arg)?;
    let ExprKind::Symbol(name) = &expr.kind else {
        return Err(
            Diagnostic::error(arg.span, "expected a register").with_kind(ErrorKind::InvalidOperand)
        );
    };
    name.parse::<Reg>()
        .map(|r| i64::from(r.index()))
        .or_else(|_| name.parse::<FReg>().map(|r| i64::from(r.index())))
        .map_err(|_| {
            Diagnostic::error(arg.span, format!("unknown register `{name}`"))
                .with_kind(ErrorKind::UnknownRegister)
        })
}

fn expect_expr(arg: &DirectiveArg) -> Result<&Expr, Diagnostic> {
    match &arg.kind {
        DirectiveArgKind::Expr(expr) => Ok(expr),
        _ => Err(invalid(arg.span, "expected an expression")),
    }
}

fn section_name(arg: &DirectiveArg) -> Result<String, Diagnostic> {
    match &arg.kind {
        DirectiveArgKind::String(bytes) => Ok(String::from_utf8_lossy(bytes).into_owned()),
        DirectiveArgKind::Expr(_) if !arg.text.trim().is_empty() => Ok(arg.text.trim().to_owned()),
        _ => Err(invalid(arg.span, "expected a section name")),
    }
}

fn check_data_range(value: i64, width: u8, span: Span) -> Result<(), Diagnostic> {
    if width == 8 {
        return Ok(());
    }
    let bits = u32::from(width) * 8;
    let min = -(1i64 << (bits - 1));
    let max = (1i64 << bits) - 1;
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(Diagnostic::error(
            span,
            format!(
                "value {value} does not fit in {width} byte{}",
                if width == 1 { "" } else { "s" }
            ),
        )
        .with_kind(ErrorKind::ImmediateOutOfRange)
        .with_help(format!("expected an integer in [{min}, {max}]")))
    }
}

fn float_value(arg: &DirectiveArg) -> Option<f64> {
    fn value(expr: &Expr) -> Option<f64> {
        match &expr.kind {
            ExprKind::Float(f) => Some(*f),
            ExprKind::Integer(i) => Some(*i as f64),
            ExprKind::Symbol(name) => match name.to_ascii_lowercase().as_str() {
                "inf" | "infinity" => Some(f64::INFINITY),
                "nan" => Some(f64::NAN),
                _ => None,
            },
            ExprKind::Unary {
                op: UnaryOp::Neg,
                operand,
            } => value(operand).map(|v| -v),
            ExprKind::Unary {
                op: UnaryOp::Plus,
                operand,
            } => value(operand),
            _ => None,
        }
    }
    match &arg.kind {
        DirectiveArgKind::Expr(expr) => value(expr),
        _ => None,
    }
}

fn leb128(out: &mut Vec<u8>, value: i64, signed: bool) {
    let mut value = value;
    loop {
        let byte = (value & 0x7f) as u8;
        value = if signed {
            value >> 7
        } else {
            ((value as u64) >> 7) as i64
        };
        let done = if signed {
            (value == 0 && byte & 0x40 == 0) || (value == -1 && byte & 0x40 != 0)
        } else {
            value == 0
        };
        out.push(if done { byte } else { byte | 0x80 });
        if done {
            return;
        }
    }
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(text)
}

fn unknown_directive(name: &Ident) -> Diagnostic {
    let lower = name.name.to_ascii_lowercase();
    let suggestion = names()
        .chain(UNSUPPORTED.iter().copied())
        .filter(|n| n.len().abs_diff(lower.len()) <= 2 && similar(n, &lower))
        .min_by_key(|n| n.len().abs_diff(lower.len()));
    let diagnostic = Diagnostic::error(name.span, format!("unknown directive `{}`", name.name))
        .with_kind(ErrorKind::UnknownDirective);
    match suggestion {
        Some(s) => diagnostic.with_help(format!("did you mean `{s}`?")),
        None => diagnostic,
    }
}

fn similar(a: &str, b: &str) -> bool {
    let common = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    common + 2 >= a.len().max(b.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leb128_encodings() {
        let cases: &[(i64, bool, &[u8])] = &[
            (0, false, &[0]),
            (127, false, &[0x7f]),
            (128, false, &[0x80, 0x01]),
            (624_485, false, &[0xe5, 0x8e, 0x26]),
            (-1, true, &[0x7f]),
            (-128, true, &[0x80, 0x7f]),
            (63, true, &[0x3f]),
            (64, true, &[0xc0, 0x00]),
        ];
        for (value, signed, want) in cases {
            let mut out = Vec::new();
            leb128(&mut out, *value, *signed);
            assert_eq!(out, *want, "{value} signed={signed}");
        }
    }

    #[test]
    fn branch_and_jump_immediates() {
        assert_eq!(b_immediate(8) | 0x63, 0x0000_0463);
        assert_eq!(j_immediate(2048) | 0x6f, 0x0010_006f);
    }

    #[test]
    fn registry_names_are_lowercase_and_unique() {
        for (i, (name, _)) in DIRECTIVES.iter().enumerate() {
            assert_eq!(*name, name.to_ascii_lowercase());
            assert!(DIRECTIVES[i + 1..].iter().all(|(n, _)| n != name), "{name}");
        }
    }
}
