//! Differential test against `llvm-mc`: every table row, encoded, compressed, decoded and printed,
//! must match LLVM byte for byte and character for character.

use riscv_isa::{
    CompressedOp, FReg, FenceSet, Form, Inst, IsaConfig, MnemonicMatch, Operand, OperandKind, Reg,
    RoundingMode, Xlen, compress, compressed_table, decode, encode, encode_compressed, lookup,
    table,
};
use riscv_testkit::{Tool, llvm, skip_if_missing};

fn config(xlen: Xlen, compressed: bool) -> IsaConfig {
    let base = format!(
        "rv{}imafd{}_zicsr_zifencei_zba_zbb_zbs",
        xlen.bits(),
        if compressed { "c" } else { "" }
    );
    base.parse().expect("valid ISA string")
}

fn word(bytes: &[u8]) -> u32 {
    bytes.iter().rev().fold(0, |w, b| (w << 8) | u32::from(*b))
}

fn base_candidates(kind: OperandKind, xlen: Xlen) -> Vec<Operand> {
    use OperandKind::*;
    let regs = |list: &[u8]| {
        list.iter()
            .map(|n| Operand::Reg(Reg::new(*n).expect("reg")))
            .collect()
    };
    let fregs = |list: &[u8]| {
        list.iter()
            .map(|n| Operand::FReg(FReg::new(*n).expect("freg")))
            .collect()
    };
    let imms = |list: &[i64]| list.iter().map(|v| Operand::Imm(*v)).collect();
    let mems = |offsets: &[i64], bases: &[u8]| {
        offsets
            .iter()
            .zip(bases.iter().cycle())
            .map(|(offset, base)| Operand::Mem {
                offset: *offset,
                base: Reg::new(*base).expect("reg"),
            })
            .collect()
    };
    let fences = |list: &[u8]| {
        list.iter()
            .map(|b| Operand::Fence(FenceSet::new(*b).expect("fence")))
            .collect()
    };
    match kind {
        Rd | Rs1 | Rs2 => regs(&[10, 0, 31, 5, 8]),
        FRd | FRs1 | FRs2 | FRs3 => fregs(&[10, 0, 31, 7, 8]),
        Imm12 => imms(&[-2048, 2047, 0, 1, -1]),
        Shamt if xlen == Xlen::Rv64 => imms(&[0, 31, 63, 1, 32]),
        Shamt | ShamtW => imms(&[0, 31, 1, 16]),
        UImm20 => imms(&[0, 1048575, 1, 524288]),
        BranchOffset => imms(&[-4096, 4094, 12, 0, -2]),
        JumpOffset => imms(&[-1048576, 1048574, 2048, 0, -2]),
        MemOffset => mems(&[-2048, 2047, 0, 8, -1], &[2, 10, 0, 31, 8]),
        MemNoOffset => mems(&[0, 0, 0], &[12, 0, 31]),
        Csr => [0x300, 0x7ff, 0xc80, 0x001, 0x310, 0xf14]
            .map(Operand::Csr)
            .to_vec(),
        Zimm5 => imms(&[0, 31, 5, 16]),
        FencePred => fences(&[15, 2, 0, 9, 3]),
        FenceSucc => fences(&[15, 1, 0, 6, 3]),
        OptionalRoundingMode | OptionalRoundingModeRne => {
            RoundingMode::ALL.map(Operand::RoundingMode).to_vec()
        }
        CImm | CBranchOffset | CJumpOffset => unreachable!("compressed-only kind in a base row"),
    }
}

