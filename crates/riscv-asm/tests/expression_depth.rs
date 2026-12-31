//! Expression depth is bounded so that parsing, symbol substitution and
//! evaluation fit the 1 MiB stack a WASM build runs on. Every case runs
//! `assemble` on a thread with exactly that stack, in whatever profile the
//! tests are built.

use riscv_asm::{ErrorKind, IsaConfig, Program, assemble};

const LIMIT: usize = 128;
const STACK: usize = 1 << 20;

fn on_small_stack(source: String) -> Program {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || assemble(&source, &"rv64gc".parse::<IsaConfig>().expect("rv64gc")))
        .expect("spawn")
        .join()
        .expect("assemble panicked")
}

fn left_chained(depth: usize) -> String {
    vec!["1"; depth].join(" + ")
}

fn right_nested(depth: usize) -> String {
    format!("{}1{}", "(1 + ".repeat(depth - 1), ")".repeat(depth - 1))
}

fn unary_chained(depth: usize) -> String {
    format!("{}1", "- ".repeat(depth - 1))
}

fn contexts(expr: &str) -> [(&'static str, String); 3] {
    [
        (".word", format!(".data\n.word {expr}\n")),
        ("addi", format!("addi a0, a0, {expr}\n")),
        (".equ", format!(".equ x, {expr}\n.data\n.word x\n")),
    ]
}

type Shape = fn(usize) -> String;

fn shapes() -> [(&'static str, Shape); 3] {
    [
        ("left-chained", left_chained),
        ("right-nested", right_nested),
        ("unary-chained", unary_chained),
    ]
}

fn assert_too_deep(what: &str, program: &Program) {
    let first = program.diagnostics.iter().next();
    assert!(
        first.is_some_and(|d| d.kind == Some(ErrorKind::InvalidExpression)
            && d.message.contains("nested too deeply")),
        "{what}: {:?}",
        program.diagnostics
    );
}

#[test]
fn every_shape_at_the_limit_assembles() {
    for (shape, build) in shapes() {
        for (context, source) in contexts(&build(LIMIT)) {
            let program = on_small_stack(source);
            assert!(
                program.is_ok(),
                "{shape} in {context}: {:?}",
                program.diagnostics
            );
        }
    }
}

#[test]
fn every_shape_past_the_limit_is_reported() {
    for (shape, build) in shapes() {
        for (context, source) in contexts(&build(LIMIT + 1)) {
            assert_too_deep(&format!("{shape} in {context}"), &on_small_stack(source));
        }
    }
}

#[test]
fn long_left_chained_sum_is_reported_without_overflow() {
    let program = on_small_stack(format!(".dword {}\n", left_chained(600)));
    assert_too_deep("600 terms", &program);
}

#[test]
fn substitution_past_the_limit_is_reported() {
    let mut source = String::from("l:\n.set s0, l\n");
    for i in 1..LIMIT {
        source += &format!(".set s{i}, s{} + 1\n", i - 1);
    }
    source += &format!(".data\n.dword s{}\n", LIMIT - 1);
    let program = on_small_stack(source.clone());
    assert!(program.is_ok(), "{:?}", program.diagnostics);

    source += &format!(".dword s{} + 1\n", LIMIT - 1);
    assert_too_deep("one more level", &on_small_stack(source));
}

fn forward_chain(value_depth: usize) -> String {
    format!(
        ".data\n.dword s0{}\n.set s0, s1{}\n.set s1, l\nl:\n",
        " + 1".repeat(LIMIT - 1),
        " + 1".repeat(value_depth - 1)
    )
}

#[test]
fn forward_references_nest_within_the_limit() {
    let program = on_small_stack(forward_chain(LIMIT - 1));
    assert!(program.is_ok(), "{:?}", program.diagnostics);
    assert_too_deep("past the limit", &on_small_stack(forward_chain(LIMIT)));
}
