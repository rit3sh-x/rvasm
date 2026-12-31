//! Differential test against qemu-user: random straight-line ALU programs (every I, M, Zba, Zbb
//! and Zbs op the ISA table lists for the target) end by writing a register dump to stdout. The
//! simulator's console must match qemu's stdout byte for byte. Skips with a notice when qemu is
//! absent.

mod common;

use std::os::unix::fs::PermissionsExt;

use riscv_isa::{Extension, Inst, IsaConfig, Op, OperandKind, Xlen, encode};
use riscv_sim::{HaltReason, SimConfig, Simulator};
use riscv_testkit::{Tool, qemu, skip_if_missing};

const PROGRAMS: u64 = 40;
const OPS_PER_PROGRAM: usize = 300;
const LOAD_ADDR: u64 = 0x10000;
const CODE_OFFSET: u64 = 0x100;
/// x1 and x5..x31: everything except zero, sp, gp and tp, whose initial values differ.
const DUMPED: [u8; 28] = [
    1, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
    29, 30, 31,
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn reg(&mut self) -> u8 {
        DUMPED[self.below(DUMPED.len() as u64) as usize]
    }
}

fn alu_ops(isa: &IsaConfig) -> Vec<Op> {
    let exts = [
        Extension::I,
        Extension::M,
        Extension::Zba,
        Extension::Zbb,
        Extension::Zbs,
    ];
    Op::all()
        .filter(|op| exts.contains(&op.extension()) && op.def().xlen.allows(isa.xlen))
        .filter(|op| *op != Op::Auipc)
        .filter(|op| !op.syntax().is_empty() && op.syntax().iter().all(is_alu_operand))
        .collect()
}

fn is_alu_operand(kind: &OperandKind) -> bool {
    matches!(
        kind,
        OperandKind::Rd
            | OperandKind::Rs1
            | OperandKind::Rs2
            | OperandKind::Imm12
            | OperandKind::Shamt
            | OperandKind::ShamtW
            | OperandKind::UImm20
    )
}

fn random_inst(rng: &mut Rng, op: Op, xlen: Xlen) -> Inst {
    let mut inst = Inst::new(op);
    for kind in op.syntax() {
        match kind {
            OperandKind::Rd => inst.rd = rng.reg(),
            OperandKind::Rs1 => inst.rs1 = rng.reg(),
            OperandKind::Rs2 => inst.rs2 = rng.reg(),
            OperandKind::Imm12 => inst.imm = rng.below(4096) as i64 - 2048,
            OperandKind::Shamt => inst.imm = rng.below(u64::from(xlen.bits())) as i64,
            OperandKind::ShamtW => inst.imm = rng.below(32) as i64,
            OperandKind::UImm20 => inst.imm = rng.below(1 << 20) as i64,
            other => panic!("{op:?} has non-ALU operand {other:?}"),
        }
    }
    inst
}

fn li(rd: u8, value: u64) -> [Inst; 2] {
    let lo = ((value as i64) << 52) >> 52;
    let hi = ((value as i64 - lo) >> 12) as u64 & 0xfffff;
    [
        Inst {
            rd,
            imm: hi as i64,
            ..Inst::new(Op::Lui)
        },
        Inst {
            rd,
            rs1: rd,
            imm: lo,
            ..Inst::new(Op::Addi)
        },
    ]
}

fn program(rng: &mut Rng, isa: &IsaConfig, ops: &[Op]) -> Vec<u8> {
    let xbytes = i64::from(isa.xlen.bits() / 8);
    let mut insts = Vec::new();
    for reg in DUMPED {
        insts.extend(li(reg, rng.next()));
    }
    for _ in 0..OPS_PER_PROGRAM {
        let op = ops[rng.below(ops.len() as u64) as usize];
        insts.push(random_inst(rng, op, isa.xlen));
    }
    let store = if isa.xlen == Xlen::Rv64 {
        Op::Sd
    } else {
        Op::Sw
    };
    let frame = 256;
    insts.push(Inst {
        rd: 2,
        rs1: 2,
        imm: -frame,
        ..Inst::new(Op::Addi)
    });
    for (slot, reg) in DUMPED.into_iter().enumerate() {
        insts.push(Inst {
            rs1: 2,
            rs2: reg,
            imm: slot as i64 * xbytes,
            ..Inst::new(store)
        });
    }
    insts.extend([
        Inst {
            rd: 10,
            imm: 1,
            ..Inst::new(Op::Addi)
        },
        Inst {
            rd: 11,
            rs1: 2,
            ..Inst::new(Op::Addi)
        },
        Inst {
            rd: 12,
            imm: DUMPED.len() as i64 * xbytes,
            ..Inst::new(Op::Addi)
        },
        Inst {
            rd: 17,
            imm: 64,
            ..Inst::new(Op::Addi)
        },
        Inst::new(Op::Ecall),
        Inst {
            rd: 10,
            imm: 0,
            ..Inst::new(Op::Addi)
        },
        Inst {
            rd: 17,
            imm: 93,
            ..Inst::new(Op::Addi)
        },
        Inst::new(Op::Ecall),
    ]);
    insts
        .iter()
        .flat_map(|i| encode(i, isa).expect("encodable").to_le_bytes())
        .collect()
}

