use riscv_isa::{Inst, IsaConfig, Op, RoundingMode};

use super::Effects;
use crate::hart::{Fault, HaltReason, Hart};
use crate::image::LoadImage;

const NEG1: u64 = u64::MAX;

fn isa(s: &str) -> IsaConfig {
    s.parse().unwrap()
}

fn hart(isa: IsaConfig) -> Hart {
    Hart::new(&LoadImage {
        isa,
        entry: 0,
        segments: Vec::new(),
        text_range: 0..0,
    })
}

fn exec(h: &mut Hart, inst: Inst) -> Result<Effects, Fault> {
    let mut fx = Effects::new(4);
    h.execute(&inst, 0, &mut fx)?;
    h.accrue_fflags(&fx);
    Ok(fx)
}

/// Each case: `op`, `x5`, `x6`, `imm`, expected `x7` (given as an XLEN pattern).
fn check_alu(isa: IsaConfig, cases: &[(Op, u64, u64, i64, u64)]) {
    for &(op, a, b, imm, want) in cases {
        let mut h = hart(isa);
        h.x[5] = h.sext(a);
        h.x[6] = h.sext(b);
        let inst = Inst {
            rd: 7,
            rs1: 5,
            rs2: 6,
            imm,
            ..Inst::new(op)
        };
        let _ = exec(&mut h, inst).unwrap();
        assert_eq!(
            h.x[7],
            h.sext(want),
            "{isa} {op:?} a={a:#x} b={b:#x} imm={imm}"
        );
    }
}

#[test]
fn rv32i_alu() {
    check_alu(
        IsaConfig::RV32I,
        &[
            (Op::Add, 0x7fff_ffff, 1, 0, 0x8000_0000),
            (Op::Sub, 0, 1, 0, 0xffff_ffff),
            (Op::Sll, 1, 31, 0, 0x8000_0000),
            (Op::Sll, 1, 32, 0, 1),
            (Op::Srl, 0x8000_0000, 31, 0, 1),
            (Op::Sra, 0x8000_0000, 31, 0, 0xffff_ffff),
            (Op::Slli, 1, 0, 31, 0x8000_0000),
            (Op::Srli, 0xffff_ffff, 0, 31, 1),
            (Op::Srai, 0x8000_0000, 0, 31, 0xffff_ffff),
            (Op::Slt, 0xffff_ffff, 0, 0, 1),
            (Op::Sltu, 0xffff_ffff, 0, 0, 0),
            (Op::Slti, 0xffff_ffff, 0, 0, 1),
            (Op::Sltiu, 0, 0, -1, 1),
            (Op::Xori, 0x0f0f, 0, -1, 0xffff_f0f0),
            (Op::Andi, 0xffff_ffff, 0, 0x7ff, 0x7ff),
            (Op::Ori, 0, 0, -2048, 0xffff_f800),
            (Op::Lui, 0, 0, 0xfffff, 0xffff_f000),
            (Op::Auipc, 0, 0, 0x80000, 0x8000_0000),
        ],
    );
}

#[test]
fn rv64i_alu_and_word_ops() {
    check_alu(
        IsaConfig::RV64I,
        &[
            (Op::Sll, 1, 63, 0, 1 << 63),
            (Op::Srl, 1 << 63, 63, 0, 1),
            (Op::Sra, 1 << 63, 63, 0, NEG1),
            (Op::Srai, 1 << 63, 0, 63, NEG1),
            (Op::Lui, 0, 0, 0xfffff, 0xffff_ffff_ffff_f000),
            (Op::Lui, 0, 0, 0x80000, 0xffff_ffff_8000_0000),
            (Op::Addw, 0x7fff_ffff, 1, 0, 0xffff_ffff_8000_0000),
            (Op::Addiw, 0xffff_ffff, 0, 1, 0),
            (Op::Subw, 0, 1, 0, NEG1),
            (Op::Sllw, 1, 31, 0, 0xffff_ffff_8000_0000),
            (Op::Srlw, 0xffff_ffff_8000_0000, 31, 0, 1),
            (Op::Sraw, 0x8000_0000, 31, 0, NEG1),
            (Op::Slliw, 1, 0, 31, 0xffff_ffff_8000_0000),
            (Op::Srliw, 0x8000_0000, 0, 0, 0xffff_ffff_8000_0000),
            (Op::Sraiw, 0x8000_0000, 0, 31, NEG1),
            (Op::Sltu, NEG1, 0, 0, 0),
        ],
    );
}

