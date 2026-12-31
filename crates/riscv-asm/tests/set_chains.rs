//! `.set` symbols whose values name later symbols are evaluated after layout.

use riscv_asm::{ErrorKind, IsaConfig, assemble};

/// `.set s0, s1` ... `.set s{len-1}, s{len}`, then `s{len}` as `end`.
fn chain(len: usize, end: &str) -> String {
    let mut source = String::new();
    for i in 0..len {
        source.push_str(&format!(".set s{i}, s{}\n", i + 1));
    }
    source.push_str(&format!(".set s{len}, {end}\n.data\n.word s0\n"));
    source
}

#[test]
fn a_long_alias_chain_resolves() {
    for len in [64, 65, 100] {
        let program = assemble(&chain(len, "0x1234"), &IsaConfig::RV32I);
        assert!(program.is_ok(), "{len}: {:?}", program.diagnostics);
        let data = &program.section(".data").expect(".data").bytes;
        assert_eq!(data, &0x1234u32.to_le_bytes(), "{len}");
    }
}

#[test]
fn a_long_chain_to_a_label_resolves() {
    let program = assemble(&(chain(65, "target") + "target:\n"), &IsaConfig::RV32I);
    assert!(program.is_ok(), "{:?}", program.diagnostics);
    let data = &program.section(".data").expect(".data").bytes;
    assert_eq!(data, &0x1000_0004u32.to_le_bytes());
}

#[test]
fn a_genuine_cycle_is_reported() {
    for len in [1, 2, 65] {
        let program = assemble(&chain(len, "s0"), &IsaConfig::RV32I);
        let first = program.diagnostics.iter().next();
        assert!(
            first.is_some_and(|d| d.kind == Some(ErrorKind::InvalidExpression)
                && d.message.contains("refers to itself")),
            "{len}: {:?}",
            program.diagnostics
        );
    }
}
