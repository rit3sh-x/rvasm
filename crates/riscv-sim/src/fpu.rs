//! IEEE 754 helpers on raw register bits. Arithmetic uses the host's round-to-nearest-even
//! operations.

use std::ops::{Add, Div, Mul, Sub};

use riscv_isa::RoundingMode;

pub(crate) const NV: u8 = 0x10;
pub(crate) const DZ: u8 = 0x08;
pub(crate) const OF: u8 = 0x04;
pub(crate) const UF: u8 = 0x02;
pub(crate) const NX: u8 = 0x01;

const BOX: u64 = 0xffff_ffff_0000_0000;

/// Single-precision values live NaN-boxed in 64-bit registers.
pub(crate) fn box_s(bits: u32) -> u64 {
    BOX | u64::from(bits)
}

/// The single held in a register, or the canonical NaN when it is not properly NaN-boxed.
pub(crate) fn unbox_s(reg: u64) -> u32 {
    if reg & BOX == BOX {
        reg as u32
    } else {
        f32::CANONICAL_NAN as u32
    }
}

pub(crate) trait Fp:
    Copy
    + PartialOrd
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    const CANONICAL_NAN: u64;
    const SIGN: u64;
    const QUIET: u64;
    const ZERO: Self;
    fn raw(self) -> u64;
    fn is_nan(self) -> bool;
    fn is_infinite(self) -> bool;
    fn is_subnormal(self) -> bool;
    fn sqrt(self) -> Self;
    fn mul_add(self, b: Self, c: Self) -> Self;
    fn neg(self) -> Self;
    fn to_f64(self) -> f64;
    fn tiny(self) -> bool;
    /// Whether `r`, the rounded result of `op` on `a` and `b`, differs from the exact result.
    fn inexact(op: Arith, a: Self, b: Self, r: Self) -> bool;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Sqrt,
}

fn two_sum_err(a: f64, b: f64) -> f64 {
    let s = a + b;
    let bb = s - a;
    (a - (s - bb)) + (b - bb)
}

impl Fp for f32 {
    const CANONICAL_NAN: u64 = 0x7fc0_0000;
    const SIGN: u64 = 0x8000_0000;
    const QUIET: u64 = 0x0040_0000;
    const ZERO: f32 = 0.0;
    fn raw(self) -> u64 {
        u64::from(self.to_bits())
    }
    fn is_nan(self) -> bool {
        f32::is_nan(self)
    }
    fn is_infinite(self) -> bool {
        f32::is_infinite(self)
    }
    fn is_subnormal(self) -> bool {
        f32::is_subnormal(self)
    }
    fn sqrt(self) -> f32 {
        f32::sqrt(self)
    }
    fn mul_add(self, b: f32, c: f32) -> f32 {
        f32::mul_add(self, b, c)
    }
    fn neg(self) -> f32 {
        -self
    }
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
    fn tiny(self) -> bool {
        self.abs() < f32::MIN_POSITIVE
    }
    fn inexact(op: Arith, a: f32, b: f32, r: f32) -> bool {
        let (a, b, r) = (f64::from(a), f64::from(b), f64::from(r));
        match op {
            Arith::Add => two_sum_err(a, b) != 0.0 || r != a + b,
            Arith::Sub => two_sum_err(a, -b) != 0.0 || r != a - b,
            Arith::Mul => r != a * b,
            Arith::Div => r * b != a,
            Arith::Sqrt => r * r != a,
        }
    }
}

impl Fp for f64 {
    const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;
    const SIGN: u64 = 1 << 63;
    const QUIET: u64 = 1 << 51;
    const ZERO: f64 = 0.0;
    fn raw(self) -> u64 {
        self.to_bits()
    }
    fn is_nan(self) -> bool {
        f64::is_nan(self)
    }
    fn is_infinite(self) -> bool {
        f64::is_infinite(self)
    }
    fn is_subnormal(self) -> bool {
        f64::is_subnormal(self)
    }
    fn sqrt(self) -> f64 {
        f64::sqrt(self)
    }
    fn mul_add(self, b: f64, c: f64) -> f64 {
        f64::mul_add(self, b, c)
    }
    fn neg(self) -> f64 {
        -self
    }
    fn to_f64(self) -> f64 {
        self
    }
    fn tiny(self) -> bool {
        self.abs() < f64::MIN_POSITIVE
    }
    fn inexact(op: Arith, a: f64, b: f64, r: f64) -> bool {
        match op {
            Arith::Add => two_sum_err(a, b) != 0.0,
            Arith::Sub => two_sum_err(a, -b) != 0.0,
            Arith::Mul => a.mul_add(b, -r) != 0.0,
            Arith::Div => (-r).mul_add(b, a) != 0.0,
            Arith::Sqrt => (-r).mul_add(r, a) != 0.0,
        }
    }
}

