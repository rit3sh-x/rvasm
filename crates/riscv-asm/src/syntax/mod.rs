//! The front end: source text to a flat list of statements. It is purely
//! syntactic. Registers, mnemonics, sections and symbol values are the back
//! end's business.

pub(crate) mod ast;
mod lexer;
mod macros;
mod parser;
#[cfg(test)]
mod tests;
mod token;

use crate::diagnostic::Diagnostics;
use ast::Statement;

/// Lexes and parses `source`, expanding macros, `.rept`, `.irp` and
/// `.irpc`. Every span in the result points into `source`.
pub(crate) fn parse(source: &str) -> (Vec<Statement>, Diagnostics) {
    macros::expand(source)
}
