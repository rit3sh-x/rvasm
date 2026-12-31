//! Randomized programs assembled by us and by the LLVM oracle.

use std::fmt::Write as _;

use riscv_asm::{IsaConfig, assemble};
use riscv_testkit::{Tool, llvm, skip_if_missing};

/// xorshift64*, so every failure reproduces from its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

const REGS: &[&str] = &[
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];
const PRIME: &[&str] = &["s0", "s1", "a0", "a1", "a2", "a3", "a4", "a5"];
const FREGS: &[&str] = &[
    "ft0", "ft1", "fs0", "fs1", "fa0", "fa1", "fa2", "fa5", "ft8", "fs11",
];

struct Gen<'a> {
    rng: Rng,
    target: &'a str,
    rv64: bool,
    m: bool,
    c: bool,
    f: bool,
    labels: usize,
}

impl Gen<'_> {
    fn reg(&mut self) -> &'static str {
        if self.c && self.rng.chance(60) {
            self.rng.pick(PRIME)
        } else {
            self.rng.pick(REGS)
        }
    }

    fn label(&mut self) -> String {
        format!("L{}", self.rng.below(self.labels as u64))
    }

    fn li_value(&mut self) -> i64 {
        let bits = *self
            .rng
            .pick(&[5u32, 6, 11, 12, 13, 20, 31, 32, 33, 44, 63, 64]);
        let mask = u64::MAX >> (64 - bits);
        let value = (self.rng.next() & mask) as i64;
        let value = if self.rng.chance(40) {
            value.wrapping_neg()
        } else {
            value
        };
        let value = match self.rng.below(4) {
            0 => value & !0xfff,
            1 => value.wrapping_shl(self.rng.below(16) as u32),
            _ => value,
        };
        if self.rv64 {
            value
        } else {
            i64::from(value as i32)
        }
    }

    fn instruction(&mut self) -> String {
        let r = |g: &mut Self| g.reg();
        match self.rng.below(22) {
            0 => {
                let op = self.rng.pick(&[
                    "add", "sub", "sll", "slt", "sltu", "xor", "srl", "sra", "or", "and",
                ]);
                format!("{op} {}, {}, {}", r(self), r(self), r(self))
            }
            1 => {
                let op = self
                    .rng
                    .pick(&["addi", "slti", "sltiu", "xori", "ori", "andi"]);
                let imm = *self
                    .rng
                    .pick(&[0, 1, -1, 31, -32, 32, 2047, -2048, 100, -7]);
                format!("{op} {}, {}, {imm}", r(self), r(self))
            }
            2 => {
                let op = self.rng.pick(&["slli", "srli", "srai"]);
                let max = if self.rv64 { 63 } else { 31 };
                format!("{op} {}, {}, {}", r(self), r(self), self.rng.range(0, max))
            }
            3 => format!("lui {}, {}", r(self), self.rng.range(0, 0xfffff)),
            4 => {
                let op = self
                    .rng
                    .pick(&["lb", "lh", "lw", "lbu", "lhu", "sb", "sh", "sw"]);
                let off = *self
                    .rng
                    .pick(&[0, 4, 8, 64, 252, 256, -4, 2047, -2048, 124]);
                let base = if self.rng.chance(30) { "sp" } else { r(self) };
                format!("{op} {}, {off}({base})", r(self))
            }
            5 | 6 => {
                let op = self.rng.pick(&["beq", "bne", "blt", "bge", "bltu", "bgeu"]);
                let (a, b) = if self.rng.chance(40) {
                    (r(self), "zero")
                } else {
                    (r(self), r(self))
                };
                format!("{op} {a}, {b}, {}", self.label())
            }
            7 => {
                let op = self
                    .rng
                    .pick(&["beqz", "bnez", "blez", "bgez", "bltz", "bgtz"]);
                format!("{op} {}, {}", r(self), self.label())
            }
            8 => {
                let op = self.rng.pick(&["j", "jal", "call", "tail"]);
                format!("{op} {}", self.label())
            }
            9 | 10 => format!("li {}, {}", r(self), self.li_value()),
            11 => {
                let op = self
                    .rng
                    .pick(&["mv", "not", "neg", "seqz", "snez", "sltz", "sgtz", "zext.b"]);
                format!("{op} {}, {}", r(self), r(self))
            }
            12 => {
                let op = self.rng.pick(&["la", "lla"]);
                format!("{op} {}, D{}", r(self), self.rng.below(3))
            }
            13 => {
                let op = self.rng.pick(&["lw", "lbu", "lh"]);
                format!("{op} {}, D{}", r(self), self.rng.below(3))
            }
            14 => format!("sw {}, D{}, {}", r(self), self.rng.below(3), r(self)),
            15 if self.m => {
                let op = self.rng.pick(&[
                    "mul", "mulh", "mulhu", "mulhsu", "div", "divu", "rem", "remu",
                ]);
                format!("{op} {}, {}, {}", r(self), r(self), r(self))
            }
            16 if self.rv64 => {
                let op = self.rng.pick(&["addiw", "slliw", "srliw", "sraiw"]);
                let imm = if *op == "addiw" {
                    self.rng.range(-2048, 2047)
                } else {
                    self.rng.range(0, 31)
                };
                format!("{op} {}, {}, {imm}", r(self), r(self))
            }
            17 if self.rv64 => {
                let op = self.rng.pick(&["ld", "sd", "lwu"]);
                let off = *self.rng.pick(&[0, 8, 16, 248, 504, -8]);
                let base = if self.rng.chance(40) { "sp" } else { r(self) };
                format!("{op} {}, {off}({base})", r(self))
            }
            18 if self.rv64 => {
                let op = self
                    .rng
                    .pick(&["addw", "subw", "sllw", "srlw", "sraw", "negw", "sext.w"]);
                if op.starts_with("negw") || op.starts_with("sext") {
                    format!("{op} {}, {}", r(self), r(self))
                } else {
                    format!("{op} {}, {}, {}", r(self), r(self), r(self))
                }
            }
            19 if self.f => {
                let op = self
                    .rng
                    .pick(&["fadd.s", "fsub.s", "fmul.s", "fsgnj.s", "fmin.s"]);
                let f = |g: &mut Self| *g.rng.pick(FREGS);
                format!("{op} {}, {}, {}", f(self), f(self), f(self))
            }
            20 => {
                let op = self
                    .rng
                    .pick(&["ret", "nop", "ebreak", "ecall", "fence", "jr ra", "jalr a0"]);
                (*op).to_owned()
            }
            _ => format!("addi {}, {}, {}", r(self), r(self), self.rng.range(-40, 40)),
        }
    }

    fn program(&mut self) -> String {
        let mut out = format!("# target: {}\n", self.target);
        let count = 20 + self.rng.below(60) as usize;
        self.labels = 1 + count / 6;
        let mut placed = 0;
        for i in 0..count {
            if placed < self.labels && (self.rng.chance(20) || count - i <= self.labels - placed) {
                let _ = writeln!(out, "L{placed}:");
                placed += 1;
            }
            match self.rng.below(40) {
                0 => {
                    let gap = *self.rng.pick(&[
                        2u64, 100, 248, 252, 254, 256, 2040, 2044, 2046, 2048, 4088, 4092, 4094,
                        4096,
                    ]);
                    let _ = writeln!(out, "    .zero {gap}");
                }
                1 => {
                    let align = self.rng.pick(&[
                        ".balign 4",
                        ".balign 8",
                        ".p2align 4",
                        ".align 2",
                        ".balign 16",
                    ]);
                    let _ = writeln!(out, "    {align}");
                }
                2 if self.c => {
                    let toggle = self.rng.pick(&[".option norvc", ".option rvc"]);
                    let _ = writeln!(out, "    {toggle}");
                }
                _ => {
                    let _ = writeln!(out, "    {}", self.instruction());
                }
            }
        }
        while placed < self.labels {
            let _ = writeln!(out, "L{placed}:");
            placed += 1;
        }
        out.push_str("    ret\n.data\n");
        for i in 0..3 {
            let _ = writeln!(out, "D{i}: .word {}, L0", self.rng.range(-1000, 1000));
            if self.rng.chance(50) {
                let _ = writeln!(out, "    .byte {}\n    .balign 4", self.rng.range(0, 255));
            }
        }
        out
    }
}