/// A static executable with one RWX segment holding `code` at `LOAD_ADDR + CODE_OFFSET`.
fn elf(xlen: Xlen, code: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; CODE_OFFSET as usize];
    out.extend_from_slice(code);
    let total = out.len() as u64;
    let entry = LOAD_ADDR + CODE_OFFSET;
    let mut h = Vec::new();
    let wide = xlen == Xlen::Rv64;
    let word = |h: &mut Vec<u8>, v: u64| {
        if wide {
            h.extend_from_slice(&v.to_le_bytes());
        } else {
            h.extend_from_slice(&(v as u32).to_le_bytes());
        }
    };
    h.extend_from_slice(&[0x7f, b'E', b'L', b'F', if wide { 2 } else { 1 }, 1, 1, 0]);
    h.extend_from_slice(&[0; 8]);
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&243u16.to_le_bytes());
    h.extend_from_slice(&1u32.to_le_bytes());
    let (ehsize, phentsize) = if wide { (64u16, 56u16) } else { (52, 32) };
    word(&mut h, entry);
    word(&mut h, u64::from(ehsize));
    word(&mut h, 0);
    h.extend_from_slice(&0u32.to_le_bytes());
    for v in [ehsize, phentsize, 1, 0, 0, 0] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    h.extend_from_slice(&1u32.to_le_bytes());
    if wide {
        h.extend_from_slice(&7u32.to_le_bytes());
    }
    for v in [0, LOAD_ADDR, LOAD_ADDR, total, total] {
        word(&mut h, v);
    }
    if !wide {
        h.extend_from_slice(&7u32.to_le_bytes());
    }
    word(&mut h, 0x1000);
    out[..h.len()].copy_from_slice(&h);
    out
}

#[test]
fn random_alu_programs_match_qemu() {
    for (target, seed) in [
        ("rv32im_zba_zbb_zbs", 0x9e37_79b9_7f4a_7c15),
        ("rv64im_zba_zbb_zbs", 7),
    ] {
        let isa: IsaConfig = target.parse().unwrap();
        if skip_if_missing(Tool::Qemu(isa.xlen)) {
            continue;
        }
        let ops = alu_ops(&isa);
        assert!(ops.len() > 50, "{target}: only {} ops", ops.len());
        let mut rng = Rng(seed);
        for n in 0..PROGRAMS {
            let code = program(&mut rng, &isa, &ops);
            let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
                .join(format!("riscv-sim-diff-{target}-{n}.elf"));
            std::fs::write(&path, elf(isa.xlen, &code)).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            let out = qemu::run(isa.xlen, &path);
            assert_eq!(out.exit_code, 0, "{target} #{n}: qemu exit code");

            let image = common::image_of_bytes(isa, code);
            let mut sim = Simulator::new(image, SimConfig::default());
            let _ = sim.run(100_000);
            assert_eq!(
                sim.snapshot().halt_reason,
                Some(HaltReason::Exit(0)),
                "{target} #{n}"
            );
            let ours = sim.console().to_vec();
            if ours != out.stdout {
                let width = (isa.xlen.bits() / 8) as usize;
                for (slot, reg) in DUMPED.iter().enumerate() {
                    let r = slot * width..(slot + 1) * width;
                    assert_eq!(
                        ours[r.clone()],
                        out.stdout[r],
                        "{target} #{n}: x{reg} differs"
                    );
                }
            }
            std::fs::remove_file(&path).unwrap();
        }
    }
}
