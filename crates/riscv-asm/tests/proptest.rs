//! `assemble` never panics, and every span it reports lies inside the source
//! on character boundaries.

use proptest::prelude::*;
use riscv_asm::{IsaConfig, Span, assemble};

fn assert_in_bounds(source: &str, span: Span) {
    assert!(span.start <= span.end, "inverted span {span:?}");
    assert!(
        span.end <= source.len(),
        "span {span:?} past end {}",
        source.len()
    );
    assert!(source.is_char_boundary(span.start) && source.is_char_boundary(span.end));
}

fn check(source: &str, targets: &[&str]) {
    for target in targets {
        let target: IsaConfig = target.parse().expect("target");
        let program = assemble(source, &target);
        for diagnostic in &program.diagnostics {
            assert_in_bounds(source, diagnostic.span);
            for label in &diagnostic.labels {
                assert_in_bounds(source, label.span);
            }
        }
    }
}

const FRAGMENTS: &[&str] = &[
    "addi",
    "a0",
    "x1",
    "sp",
    ",",
    " ",
    "\n",
    ";",
    "(",
    ")",
    ":",
    "4",
    "0x1f",
    "1f",
    "1b",
    "-",
    "+",
    "*",
    "<<",
    "%hi",
    "%lo(",
    "%foo",
    ".",
    ".word",
    ".macro m a=1",
    ".endm",
    "m",
    "\\a",
    "\\@",
    "\\()",
    ".rept 2",
    ".rept",
    ".endr",
    ".irp r, a, b",
    ".irpc c, xy",
    "\\r",
    ".exitm",
    "\"s\\n\"",
    "\"",
    "'a'",
    "'",
    "# c",
    "/*",
    "*/",
    "//",
    "é",
    "😀",
    "@progbits",
    "=",
    "1.5e3",
    "0x1p4",
    "\\",
    ".purgem m",
    "lw a0, 4(sp)",
    ".option arch, +c",
    ".insn r 1, 2",
];

const LINES: &[&str] = &[
    "nop",
    "li a0, 0x7fffffff",
    "beqz a0, 1f",
    "1:",
    "j 1b",
    ".balign 8",
    ".word .",
    ".org 4",
    ".data",
    ".text",
    ".zero 3",
    "la a0, x",
    "x:",
    ".set x, x + 1",
    ".equ y, y",
    ".if x",
    ".else",
    ".endif",
    ".option norvc",
    ".option rvc",
    ".option pop",
    "c.nop",
    ".fill -1",
    ".byte 1 / 0",
    "call x",
    ".insn i 0x13, 0, a0, a0, x",
    "addi a0, a0, %pcrel_lo(x)",
    ".p2align 40",
    ".space 0x7fffffffffffffff",
    ".rept 3",
    ".endr",
    ".macro m a",
    ".endm",
    "m 1",
    ".section .foo",
    ".pushsection .bar",
    ".popsection",
    ".previous",
    ".globl x",
    ".sleb128 -1",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn arbitrary_text(source in "\\PC{0,200}") {
        check(&source, &["rv64gc"]);
    }

    #[test]
    fn token_soup(parts in prop::collection::vec(prop::sample::select(FRAGMENTS), 0..64)) {
        check(&parts.concat(), &["rv32imc"]);
    }

    #[test]
    fn assembly_like_lines(lines in prop::collection::vec(prop::sample::select(LINES), 0..40)) {
        check(&lines.join("\n"), &["rv32imc", "rv64gc"]);
    }
}