fn compare(source: &str, target: &str) -> Result<(), String> {
    let cfg: IsaConfig = target.parse().map_err(|e| format!("{e}"))?;
    let oracle = llvm::link(source, &cfg, llvm::Layout::Image)
        .map_err(|e| e.to_string())?
        .sections();
    let program = assemble(source, &cfg);
    if !program.is_ok() {
        let messages: Vec<String> = program
            .diagnostics
            .iter()
            .map(|d| d.message.clone())
            .collect();
        return Err(format!("we rejected it: {messages:?}"));
    }
    for want in &oracle {
        let Some(got) = program.section(&want.name) else {
            return Err(format!("missing section {}", want.name));
        };
        if got.address != want.address || got.size != want.size() {
            return Err(format!(
                "{}: address/size {:#x}/{} vs LLVM {:#x}/{}",
                want.name,
                got.address,
                got.size,
                want.address,
                want.size()
            ));
        }
        if let Some(bytes) = want.bytes()
            && bytes != got.bytes
        {
            let at = bytes
                .iter()
                .zip(&got.bytes)
                .position(|(a, b)| a != b)
                .unwrap_or(0);
            let line = program
                .listing
                .iter()
                .find(|l| l.address >= got.address + at as u64 - (at as u64 % 2))
                .map(|l| format!("{} `{}` -> {} {}", l.line, l.source, l.hex, l.disasm))
                .unwrap_or_default();
            return Err(format!(
                "{}: first difference at {:#x}: ours {:02x?} LLVM {:02x?} (near line {line})",
                want.name,
                got.address + at as u64,
                &got.bytes[at..(at + 4).min(got.bytes.len())],
                &bytes[at..(at + 4).min(bytes.len())]
            ));
        }
    }
    Ok(())
}

