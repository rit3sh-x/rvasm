use riscv_asm::{Diagnostic, IsaConfig, Renderer, SourceMap, Span, assemble};

fn render(name: &str, source: &str) -> String {
    let target: IsaConfig = "rv32i".parse().expect("rv32i");
    let program = assemble(source, &target);
    Renderer::new(&SourceMap::new(name, source)).render_all(&program.diagnostics)
}

#[test]
fn renders_rustc_style_with_labels_and_help() {
    let source = "\
.macro bad
  addi a0, a0,
.endm
bad";
    assert_eq!(
        render("prog.s", source),
        "\
error: expected an operand, found end of line
 --> prog.s:2:15
  |
2 |   addi a0, a0,
  |               ^
...
4 | bad
  | --- in expansion of macro `bad`

"
    );
}

#[test]
fn renders_help_tabs_and_multibyte_columns() {
    assert_eq!(
        render("t.s", "\tli a0, %foo(x) # é"),
        "\
error: unknown relocation modifier `%foo`
 --> t.s:1:9
  |
1 |     li a0, %foo(x) # é
  |            ^^^^
  |
  = help: known modifiers: %hi, %lo, %pcrel_hi, %pcrel_lo, %tprel_hi, %tprel_lo, %tprel_add, %got_pcrel_hi

"
    );
}

#[test]
fn renders_color_codes_only_when_enabled() {
    let source = "nop";
    let map = SourceMap::new("t.s", source);
    let diagnostic =
        Diagnostic::warning(Span::new(0, 3), "useless").with_label(Span::new(0, 3), "here");
    let plain = Renderer::new(&map).render(&diagnostic);
    assert!(!plain.contains('\x1b'));
    assert!(plain.starts_with("warning: useless\n"));
    assert!(plain.contains("  | --- here\n"));
    let colored = Renderer::new(&map).with_color(true).render(&diagnostic);
    assert!(colored.starts_with("\x1b[1;33mwarning\x1b[0m\x1b[1m: useless\x1b[0m\n"));
}

#[test]
fn renders_spans_past_line_end_and_out_of_range() {
    let source = "a\nb";
    let map = SourceMap::new("t.s", source);
    let diagnostic =
        Diagnostic::error(Span::new(0, 99), "wide").with_label(Span::new(500, 600), "far");
    let rendered = Renderer::new(&map).render(&diagnostic);
    assert!(rendered.contains("1 | a\n  | ^\n"));
    assert!(rendered.contains("2 | b\n  |  - far\n"));
}
