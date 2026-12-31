//! Values the assembler computes from source text: literals, string escapes
//! and expressions, observed as the data bytes they assemble to.

use riscv_asm::{ErrorKind, IsaConfig, Program, assemble};

fn rv64() -> IsaConfig {
    "rv64gc".parse().expect("rv64gc")
}

fn data(directive: &str, operand: &str) -> Vec<u8> {
    let source =
        format!(".equ x, 10\n.equ big, 0x7fffffffffffffff\n.data\n{directive} {operand}\n");
    let program = assemble(&source, &rv64());
    assert!(program.is_ok(), "{operand}: {:?}", program.diagnostics);
    program
        .section(".data")
        .map(|s| s.bytes.clone())
        .unwrap_or_default()
}

fn dword(operand: &str) -> i64 {
    let bytes = data(".dword", operand);
    i64::from_le_bytes(bytes.try_into().expect("eight bytes"))
}

#[test]
fn integer_literals() {
    let cases: &[(&str, u64)] = &[
        ("0", 0),
        ("42", 42),
        ("1_000_000", 1_000_000),
        ("0x2A", 42),
        ("0XfF", 255),
        ("0xdead_beef", 0xdead_beef),
        ("0b1010", 10),
        ("0B1_1", 3),
        ("0o17", 15),
        ("0O7", 7),
        ("017", 15),
        ("00", 0),
        ("0xffffffffffffffff", u64::MAX),
        ("18446744073709551615", u64::MAX),
        ("'a'", 97),
        ("'\\n'", 10),
        ("'\\''", 39),
        ("'\\x41'", 65),
        ("'\\101'", 65),
        ("'\\0'", 0),
        ("'é'", 0xe9),
    ];
    for &(literal, value) in cases {
        assert_eq!(dword(literal) as u64, value, "{literal}");
    }
}

#[test]
fn float_literals() {
    let cases: &[(&str, f64)] = &[
        ("1.5", 1.5),
        ("1e-3", 1e-3),
        ("2E+2", 200.0),
        ("0.25", 0.25),
        ("1_0.5", 10.5),
        ("0x1p4", 16.0),
        ("0x1.8p1", 3.0),
        ("0x10p-4", 1.0),
        ("-2.0", -2.0),
        ("inf", f64::INFINITY),
    ];
    for &(literal, value) in cases {
        assert_eq!(data(".double", literal), value.to_le_bytes(), "{literal}");
    }
    let nan = f64::from_le_bytes(data(".double", "nan").try_into().expect("eight bytes"));
    assert!(nan.is_nan());
}

#[test]
fn string_escapes() {
    let cases: &[(&str, &[u8])] = &[
        (r#""plain""#, b"plain"),
        (r#""\n\t\r\\\"\'\0""#, b"\n\t\r\\\"'\0"),
        (r#""\a\b\f\v""#, &[7, 8, 12, 11]),
        (r#""\x41\x4a""#, b"AJ"),
        (r#""\101\60\0""#, b"A0\0"),
        (r#""\1234""#, b"S4"),
        (r#""é""#, "é".as_bytes()),
        (r#""a#b//c""#, b"a#b//c"),
    ];
    for &(literal, bytes) in cases {
        assert_eq!(data(".ascii", literal), bytes, "{literal}");
    }
}

#[test]
fn expressions_follow_llvm_semantics() {
    let cases: &[(&str, i64)] = &[
        ("1 + 2 * 3", 7),
        ("(1 + 2) * 3", 9),
        ("1 << 2 + 3", 32),
        ("10 % 3 * 2", 2),
        ("-7 / 2", -3),
        ("-7 % 2", -1),
        ("1 << 4", 16),
        ("1 << 63", i64::MIN),
        ("1 << 64", 1),
        ("~0 << 12", -4096),
        ("-1024 >> 2", 0x3fff_ffff_ffff_ff00),
        ("-1 >> 60", 15),
        ("~0", -1),
        ("!0", 1),
        ("!5", 0),
        ("+3", 3),
        ("3 == 3", -1),
        ("3 != 3", 0),
        ("2 < 3", -1),
        ("2 <= 2", -1),
        ("2 > 3", 0),
        ("3 >= 4", 0),
        ("6 & 3", 2),
        ("6 ^ 3", 5),
        ("6 | 3", 7),
        ("2 && 3", 1),
        ("2 && 0", 0),
        ("0 || 7", 1),
        ("0 || 0", 0),
        ("0xffffffffffffffff", -1),
        ("big + 1", i64::MIN),
        ("-big - 2", i64::MAX),
        ("(-big - 1) / -1", i64::MIN),
        ("(-big - 1) % -1", 0),
        ("x * 2 + 4", 24),
        ("'a' + 1", 98),
    ];
    for &(expr, value) in cases {
        assert_eq!(dword(expr), value, "{expr}");
    }
}

#[test]
fn expression_errors_point_at_the_culprit() {
    let cases: &[(&str, &str, ErrorKind, &str)] = &[
        (
            ".word 1 / (2 - 2)",
            "(2 - 2)",
            ErrorKind::InvalidExpression,
            "division by zero",
        ),
        (
            ".word 1.5",
            "1.5",
            ErrorKind::InvalidExpression,
            "floating-point literal in an integer expression",
        ),
        (
            ".word %hi(4) + 1",
            "%hi(4)",
            ErrorKind::InvalidRelocation,
            "relocation operator `%hi` must be the whole operand",
        ),
        (
            ".fill a + b, 1",
            "a + b",
            ErrorKind::NonConstantExpression,
            "expression must be constant here, but `a` is not",
        ),
    ];
    for &(source, culprit, kind, message) in cases {
        let program: Program = assemble(source, &rv64());
        let found: Vec<_> = program
            .diagnostics
            .iter()
            .map(|d| (&source[d.span.range()], d.kind, d.message.as_str()))
            .collect();
        assert_eq!(found, [(culprit, Some(kind), message)], "{source}");
    }
}