#[test]
fn m_extension_edge_cases() {
    check_alu(
        IsaConfig::RV32IM,
        &[
            (Op::Div, 7, 0, 0, 0xffff_ffff),
            (Op::Divu, 7, 0, 0, 0xffff_ffff),
            (Op::Rem, 7, 0, 0, 7),
            (Op::Remu, 7, 0, 0, 7),
            (Op::Div, 0x8000_0000, 0xffff_ffff, 0, 0x8000_0000),
            (Op::Rem, 0x8000_0000, 0xffff_ffff, 0, 0),
            (Op::Div, 0xffff_fff9, 2, 0, 0xffff_fffd),
            (Op::Rem, 0xffff_fff9, 2, 0, 0xffff_ffff),
            (Op::Divu, 0xffff_fff9, 2, 0, 0x7fff_fffc),
            (Op::Mul, 0x8000_0000, 2, 0, 0),
            (Op::Mulh, 0x8000_0000, 0x8000_0000, 0, 0x4000_0000),
            (Op::Mulhu, 0xffff_ffff, 0xffff_ffff, 0, 0xffff_fffe),
            (Op::Mulhsu, 0xffff_ffff, 0xffff_ffff, 0, 0xffff_ffff),
        ],
    );
    check_alu(
        IsaConfig::RV64IM,
        &[
            (Op::Div, 1 << 63, NEG1, 0, 1 << 63),
            (Op::Rem, 1 << 63, NEG1, 0, 0),
            (Op::Divu, 5, 0, 0, NEG1),
            (Op::Mulh, NEG1, NEG1, 0, 0),
            (Op::Mulhu, NEG1, NEG1, 0, NEG1 - 1),
            (Op::Mulhsu, NEG1, NEG1, 0, NEG1),
            (Op::Mulw, 0x8000_0000, 1, 0, 0xffff_ffff_8000_0000),
            (Op::Divw, 5, 0xffff_ffff_0000_0000, 0, NEG1),
            (Op::Divw, 0x8000_0000, NEG1, 0, 0xffff_ffff_8000_0000),
            (Op::Remw, 0x8000_0000, NEG1, 0, 0),
            (Op::Remw, 0x1_8000_0000, 0, 0, 0xffff_ffff_8000_0000),
            (Op::Divuw, 5, 0, 0, NEG1),
            (Op::Divuw, 0xffff_ffff, 2, 0, 0x7fff_ffff),
            (Op::Remuw, 0x1_8000_0001, 0, 0, 0xffff_ffff_8000_0001),
        ],
    );
}

#[test]
fn zbb_zba_zbs() {
    let rv32 = isa("rv32i_zba_zbb_zbs");
    check_alu(
        rv32,
        &[
            (Op::Clz, 0, 0, 0, 32),
            (Op::Clz, 1, 0, 0, 31),
            (Op::Ctz, 0, 0, 0, 32),
            (Op::Ctz, 0x8000_0000, 0, 0, 31),
            (Op::Cpop, 0xffff_ffff, 0, 0, 32),
            (Op::Rev8, 0x1122_3344, 0, 0, 0x4433_2211),
            (Op::OrcB, 0x0012_0001, 0, 0, 0x00ff_00ff),
            (Op::SextB, 0x80, 0, 0, 0xffff_ff80),
            (Op::SextH, 0x8000, 0, 0, 0xffff_8000),
            (Op::ZextH, 0xffff_1234, 0, 0, 0x1234),
            (Op::Max, 0xffff_ffff, 1, 0, 1),
            (Op::Min, 0xffff_ffff, 1, 0, 0xffff_ffff),
            (Op::Maxu, 0xffff_ffff, 1, 0, 0xffff_ffff),
            (Op::Minu, 0xffff_ffff, 1, 0, 1),
            (Op::Andn, 0xff, 0x0f, 0, 0xf0),
            (Op::Orn, 0, 0xffff_fff0, 0, 0xf),
            (Op::Xnor, 0xff, 0xff, 0, 0xffff_ffff),
            (Op::Rol, 0x8000_0001, 1, 0, 3),
            (Op::Ror, 0x8000_0001, 1, 0, 0xc000_0000),
            (Op::Rori, 1, 0, 31, 2),
            (Op::Sh1add, 3, 1, 0, 7),
            (Op::Sh3add, 1, 1, 0, 9),
            (Op::Bseti, 0, 0, 31, 0x8000_0000),
            (Op::Bclr, 0xffff_ffff, 31, 0, 0x7fff_ffff),
            (Op::Binv, 0, 63, 0, 0x8000_0000),
            (Op::Bext, 0x8000_0000, 31, 0, 1),
        ],
    );
    let rv64 = isa("rv64i_zba_zbb_zbs");
    check_alu(
        rv64,
        &[
            (Op::Clz, 0, 0, 0, 64),
            (Op::Clzw, 0xffff_ffff_0000_0000, 0, 0, 32),
            (Op::Ctzw, 0, 0, 0, 32),
            (Op::Cpopw, 0xffff_ffff_0000_0001, 0, 0, 1),
            (Op::Cpop, NEG1, 0, 0, 64),
            (Op::Rev8, 0x0102_0304_0506_0708, 0, 0, 0x0807_0605_0403_0201),
            (Op::OrcB, 0x0100_0000_0000_0010, 0, 0, 0xff00_0000_0000_00ff),
            (Op::Rolw, 0x8000_0000, 1, 0, 1),
            (Op::Rorw, 1, 1, 0, 0xffff_ffff_8000_0000),
            (Op::Roriw, 1, 0, 1, 0xffff_ffff_8000_0000),
            (Op::Ror, 1, 1, 0, 1 << 63),
            (Op::AddUw, NEG1, 1, 0, 0x1_0000_0000),
            (Op::Sh2addUw, 0xffff_ffff_0000_0001, 0, 0, 4),
            (Op::SlliUw, 0xffff_ffff_8000_0000, 0, 4, 0x8_0000_0000),
            (Op::Bset, 0, 63, 0, 1 << 63),
            (Op::Bexti, 1 << 63, 0, 63, 1),
            (Op::Bclri, NEG1, 0, 63, NEG1 >> 1),
        ],
    );
}

