mod common;

use riscv_isa::IsaConfig;
use riscv_sim::{HaltReason, LoadImage, ProgramHasErrors, SimConfig, Simulator};
use riscv_testkit::{Corpus, ProgramExpectation, fixtures};

const MAX_CYCLES: u64 = 50_000_000;

#[test]
fn fixture_programs_match_qemu_in_every_config() {
    let programs = common::programs();
    assert!(programs.len() >= 10, "found {} programs", programs.len());
    for program in programs {
        assert_runs_as_expected(&program.fixture.name, &program.image, &program.expected);
    }
}

#[test]
fn assembled_fixture_programs_match_qemu_in_every_config() {
    let sources = fixtures(Corpus::Programs);
    assert!(sources.len() >= 10, "found {} sources", sources.len());
    for fixture in sources {
        let program = riscv_asm::assemble(&fixture.source, &fixture.target);
        let image = LoadImage::from_program(&program)
            .unwrap_or_else(|e| panic!("{}: {e}: {:?}", fixture.name, program.diagnostics));
        assert_runs_as_expected(&fixture.name, &image, &fixture.program_expectation());
    }
}

#[test]
fn only_error_free_programs_load_and_text_ends_at_its_last_instruction() {
    let broken = riscv_asm::assemble("addi a0, zero\n", &IsaConfig::RV32I);
    assert_eq!(LoadImage::from_program(&broken), Err(ProgramHasErrors));

    let program = riscv_asm::assemble("addi a0, zero, 1\n.data\n.word 0x13\n", &IsaConfig::RV32I);
    let image = LoadImage::from_program(&program).unwrap();
    let mut sim = Simulator::new(image, SimConfig::default());
    let _ = sim.run(100);
    let snap = sim.snapshot();
    assert_eq!(
        (snap.halt_reason, snap.stats.instructions_retired),
        (Some(HaltReason::EndOfText), 1)
    );
}

fn assert_runs_as_expected(name: &str, image: &LoadImage, expected: &ProgramExpectation) {
    let mut baseline = None;
    for config in common::all_configs() {
        let mut sim = Simulator::new(image.clone(), config);
        let _ = sim.run(MAX_CYCLES);
        let snap = sim.snapshot();
        let label = format!("{name} under {config:?}");
        assert!(snap.halted, "{label}: did not halt");
        assert!(
            matches!(snap.halt_reason, Some(HaltReason::Exit(_))),
            "{label}: halted with {:?}",
            snap.halt_reason
        );
        assert_eq!(snap.console, expected.stdout, "{label}: console");
        assert_eq!(
            snap.exit_code.map(|c| c & 0xff),
            Some(i64::from(expected.exit_code)),
            "{label}: exit"
        );
        let arch = (
            snap.stats.instructions_retired,
            snap.registers,
            snap.fregisters,
        );
        let baseline = baseline.get_or_insert(arch);
        assert_eq!(
            *baseline, arch,
            "{label}: architectural state differs between configs"
        );
        if config.pipeline {
            assert!(
                snap.stats.cycles >= snap.stats.instructions_retired + 4,
                "{label}: cycles"
            );
        } else {
            assert_eq!(
                snap.stats.cycles, snap.stats.instructions_retired,
                "{label}: cycles"
            );
        }
    }
}

#[test]
fn snapshot_formats_registers_like_the_contract() {
    let rv64 = common::programs()
        .into_iter()
        .find(|p| p.fixture.name == "rv64_arith")
        .unwrap();
    let mut sim = Simulator::new(rv64.image, SimConfig::default());
    let _ = sim.run(MAX_CYCLES);
    let snap = sim.snapshot();
    let regs = snap.register_hex();
    assert_eq!(regs.len(), 32);
    assert!(
        regs.iter().all(|r| r.len() == 18 && r.starts_with("0x")),
        "XLEN/4 digits"
    );
    assert_eq!(
        snap.fregister_hex().map(|f| f[0].len()),
        Some(18),
        "FLEN 64 on rv64gc"
    );
    assert_eq!(
        snap.halt_reason.map(|r| r.to_string()).as_deref(),
        Some("exit")
    );

    let rv32 = common::programs()
        .into_iter()
        .find(|p| p.fixture.name == "gcd")
        .unwrap();
    let sim = Simulator::new(rv32.image, SimConfig::default());
    let snap = sim.snapshot();
    assert_eq!(snap.register_hex()[2], "0x7ffffff0");
    assert_eq!((snap.fregisters, snap.flen), (None, 0));
}
