use proptest::prelude::*;

use riscv_isa::{
    EncodeError, ImmRange, Inst, IsaConfig, Op, OperandKind, RoundingMode, Xlen, compress_form,
    decode, encode, encode_compressed, table,
};

fn full_config(xlen: Xlen) -> IsaConfig {
    format!("rv{}gcb", xlen.bits())
        .parse()
        .expect("valid ISA string")
}

fn fit(range: ImmRange, raw: i64) -> i64 {
    match range {
        ImmRange::Interval {
            min,
            max,
            align,
            nonzero,
        } => {
            let span = max - min + 1;
            let value = min + raw.rem_euclid(span);
            let value = value - value.rem_euclid(i64::from(align));
            if nonzero && value == 0 {
                i64::from(align)
            } else {
                value
            }
        }
        ImmRange::CLui => {
            if raw % 2 == 0 {
                1 + raw.rem_euclid(31)
            } else {
                0xfffe0 + raw.rem_euclid(32)
            }
        }
    }
}

fn fills_imm(kind: OperandKind) -> bool {
    use OperandKind::*;
    matches!(
        kind,
        Imm12
            | Shamt
            | ShamtW
            | UImm20
            | BranchOffset
            | JumpOffset
            | MemOffset
            | Zimm5
            | FencePred
            | FenceSucc
    )
}

prop_compose! {
    fn valid_inst()(
        rv64 in any::<bool>(),
        row in 0..table().len(),
        regs in prop::array::uniform4(prop_oneof![0u8..32, prop::sample::select(vec![0u8, 1, 2, 8, 9, 15])]),
        raw_imm in prop_oneof![any::<i64>(), -64i64..512],
        csr in 0u16..4096,
        rm in prop::sample::select(RoundingMode::ALL.to_vec()),
        aq in any::<bool>(),
        rl in any::<bool>(),
    ) -> Option<(Inst, IsaConfig)> {
        let xlen = if rv64 { Xlen::Rv64 } else { Xlen::Rv32 };
        let def = &table()[row];
        if !def.xlen.allows(xlen) {
            return None;
        }
        let mut inst = Inst::new(def.op);
        for kind in def.syntax {
            match kind {
                OperandKind::Rd | OperandKind::FRd => inst.rd = regs[0],
                OperandKind::Rs1 | OperandKind::FRs1 | OperandKind::MemOffset | OperandKind::MemNoOffset => inst.rs1 = regs[1],
                OperandKind::Rs2 | OperandKind::FRs2 => inst.rs2 = regs[2],
                OperandKind::FRs3 => inst.rs3 = regs[3],
                OperandKind::Csr => inst.csr = csr,
                OperandKind::OptionalRoundingMode | OperandKind::OptionalRoundingModeRne => inst.rm = rm,
                _ => {}
            }
            if fills_imm(*kind) {
                inst.imm = raw_imm;
            }
        }
        if def.has_ordering() {
            inst.aq = aq;
            inst.rl = rl;
        }
        let cfg = full_config(xlen);
        if let Err(EncodeError::ImmOutOfRange { range, .. }) = encode(&inst, &cfg) {
            inst.imm = fit(range, raw_imm);
        }
        Some((inst, cfg))
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn decode_inverts_encode(case in valid_inst()) {
        let Some((inst, cfg)) = case else { return Ok(()) };
        let word = encode(&inst, &cfg).map_err(|e| TestCaseError::fail(format!("{inst:?}: {e}")))?;
        let decoded = decode(word, &cfg).map_err(|e| TestCaseError::fail(format!("{inst:?}: {e}")))?;
        prop_assert_eq!(decoded.inst, inst);
        prop_assert_eq!(decoded.compressed, None);
    }

    #[test]
    fn compressed_form_decodes_to_its_expansion(case in valid_inst()) {
        let Some((inst, cfg)) = case else { return Ok(()) };
        let Some(form) = compress_form(&inst, &cfg) else { return Ok(()) };
        let decoded = decode(u32::from(form.bits), &cfg).map_err(|e| TestCaseError::fail(format!("{inst:?}: {e}")))?;
        prop_assert_eq!(decoded.compressed, Some(form.cop));
        prop_assert_eq!(decoded.inst, form.expanded);
        if form.expanded != inst {
            prop_assert!(
                matches!(inst.op, Op::Add | Op::And | Op::Or | Op::Xor | Op::Addw | Op::Addi | Op::Addiw | Op::Beq | Op::Bne),
                "unexpected compress-only rewrite of {:?} to {:?}", inst, form.expanded
            );
        }
    }

    #[test]
    fn decoded_words_re_encode(word in any::<u32>(), rv64 in any::<bool>()) {
        let cfg = full_config(if rv64 { Xlen::Rv64 } else { Xlen::Rv32 });
        let Ok(decoded) = decode(word, &cfg) else { return Ok(()) };
        match decoded.compressed {
            Some(cop) => prop_assert_eq!(encode_compressed(cop, &decoded.inst, &cfg).map(u32::from), Ok(word & 0xffff)),
            None => prop_assert_eq!(encode(&decoded.inst, &cfg), Ok(word)),
        }
    }
}

#[test]
fn every_compressible_halfword_round_trips() {
    for xlen in [Xlen::Rv32, Xlen::Rv64] {
        let cfg = full_config(xlen);
        for half in (0..=u16::MAX).filter(|h| h & 0b11 != 0b11) {
            if let Ok(decoded) = decode(u32::from(half), &cfg) {
                let cop = decoded.compressed.expect("16-bit decode names its form");
                assert_eq!(
                    encode_compressed(cop, &decoded.inst, &cfg),
                    Ok(half),
                    "{half:#06x} on {xlen}"
                );
            }
        }
    }
}
