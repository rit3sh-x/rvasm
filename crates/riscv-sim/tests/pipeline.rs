//! Cycle counts for tiny sequences, computed by hand. `run` appends an `ebreak`, so N
//! instructions with no hazards retire N + 1 and take N + 5 cycles.  Every penalty below
//! adds one cycle to that.

mod common;

use riscv_isa::{Inst, IsaConfig, Op};
use riscv_sim::{
    BranchPredictor, CycleSpan, ForwardPath, HaltReason, LoadImage, SimConfig, SimSnapshot,
    SimStats, Simulator, StageName,
};

const A0: u8 = 10;
const A1: u8 = 11;
const A2: u8 = 12;
const A7: u8 = 17;
const S0: u8 = 8;
const SP: u8 = 2;

fn addi(rd: u8, rs1: u8, imm: i64) -> Inst {
    Inst {
        rd,
        rs1,
        imm,
        ..Inst::new(Op::Addi)
    }
}

fn add(rd: u8, rs1: u8, rs2: u8) -> Inst {
    Inst {
        rd,
        rs1,
        rs2,
        ..Inst::new(Op::Add)
    }
}

fn lw(rd: u8, rs1: u8, imm: i64) -> Inst {
    Inst {
        rd,
        rs1,
        imm,
        ..Inst::new(Op::Lw)
    }
}

fn sw(rs2: u8, rs1: u8, imm: i64) -> Inst {
    Inst {
        rs1,
        rs2,
        imm,
        ..Inst::new(Op::Sw)
    }
}

fn bne(rs1: u8, rs2: u8, imm: i64) -> Inst {
    Inst {
        rs1,
        rs2,
        imm,
        ..Inst::new(Op::Bne)
    }
}

fn pipelined(forwarding: bool, branch_prediction: BranchPredictor) -> SimConfig {
    SimConfig {
        pipeline: true,
        forwarding,
        branch_prediction,
    }
}

const FWD: SimConfig = SimConfig {
    pipeline: true,
    forwarding: true,
    branch_prediction: BranchPredictor::StaticNotTaken,
};

const NO_FWD: SimConfig = SimConfig {
    forwarding: false,
    ..FWD
};

fn image(insts: &[Inst]) -> LoadImage {
    let mut program = insts.to_vec();
    program.push(Inst::new(Op::Ebreak));
    common::image_of(IsaConfig::RV32IM, &program)
}

fn run(insts: &[Inst], config: SimConfig) -> (Simulator, SimStats) {
    let mut sim = Simulator::new(image(insts), config);
    let _ = sim.run(1000);
    assert!(sim.is_halted());
    assert_eq!(sim.snapshot().halt_reason, Some(HaltReason::Ebreak));
    let stats = sim.stats();
    (sim, stats)
}

/// The snapshot after `cycle` cycles.
fn at_cycle(insts: &[Inst], config: SimConfig, cycle: u64) -> SimSnapshot {
    let mut sim = Simulator::new(image(insts), config);
    let _ = sim.run(cycle);
    sim.snapshot()
}

fn fwd(from: StageName, to: StageName, register: &str) -> ForwardPath {
    ForwardPath {
        from,
        to,
        register: register.into(),
    }
}

fn span(first: u64, last: u64) -> Option<CycleSpan> {
    Some(CycleSpan { first, last })
}

#[test]
fn independent_alu_ops_reach_cpi_one_after_fill() {
    let prog: Vec<Inst> = (1..=5).map(|r| addi(r + 4, 0, i64::from(r))).collect();
    for config in [FWD, NO_FWD] {
        let (_, s) = run(&prog, config);
        assert_eq!(
            (s.cycles, s.instructions_retired, s.stalls, s.data_hazards),
            (10, 6, 0, 0)
        );
    }
    let long: Vec<Inst> = (0..400u32).map(|i| addi(5 + (i % 3) as u8, 0, 1)).collect();
    let (_, s) = run(&long, FWD);
    assert_eq!(s.cycles, 405);
    assert!((s.cpi - 405.0 / 401.0).abs() < 1e-9);
}

#[test]
fn back_to_back_raw() {
    let prog = [addi(A0, 0, 1), add(A1, A0, A0)];
    let (_, s) = run(&prog, FWD);
    assert_eq!((s.cycles, s.stalls, s.data_hazards), (7, 0, 1));
    assert_eq!(
        at_cycle(&prog, FWD, 4).forwards,
        [fwd(StageName::Ex, StageName::Ex, "a0")]
    );

    let (sim, s) = run(&prog, NO_FWD);
    assert_eq!((s.cycles, s.stalls, s.data_hazards), (9, 2, 1));
    let add_timing = sim.history().nth(1).unwrap();
    assert_eq!(
        add_timing.stages,
        [span(2, 2), span(3, 5), span(6, 6), span(7, 7), span(8, 8)],
        "add waits in ID until addi is in WB (cycle 5)"
    );
    let snap = at_cycle(&prog, NO_FWD, 4);
    assert_eq!(
        snap.events,
        ["stall: a0 waits for writeback of addi at 0x0"]
    );
    assert!(snap.pipeline[0].stalled && snap.pipeline[1].stalled && snap.pipeline[2].bubble);
    assert!(snap.forwards.is_empty());
}