fn is_snan<F: Fp>(x: F) -> bool {
    x.is_nan() && x.raw() & F::QUIET == 0
}

fn finite<F: Fp>(x: F) -> bool {
    !x.is_nan() && !x.is_infinite()
}

/// Turns a raw result into the register value and flags: NaNs become canonical, invalid
/// operations raise NV, and finite inputs producing infinity raise OF.
fn finish<F: Fp>(inputs: &[F], r: F, mut flags: u8) -> (u64, u8) {
    if inputs.iter().any(|&x| is_snan(x)) {
        flags |= NV;
    }
    if r.is_nan() {
        if !inputs.iter().any(|x| x.is_nan()) {
            flags |= NV;
        }
        return (F::CANONICAL_NAN, flags);
    }
    (r.raw(), flags)
}

pub(crate) fn arith<F: Fp>(op: Arith, a: F, b: F) -> (u64, u8) {
    let r = match op {
        Arith::Add => a + b,
        Arith::Sub => a - b,
        Arith::Mul => a * b,
        Arith::Div => a / b,
        Arith::Sqrt => a.sqrt(),
    };
    let inputs: &[F] = if op == Arith::Sqrt { &[a] } else { &[a, b] };
    let mut flags = 0;
    if inputs.iter().all(|&x| finite(x)) && !r.is_nan() {
        if op == Arith::Div && b == F::ZERO {
            if a != F::ZERO {
                flags |= DZ;
            }
        } else if r.is_infinite() {
            flags |= OF | NX;
        } else if F::inexact(op, a, b, r) {
            flags |= NX;
            if r.tiny() || r == F::ZERO {
                flags |= UF;
            }
        }
    }
    finish(inputs, r, flags)
}

/// `a * b + c` with the sign changes of `fmadd`/`fmsub`/`fnmsub`/`fnmadd`, fused.
pub(crate) fn fma<F: Fp>(a: F, b: F, c: F, negate_product: bool, negate_addend: bool) -> (u64, u8) {
    let p = if negate_product { a.neg() } else { a };
    let c2 = if negate_addend { c.neg() } else { c };
    let r = p.mul_add(b, c2);
    let mut flags = 0;
    let product_invalid = (a.is_infinite() && b == F::ZERO) || (b.is_infinite() && a == F::ZERO);
    if product_invalid {
        flags |= NV;
    }
    if finite(a) && finite(b) && finite(c) && r.is_infinite() {
        flags |= OF | NX;
    }
    finish(&[a, b, c], r, flags)
}