#[test]
fn loads_and_stores_sign_extend() {
    let mut h = hart(IsaConfig::RV64I);
    h.x[5] = 0x1000;
    h.x[6] = 0x8899_aabb_ccdd_eeff;
    let sd = Inst {
        rs1: 5,
        rs2: 6,
        imm: 8,
        ..Inst::new(Op::Sd)
    };
    let _ = exec(&mut h, sd).unwrap();
    assert_eq!(h.mem.load(0x1008, 8), 0x8899_aabb_ccdd_eeff);
    let cases = [
        (Op::Lb, 0xffff_ffff_ffff_ffff),
        (Op::Lbu, 0xff),
        (Op::Lh, 0xffff_ffff_ffff_eeff),
        (Op::Lhu, 0xeeff),
        (Op::Lw, 0xffff_ffff_ccdd_eeff),
        (Op::Lwu, 0xccdd_eeff),
        (Op::Ld, 0x8899_aabb_ccdd_eeff),
    ];
    for (op, want) in cases {
        let _ = exec(
            &mut h,
            Inst {
                rd: 7,
                rs1: 5,
                imm: 8,
                ..Inst::new(op)
            },
        )
        .unwrap();
        assert_eq!(h.x[7], want, "{op:?}");
    }
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 5,
            imm: 11,
            ..Inst::new(Op::Lw)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 0xffff_ffff_99aa_bbcc, "misaligned load");
    let _ = exec(
        &mut h,
        Inst {
            rd: 0,
            rs1: 5,
            imm: 8,
            ..Inst::new(Op::Ld)
        },
    )
    .unwrap();
    assert_eq!(h.x[0], 0, "x0 stays zero");
}

#[test]
fn rv32_addresses_wrap() {
    let mut h = hart(IsaConfig::RV32I);
    h.x[5] = h.sext(0xffff_fffc);
    h.x[6] = 0x55;
    let _ = exec(
        &mut h,
        Inst {
            rs1: 5,
            rs2: 6,
            imm: 8,
            ..Inst::new(Op::Sb)
        },
    )
    .unwrap();
    assert_eq!(h.mem.load(4, 1), 0x55);
}

