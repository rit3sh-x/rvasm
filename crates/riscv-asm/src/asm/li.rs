//! A port of LLVM's `RISCVMatInt::generateInstSeq` for the base ISA.

use riscv_isa::{Op, Xlen};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Step {
    pub op: Op,
    pub imm: i64,
}

impl Step {
    const fn new(op: Op, imm: i64) -> Step {
        Step { op, imm }
    }
}

type Seq = Vec<Step>;

fn sext12(value: i64) -> i64 {
    (value << 52) >> 52
}

fn fits(value: i64, bits: u32) -> bool {
    let shift = 64 - bits;
    (value << shift) >> shift == value
}

fn impl_seq(val: i64, xlen: Xlen, res: &mut Seq) {
    if fits(val, 32) {
        let hi20 = ((val + 0x800) >> 12) & 0xfffff;
        let lo12 = sext12(val);
        if hi20 != 0 {
            res.push(Step::new(Op::Lui, hi20));
        }
        if lo12 != 0 || hi20 == 0 {
            let op = if xlen == Xlen::Rv64 && hi20 != 0 {
                Op::Addiw
            } else {
                Op::Addi
            };
            res.push(Step::new(op, lo12));
        }
        return;
    }
    let lo12 = sext12(val);
    let mut val = (val as u64).wrapping_sub(lo12 as u64) as i64;
    let mut shift = 0;
    if !fits(val, 32) {
        shift = (val as u64).trailing_zeros();
        val >>= shift;
        if shift > 12 && !fits(val, 12) && fits(((val as u64) << 12) as i64, 32) {
            shift -= 12;
            val = ((val as u64) << 12) as i64;
        }
    }
    impl_seq(val, xlen, res);
    if shift != 0 {
        res.push(Step::new(Op::Slli, i64::from(shift)));
    }
    if lo12 != 0 {
        res.push(Step::new(Op::Addi, lo12));
    }
}

fn leading_zeros_seq(val: i64, xlen: Xlen, res: &mut Seq) {
    let leading = (val as u64).leading_zeros();
    let shifted = ((val as u64) << leading) | ((1u64 << leading) - 1);
    let consider = |candidate: u64, res: &mut Seq| {
        let mut tmp = Seq::new();
        impl_seq(candidate as i64, xlen, &mut tmp);
        if tmp.len() + 1 < res.len() || (res.is_empty() && tmp.len() < 8) {
            tmp.push(Step::new(Op::Srli, i64::from(leading)));
            *res = tmp;
        }
    };
    consider(shifted, res);
    consider(shifted & !((1u64 << leading) - 1), res);
}

