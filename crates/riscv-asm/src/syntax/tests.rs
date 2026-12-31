use super::ast::{DirectiveArgKind, ExprKind, Operand, Statement, StatementKind};
use super::lexer::lex;
use super::parse;
use super::token::{Direction, ModifierKind, TokenKind};

fn kinds(source: &str) -> Vec<TokenKind> {
    let (tokens, diagnostics) = lex(source);
    assert!(diagnostics.is_empty(), "{source:?}: {diagnostics:?}");
    tokens
        .into_iter()
        .map(|t| t.kind)
        .filter(|k| *k != TokenKind::Eof)
        .collect()
}

fn single(source: &str) -> TokenKind {
    let kinds = kinds(source);
    assert_eq!(kinds.len(), 1, "{source:?} lexed to {kinds:?}");
    kinds[0]
}

fn parse_ok(source: &str) -> Vec<String> {
    let (statements, diagnostics) = parse(source);
    assert!(diagnostics.is_empty(), "{source:?}: {diagnostics:?}");
    statements.iter().map(show).collect()
}

fn show(statement: &Statement) -> String {
    let (head, args): (&str, Vec<String>) = match &statement.kind {
        StatementKind::Label(name) => return format!("{}:", name.name),
        StatementKind::NumericLabel { number } => return format!("{number}:"),
        StatementKind::Instruction { mnemonic, operands } => {
            (&mnemonic.name, operands.iter().map(show_operand).collect())
        }
        StatementKind::Directive { name, args } => (
            &name.name,
            args.iter()
                .map(|arg| match &arg.kind {
                    DirectiveArgKind::Expr(expr) => expr.to_string(),
                    DirectiveArgKind::String(bytes) => {
                        format!("{:?}", String::from_utf8_lossy(bytes))
                    }
                    DirectiveArgKind::Type(ident) => format!("@{}", ident.name),
                    DirectiveArgKind::Empty => "<empty>".to_owned(),
                })
                .collect(),
        ),
    };
    format!("{head} {}", args.join(", ")).trim_end().to_owned()
}

fn show_operand(operand: &Operand) -> String {
    match operand {
        Operand::Expr(expr) => expr.to_string(),
        Operand::Memory {
            offset: Some(offset),
            base,
            ..
        } => format!("mem({offset}, {})", base.name),
        Operand::Memory {
            offset: None, base, ..
        } => format!("mem({})", base.name),
    }
}

#[test]
fn local_label_references() {
    let cases: &[(&str, u64, Direction)] = &[
        ("1f", 1, Direction::Forward),
        ("1b", 1, Direction::Backward),
        ("0b", 0, Direction::Backward),
        ("0f", 0, Direction::Forward),
        ("42b", 42, Direction::Backward),
    ];
    for &(source, number, direction) in cases {
        assert_eq!(
            single(source),
            TokenKind::LocalRef { number, direction },
            "{source}"
        );
    }
    assert_eq!(kinds("1:"), [TokenKind::Integer(1), TokenKind::Colon]);
}

#[test]
fn identifiers_and_directives() {
    let source = "fence.i amoadd.w.aqrl c.addi $x _y .word .L1 a.b$c";
    let (tokens, diagnostics) = lex(source);
    assert!(diagnostics.is_empty());
    let texts: Vec<&str> = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Ident)
        .map(|t| t.text(source))
        .collect();
    assert_eq!(
        texts,
        [
            "fence.i",
            "amoadd.w.aqrl",
            "c.addi",
            "$x",
            "_y",
            ".word",
            ".L1",
            "a.b$c"
        ]
    );
    assert_eq!(
        kinds(". + 4"),
        [TokenKind::Dot, TokenKind::Plus, TokenKind::Integer(4)]
    );
    assert_eq!(single("inf"), TokenKind::Ident);
}

#[test]
fn punctuation_and_operators() {
    use TokenKind::*;
    assert_eq!(
        kinds(", ( ) : + - * / % << >> & | ^ ~ ! == != < <= > >= && || = @ \\"),
        [
            Comma, LParen, RParen, Colon, Plus, Minus, Star, Slash, Percent, Shl, Shr, Amp, Pipe,
            Caret, Tilde, Bang, EqEq, NotEq, Lt, Le, Gt, Ge, AndAnd, OrOr, Eq, At, Backslash
        ]
    );
}