fn compressed_candidates(kind: OperandKind) -> Vec<Operand> {
    use OperandKind::*;
    let imms = |list: &[i64]| list.iter().map(|v| Operand::Imm(*v)).collect();
    match kind {
        Rd | Rs1 | Rs2 => [8, 15, 10, 2, 1, 31, 0, 9]
            .map(|n| Operand::Reg(Reg::new(n).expect("reg")))
            .to_vec(),
        FRd | FRs2 => [8, 15, 10, 0, 31]
            .map(|n| Operand::FReg(FReg::new(n).expect("freg")))
            .to_vec(),
        CImm => imms(&[1, -32, 31, -1, 0, 4, 1020, 16, -512, 496, 8, 252]),
        Shamt => imms(&[1, 31, 63, 5, 32]),
        UImm20 => imms(&[1, 31, 1048575, 1048544, 7]),
        CBranchOffset => imms(&[-256, 254, 8, -2]),
        CJumpOffset => imms(&[-2048, 2046, 8, -2]),
        MemOffset => {
            let offsets = [0, 4, 8, 124, 248, 252, 504, 120, 64, 256];
            let bases = [8, 15, 2, 10, 9];
            offsets
                .iter()
                .flat_map(|o| bases.iter().map(move |b| (o, b)))
                .map(|(offset, base)| Operand::Mem {
                    offset: *offset,
                    base: Reg::new(*base).expect("reg"),
                })
                .collect()
        }
        other => panic!("no compressed candidates for {other:?}"),
    }
}

/// Up to `rounds` operand lists, picking candidate `(round * stride + position) % len` for each slot.
fn operand_lists(
    syntax: &[OperandKind],
    candidates: impl Fn(OperandKind) -> Vec<Operand>,
    rounds: usize,
) -> Vec<Vec<Operand>> {
    let pools: Vec<_> = syntax.iter().map(|k| candidates(*k)).collect();
    (0..rounds)
        .map(|round| {
            pools
                .iter()
                .enumerate()
                .map(|(position, pool)| pool[(round * (position + 1) + position) % pool.len()])
                .collect()
        })
        .collect()
}

/// Every combination of candidates.
fn operand_product(
    syntax: &[OperandKind],
    candidates: impl Fn(OperandKind) -> Vec<Operand>,
) -> Vec<Vec<Operand>> {
    syntax.iter().fold(vec![Vec::new()], |lists, kind| {
        let pool = candidates(*kind);
        lists
            .iter()
            .flat_map(|list| {
                pool.iter()
                    .map(move |operand| [list.as_slice(), &[*operand]].concat())
            })
            .collect()
    })
}

fn with_ordering(m: MnemonicMatch) -> Vec<MnemonicMatch> {
    match m.form {
        Form::Base(op) if op.def().has_ordering() => {
            [(false, false), (true, false), (false, true), (true, true)]
                .map(|(aq, rl)| MnemonicMatch { aq, rl, ..m })
                .to_vec()
        }
        _ => vec![m],
    }
}

fn base_insts(xlen: Xlen) -> Vec<Inst> {
    let mut insts = Vec::new();
    for def in table().iter().filter(|d| d.xlen.allows(xlen)) {
        let m = lookup(def.mnemonic).expect("table mnemonic resolves");
        for m in with_ordering(m) {
            let rounds = 8;
            for operands in operand_lists(def.syntax, |k| base_candidates(k, xlen), rounds) {
                let inst = m
                    .build(&operands)
                    .unwrap_or_else(|e| panic!("{}: {e}", def.mnemonic));
                if !insts.contains(&inst) {
                    insts.push(inst);
                }
            }
        }
    }
    insts
}

fn compressed_insts(xlen: Xlen, cfg: &IsaConfig) -> Vec<(CompressedOp, Inst)> {
    let mut out = Vec::new();
    for def in compressed_table().iter().filter(|d| d.xlen.allows(xlen)) {
        let m = lookup(def.mnemonic).expect("compressed mnemonic resolves");
        let before = out.len();
        for operands in operand_product(def.syntax, compressed_candidates) {
            let Ok(inst) = m.build(&operands) else {
                continue;
            };
            if encode_compressed(def.cop, &inst, cfg).is_ok() && !out.contains(&(def.cop, inst)) {
                out.push((def.cop, inst));
            }
        }
        assert!(
            out.len() > before,
            "no valid operands synthesized for {}",
            def.mnemonic
        );
    }
    out
}