#[test]
fn raw_at_distance_two() {
    let prog = [addi(A0, 0, 1), addi(A2, 0, 2), add(A1, A0, A2)];
    let (_, s) = run(&prog, FWD);
    assert_eq!((s.cycles, s.stalls), (8, 0));
    assert_eq!(
        at_cycle(&prog, FWD, 5).forwards,
        [
            fwd(StageName::Mem, StageName::Ex, "a0"),
            fwd(StageName::Ex, StageName::Ex, "a2")
        ]
    );
    let (_, s) = run(&prog, NO_FWD);
    assert_eq!((s.cycles, s.stalls), (10, 2));
}

#[test]
fn load_use() {
    let prog = [lw(A0, SP, 0), addi(A1, A0, 1)];
    let (sim, s) = run(&prog, FWD);
    assert_eq!((s.cycles, s.stalls), (8, 1));
    let timing = sim.history().nth(1).unwrap();
    assert_eq!(
        timing.stages,
        [span(2, 2), span(3, 4), span(5, 5), span(6, 6), span(7, 7)]
    );
    assert_eq!(
        at_cycle(&prog, FWD, 4).events,
        ["stall: load-use on a0 (lw at 0x0)"]
    );
    assert_eq!(
        at_cycle(&prog, FWD, 5).forwards,
        [fwd(StageName::Mem, StageName::Ex, "a0")]
    );

    let (_, s) = run(&prog, NO_FWD);
    assert_eq!((s.cycles, s.stalls), (9, 2));
}

#[test]
fn store_after_load_forwards_mem_to_mem() {
    let prog = [lw(A0, SP, 0), sw(A0, SP, 4)];
    let (_, s) = run(&prog, FWD);
    assert_eq!((s.cycles, s.stalls, s.data_hazards), (7, 0, 1));
    assert_eq!(
        at_cycle(&prog, FWD, 5).forwards,
        [fwd(StageName::Mem, StageName::Mem, "a0")]
    );

    let base_dependency = [lw(A0, SP, 0), sw(A1, A0, 0)];
    let (_, s) = run(&base_dependency, FWD);
    assert_eq!(
        (s.cycles, s.stalls),
        (8, 1),
        "the address needs the value in EX"
    );

    let (_, s) = run(&prog, NO_FWD);
    assert_eq!((s.cycles, s.stalls), (9, 2));
}

/// ```text
/// 0:  addi s0, zero, 2
/// 4:  addi a0, zero, 3      outer
/// 8:  addi a0, a0, -1       inner
/// 12: bne  a0, zero, -4     inner: T T N, twice
/// 16: addi s0, s0, -1
/// 20: bne  s0, zero, -16    outer: T N
/// 24: ebreak
/// ```
/// 20 instructions retire: 24 cycles with perfect prediction, plus 2 per penalty.
fn nested_loops() -> [Inst; 6] {
    [
        addi(S0, 0, 2),
        addi(A0, 0, 3),
        addi(A0, A0, -1),
        bne(A0, 0, -4),
        addi(S0, S0, -1),
        bne(S0, 0, -16),
    ]
}

#[test]
fn branch_predictors_on_nested_loops() {
    // Inner T T N T T N, outer T N.
    let cases = [
        (BranchPredictor::None, 24 + 2 * 8, 0, 0, 16, 0.0),
        (
            BranchPredictor::StaticNotTaken,
            24 + 2 * 5,
            5,
            5,
            0,
            3.0 / 8.0,
        ),
        (BranchPredictor::OneBit, 24 + 2 * 6, 6, 6, 0, 2.0 / 8.0),
        (BranchPredictor::TwoBit, 24 + 2 * 5, 5, 5, 0, 3.0 / 8.0),
    ];
    for (predictor, cycles, flushes, mispredictions, stalls, accuracy) in cases {
        let (sim, s) = run(&nested_loops(), pipelined(true, predictor));
        let got = (
            s.cycles,
            s.flushes,
            s.mispredictions,
            s.stalls,
            s.instructions_retired,
        );
        assert_eq!(
            got,
            (cycles, flushes, mispredictions, stalls, 20),
            "{predictor:?}"
        );
        assert_eq!(s.branches, 8);
        assert!(
            (s.prediction_accuracy - accuracy).abs() < 1e-9,
            "{predictor:?}"
        );
        assert_eq!(sim.snapshot().registers[usize::from(S0)], 0);
    }
}

#[test]
fn not_taken_branch_costs_nothing_when_predicted() {
    let prog = [addi(A0, 0, 1), bne(0, 0, 8), addi(A1, 0, 1), addi(A2, 0, 2)];
    for (predictor, cycles) in [
        (BranchPredictor::None, 11),
        (BranchPredictor::StaticNotTaken, 9),
        (BranchPredictor::OneBit, 9),
        (BranchPredictor::TwoBit, 9),
    ] {
        let (_, s) = run(&prog, pipelined(true, predictor));
        assert_eq!(s.cycles, cycles, "{predictor:?}");
    }
}