#[test]
fn branches_and_jumps() {
    let cases = [
        (Op::Beq, 1, 1, true),
        (Op::Bne, 1, 1, false),
        (Op::Blt, NEG1, 0, true),
        (Op::Bge, NEG1, 0, false),
        (Op::Bltu, NEG1, 0, false),
        (Op::Bgeu, NEG1, 0, true),
    ];
    for (op, a, b, taken) in cases {
        let mut h = hart(IsaConfig::RV64I);
        h.x[5] = a;
        h.x[6] = b;
        let fx = exec(
            &mut h,
            Inst {
                rs1: 5,
                rs2: 6,
                imm: -8,
                ..Inst::new(op)
            },
        )
        .unwrap();
        let cf = fx.control.unwrap();
        assert_eq!(cf.taken, taken, "{op:?}");
        assert_eq!(cf.target, (-8i64) as u64);
        assert_eq!(fx.next_pc, if taken { cf.target } else { 4 });
    }
    let mut h = hart(IsaConfig::RV64I);
    h.x[1] = 0x101;
    let fx = exec(
        &mut h,
        Inst {
            rd: 1,
            rs1: 1,
            imm: 4,
            ..Inst::new(Op::Jalr)
        },
    )
    .unwrap();
    assert_eq!(
        fx.next_pc, 0x104,
        "jalr clears bit 0 and reads rs1 before writing rd"
    );
    assert_eq!(h.x[1], 4);
}

#[test]
fn atomics_and_reservations() {
    let mut h = hart(IsaConfig::RV64GC);
    h.x[5] = 0x2000;
    h.mem.store(0x2000, 4, 0xffff_fffe);
    h.x[6] = 5;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 5,
            rs2: 6,
            ..Inst::new(Op::AmoaddW)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 0xffff_ffff_ffff_fffe);
    assert_eq!(h.mem.load(0x2000, 4), 3);
    h.x[6] = h.sext(0xffff_ffff_8000_0000);
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 5,
            rs2: 6,
            ..Inst::new(Op::AmominW)
        },
    )
    .unwrap();
    assert_eq!(h.mem.load(0x2000, 4), 0x8000_0000);
    h.x[6] = 1;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 5,
            rs2: 6,
            ..Inst::new(Op::AmomaxuW)
        },
    )
    .unwrap();
    assert_eq!(h.mem.load(0x2000, 4), 0x8000_0000);

    h.x[6] = 42;
    let sc = Inst {
        rd: 7,
        rs1: 5,
        rs2: 6,
        ..Inst::new(Op::ScD)
    };
    let _ = exec(&mut h, sc).unwrap();
    assert_eq!(h.x[7], 1, "sc without reservation fails");
    let _ = exec(
        &mut h,
        Inst {
            rd: 8,
            rs1: 5,
            ..Inst::new(Op::LrD)
        },
    )
    .unwrap();
    let _ = exec(&mut h, sc).unwrap();
    assert_eq!(h.x[7], 0, "sc after lr succeeds");
    assert_eq!(h.mem.load(0x2000, 8), 42);
    let _ = exec(&mut h, sc).unwrap();
    assert_eq!(h.x[7], 1, "reservation is consumed");
}

#[test]
fn csrs() {
    let mut h = hart(IsaConfig::RV64GC);
    h.instret = 9;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            csr: 0xc02,
            ..Inst::new(Op::Csrrs)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 9, "instret");
    let write_counter = exec(
        &mut h,
        Inst {
            rs1: 5,
            csr: 0xc00,
            ..Inst::new(Op::Csrrw)
        },
    );
    assert!(matches!(
        write_counter,
        Err(Fault::IllegalCsr { csr: 0xc00, .. })
    ));
    assert!(matches!(
        exec(
            &mut h,
            Inst {
                rd: 7,
                csr: 0x7c0,
                ..Inst::new(Op::Csrrs)
            }
        ),
        Err(Fault::IllegalCsr { .. })
    ));
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            csr: 0x002,
            imm: 1,
            ..Inst::new(Op::Csrrwi)
        },
    )
    .unwrap();
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            csr: 0x003,
            ..Inst::new(Op::Csrrs)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 0x20, "frm lands in fcsr[7:5]");
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            csr: 0x301,
            ..Inst::new(Op::Csrrs)
        },
    )
    .unwrap();
    assert_eq!(h.x[7] >> 62, 2, "misa MXL");
    assert_ne!(h.x[7] & (1 << 12), 0, "misa M");
    h.x[5] = 0xabc;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 5,
            csr: 0x340,
            ..Inst::new(Op::Csrrw)
        },
    )
    .unwrap();
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 0,
            csr: 0x340,
            ..Inst::new(Op::Csrrs)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 0xabc, "mscratch");
    let rv32i = hart(IsaConfig::RV32I);
    assert!(rv32i.csr_read(0x001, 0).is_err(), "fflags needs F");
}

