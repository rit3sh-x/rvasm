use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, ErrorKind};
use crate::program::{Binding, Visibility};
use crate::span::Span;
use crate::syntax::ast::Expr;

#[derive(Debug, Clone)]
pub(crate) enum SymDef {
    /// Defined before item `index` of input section `section`.
    Label {
        section: usize,
        index: usize,
    },
    Const(i64),
    /// A `.set`/`.equ` whose value depends on labels; already rewritten.
    Value(Expr),
}

#[derive(Debug)]
pub(crate) struct SymbolEntry {
    pub name: String,
    pub def: Option<SymDef>,
    pub def_span: Option<Span>,
    pub binding: Binding,
    pub visibility: Visibility,
    /// `.set`/`.equ` symbols may be defined again.
    pub redefinable: bool,
    pub synthetic: bool,
}

#[derive(Debug, Default)]
pub(crate) struct SymbolTable {
    by_name: HashMap<String, usize>,
    pub entries: Vec<SymbolEntry>,
}

impl SymbolTable {
    pub fn get(&self, name: &str) -> Option<&SymbolEntry> {
        self.by_name.get(name).map(|&i| &self.entries[i])
    }

    pub fn entry(&mut self, name: &str) -> &mut SymbolEntry {
        let index = *self.by_name.entry(name.to_owned()).or_insert_with(|| {
            self.entries.push(SymbolEntry {
                name: name.to_owned(),
                def: None,
                def_span: None,
                binding: Binding::Local,
                visibility: Visibility::Default,
                redefinable: false,
                synthetic: is_synthetic(name),
            });
            self.entries.len() - 1
        });
        &mut self.entries[index]
    }

    pub fn define(
        &mut self,
        name: &str,
        def: SymDef,
        span: Span,
        redefinable: bool,
        synthetic: bool,
    ) -> Result<(), Diagnostic> {
        let entry = self.entry(name);
        if let Some(previous) = entry.def_span
            && !(entry.redefinable && redefinable)
        {
            let mut diagnostic = Diagnostic::error(
                span,
                format!("symbol `{}` is already defined", describe(name)),
            )
            .with_kind(ErrorKind::DuplicateSymbol);
            if !synthetic {
                diagnostic = diagnostic.with_label(previous, "previous definition here");
            }
            return Err(diagnostic);
        }
        entry.def = Some(def);
        entry.def_span = Some(span);
        entry.redefinable = redefinable;
        entry.synthetic |= synthetic;
        Ok(())
    }
}

const NUMERIC_MARK: char = '\u{2}';
const TEMPORARY_MARK: char = '\u{1}';

pub(crate) fn numeric_name(number: u64, ordinal: u64) -> String {
    format!("{number}{NUMERIC_MARK}{ordinal}")
}

pub(crate) fn temporary_name(index: usize) -> String {
    format!("{TEMPORARY_MARK}{index}")
}

fn is_synthetic(name: &str) -> bool {
    name.contains(NUMERIC_MARK) || name.starts_with(TEMPORARY_MARK)
}

pub(crate) fn describe(name: &str) -> String {
    match name.split_once(NUMERIC_MARK) {
        Some((number, _)) => number.to_owned(),
        None if name.starts_with(TEMPORARY_MARK) => ".".to_owned(),
        None => name.to_owned(),
    }
}

pub(crate) fn undefined_message(name: &str) -> String {
    match name.split_once(NUMERIC_MARK) {
        Some((number, _)) => {
            format!("no local label `{number}:` after this reference `{number}f`")
        }
        None => format!("undefined symbol `{name}`"),
    }
}