#[test]
fn taken_branch_flushes_if_and_id() {
    let prog = [
        addi(A0, 0, 1),
        bne(A0, 0, 8),
        addi(A1, 0, 1),
        addi(A2, 0, 2),
    ];
    let (sim, s) = run(&prog, FWD);
    assert_eq!((s.cycles, s.flushes, s.control_hazards), (10, 1, 1));
    assert_eq!(
        sim.snapshot().registers[usize::from(A1)],
        0,
        "the wrong-path addi never executes"
    );
    let snap = at_cycle(&prog, FWD, 4);
    assert_eq!(
        snap.events,
        ["flush: mispredicted bne at 0x4 (fetch redirected to 0xc)"]
    );
    assert!(snap.pipeline[0].flushed && snap.pipeline[1].flushed);
    assert_eq!(snap.pipeline[1].pc, Some(8));
    let snap = at_cycle(&prog, FWD, 5);
    assert_eq!(snap.pipeline[0].pc, Some(12));
    assert!(snap.pipeline[1].bubble && snap.pipeline[2].bubble);
}

#[test]
fn no_predictor_stalls_fetch_until_resolution() {
    let prog = [
        addi(A0, 0, 1),
        bne(A0, 0, 8),
        addi(A1, 0, 1),
        addi(A2, 0, 2),
    ];
    let config = pipelined(true, BranchPredictor::None);
    let snap = at_cycle(&prog, config, 3);
    assert_eq!(
        snap.events,
        ["stall: fetch waits for bne at 0x4 to resolve"]
    );
    assert!(snap.pipeline[0].bubble);
    let (_, s) = run(&prog, config);
    assert_eq!((s.cycles, s.stalls, s.flushes), (10, 2, 0));
}

#[test]
fn jumps_learn_through_the_btb() {
    let prog = [
        addi(S0, 0, 3),
        Inst {
            imm: 8,
            ..Inst::new(Op::Jal)
        },
        addi(A1, 0, 1),
        addi(S0, S0, -1),
        bne(S0, 0, -12),
    ];
    for (predictor, cycles) in [
        (BranchPredictor::StaticNotTaken, 15 + 2 * 5),
        (BranchPredictor::TwoBit, 15 + 2 * 3),
        (BranchPredictor::None, 15 + 2 * 6),
    ] {
        let (sim, s) = run(&prog, pipelined(true, predictor));
        assert_eq!(s.cycles, cycles, "{predictor:?}");
        assert_eq!(sim.snapshot().registers[usize::from(A1)], 0);
    }
}

#[test]
fn exit_drains_older_instructions_and_squashes_younger() {
    let prog = [
        addi(A0, 0, 7),
        addi(A7, 0, 93),
        Inst::new(Op::Ecall),
        addi(A1, 0, 1),
    ];
    let mut sim = Simulator::new(common::image_of(IsaConfig::RV32IM, &prog), FWD);
    let _ = sim.run(100);
    let snap = sim.snapshot();
    assert_eq!(
        (snap.halt_reason, snap.exit_code),
        (Some(HaltReason::Exit(7)), Some(7))
    );
    assert_eq!((snap.stats.cycles, snap.stats.instructions_retired), (7, 3));
    assert_eq!(
        sim.snapshot().registers[usize::from(A1)],
        0,
        "younger instruction squashed"
    );
    sim.reset();
    assert_eq!((sim.snapshot().cycle, sim.is_halted()), (0, false));
}

#[test]
fn falling_off_text_halts_when_the_fetch_reaches_ex() {
    let prog = [addi(A0, 0, 1), addi(A1, 0, 2)];
    let mut sim = Simulator::new(common::image_of(IsaConfig::RV32IM, &prog), FWD);
    let _ = sim.run(100);
    let snap = sim.snapshot();
    assert_eq!(snap.halt_reason, Some(HaltReason::EndOfText));
    assert_eq!((snap.stats.cycles, snap.stats.instructions_retired), (6, 2));
}

#[test]
fn non_pipelined_is_one_instruction_per_step() {
    let prog = [
        lw(A0, SP, 0),
        addi(A1, A0, 1),
        bne(A1, 0, 4),
        addi(A2, 0, 2),
    ];
    let mut sim = Simulator::new(
        image(&prog),
        SimConfig {
            pipeline: false,
            ..FWD
        },
    );
    sim.step();
    let snap = sim.snapshot();
    assert_eq!(snap.pipeline[2].disasm, "lw a0, 0(sp)");
    assert!(
        snap.pipeline
            .iter()
            .enumerate()
            .all(|(i, s)| i == 2 || s.bubble)
    );
    let _ = sim.run(100);
    let s = sim.stats();
    assert_eq!((s.cycles, s.instructions_retired, s.stalls), (5, 5, 0));
    assert_eq!(sim.snapshot().halt_reason, Some(HaltReason::Ebreak));
}
