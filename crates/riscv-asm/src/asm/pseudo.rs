//! Pseudo-instructions and aliases, one row per accepted operand pattern.
//! Rows sharing a mnemonic are tried in order after the real instruction.

use riscv_isa::{Extension, IsaConfig, Op, XlenReq};

use super::operand::Class::{self, Csr as C, F, Imm as I, Symbol as S, X};

#[derive(Debug)]
pub(crate) struct PseudoDef {
    pub mnemonic: &'static str,
    pub operands: &'static [Class],
    pub expansion: Expansion,
    pub requires: Option<Extension>,
    pub xlen: XlenReq,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Expansion {
    Insts(&'static [Template]),
    /// `li rd, imm`: LLVM's `RISCVMatInt` sequence.
    Li,
    /// `la`/`lla rd, sym`: `auipc rd, %pcrel_hi(sym)` + `addi rd, rd, %pcrel_lo`.
    AddressOf,
    /// `l* rd, sym` / `fl* fd, sym, tmp`: `auipc` into the temporary, then the load.
    LoadSymbol(Op),
    /// `s* rs, sym, tmp`: `auipc tmp`, then the store.
    StoreSymbol(Op),
    /// `call [rd,] sym`: `auipc rd, ...` + `jalr rd, ...(rd)`, `rd` defaulting to `ra`.
    Call,
    /// `tail sym`: `auipc t1, ...` + `jalr zero, ...(t1)`.
    Tail,
    /// `jump sym, tmp`: `auipc tmp, ...` + `jalr zero, ...(tmp)`.
    Jump,
    /// `unimp`: `c.unimp` (0x0000) when compressing, else `csrrw zero, cycle, zero`.
    Unimp,
    CUnimp,
}

/// One instruction of a fixed expansion, operands in the op's syntax order.
#[derive(Debug)]
pub(crate) struct Template {
    pub op: Op,
    pub args: &'static [T],
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum T {
    /// The n-th source operand.
    Src(usize),
    Reg(u8),
    Imm(i64),
    Csr(u16),
    Fence(u8),
    /// `offset(base)` from source operands; a missing offset is 0.
    Mem {
        offset: Option<usize>,
        base: usize,
    },
    /// `0(reg)`.
    MemReg(u8),
}

use T::{Csr as Cn, Fence as Fn, Imm as N, Mem, MemReg, Reg as R, Src as O};

const ZERO: T = R(0);
const RA: T = R(1);

const fn t(op: Op, args: &'static [T]) -> Template {
    Template { op, args }
}

const fn p(mnemonic: &'static str, operands: &'static [Class], expansion: Expansion) -> PseudoDef {
    PseudoDef {
        mnemonic,
        operands,
        expansion,
        requires: None,
        xlen: XlenReq::Any,
    }
}

const fn one(
    mnemonic: &'static str,
    operands: &'static [Class],
    insts: &'static [Template],
) -> PseudoDef {
    p(mnemonic, operands, Expansion::Insts(insts))
}

impl PseudoDef {
    const fn rv64(mut self) -> Self {
        self.xlen = XlenReq::Rv64Only;
        self
    }

    const fn rv32(mut self) -> Self {
        self.xlen = XlenReq::Rv32Only;
        self
    }

    const fn needs(mut self, extension: Extension) -> Self {
        self.requires = Some(extension);
        self
    }
}

pub(crate) fn lookup(mnemonic: &str) -> impl Iterator<Item = &'static PseudoDef> + '_ {
    PSEUDOS.iter().filter(move |p| p.mnemonic == mnemonic)
}

pub(crate) fn mnemonics() -> impl Iterator<Item = &'static str> {
    PSEUDOS.iter().map(|p| p.mnemonic)
}

/// Pseudo mnemonics with at least one row `cfg` accepts, once each, in table order.
pub(super) fn available(cfg: &IsaConfig) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    for def in PSEUDOS.iter().filter(|def| def.available(cfg)) {
        if !names.contains(&def.mnemonic) {
            names.push(def.mnemonic);
        }
    }
    names
}

impl PseudoDef {
    /// The row's own requirements and those of every instruction it expands to.
    fn available(&self, cfg: &IsaConfig) -> bool {
        let op_ok = |op: Op| cfg.supports(op.extension()) && op.def().xlen.allows(cfg.xlen);
        self.requires.is_none_or(|e| cfg.supports(e))
            && self.xlen.allows(cfg.xlen)
            && match self.expansion {
                Expansion::Insts(insts) => insts.iter().all(|t| op_ok(t.op)),
                Expansion::LoadSymbol(op) | Expansion::StoreSymbol(op) => op_ok(op),
                Expansion::Li
                | Expansion::AddressOf
                | Expansion::Call
                | Expansion::Tail
                | Expansion::Jump
                | Expansion::Unimp
                | Expansion::CUnimp => true,
            }
    }
}

static PSEUDOS: &[PseudoDef] = &[
    one("nop", &[], &[t(Op::Addi, &[ZERO, ZERO, N(0)])]),
    one("mv", &[X, X], &[t(Op::Addi, &[O(0), O(1), N(0)])]),
    one("not", &[X, X], &[t(Op::Xori, &[O(0), O(1), N(-1)])]),
    one("neg", &[X, X], &[t(Op::Sub, &[O(0), ZERO, O(1)])]),
    one("negw", &[X, X], &[t(Op::Subw, &[O(0), ZERO, O(1)])]).rv64(),
    one("sext.w", &[X, X], &[t(Op::Addiw, &[O(0), O(1), N(0)])]).rv64(),
    one("zext.b", &[X, X], &[t(Op::Andi, &[O(0), O(1), N(255)])]),
    one("zext.w", &[X, X], &[t(Op::AddUw, &[O(0), O(1), ZERO])]).rv64(),
    one("seqz", &[X, X], &[t(Op::Sltiu, &[O(0), O(1), N(1)])]),
    one("snez", &[X, X], &[t(Op::Sltu, &[O(0), ZERO, O(1)])]),
    one("sltz", &[X, X], &[t(Op::Slt, &[O(0), O(1), ZERO])]),
    one("sgtz", &[X, X], &[t(Op::Slt, &[O(0), ZERO, O(1)])]),
    one("sgt", &[X, X, X], &[t(Op::Slt, &[O(0), O(2), O(1)])]),
    one("sgtu", &[X, X, X], &[t(Op::Sltu, &[O(0), O(2), O(1)])]),
    one("beqz", &[X, I], &[t(Op::Beq, &[O(0), ZERO, O(1)])]),
    one("bnez", &[X, I], &[t(Op::Bne, &[O(0), ZERO, O(1)])]),
    one("blez", &[X, I], &[t(Op::Bge, &[ZERO, O(0), O(1)])]),
    one("bgez", &[X, I], &[t(Op::Bge, &[O(0), ZERO, O(1)])]),
    one("bltz", &[X, I], &[t(Op::Blt, &[O(0), ZERO, O(1)])]),
    one("bgtz", &[X, I], &[t(Op::Blt, &[ZERO, O(0), O(1)])]),
    one("bgt", &[X, X, I], &[t(Op::Blt, &[O(1), O(0), O(2)])]),
    one("ble", &[X, X, I], &[t(Op::Bge, &[O(1), O(0), O(2)])]),
    one("bgtu", &[X, X, I], &[t(Op::Bltu, &[O(1), O(0), O(2)])]),
    one("bleu", &[X, X, I], &[t(Op::Bgeu, &[O(1), O(0), O(2)])]),
    one("j", &[I], &[t(Op::Jal, &[ZERO, O(0)])]),
    one("jal", &[I], &[t(Op::Jal, &[RA, O(0)])]),
    one(
        "jr",
        &[X],
        &[t(
            Op::Jalr,
            &[
                ZERO,
                Mem {
                    offset: None,
                    base: 0,
                },
            ],
        )],
    ),
    one(
        "jr",
        &[X, I],
        &[t(
            Op::Jalr,
            &[
                ZERO,
                Mem {
                    offset: Some(1),
                    base: 0,
                },
            ],
        )],
    ),
    one(
        "jalr",
        &[X],
        &[t(
            Op::Jalr,
            &[
                RA,
                Mem {
                    offset: None,
                    base: 0,
                },
            ],
        )],
    ),
    one(
        "jalr",
        &[X, I],
        &[t(
            Op::Jalr,
            &[
                RA,
                Mem {
                    offset: Some(1),
                    base: 0,
                },
            ],
        )],
    ),
    one(
        "jalr",
        &[X, X, I],
        &[t(
            Op::Jalr,
            &[
                O(0),
                Mem {
                    offset: Some(2),
                    base: 1,
                },
            ],
        )],
    ),
    one("ret", &[], &[t(Op::Jalr, &[ZERO, MemReg(1)])]),
    p("call", &[S], Expansion::Call),
    p("call", &[X, S], Expansion::Call),
    p("tail", &[S], Expansion::Tail),
    p("jump", &[S, X], Expansion::Jump),
    p("li", &[X, I], Expansion::Li),
    p("la", &[X, S], Expansion::AddressOf),
    p("lla", &[X, S], Expansion::AddressOf),
    p("lb", &[X, S], Expansion::LoadSymbol(Op::Lb)),
    p("lh", &[X, S], Expansion::LoadSymbol(Op::Lh)),
    p("lw", &[X, S], Expansion::LoadSymbol(Op::Lw)),
    p("lbu", &[X, S], Expansion::LoadSymbol(Op::Lbu)),
    p("lhu", &[X, S], Expansion::LoadSymbol(Op::Lhu)),
    p("lwu", &[X, S], Expansion::LoadSymbol(Op::Lwu)).rv64(),
    p("ld", &[X, S], Expansion::LoadSymbol(Op::Ld)).rv64(),
    p("flw", &[F, S, X], Expansion::LoadSymbol(Op::Flw)),
    p("fld", &[F, S, X], Expansion::LoadSymbol(Op::Fld)),
    p("sb", &[X, S, X], Expansion::StoreSymbol(Op::Sb)),
    p("sh", &[X, S, X], Expansion::StoreSymbol(Op::Sh)),
    p("sw", &[X, S, X], Expansion::StoreSymbol(Op::Sw)),
    p("sd", &[X, S, X], Expansion::StoreSymbol(Op::Sd)).rv64(),
    p("fsw", &[F, S, X], Expansion::StoreSymbol(Op::Fsw)),
    p("fsd", &[F, S, X], Expansion::StoreSymbol(Op::Fsd)),
    p("unimp", &[], Expansion::Unimp),
    p("c.unimp", &[], Expansion::CUnimp).needs(Extension::C),
    one("add", &[X, X, I], &[t(Op::Addi, &[O(0), O(1), O(2)])]),
    one("and", &[X, X, I], &[t(Op::Andi, &[O(0), O(1), O(2)])]),
    one("or", &[X, X, I], &[t(Op::Ori, &[O(0), O(1), O(2)])]),
    one("xor", &[X, X, I], &[t(Op::Xori, &[O(0), O(1), O(2)])]),
    one("sll", &[X, X, I], &[t(Op::Slli, &[O(0), O(1), O(2)])]),
    one("srl", &[X, X, I], &[t(Op::Srli, &[O(0), O(1), O(2)])]),
    one("sra", &[X, X, I], &[t(Op::Srai, &[O(0), O(1), O(2)])]),
    one("slt", &[X, X, I], &[t(Op::Slti, &[O(0), O(1), O(2)])]),
    one("sltu", &[X, X, I], &[t(Op::Sltiu, &[O(0), O(1), O(2)])]),
    one("addw", &[X, X, I], &[t(Op::Addiw, &[O(0), O(1), O(2)])]).rv64(),
    one("sllw", &[X, X, I], &[t(Op::Slliw, &[O(0), O(1), O(2)])]).rv64(),
    one("srlw", &[X, X, I], &[t(Op::Srliw, &[O(0), O(1), O(2)])]).rv64(),
    one("sraw", &[X, X, I], &[t(Op::Sraiw, &[O(0), O(1), O(2)])]).rv64(),
    one("fence", &[], &[t(Op::Fence, &[Fn(0xf), Fn(0xf)])]),
    one("scall", &[], &[t(Op::Ecall, &[])]),
    one("sbreak", &[], &[t(Op::Ebreak, &[])]),
    one("csrr", &[X, C], &[t(Op::Csrrs, &[O(0), O(1), ZERO])]),
    one("csrw", &[C, X], &[t(Op::Csrrw, &[ZERO, O(0), O(1)])]),
    one("csrs", &[C, X], &[t(Op::Csrrs, &[ZERO, O(0), O(1)])]),
    one("csrc", &[C, X], &[t(Op::Csrrc, &[ZERO, O(0), O(1)])]),
    one("csrwi", &[C, I], &[t(Op::Csrrwi, &[ZERO, O(0), O(1)])]),
    one("csrsi", &[C, I], &[t(Op::Csrrsi, &[ZERO, O(0), O(1)])]),
    one("csrci", &[C, I], &[t(Op::Csrrci, &[ZERO, O(0), O(1)])]),
    one("csrw", &[C, I], &[t(Op::Csrrwi, &[ZERO, O(0), O(1)])]),
    one("csrs", &[C, I], &[t(Op::Csrrsi, &[ZERO, O(0), O(1)])]),
    one("csrc", &[C, I], &[t(Op::Csrrci, &[ZERO, O(0), O(1)])]),
    one("csrrw", &[X, C, I], &[t(Op::Csrrwi, &[O(0), O(1), O(2)])]),
    one("csrrs", &[X, C, I], &[t(Op::Csrrsi, &[O(0), O(1), O(2)])]),
    one("csrrc", &[X, C, I], &[t(Op::Csrrci, &[O(0), O(1), O(2)])]),
    one("rdcycle", &[X], &[t(Op::Csrrs, &[O(0), Cn(0xc00), ZERO])]),
    one("rdtime", &[X], &[t(Op::Csrrs, &[O(0), Cn(0xc01), ZERO])]),
    one("rdinstret", &[X], &[t(Op::Csrrs, &[O(0), Cn(0xc02), ZERO])]),
    one("rdcycleh", &[X], &[t(Op::Csrrs, &[O(0), Cn(0xc80), ZERO])]).rv32(),
    one("rdtimeh", &[X], &[t(Op::Csrrs, &[O(0), Cn(0xc81), ZERO])]).rv32(),
    one(
        "rdinstreth",
        &[X],
        &[t(Op::Csrrs, &[O(0), Cn(0xc82), ZERO])],
    )
    .rv32(),
    one("frcsr", &[X], &[t(Op::Csrrs, &[O(0), Cn(3), ZERO])]).needs(Extension::F),
    one("fscsr", &[X], &[t(Op::Csrrw, &[ZERO, Cn(3), O(0)])]).needs(Extension::F),
    one("fscsr", &[X, X], &[t(Op::Csrrw, &[O(0), Cn(3), O(1)])]).needs(Extension::F),
    one("frrm", &[X], &[t(Op::Csrrs, &[O(0), Cn(2), ZERO])]).needs(Extension::F),
    one("fsrm", &[X], &[t(Op::Csrrw, &[ZERO, Cn(2), O(0)])]).needs(Extension::F),
    one("fsrm", &[X, X], &[t(Op::Csrrw, &[O(0), Cn(2), O(1)])]).needs(Extension::F),
    one("fsrmi", &[I], &[t(Op::Csrrwi, &[ZERO, Cn(2), O(0)])]).needs(Extension::F),
    one("fsrmi", &[X, I], &[t(Op::Csrrwi, &[O(0), Cn(2), O(1)])]).needs(Extension::F),
    one("frflags", &[X], &[t(Op::Csrrs, &[O(0), Cn(1), ZERO])]).needs(Extension::F),
    one("fsflags", &[X], &[t(Op::Csrrw, &[ZERO, Cn(1), O(0)])]).needs(Extension::F),
    one("fsflags", &[X, X], &[t(Op::Csrrw, &[O(0), Cn(1), O(1)])]).needs(Extension::F),
    one("fsflagsi", &[I], &[t(Op::Csrrwi, &[ZERO, Cn(1), O(0)])]).needs(Extension::F),
    one("fsflagsi", &[X, I], &[t(Op::Csrrwi, &[O(0), Cn(1), O(1)])]).needs(Extension::F),
    one("fmv.s", &[F, F], &[t(Op::FsgnjS, &[O(0), O(1), O(1)])]),
    one("fabs.s", &[F, F], &[t(Op::FsgnjxS, &[O(0), O(1), O(1)])]),
    one("fneg.s", &[F, F], &[t(Op::FsgnjnS, &[O(0), O(1), O(1)])]),
    one("fmv.d", &[F, F], &[t(Op::FsgnjD, &[O(0), O(1), O(1)])]),
    one("fabs.d", &[F, F], &[t(Op::FsgnjxD, &[O(0), O(1), O(1)])]),
    one("fneg.d", &[F, F], &[t(Op::FsgnjnD, &[O(0), O(1), O(1)])]),
    one("fgt.s", &[X, F, F], &[t(Op::FltS, &[O(0), O(2), O(1)])]),
    one("fge.s", &[X, F, F], &[t(Op::FleS, &[O(0), O(2), O(1)])]),
    one("fgt.d", &[X, F, F], &[t(Op::FltD, &[O(0), O(2), O(1)])]),
    one("fge.d", &[X, F, F], &[t(Op::FleD, &[O(0), O(2), O(1)])]),
    one("fmv.x.s", &[X, F], &[t(Op::FmvXW, &[O(0), O(1)])]),
    one("fmv.s.x", &[F, X], &[t(Op::FmvWX, &[O(0), O(1)])]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::asm::operand::Class;

    #[test]
    fn templates_match_op_syntax() {
        for def in PSEUDOS {
            let Expansion::Insts(insts) = def.expansion else {
                continue;
            };
            for inst in insts {
                assert_eq!(
                    inst.args.len(),
                    inst.op.syntax().iter().filter(|k| !k.is_optional()).count(),
                    "{} -> {}",
                    def.mnemonic,
                    inst.op.mnemonic()
                );
                for (arg, kind) in inst.args.iter().zip(inst.op.syntax()) {
                    if let T::Src(i) = arg {
                        let class = def.operands[*i];
                        let want = Class::of(*kind);
                        assert!(
                            class == want || (class == Class::Imm && want == Class::Imm),
                            "{}: operand {i} is {class:?}, {} needs {want:?}",
                            def.mnemonic,
                            inst.op.mnemonic()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rows_sharing_a_mnemonic_differ_in_pattern() {
        for (i, a) in PSEUDOS.iter().enumerate() {
            for b in &PSEUDOS[i + 1..] {
                assert!(
                    a.mnemonic != b.mnemonic || a.operands != b.operands,
                    "duplicate row for {}",
                    a.mnemonic
                );
            }
        }
    }
}