#[test]
fn relocation_modifiers() {
    for kind in ModifierKind::ALL {
        let source = kind.to_string();
        assert_eq!(single(&source), TokenKind::Modifier(kind), "{source}");
    }
    assert_eq!(kinds("%progbits"), [TokenKind::Percent, TokenKind::Ident]);
    assert_eq!(
        kinds("a % b"),
        [TokenKind::Ident, TokenKind::Percent, TokenKind::Ident]
    );
}

#[test]
fn comments_and_separators() {
    use TokenKind::*;
    let cases: &[(&str, &[TokenKind])] = &[
        ("nop # comment", &[Ident]),
        ("nop#comment", &[Ident]),
        ("# whole line", &[]),
        ("nop // comment", &[Ident]),
        ("nop /* inline */ nop", &[Ident, Ident]),
        ("nop /* multi\nline */ nop", &[Ident, Newline, Ident]),
        ("nop; nop\nnop", &[Ident, Semicolon, Ident, Newline, Ident]),
        ("a / b", &[Ident, Slash, Ident]),
    ];
    for &(source, expected) in cases {
        assert_eq!(kinds(source), expected, "{source}");
    }
    let source = "/* one\ntwo */ addi";
    let (tokens, _) = lex(source);
    let addi = tokens.iter().find(|t| t.kind == TokenKind::Ident);
    assert_eq!(addi.map(|t| t.span.start), Some(source.len() - 4));
}

#[test]
fn operand_shapes() {
    let cases: &[(&str, &str)] = &[
        ("nop", "nop"),
        ("ret", "ret"),
        ("addi a0, a1, -1", "addi a0, a1, -1"),
        ("add x1, x2, x3", "add x1, x2, x3"),
        ("lw a0, 4(sp)", "lw a0, mem(4, sp)"),
        ("lw a0, -8 (s0)", "lw a0, mem(-8, s0)"),
        ("sw a0, (sp)", "sw a0, mem(sp)"),
        ("lw a0, %lo(sym)(a1)", "lw a0, mem(%lo(sym), a1)"),
        ("lw a0, sym+4(a1)", "lw a0, mem((sym + 4), a1)"),
        ("lui a0, %hi(sym)", "lui a0, %hi(sym)"),
        (
            "auipc t0, %pcrel_hi(sym + 8)",
            "auipc t0, %pcrel_hi((sym + 8))",
        ),
        ("addi a0, t0, %pcrel_lo(1b)", "addi a0, t0, %pcrel_lo(1b)"),
        ("j 1f", "j 1f"),
        ("j .", "j ."),
        ("beq a0, a1, .+8", "beq a0, a1, (. + 8)"),
        ("fence rw, w", "fence rw, w"),
        ("fence.i", "fence.i"),
        ("fcvt.w.s a0, fa0, rtz", "fcvt.w.s a0, fa0, rtz"),
        ("csrrw x0, mstatus, a0", "csrrw x0, mstatus, a0"),
        (
            "amoadd.w.aqrl a0, a1, (a2)",
            "amoadd.w.aqrl a0, a1, mem(a2)",
        ),
        ("lr.w a0, 0(a1)", "lr.w a0, mem(0, a1)"),
        ("li a0, 'A'", "li a0, 65"),
        ("li a0, (4)", "li a0, 4"),
        ("jalr (t0)", "jalr mem(t0)"),
        ("li a0, (x) + 1", "li a0, (x + 1)"),
        ("c.addi a0, 1", "c.addi a0, 1"),
        ("ADDI A0, A0, 1", "ADDI A0, A0, 1"),
    ];
    for &(source, expected) in cases {
        assert_eq!(parse_ok(source), [expected], "{source}");
    }
}