/// The instructions `li rd, value` expands to. Each step reads the previous
/// result and writes `rd`, `Lui` ignores the source.
pub(crate) fn sequence(value: i64, xlen: Xlen) -> Seq {
    let val = match xlen {
        Xlen::Rv32 => i64::from(value as i32),
        Xlen::Rv64 => value,
    };
    let mut res = Seq::new();
    impl_seq(val, xlen, &mut res);

    if val & 0xfff != 0 && val & 1 == 0 && res.len() >= 2 {
        let trailing = (val as u64).trailing_zeros();
        let shifted = val >> trailing;
        let compressible = fits(shifted, 6);
        let mut tmp = Seq::new();
        impl_seq(shifted, xlen, &mut tmp);
        if tmp.len() + 1 < res.len() || compressible {
            tmp.push(Step::new(Op::Slli, i64::from(trailing)));
            res = tmp;
        }
    }
    if res.len() <= 2 {
        return res;
    }

    if val & 0xfff != 0 && val & 0x1800 == 0x1000 {
        let imm12 = -(0x800 - (val & 0xfff));
        let mut tmp = Seq::new();
        impl_seq(val.wrapping_sub(imm12), xlen, &mut tmp);
        if tmp.len() + 1 < res.len() {
            tmp.push(Step::new(Op::Addi, imm12));
            res = tmp;
        }
    }
    if val > 0 && res.len() > 2 {
        leading_zeros_seq(val, xlen, &mut res);
    }
    if val < 0 && res.len() > 3 {
        let mut tmp = Seq::new();
        leading_zeros_seq(!val, xlen, &mut tmp);
        if !tmp.is_empty() && tmp.len() + 1 < res.len() {
            tmp.push(Step::new(Op::Xori, -1));
            res = tmp;
        }
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn execute(seq: &[Step], xlen: Xlen) -> i64 {
        let wrap = |v: i64| match xlen {
            Xlen::Rv32 => i64::from(v as i32),
            Xlen::Rv64 => v,
        };
        seq.iter().fold(0i64, |acc, step| match step.op {
            Op::Lui => i64::from(((step.imm as u32) << 12) as i32),
            Op::Addi => wrap(acc.wrapping_add(step.imm)),
            Op::Addiw => i64::from(acc.wrapping_add(step.imm) as i32),
            Op::Slli => wrap(((acc as u64) << step.imm) as i64),
            Op::Srli => match xlen {
                Xlen::Rv32 => i64::from(((acc as u32) >> step.imm) as i32),
                Xlen::Rv64 => ((acc as u64) >> step.imm) as i64,
            },
            Op::Xori => wrap(acc ^ step.imm),
            other => panic!("unexpected {other:?}"),
        })
    }

    fn check_fields(seq: &[Step], xlen: Xlen) {
        for step in seq {
            match step.op {
                Op::Lui => assert!((0..=0xfffff).contains(&step.imm)),
                Op::Slli | Op::Srli => {
                    assert!((1..i64::from(xlen.bits())).contains(&step.imm))
                }
                _ => assert!((-2048..=2047).contains(&step.imm), "{step:?}"),
            }
        }
    }

    #[test]
    fn known_sequences() {
        use Op::*;
        type Case = (i64, Xlen, &'static [(Op, i64)]);
        let cases: &[Case] = &[
            (0, Xlen::Rv32, &[(Addi, 0)]),
            (2048, Xlen::Rv32, &[(Addi, 1), (Slli, 11)]),
            (-2049, Xlen::Rv32, &[(Lui, 0xfffff), (Addi, 2047)]),
            (0x1234_5800, Xlen::Rv32, &[(Lui, 0x12346), (Addi, -2048)]),
            (0x8000_0000, Xlen::Rv64, &[(Addi, 1), (Slli, 31)]),
            (0xffff_ffff, Xlen::Rv64, &[(Addi, -1), (Srli, 32)]),
            (
                0x1234_5678_90ab_cdef,
                Xlen::Rv64,
                &[
                    (Lui, 0x247),
                    (Addiw, -1875),
                    (Slli, 15),
                    (Addi, -1903),
                    (Slli, 12),
                    (Addi, -1347),
                    (Slli, 12),
                    (Addi, -529),
                ],
            ),
        ];
        for (value, xlen, want) in cases {
            let got: Vec<(Op, i64)> = sequence(*value, *xlen)
                .iter()
                .map(|s| (s.op, s.imm))
                .collect();
            assert_eq!(&got, want, "li {value:#x}");
        }
    }

    proptest! {
        #[test]
        fn rv64_sequences_compute_their_value(value: i64) {
            let seq = sequence(value, Xlen::Rv64);
            check_fields(&seq, Xlen::Rv64);
            prop_assert!(seq.len() <= 8);
            prop_assert_eq!(execute(&seq, Xlen::Rv64), value);
        }

        #[test]
        fn rv32_sequences_compute_their_value(value: i32) {
            let seq = sequence(i64::from(value), Xlen::Rv32);
            check_fields(&seq, Xlen::Rv32);
            prop_assert!(seq.len() <= 2);
            prop_assert_eq!(execute(&seq, Xlen::Rv32), i64::from(value));
        }

        #[test]
        fn sparse_rv64_values(bits in proptest::collection::vec(0u32..64, 0..6), negate: bool) {
            let mut value = bits.iter().fold(0i64, |acc, b| acc | (1i64 << b));
            if negate { value = !value; }
            let seq = sequence(value, Xlen::Rv64);
            check_fields(&seq, Xlen::Rv64);
            prop_assert_eq!(execute(&seq, Xlen::Rv64), value);
        }
    }
}