#[test]
fn matches_llvm() {
    if skip_if_missing(Tool::Llvm) {
        return;
    }
    let mut checked = 0;
    for xlen in [Xlen::Rv32, Xlen::Rv64] {
        let cfg = config(xlen, false);
        let ccfg = config(xlen, true);
        let base = base_insts(xlen);
        let compressed = compressed_insts(xlen, &ccfg);

        let lines: Vec<String> = base.iter().map(|i| i.display(xlen).to_string()).collect();
        for ((inst, line), llvm) in base
            .iter()
            .zip(&lines)
            .zip(llvm::encodings(&cfg, &lines).unwrap_or_else(|e| panic!("{e}")))
        {
            let ours = encode(inst, &cfg).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(
                ours.to_le_bytes().to_vec(),
                llvm.bytes,
                "encode `{line}` on {xlen}"
            );
            let decoded = decode(word(&llvm.bytes), &cfg).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(decoded.inst, *inst, "decode `{line}` on {xlen}");
            assert_eq!(
                decoded.to_string(),
                llvm.text,
                "disassemble `{line}` on {xlen}"
            );
            checked += 1;
        }

        let lines: Vec<String> = compressed
            .iter()
            .map(|(cop, i)| i.display_compressed(*cop, xlen).to_string())
            .collect();
        for (((cop, inst), line), llvm) in compressed
            .iter()
            .zip(&lines)
            .zip(llvm::encodings(&ccfg, &lines).unwrap_or_else(|e| panic!("{e}")))
        {
            let ours =
                encode_compressed(*cop, inst, &ccfg).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(
                ours.to_le_bytes().to_vec(),
                llvm.bytes,
                "encode `{line}` on {xlen}"
            );
            let decoded =
                decode(word(&llvm.bytes), &ccfg).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(
                (decoded.compressed, decoded.inst),
                (Some(*cop), *inst),
                "decode `{line}` on {xlen}"
            );
            assert_eq!(
                decoded.to_string(),
                llvm.text,
                "disassemble `{line}` on {xlen}"
            );
            checked += 1;
        }

        let mut compressed_forms = std::collections::BTreeSet::new();
        let auto: Vec<Inst> = base
            .iter()
            .copied()
            .chain(compressed.iter().map(|(_, i)| *i))
            .collect();
        let lines: Vec<String> = auto.iter().map(|i| i.display(xlen).to_string()).collect();
        for ((inst, line), llvm) in auto
            .iter()
            .zip(&lines)
            .zip(llvm::encodings(&ccfg, &lines).unwrap_or_else(|e| panic!("{e}")))
        {
            let ours = match compress(inst, &ccfg) {
                Some(half) => half.to_le_bytes().to_vec(),
                None => encode(inst, &ccfg)
                    .unwrap_or_else(|e| panic!("{line}: {e}"))
                    .to_le_bytes()
                    .to_vec(),
            };
            assert_eq!(ours, llvm.bytes, "compress `{line}` on {xlen}");
            let decoded =
                decode(word(&llvm.bytes), &ccfg).unwrap_or_else(|e| panic!("{line}: {e}"));
            assert_eq!(
                decoded.to_string(),
                llvm.text,
                "disassemble compressed `{line}` on {xlen}"
            );
            compressed_forms.extend(decoded.compressed);
            checked += 1;
        }
        let expected: std::collections::BTreeSet<_> =
            compressed.iter().map(|(cop, _)| *cop).collect();
        assert_eq!(
            compressed_forms, expected,
            "every compressed form is chosen by auto-compression on {xlen}"
        );
        let ops: std::collections::BTreeSet<_> = base.iter().map(|i| i.op).collect();
        assert_eq!(
            ops.len(),
            table().iter().filter(|d| d.xlen.allows(xlen)).count(),
            "every row covered on {xlen}"
        );
    }
    eprintln!("checked {checked} instructions against llvm-mc");
}
