//! A RISC-V assembler that produces a flat, fully linked image.
//!
//! The known divergences from LLVM are these. `li` never uses the shorter
//! Zba, Zbb or Zbs sequences. `.cfi_*` produces no `.eh_frame`. `.insn`
//! accepts a raw word. `la rd, constant` is rejected. `.set` of an expression
//! that names a label captures it when the directive runs.

mod asm;
mod diagnostic;
mod elf;
mod program;
mod render;
mod source;
mod span;
mod syntax;

pub use asm::{Layout, SyntaxVocabulary, assemble, assemble_with, syntax_vocabulary};
pub use diagnostic::{Diagnostic, Diagnostics, ErrorKind, Label, Renderer, Severity};
pub use elf::ElfError;
pub use program::{
    Attribute, Binding, LineKind, ListingLine, Program, Section, SectionKind, Stats, Symbol,
    SymbolKind, Visibility,
};
pub use render::Image;
pub use riscv_isa::IsaConfig;
pub use source::{Position, SourceMap, SourceRange};
pub use span::Span;