#[test]
fn syscalls() {
    let mut h = hart(IsaConfig::RV32I);
    h.mem.write_bytes(0x100, b"hi\0");
    let ecall = Inst::new(Op::Ecall);
    let run = |h: &mut Hart, a7: u64, a0: u64, a1: u64, a2: u64| {
        h.x[17] = a7;
        h.x[10] = h.sext(a0);
        h.x[11] = a1;
        h.x[12] = a2;
        exec(h, ecall)
    };
    let _ = run(&mut h, 64, 1, 0x100, 2).unwrap();
    assert_eq!(h.x[10], 2, "write returns the length");
    let _ = run(&mut h, 1, 0xffff_fff9, 0, 0).unwrap();
    let _ = run(&mut h, 4, 0x100, 0, 0).unwrap();
    let _ = run(&mut h, 11, u64::from(b'!'), 0, 0).unwrap();
    assert_eq!(h.console, b"hi-7hi!");
    let fx = run(&mut h, 93, 0xffff_ffff, 0, 0).unwrap();
    assert_eq!(fx.halt, Some(HaltReason::Exit(-1)));
    let fx = run(&mut h, 10, 5, 0, 0).unwrap();
    assert_eq!(fx.halt, Some(HaltReason::Exit(0)));
    assert!(matches!(
        run(&mut h, 999, 0, 0, 0),
        Err(Fault::UnknownSyscall { number: 999, .. })
    ));
    let fx = exec(&mut h, Inst::new(Op::Ebreak)).unwrap();
    assert_eq!(fx.halt, Some(HaltReason::Ebreak));
    assert!(matches!(
        exec(&mut h, Inst::new(Op::Mret)),
        Err(Fault::Unsupported { .. })
    ));
}

const S_NAN: u32 = 0x7f80_0001;
const CANON_S: u64 = 0xffff_ffff_7fc0_0000;

fn fp_hart() -> Hart {
    hart(IsaConfig::RV64GC)
}

fn set_s(h: &mut Hart, reg: usize, v: f32) {
    h.f[reg] = crate::fpu::box_s(v.to_bits());
}

#[test]
fn single_precision_nan_rules() {
    let mut h = fp_hart();
    set_s(&mut h, 1, f32::INFINITY);
    set_s(&mut h, 2, f32::NEG_INFINITY);
    let fadd = Inst {
        rd: 3,
        rs1: 1,
        rs2: 2,
        rm: RoundingMode::Rne,
        ..Inst::new(Op::FaddS)
    };
    let _ = exec(&mut h, fadd).unwrap();
    assert_eq!(h.f[3], CANON_S, "inf + -inf is the canonical NaN");
    assert_eq!(h.fcsr & 0x1f, 0x10, "NV");

    h.f[1] = 0x3f80_0000;
    set_s(&mut h, 2, 1.0);
    let _ = exec(&mut h, fadd).unwrap();
    assert_eq!(h.f[3], CANON_S, "an improperly boxed input reads as NaN");

    h.f[1] = crate::fpu::box_s(S_NAN);
    set_s(&mut h, 2, 2.0);
    h.fcsr = 0;
    let _ = exec(
        &mut h,
        Inst {
            rd: 3,
            rs1: 1,
            rs2: 2,
            ..Inst::new(Op::FminS)
        },
    )
    .unwrap();
    assert_eq!(
        h.f[3],
        crate::fpu::box_s(2.0f32.to_bits()),
        "fmin returns the non-NaN operand"
    );
    assert_eq!(h.fcsr & 0x1f, 0x10, "sNaN raises NV");

    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 1,
            ..Inst::new(Op::FclassS)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 1 << 8, "signaling NaN class");

    h.fcsr = 0;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 1,
            rs2: 2,
            ..Inst::new(Op::FeqS)
        },
    )
    .unwrap();
    assert_eq!((h.x[7], h.fcsr & 0x1f), (0, 0x10));
    h.f[1] = crate::fpu::box_s(0x7fc0_0000);
    h.fcsr = 0;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 1,
            rs2: 2,
            ..Inst::new(Op::FeqS)
        },
    )
    .unwrap();
    assert_eq!((h.x[7], h.fcsr & 0x1f), (0, 0), "feq is quiet on qNaN");
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 1,
            rs2: 2,
            ..Inst::new(Op::FltS)
        },
    )
    .unwrap();
    assert_eq!((h.x[7], h.fcsr & 0x1f), (0, 0x10), "flt signals on qNaN");
}