pub(crate) fn min_max<F: Fp>(a: F, b: F, max: bool) -> (u64, u8) {
    let flags = if is_snan(a) || is_snan(b) { NV } else { 0 };
    let bits = match (a.is_nan(), b.is_nan()) {
        (true, true) => F::CANONICAL_NAN,
        (true, false) => b.raw(),
        (false, true) => a.raw(),
        _ if a == b => {
            let a_negative = a.raw() & F::SIGN != 0;
            if a_negative != max { a.raw() } else { b.raw() }
        }
        _ if (a < b) != max => a.raw(),
        _ => b.raw(),
    };
    (bits, flags)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Compare {
    Eq,
    Lt,
    Le,
}

pub(crate) fn compare<F: Fp>(cmp: Compare, a: F, b: F) -> (u64, u8) {
    let any_nan = a.is_nan() || b.is_nan();
    let flags = match cmp {
        Compare::Eq if is_snan(a) || is_snan(b) => NV,
        Compare::Lt | Compare::Le if any_nan => NV,
        _ => 0,
    };
    let result = match cmp {
        Compare::Eq => a == b,
        Compare::Lt => a < b,
        Compare::Le => a <= b,
    };
    (u64::from(result), flags)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SignOp {
    Inject,
    Negate,
    Xor,
}

pub(crate) fn sign_inject<F: Fp>(op: SignOp, a: F, b: F) -> u64 {
    let (a, b) = (a.raw(), b.raw());
    let sign = match op {
        SignOp::Inject => b & F::SIGN,
        SignOp::Negate => !b & F::SIGN,
        SignOp::Xor => (a ^ b) & F::SIGN,
    };
    (a & !F::SIGN) | sign
}

pub(crate) fn classify<F: Fp>(x: F) -> u64 {
    let negative = x.raw() & F::SIGN != 0;
    let bit = if x.is_nan() {
        if is_snan(x) { 8 } else { 9 }
    } else if x.is_infinite() {
        if negative { 0 } else { 7 }
    } else if x == F::ZERO {
        if negative { 3 } else { 4 }
    } else if x.is_subnormal() {
        if negative { 2 } else { 5 }
    } else if negative {
        1
    } else {
        6
    };
    1 << bit
}

/// Integer width and signedness of an `fcvt` integer operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntKind {
    W,
    Wu,
    L,
    Lu,
}

impl IntKind {
    fn bounds(self) -> (f64, f64) {
        match self {
            IntKind::W => (-2_147_483_648.0, 2_147_483_647.0),
            IntKind::Wu => (0.0, 4_294_967_295.0),
            IntKind::L => (-9_223_372_036_854_775_808.0, 9_223_372_036_854_775_807.0),
            IntKind::Lu => (0.0, 18_446_744_073_709_551_615.0),
        }
    }

    fn saturate(self, high: bool) -> i128 {
        match (self, high) {
            (IntKind::W, false) => i128::from(i32::MIN),
            (IntKind::W, true) => i128::from(i32::MAX),
            (IntKind::Wu | IntKind::Lu, false) => 0,
            (IntKind::Wu, true) => i128::from(u32::MAX),
            (IntKind::L, false) => i128::from(i64::MIN),
            (IntKind::L, true) => i128::from(i64::MAX),
            (IntKind::Lu, true) => i128::from(u64::MAX),
        }
    }

    /// Register value: 32-bit results are sign-extended, as the spec requires even for `wu`.
    fn to_reg(self, v: i128) -> u64 {
        match self {
            IntKind::W | IntKind::Wu => i64::from(v as u32 as i32) as u64,
            IntKind::L | IntKind::Lu => v as u64,
        }
    }

    pub(crate) fn read_reg(self, reg: u64) -> i128 {
        match self {
            IntKind::W => i128::from(reg as i32),
            IntKind::Wu => i128::from(reg as u32),
            IntKind::L => i128::from(reg as i64),
            IntKind::Lu => i128::from(reg),
        }
    }
}

fn round(x: f64, rm: RoundingMode) -> f64 {
    match rm {
        RoundingMode::Rtz => x.trunc(),
        RoundingMode::Rdn => x.floor(),
        RoundingMode::Rup => x.ceil(),
        RoundingMode::Rmm => x.round(),
        RoundingMode::Rne | RoundingMode::Dyn => x.round_ties_even(),
    }
}

/// `fcvt.{w,wu,l,lu}.{s,d}`: saturating conversion, NV on NaN or out of range.
pub(crate) fn to_int<F: Fp>(x: F, kind: IntKind, rm: RoundingMode) -> (u64, u8) {
    let x = x.to_f64();
    if x.is_nan() {
        return (kind.to_reg(kind.saturate(true)), NV);
    }
    let r = round(x, rm);
    let (lo, hi) = kind.bounds();
    if r < lo {
        return (kind.to_reg(kind.saturate(false)), NV);
    }
    if r > hi || (matches!(kind, IntKind::L | IntKind::Lu) && r >= hi) {
        return (kind.to_reg(kind.saturate(true)), NV);
    }
    let flags = if r == x { 0 } else { NX };
    (kind.to_reg(r as i128), flags)
}

/// `fcvt.{s,d}.{w,wu,l,lu}` with round-to-nearest-even.
pub(crate) fn from_int_s(v: i128) -> (u64, u8) {
    let r = v as f32;
    (u64::from(r.to_bits()), if r as i128 == v { 0 } else { NX })
}

pub(crate) fn from_int_d(v: i128) -> (u64, u8) {
    let r = v as f64;
    (r.to_bits(), if r as i128 == v { 0 } else { NX })
}

pub(crate) fn d_to_s(d: f64) -> (u64, u8) {
    let r = d as f32;
    let mut flags = 0;
    if !d.is_nan() && !d.is_infinite() {
        if r.is_infinite() {
            flags |= OF | NX;
        } else if f64::from(r) != d {
            flags |= NX;
            if r.tiny() || r == 0.0 {
                flags |= UF;
            }
        }
    }
    let (bits, flags) = finish(&[d], f64::from(r), flags);
    if bits == f64::CANONICAL_NAN {
        (f32::CANONICAL_NAN, flags)
    } else {
        (u64::from(r.to_bits()), flags)
    }
}

pub(crate) fn s_to_d(s: f32) -> (u64, u8) {
    if s.is_nan() {
        return (f64::CANONICAL_NAN, if is_snan(s) { NV } else { 0 });
    }
    (f64::from(s).to_bits(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nan_boxing() {
        assert_eq!(unbox_s(box_s(0x3f80_0000)), 0x3f80_0000);
        assert_eq!(unbox_s(0x0000_0000_3f80_0000), 0x7fc0_0000);
    }

    #[test]
    fn min_max_nan_and_signed_zero() {
        let snan = f32::from_bits(0x7f80_0001);
        let cases: [(f32, f32, bool, u64, u8); 6] = [
            (f32::NAN, 1.0, false, 1.0f32.to_bits().into(), 0),
            (snan, 2.0, true, 2.0f32.to_bits().into(), NV),
            (f32::NAN, f32::NAN, false, 0x7fc0_0000, 0),
            (0.0, -0.0, false, 0x8000_0000, 0),
            (-0.0, 0.0, true, 0, 0),
            (1.0, 3.0, true, 3.0f32.to_bits().into(), 0),
        ];
        for (a, b, max, bits, flags) in cases {
            assert_eq!(min_max(a, b, max), (bits, flags), "{a} {b} {max}");
        }
    }

    #[test]
    fn conversions_saturate() {
        let cases = [
            (f64::NAN, IntKind::W, RoundingMode::Rtz, i32::MAX as u64, NV),
            (1e20, IntKind::W, RoundingMode::Rtz, i32::MAX as u64, NV),
            (
                -1e20,
                IntKind::W,
                RoundingMode::Rtz,
                i32::MIN as i64 as u64,
                NV,
            ),
            (-1.5, IntKind::Wu, RoundingMode::Rtz, 0, NV),
            (-0.5, IntKind::Wu, RoundingMode::Rtz, 0, NX),
            (f64::NAN, IntKind::Wu, RoundingMode::Rne, u64::MAX, NV),
            (2.5, IntKind::W, RoundingMode::Rne, 2, NX),
            (2.5, IntKind::W, RoundingMode::Rmm, 3, NX),
            (-2.5, IntKind::W, RoundingMode::Rdn, (-3i64) as u64, NX),
            (9.3e18, IntKind::L, RoundingMode::Rtz, i64::MAX as u64, NV),
            (
                1.8e19,
                IntKind::Lu,
                RoundingMode::Rtz,
                18_000_000_000_000_000_000,
                0,
            ),
            (
                4e9,
                IntKind::Wu,
                RoundingMode::Rtz,
                4_000_000_000u32 as i32 as i64 as u64,
                0,
            ),
        ];
        for (x, kind, rm, bits, flags) in cases {
            assert_eq!(to_int(x, kind, rm), (bits, flags), "{x} {kind:?} {rm:?}");
        }
    }

    #[test]
    fn arith_flags() {
        assert_eq!(
            arith(Arith::Div, 1.0f64, 0.0),
            (f64::INFINITY.to_bits(), DZ)
        );
        assert_eq!(arith(Arith::Div, 0.0f64, 0.0), (f64::CANONICAL_NAN, NV));
        assert_eq!(arith(Arith::Sqrt, -1.0f32, 0.0), (0x7fc0_0000, NV));
        assert_eq!(arith(Arith::Add, 1.0f32, 2.0).1, 0);
        assert_eq!(arith(Arith::Div, 1.0f32, 3.0).1, NX);
        assert_eq!(
            arith(Arith::Mul, f64::MAX, 2.0),
            (f64::INFINITY.to_bits(), OF | NX)
        );
        assert_eq!(arith(Arith::Add, f32::INFINITY, f32::NEG_INFINITY).1, NV);
    }

    #[test]
    fn classes() {
        let cases: [(f64, u64); 8] = [
            (f64::NEG_INFINITY, 1 << 0),
            (-1.0, 1 << 1),
            (-5e-324, 1 << 2),
            (-0.0, 1 << 3),
            (0.0, 1 << 4),
            (5e-324, 1 << 5),
            (1.0, 1 << 6),
            (f64::INFINITY, 1 << 7),
        ];
        for (x, class) in cases {
            assert_eq!(classify(x), class, "{x}");
        }
        assert_eq!(classify(f64::from_bits(0x7ff0_0000_0000_0001)), 1 << 8);
        assert_eq!(classify(f64::NAN), 1 << 9);
    }
}
