//! The assembler's own words, read from the tables that implement them.

use riscv_isa::IsaConfig;

use super::{directive, pseudo};
use crate::syntax::ast::ModifierKind;

/// Words the assembler accepts beyond instructions, registers and CSRs, for
/// highlighting and completion. Every list is read from the table that
/// implements it, so it cannot drift from what [`assemble`](crate::assemble)
/// does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxVocabulary {
    /// Pseudo-instruction mnemonics with a form `target` accepts, in table order.
    pub pseudos: Vec<&'static str>,
    /// Directives that assemble, with the leading `.`. The `.cfi_*`,
    /// conditional (`.if`) and macro (`.macro`, `.rept`) families are not listed.
    pub directives: Vec<&'static str>,
    /// First arguments of `.option`.
    pub option_args: Vec<&'static str>,
    /// Relocation operators a linked image resolves, without the leading `%`.
    pub reloc_operators: Vec<&'static str>,
}

/// The vocabulary of [`assemble`](crate::assemble) on `target`.
pub fn syntax_vocabulary(target: &IsaConfig) -> SyntaxVocabulary {
    SyntaxVocabulary {
        pseudos: pseudo::available(target),
        directives: directive::names().collect(),
        option_args: directive::OPTIONS.to_vec(),
        reloc_operators: ModifierKind::ALL
            .into_iter()
            .filter(|kind| kind.links())
            .map(ModifierKind::name)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asm::operand::Class;
    use crate::{ErrorKind, Program, assemble};

    fn errors(program: &Program) -> Vec<String> {
        program
            .diagnostics
            .iter()
            .filter(|d| d.kind.is_some())
            .map(|d| d.message.clone())
            .collect()
    }

    fn operand(class: Class) -> &'static str {
        match class {
            Class::X => "a0",
            Class::F => "fa0",
            Class::Imm => "0",
            Class::Symbol => "sym",
            Class::Csr => "mscratch",
            Class::Mem => "0(a0)",
            Class::MemNoOffset => "(a0)",
            Class::Fence => "rw",
            Class::Rm => "rne",
        }
    }

    /// Whether some row of `mnemonic` assembles cleanly on `target`.
    fn accepts(mnemonic: &str, target: &IsaConfig) -> bool {
        pseudo::lookup(mnemonic).any(|def| {
            let operands: Vec<&str> = def.operands.iter().map(|c| operand(*c)).collect();
            assemble(
                &format!("sym:\n{mnemonic} {}\n", operands.join(", ")),
                target,
            )
            .is_ok()
        })
    }

    #[test]
    fn listed_pseudos_are_exactly_those_the_target_accepts() {
        for (id, target) in IsaConfig::PRESETS {
            let listed = syntax_vocabulary(&target).pseudos;
            let mut all: Vec<&str> = pseudo::mnemonics().collect();
            all.dedup();
            for mnemonic in all {
                let accepted = accepts(mnemonic, &target);
                assert_eq!(
                    listed.contains(&mnemonic),
                    accepted,
                    "{id}: `{mnemonic}` listed must match accepted"
                );
            }
        }
        let rv32i = syntax_vocabulary(&"rv32i".parse().expect("preset")).pseudos;
        let rv64gc = syntax_vocabulary(&"rv64gc".parse().expect("preset")).pseudos;
        for not_on_rv32i in ["sext.w", "negw", "fmv.s", "ld"] {
            assert!(!rv32i.contains(&not_on_rv32i) && rv64gc.contains(&not_on_rv32i));
        }
    }

    /// Arguments that make each directive assemble on its own.
    fn sample_args(directive: &str) -> &'static str {
        match directive {
            ".section" | ".pushsection" => ".foo",
            ".globl" | ".global" | ".local" | ".weak" | ".hidden" | ".internal" | ".protected" => {
                "sym"
            }
            ".type" => "sym, @function",
            ".size" => "sym, 4",
            ".float" | ".single" | ".double" => "1.5",
            ".ascii" | ".asciz" | ".string" => "\"hi\"",
            ".fill" => "1, 1, 0",
            ".align" | ".p2align" | ".p2alignw" | ".p2alignl" => "2",
            ".balign" | ".balignw" | ".balignl" => "4",
            ".org" => "8",
            ".equ" | ".set" | ".equiv" => "k, 1",
            ".comm" | ".lcomm" => "buf, 4",
            ".attribute" => "5, \"rv32i2p1\"",
            ".insn" => "0x00000013",
            ".option" => "norelax",
            ".error" | ".warning" | ".print" => "\"message\"",
            ".file" | ".ident" => "\"x\"",
            ".loc" => "1 1 1",
            ".addrsig_sym" => "sym",
            ".gnu_attribute" => "4, 1",
            ".popsection" | ".previous" | ".addrsig" | ".loc_mark_labels" | ".text" | ".data"
            | ".bss" | ".rodata" | ".sdata" | ".sbss" | ".tdata" | ".tbss" => "",
            _ => "1",
        }
    }

    #[test]
    fn listed_directives_assemble() {
        let target: IsaConfig = "rv32i".parse().expect("preset");
        for directive in syntax_vocabulary(&target).directives {
            let prelude = if matches!(directive, ".popsection") {
                ".pushsection .foo\n"
            } else if matches!(directive, ".previous") {
                ".data\n.text\n"
            } else {
                ""
            };
            let source = format!("sym:\n{prelude}{directive} {}\n", sample_args(directive));
            let program = assemble(&source, &target);
            let errors = errors(&program);
            if directive == ".error" {
                assert!(
                    program
                        .diagnostics
                        .iter()
                        .all(|d| d.kind != Some(ErrorKind::UnknownDirective)),
                    "{source}: {errors:?}"
                );
            } else {
                assert!(errors.is_empty(), "{source}: {errors:?}");
            }
        }
    }

    #[test]
    fn listed_options_assemble() {
        let target: IsaConfig = "rv32i".parse().expect("preset");
        for option in syntax_vocabulary(&target).option_args {
            let source = match option {
                "pop" => ".option push\n.option pop\n".to_owned(),
                "arch" => ".option arch, +m\n".to_owned(),
                _ => format!(".option {option}\n"),
            };
            assert!(assemble(&source, &target).is_ok(), "{source}");
        }
    }

    #[test]
    fn listed_reloc_operators_assemble() {
        let target: IsaConfig = "rv32i".parse().expect("preset");
        for operator in syntax_vocabulary(&target).reloc_operators {
            let use_of = match operator {
                "hi" => "lui a0, %hi(sym)",
                "lo" => "addi a0, a0, %lo(sym)",
                "pcrel_hi" => "auipc a0, %pcrel_hi(sym)",
                "pcrel_lo" => "1: auipc a0, %pcrel_hi(sym)\naddi a0, a0, %pcrel_lo(1b)",
                other => panic!("add a sample use of `%{other}`"),
            };
            let source = format!("sym:\n{use_of}\n");
            let program = assemble(&source, &target);
            assert!(program.is_ok(), "{source}: {:?}", errors(&program));
        }
    }
}
