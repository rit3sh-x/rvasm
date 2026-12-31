//! Diagnostics as callers see them: position, severity, kind and message,
//! and the labels macro expansion adds. Columns count UTF-16 code units.

use riscv_asm::{Program, SourceMap, assemble};

fn run(source: &str) -> Program {
    assemble(source, &"rv32imc".parse().expect("rv32imc"))
}

fn errors_of(source: &str, program: &Program) -> Vec<String> {
    let map = SourceMap::new("t.s", source);
    program
        .diagnostics
        .iter()
        .map(|d| {
            let position = map.position(d.span.start);
            let kind = d.kind.map(|k| format!("[{k}]")).unwrap_or_default();
            format!(
                "{}:{}: {}{kind}: {}",
                position.line, position.column, d.severity, d.message
            )
        })
        .collect()
}

fn errors(source: &str) -> Vec<String> {
    errors_of(source, &run(source))
}

fn check(cases: &[(&str, &[&str])]) {
    for &(source, expected) in cases {
        assert_eq!(errors(source), expected, "{source:?}");
    }
}

#[test]
fn malformed_literals_and_stray_characters() {
    check(&[
        (
            ".ascii \"abc",
            &["1:8: error[unterminated-string]: unterminated string literal"],
        ),
        (
            "li a0, 'a",
            &["1:8: error[syntax-error]: unterminated character literal"],
        ),
        (
            "li a0, ''",
            &["1:8: error[syntax-error]: empty character literal"],
        ),
        (
            "li a0, 'ab'",
            &["1:8: error[syntax-error]: character literal may only contain one character"],
        ),
        (
            "nop /* open",
            &["1:5: error[syntax-error]: unterminated block comment"],
        ),
        (
            ".ascii \"\\q\"",
            &["1:9: error[syntax-error]: unknown escape sequence `\\q`"],
        ),
        (
            ".ascii \"\\x\"",
            &["1:9: error[syntax-error]: missing hex digits in `\\x` escape"],
        ),
        (
            ".ascii \"\\777\"",
            &["1:9: error[syntax-error]: octal escape `\\777` is out of range"],
        ),
        (
            ".word 0x",
            &["1:7: error[invalid-number]: missing digits after `0x`"],
        ),
        (
            ".word 0b102",
            &["1:7: error[invalid-number]: invalid digit `2` in binary literal"],
        ),
        (
            ".word 09",
            &["1:7: error[invalid-number]: invalid digit `9` in octal literal"],
        ),
        (
            ".word 0o8",
            &["1:7: error[invalid-number]: invalid digit `8` in octal literal"],
        ),
        (
            ".word 12abc",
            &["1:7: error[invalid-number]: invalid suffix `abc` on numeric literal"],
        ),
        (
            ".double 0x1.8",
            &[
                "1:9: error[invalid-number]: hexadecimal floating-point literal requires a `p` exponent",
            ],
        ),
        (
            ".dword 18446744073709551616",
            &["1:8: error[invalid-number]: integer literal does not fit in 64 bits"],
        ),
        (
            "nop ? nop",
            &["1:5: error[syntax-error]: unexpected character `?`"],
        ),
        (
            "a ` b \"x\n\" c",
            &[
                "1:3: error[syntax-error]: unexpected character ```",
                "1:7: error[unterminated-string]: unterminated string literal",
                "2:1: error[unterminated-string]: unterminated string literal",
            ],
        ),
    ]);
}

#[test]
fn invalid_number_labels_the_bad_digit() {
    let source = ".word 0b102";
    let program = run(source);
    let labels: Vec<_> = program.diagnostics.as_slice()[0]
        .labels
        .iter()
        .map(|l| (&source[l.span.range()], l.message.as_str()))
        .collect();
    assert_eq!(labels, [("2", "not a binary digit")]);
}