#[test]
fn directive_shapes() {
    let cases: &[(&str, &str)] = &[
        (".text", ".text"),
        (".globl main", ".globl main"),
        (".word 1, 2, sym+4", ".word 1, 2, (sym + 4)"),
        (".byte 'a', 0x10", ".byte 97, 16"),
        (".ascii \"hi\\n\"", ".ascii \"hi\\n\""),
        (".string \"a\", \"b\"", ".string \"a\", \"b\""),
        (
            ".section .rodata,\"a\",@progbits",
            ".section .rodata, \"a\", @progbits",
        ),
        (
            ".section .init_array,\"aw\",%init_array",
            ".section .init_array, \"aw\", @init_array",
        ),
        (".section .text.startup", ".section .text.startup"),
        (".type main, @function", ".type main, @function"),
        (".size main, .-main", ".size main, (. - main)"),
        (".p2align 2,,8", ".p2align 2, <empty>, 8"),
        (".balign 4, 0", ".balign 4, 0"),
        (".option push", ".option push"),
        (".option norvc", ".option norvc"),
        (".option arch, +c", ".option arch, +c"),
        (".option arch, -c, +zba", ".option arch, -c, +zba"),
        (
            ".attribute arch, \"rv32i2p1\"",
            ".attribute arch, \"rv32i2p1\"",
        ),
        (".attribute 5, \"rv32i\"", ".attribute 5, \"rv32i\""),
        (".cfi_startproc", ".cfi_startproc"),
        (".cfi_def_cfa_offset 16", ".cfi_def_cfa_offset 16"),
        (".cfi_offset ra, -8", ".cfi_offset ra, -8"),
        (".file \"a.c\"", ".file \"a.c\""),
        (".file 1 \"a.c\"", ".file 1, \"a.c\""),
        (".loc 1 2 3", ".loc 1, 2, 3"),
        (
            ".insn r OP, 0, 0, a0, a1, a2",
            ".insn r, OP, 0, 0, a0, a1, a2",
        ),
        (".insn i 0x13, 0, a0, a1, 1", ".insn i, 19, 0, a0, a1, 1"),
        (".float 1.5, -2.0, inf, nan", ".float 1.5, -2.0, inf, nan"),
        (".equ x, 5", ".equ x, 5"),
        (".set y, x << 2", ".set y, (x << 2)"),
        ("z = 3 * 4", ".set z, (3 * 4)"),
        (".if x > 3", ".if (x > 3)"),
        (".ifdef x", ".ifdef x"),
        (".else", ".else"),
        (".endif", ".endif"),
        (".word %lo(sym)", ".word %lo(sym)"),
    ];
    for &(source, expected) in cases {
        assert_eq!(parse_ok(source), [expected], "{source}");
    }
}

#[test]
fn labels_and_separators() {
    assert_eq!(
        parse_ok("main: addi a0, a0, 1\n1: j 1b\n.L2:\nx: y: nop"),
        [
            "main:",
            "addi a0, a0, 1",
            "1:",
            "j 1b",
            ".L2:",
            "x:",
            "y:",
            "nop"
        ]
    );
    assert_eq!(
        parse_ok("nop; nop # a\nnop // b\n\n/* c */ nop /*\n*/ nop"),
        ["nop", "nop", "nop", "nop", "nop"]
    );
}

#[test]
fn precedence() {
    let cases: &[(&str, &str)] = &[
        ("1 + 2 * 3", "(1 + (2 * 3))"),
        ("1 * 2 + 3", "((1 * 2) + 3)"),
        ("1 - 2 - 3", "((1 - 2) - 3)"),
        ("8 / 4 / 2", "((8 / 4) / 2)"),
        ("1 << 2 + 3", "(1 << (2 + 3))"),
        ("1 < 2 << 3", "(1 < (2 << 3))"),
        ("1 == 2 < 3", "(1 == (2 < 3))"),
        ("1 & 2 == 3", "(1 & (2 == 3))"),
        ("1 ^ 2 & 3", "(1 ^ (2 & 3))"),
        ("1 | 2 ^ 3", "(1 | (2 ^ 3))"),
        ("1 && 2 | 3", "(1 && (2 | 3))"),
        ("1 || 2 && 3", "(1 || (2 && 3))"),
        ("-1 * 2", "(-1 * 2)"),
        ("~1 + !2", "(~1 + !2)"),
        ("-(1 + 2)", "-(1 + 2)"),
        ("- - 1", "--1"),
        ("10 % 3 * 2", "((10 % 3) * 2)"),
        ("1 != 2 >= 3", "(1 != (2 >= 3))"),
        ("a <= b > c", "((a <= b) > c)"),
        ("%hi(x) + 1", "(%hi(x) + 1)"),
    ];
    for &(expr, expected) in cases {
        assert_eq!(
            parse_ok(&format!(".word {expr}")),
            [format!(".word {expected}")],
            "{expr}"
        );
    }
}