#[test]
fn conversions_and_moves() {
    let mut h = fp_hart();
    set_s(&mut h, 1, -3.7);
    let cvt = |op, rm| Inst {
        rd: 7,
        rs1: 1,
        rm,
        ..Inst::new(op)
    };
    let _ = exec(&mut h, cvt(Op::FcvtWS, RoundingMode::Rtz)).unwrap();
    assert_eq!(h.x[7] as i64, -3);
    let _ = exec(&mut h, cvt(Op::FcvtWS, RoundingMode::Rne)).unwrap();
    assert_eq!(h.x[7] as i64, -4);
    h.fcsr = 0;
    let _ = exec(&mut h, cvt(Op::FcvtWuS, RoundingMode::Rtz)).unwrap();
    assert_eq!(
        (h.x[7], h.fcsr & 0x1f),
        (0, 0x10),
        "negative to unsigned saturates at 0"
    );
    set_s(&mut h, 1, 3e9);
    let _ = exec(&mut h, cvt(Op::FcvtWuS, RoundingMode::Rtz)).unwrap();
    assert_eq!(
        h.x[7], 3_000_000_000u32 as i32 as i64 as u64,
        "wu result is sign-extended"
    );
    let _ = exec(&mut h, cvt(Op::FcvtWS, RoundingMode::Rtz)).unwrap();
    assert_eq!(h.x[7], i32::MAX as u64);

    h.fcsr = 4 << 5;
    set_s(&mut h, 1, 2.5);
    let _ = exec(&mut h, cvt(Op::FcvtWS, RoundingMode::Dyn)).unwrap();
    assert_eq!(h.x[7], 3, "dyn uses frm = rmm");
    h.fcsr = 5 << 5;
    assert!(matches!(
        exec(&mut h, cvt(Op::FcvtWS, RoundingMode::Dyn)),
        Err(Fault::InvalidRoundingMode { frm: 5, .. })
    ));
    h.fcsr = 0;

    h.f[1] = 0xffff_ffff_8000_0000;
    let _ = exec(
        &mut h,
        Inst {
            rd: 7,
            rs1: 1,
            ..Inst::new(Op::FmvXW)
        },
    )
    .unwrap();
    assert_eq!(h.x[7], 0xffff_ffff_8000_0000, "fmv.x.w sign-extends");
    h.x[5] = 0x1234_5678_4049_0fdb;
    let _ = exec(
        &mut h,
        Inst {
            rd: 2,
            rs1: 5,
            ..Inst::new(Op::FmvWX)
        },
    )
    .unwrap();
    assert_eq!(h.f[2], 0xffff_ffff_4049_0fdb, "fmv.w.x NaN-boxes");

    h.x[5] = (-7i64) as u64;
    let _ = exec(
        &mut h,
        Inst {
            rd: 2,
            rs1: 5,
            rm: RoundingMode::Rne,
            ..Inst::new(Op::FcvtDL)
        },
    )
    .unwrap();
    assert_eq!(f64::from_bits(h.f[2]), -7.0);
    let _ = exec(
        &mut h,
        Inst {
            rd: 3,
            rs1: 2,
            rm: RoundingMode::Rne,
            ..Inst::new(Op::FcvtSD)
        },
    )
    .unwrap();
    assert_eq!(h.f[3], crate::fpu::box_s((-7.0f32).to_bits()));

    h.f[1] = 0.1f64.to_bits();
    h.f[2] = 0.2f64.to_bits();
    let fadd = Inst {
        rd: 3,
        rs1: 1,
        rs2: 2,
        rm: RoundingMode::Rne,
        ..Inst::new(Op::FaddD)
    };
    let _ = exec(&mut h, fadd).unwrap();
    assert_eq!(f64::from_bits(h.f[3]), 0.1 + 0.2);
    assert_eq!(h.fcsr & 0x1f, 0x01, "NX accrues");

    h.f[1] = 2.0f64.to_bits();
    h.f[2] = 3.0f64.to_bits();
    h.f[4] = 1.0f64.to_bits();
    let fnmsub = Inst {
        rd: 3,
        rs1: 1,
        rs2: 2,
        rs3: 4,
        rm: RoundingMode::Rne,
        ..Inst::new(Op::FnmsubD)
    };
    let _ = exec(&mut h, fnmsub).unwrap();
    assert_eq!(f64::from_bits(h.f[3]), -5.0, "fnmsub = -(a*b) + c");
}