#[test]
fn every_bad_line_is_reported_and_the_rest_still_assembles() {
    let source = "\
addi a0, a0,
lw a0, 4(
nop
li a0, 1 +
.word 1 2
sw a0, 4(8)
li a0, (1 + 2
addi a0 a1
, nop
lui a0, %foo(x)
lui a0, %hi x
\\x
beq a0, a1, ?
j done";
    let program = run(source);
    assert_eq!(
        errors_of(source, &program),
        [
            "1:13: error[syntax-error]: expected an operand, found end of line",
            "2:10: error[syntax-error]: expected a base register, found end of line",
            "4:11: error[syntax-error]: expected an expression, found end of line",
            "5:9: error[syntax-error]: expected `,` or end of line, found `2`",
            "6:10: error[syntax-error]: expected a base register, found `8`",
            "7:14: error[syntax-error]: expected `)`, found end of line",
            "8:9: error[syntax-error]: expected `,` or end of line, found `a1`",
            "9:1: error[syntax-error]: expected an instruction, directive or label, found `,`",
            "10:9: error[invalid-relocation]: unknown relocation modifier `%foo`",
            "11:13: error[syntax-error]: expected `(` after `%hi`, found `x`",
            "12:1: error[syntax-error]: unexpected `\\` outside of a macro body",
            "13:13: error[syntax-error]: unexpected character `?`",
            "14:3: error[undefined-symbol]: undefined symbol `done`",
        ]
    );
    let lines: Vec<u32> = program.listing.iter().map(|l| l.line).collect();
    assert_eq!(lines, [3]);
}

#[test]
fn unclosed_paren_points_back_at_the_opener() {
    let source = "li a0, (1 + 2";
    let program = run(source);
    assert_eq!(
        errors_of(source, &program),
        ["1:14: error[syntax-error]: expected `)`, found end of file"]
    );
    let labels: Vec<_> = program.diagnostics.as_slice()[0]
        .labels
        .iter()
        .map(|l| (l.span.start, l.message.as_str()))
        .collect();
    assert_eq!(labels, [(7, "unclosed `(`")]);
}

#[test]
fn columns_count_utf16_units_after_non_ascii() {
    let source = "# 😀 é\n.ascii \"😀\" ?\n.ascii \"😀é\", ?\n# 😀😀\nli a0, )";
    let program = run(source);
    assert_eq!(
        errors_of(source, &program),
        [
            "2:13: error[syntax-error]: unexpected character `?`",
            "3:15: error[syntax-error]: unexpected character `?`",
            "5:8: error[syntax-error]: expected an expression, found `)`",
        ]
    );
    let map = SourceMap::new("t.s", source);
    let columns: Vec<_> = program
        .diagnostics
        .iter()
        .map(|d| {
            let p = map.position(d.span.start);
            (p.column, p.char_column)
        })
        .collect();
    assert_eq!(columns, [(13, 12), (15, 14), (8, 8)]);
}

fn balanced(terms: usize) -> String {
    if terms == 1 {
        "1".to_owned()
    } else {
        format!(
            "({} + {})",
            balanced(terms / 2),
            balanced(terms - terms / 2)
        )
    }
}

#[test]
fn expression_limits_are_reported_without_overflow() {
    let nested = format!(".word {}1{}", "(".repeat(5000), ")".repeat(5000));
    let long_sum = format!(".word {}", vec!["1"; 2000].join(" + "));
    let wide = format!(".word {}", balanced(2000));
    let unary = format!(".word {}1", "-".repeat(300));
    check(&[
        (
            &nested,
            &["1:135: error[invalid-expression]: expression is nested too deeply (limit 128)"],
        ),
        (
            &long_sum,
            &["1:517: error[invalid-expression]: expression is nested too deeply (limit 128)"],
        ),
        (
            &wide,
            &[
                "1:2994: error[invalid-expression]: expression is too complex (more than 1000 terms)",
            ],
        ),
        (
            &unary,
            &["1:135: error[invalid-expression]: expression is nested too deeply (limit 128)"],
        ),
    ]);
}

#[test]
fn macro_and_repeat_errors() {
    check(&[
        (
            ".macro m\nnop",
            &["1:1: error[invalid-directive]: `.macro` is never closed"],
        ),
        (
            ".rept 2\nnop",
            &["1:1: error[invalid-directive]: `.rept` is never closed"],
        ),
        (
            ".endm",
            &["1:1: error[invalid-directive]: `.endm` without a matching `.macro`"],
        ),
        (
            ".endr",
            &[
                "1:1: error[invalid-directive]: `.endr` without a matching `.rept`, `.irp` or `.irpc`",
            ],
        ),
        (
            ".exitm",
            &["1:1: error[invalid-directive]: `.exitm` outside of a macro"],
        ),
        (
            ".rept x\nnop\n.endr",
            &["1:7: error[invalid-directive]: `.rept` count must be a constant expression"],
        ),
        (
            ".rept -1\nnop\n.endr",
            &["1:7: error[invalid-directive]: `.rept` count must not be negative (found -1)"],
        ),
        (
            ".rept 2 > 1\nnop\n.endr",
            &["1:7: error[invalid-directive]: `.rept` count must not be negative (found -1)"],
        ),
        (
            ".rept 1/0\nnop\n.endr",
            &["1:9: error[invalid-expression]: division by zero"],
        ),
        (
            ".macro m\n.endm\n.macro m\n.endm",
            &["3:8: error[invalid-directive]: macro `m` is already defined"],
        ),
        (
            ".macro m a\n.endm\nm 1, 2",
            &[
                "3:6: error[invalid-directive]: too many arguments to macro `m` (expected 1, found 2)",
            ],
        ),
        (
            ".macro m a\n.endm\nm b=1",
            &["3:3: error[invalid-directive]: macro `m` has no parameter named `b`"],
        ),
        (
            ".macro m a:req\n.endm\nm",
            &[
                "3:1: error[invalid-directive]: missing value for required parameter `a` of macro `m`",
            ],
        ),
        (
            ".macro\n.endm",
            &["1:7: error[syntax-error]: expected a macro name after `.macro`, found end of line"],
        ),
        (
            ".macro m a a\n.endm",
            &["1:12: error[invalid-directive]: duplicate parameter `a` in macro `m`"],
        ),
        (
            ".macro m\nnop\n.endm\n.purgem m\nm\n.purgem m",
            &[
                "5:1: error[unknown-mnemonic]: unknown instruction `m`",
                "6:9: error[invalid-directive]: macro `m` is not defined",
            ],
        ),
    ]);
}

#[test]
fn errors_inside_expansions_point_at_the_body_and_label_the_call() {
    let source = "\
.macro bad x
  addi a0, a0,
  li a1, \\x +
.endm
bad 3";
    let program = run(source);
    assert_eq!(
        errors_of(source, &program),
        [
            "2:15: error[syntax-error]: expected an operand, found end of line",
            "3:14: error[syntax-error]: expected an expression, found end of line",
        ]
    );
    for diagnostic in &program.diagnostics {
        let labels: Vec<_> = diagnostic
            .labels
            .iter()
            .map(|l| (l.message.as_str(), &source[l.span.range()]))
            .collect();
        assert_eq!(labels, [("in expansion of macro `bad`", "bad 3")]);
    }
}

#[test]
fn nested_expansion_labels_innermost_first() {
    let program = run(".macro a\n  li a0,\n.endm\n.macro b\n  a\n.endm\nb");
    let labels: Vec<&str> = program.diagnostics.as_slice()[0]
        .labels
        .iter()
        .map(|l| l.message.as_str())
        .collect();
    assert_eq!(
        labels,
        ["in expansion of macro `a`", "in expansion of macro `b`"]
    );
}

#[test]
fn expansion_depth_and_size_are_limited() {
    let messages = |source: &str| -> Vec<String> {
        run(source)
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect()
    };
    assert_eq!(
        messages(".macro r\nr\n.endm\nr"),
        ["expansion nested too deeply (limit 64)"]
    );
    assert_eq!(
        messages(".rept 100000\n.rept 100000\nnop\n.endr\n.endr"),
        ["expansion exceeds the limit of 4194304 bytes"]
    );
}

#[test]
fn macro_bodies_are_lexed_only_when_expanded() {
    let program = run(".data\n.macro m s\n.ascii \"\\s\"\n.endm");
    assert!(program.diagnostics.is_empty(), "{:?}", program.diagnostics);
    let program = run(".data\n.macro m s\n.ascii \"\\s\"\n.endm\nm x");
    assert!(program.diagnostics.is_empty(), "{:?}", program.diagnostics);
    assert_eq!(
        program.section(".data").map(|s| s.bytes.clone()),
        Some(b"x".to_vec())
    );
}