#[test]
fn spans_cover_statements_operands_and_parentheses() {
    let source = "  lw a0, 4(sp) # load\n.word (1 + 2)\n.option arch, +zba_zbb";
    let (statements, _) = parse(source);
    assert_eq!(&source[statements[0].span.range()], "lw a0, 4(sp)");
    let StatementKind::Instruction { operands, .. } = &statements[0].kind else {
        panic!("expected an instruction");
    };
    assert_eq!(&source[operands[1].span().range()], "4(sp)");
    let Operand::Memory { base, .. } = &operands[1] else {
        panic!("expected a memory operand");
    };
    assert_eq!(&source[base.span.range()], "sp");

    let StatementKind::Directive { args, .. } = &statements[1].kind else {
        panic!("expected a directive");
    };
    let DirectiveArgKind::Expr(expr) = &args[0].kind else {
        panic!("expected an expression");
    };
    assert!(matches!(expr.kind, ExprKind::Binary { .. }));
    assert_eq!(&source[expr.span.range()], "(1 + 2)");

    let StatementKind::Directive { args, .. } = &statements[2].kind else {
        panic!("expected a directive");
    };
    assert_eq!(args[1].text, "+zba_zbb");
    assert_eq!(&source[args[1].span.range()], "+zba_zbb");
}

#[test]
fn macro_with_positional_and_default_arguments() {
    let source = "\
.macro push reg, size=4
  addi sp, sp, -\\size
  sw \\reg, 0(sp)
.endm
push a0
push a1, 8
push size=16, reg=t0";
    assert_eq!(
        parse_ok(source),
        [
            "addi sp, sp, -4",
            "sw a0, mem(0, sp)",
            "addi sp, sp, -8",
            "sw a1, mem(0, sp)",
            "addi sp, sp, -16",
            "sw t0, mem(0, sp)",
        ]
    );
}

#[test]
fn counter_and_concatenation() {
    let source = "\
.macro spin
.Lspin\\@: j .Lspin\\@
.endm
.macro op name, suffix
  \\name\\().\\suffix a0, a0, a1
.endm
spin
spin
op add, w";
    assert_eq!(
        parse_ok(source),
        [
            ".Lspin0:",
            "j .Lspin0",
            ".Lspin1:",
            "j .Lspin1",
            "add.w a0, a0, a1"
        ]
    );
}

#[test]
fn vararg_parameters_take_the_rest() {
    let source = "\
.macro words first:req, rest:vararg
  .word \\first, \\rest
.endm
words 1, 2, 3";
    assert_eq!(parse_ok(source), [".word 1, 2, 3"]);
}

#[test]
fn nested_macros_and_exitm() {
    let source = "\
.macro inner x
  li a0, \\x
  .exitm
  li a1, \\x
.endm
.macro outer y
  inner \\y
  inner \\y+1
.endm
outer 5";
    assert_eq!(parse_ok(source), ["li a0, 5", "li a0, (5 + 1)"]);
}

#[test]
fn rept_irp_irpc() {
    assert_eq!(parse_ok(".rept 3\nnop\n.endr"), ["nop", "nop", "nop"]);
    assert_eq!(parse_ok(".rept 0\nnop\n.endr\nret"), ["ret"]);
    assert_eq!(
        parse_ok(".rept 1 + 1\n.word 7\n.endr"),
        [".word 7", ".word 7"]
    );
    assert_eq!(
        parse_ok(".irp r, a0, a1, a2\n  mv \\r, zero\n.endr"),
        ["mv a0, zero", "mv a1, zero", "mv a2, zero"]
    );
    assert_eq!(
        parse_ok(".irpc c, 123\n.byte \\c\n.endr"),
        [".byte 1", ".byte 2", ".byte 3"]
    );
    assert_eq!(
        parse_ok(".rept 2\n.irp n, 1, 2\n.word \\n\n.endr\n.endr"),
        [".word 1", ".word 2", ".word 1", ".word 2"]
    );
}

#[test]
fn macro_defined_inside_expansion_is_usable_later() {
    let source = "\
.macro define_it
.macro later
nop
.endm
.endm
define_it
later";
    assert_eq!(parse_ok(source), ["nop"]);
}

#[test]
fn expanded_spans_point_at_original_source() {
    let source = ".macro load reg, off\n  lw \\reg, \\off(sp)\n.endm\nload a0, 12";
    let (statements, diagnostics) = parse(source);
    assert!(diagnostics.is_empty());
    let StatementKind::Instruction { mnemonic, operands } = &statements[0].kind else {
        panic!("expected an instruction");
    };
    assert_eq!(&source[mnemonic.span.range()], "lw");
    assert_eq!(&source[operands[0].span().range()], "a0");
    assert_eq!(
        operands[1].span().start,
        source.rfind("12").expect("argument")
    );
}