#[test]
fn random_programs_match_llvm() {
    if skip_if_missing(Tool::Llvm) {
        return;
    }
    let runs: u64 = std::env::var("DIFF_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12);
    let mut failures = Vec::new();
    for target in [
        "rv32i",
        "rv32imc",
        "rv32imac",
        "rv64i",
        "rv64imc",
        "rv64gc",
        "rv32imfc_zicsr",
    ] {
        for run in 0..runs {
            let seed = 0x9e37_79b9_7f4a_7c15
                ^ (run + 1).wrapping_mul(0x1000_0000_01b3)
                ^ (target.len() as u64 * 7919);
            let mut generator = Gen {
                rng: Rng(seed | 1),
                target,
                rv64: target.starts_with("rv64"),
                m: target.contains('m') || target.contains('g'),
                c: target.contains('c'),
                f: target.contains('f') || target.contains('g'),
                labels: 1,
            };
            let source = generator.program();
            if let Err(message) = compare(&source, target) {
                failures.push(format!("{target} seed {seed:#x}: {message}\n{source}"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} programs differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Random mixes of standard and custom sections with assorted flags, so the
/// orphan placement and default section flags follow `ld.lld` and `llvm-mc`.
fn section_program(rng: &mut Rng) -> String {
    const NAMES: &[&str] = &[
        ".data",
        ".rodata",
        ".sdata",
        ".bss",
        ".sbss",
        ".tdata",
        ".tbss",
        ".srodata",
        ".data.x",
        ".rodata.str",
        ".bss.y",
        ".text.hot",
        ".foo",
        ".bar",
        ".baz",
        ".data.rel.ro",
        ".qux",
    ];
    const FLAGS: &[&str] = &[
        "\"a\"",
        "\"aw\"",
        "\"ax\"",
        "\"awT\"",
        "\"aw\", @nobits",
        "\"a\", @nobits",
        "\"awx\"",
        "\"aw\", @progbits",
    ];
    let mut out = String::from("    nop\n");
    let mut chosen: Vec<(&str, &str)> = Vec::new();
    for _ in 0..1 + rng.below(7) {
        let name = *rng.pick(NAMES);
        let custom = [".foo", ".bar", ".baz", ".qux"].contains(&name);
        let flags = match chosen.iter().find(|(n, _)| *n == name) {
            Some(&(_, f)) => f,
            None if custom => *rng.pick(FLAGS),
            None => "",
        };
        chosen.push((name, flags));
        if flags.is_empty() {
            let _ = writeln!(out, ".section {name}");
        } else {
            let _ = writeln!(out, ".section {name}, {flags}");
        }
        if flags.contains("nobits") || name.contains("bss") {
            let _ = writeln!(out, "    .zero {}", rng.pick(&[1, 3, 4, 8]));
        } else if flags.contains('x') || name.starts_with(".text") {
            out.push_str("    nop\n");
        } else {
            let _ = writeln!(
                out,
                "    .p2align {}\n    .word {}",
                rng.pick(&[0, 2, 3]),
                rng.range(1, 99)
            );
        }
    }
    out
}

#[test]
fn section_placement_matches_lld() {
    if skip_if_missing(Tool::Llvm) {
        return;
    }
    let runs: u64 = std::env::var("DIFF_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(12)
        * 4;
    let mut failures = Vec::new();
    for run in 0..runs {
        let seed = 0x5eed_0000_0000_0001 ^ (run + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let source = section_program(&mut Rng(seed | 1));
        if let Err(message) = compare(&source, "rv32i") {
            failures.push(format!("seed {seed:#x}: {message}\n{source}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} programs differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
