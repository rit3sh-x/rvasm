//! Instruction semantics: one `Op` match in [`Hart::execute`].

use riscv_isa::{Extension, Inst, Op, RoundingMode, Xlen};

use crate::fpu::{self, Arith, Compare, IntKind, SignOp, box_s, unbox_s};
use crate::hart::{ControlFlow, Fault, HaltReason, Hart};

/// What one instruction did, collected while it executes.
#[derive(Debug)]
pub(crate) struct Effects {
    pub control: Option<ControlFlow>,
    pub halt: Option<HaltReason>,
    pub next_pc: u64,
    fallthrough: u64,
    fflags: u8,
}

impl Effects {
    pub(crate) fn new(next_pc: u64) -> Effects {
        Effects {
            control: None,
            halt: None,
            next_pc,
            fallthrough: next_pc,
            fflags: 0,
        }
    }
}

const CSR_FFLAGS: u16 = 0x001;
const CSR_FRM: u16 = 0x002;
const CSR_FCSR: u16 = 0x003;
const SYSCALL_OUTPUT_LIMIT: u64 = 1 << 20;

fn sext32(v: u64) -> u64 {
    v as i32 as i64 as u64
}

#[derive(Debug, Clone, Copy)]
enum AmoOp {
    Swap,
    Add,
    Xor,
    And,
    Or,
    Min,
    Max,
    Minu,
    Maxu,
}

impl AmoOp {
    fn apply(self, loaded: u64, src: u64, word: bool) -> u64 {
        let (ls, ss) = if word {
            (i64::from(loaded as i32), i64::from(src as i32))
        } else {
            (loaded as i64, src as i64)
        };
        let (lu, su) = if word {
            (u64::from(loaded as u32), u64::from(src as u32))
        } else {
            (loaded, src)
        };
        match self {
            AmoOp::Swap => src,
            AmoOp::Add => loaded.wrapping_add(src),
            AmoOp::Xor => loaded ^ src,
            AmoOp::And => loaded & src,
            AmoOp::Or => loaded | src,
            AmoOp::Min => ls.min(ss) as u64,
            AmoOp::Max => ls.max(ss) as u64,
            AmoOp::Minu => lu.min(su),
            AmoOp::Maxu => lu.max(su),
        }
    }
}

impl Hart {
    fn xlen_bits(&self) -> u32 {
        self.isa.xlen.bits()
    }

    fn set_x(&mut self, rd: u8, value: u64) {
        if rd == 0 {
            return;
        }
        self.x[usize::from(rd)] = self.sext(value);
    }

    fn set_f(&mut self, fx: &mut Effects, rd: u8, value: u64, flags: u8) {
        self.f[usize::from(rd)] = value;
        fx.fflags |= flags;
    }

    fn set_x_fp(&mut self, fx: &mut Effects, rd: u8, value: u64, flags: u8) {
        self.set_x(rd, value);
        fx.fflags |= flags;
    }

    fn load(&self, addr: u64, size: u32) -> u64 {
        self.mem.load(self.mask(addr), size)
    }

    fn store(&mut self, addr: u64, size: u32, value: u64) {
        let addr = self.mask(addr);
        self.mem.store(addr, size, value);
        self.invalidate_text(addr, u64::from(size));
    }

    fn jump(&self, fx: &mut Effects, taken: bool, target: u64) {
        let target = self.mask(target);
        fx.control = Some(ControlFlow { taken, target });
        if taken {
            fx.next_pc = target;
        }
    }

    fn s(&self, reg: u8) -> f32 {
        f32::from_bits(unbox_s(self.f[usize::from(reg)]))
    }

    fn d(&self, reg: u8) -> f64 {
        f64::from_bits(self.f[usize::from(reg)])
    }

    /// The effective rounding mode, resolving `dyn` through `frm`.
    fn rounding(&self, inst: &Inst, pc: u64) -> Result<RoundingMode, Fault> {
        if inst.rm != RoundingMode::Dyn {
            return Ok(inst.rm);
        }
        let frm = self.fcsr >> 5;
        match RoundingMode::from_bits(u32::from(frm)) {
            Some(rm) if rm != RoundingMode::Dyn => Ok(rm),
            _ => Err(Fault::InvalidRoundingMode { pc, frm }),
        }
    }

    fn csr_read(&self, csr: u16, pc: u64) -> Result<u64, Fault> {
        let fp = self.isa.supports(Extension::F);
        let rv32 = self.isa.xlen == Xlen::Rv32;
        let value = match csr {
            CSR_FFLAGS if fp => u64::from(self.fcsr & 0x1f),
            CSR_FRM if fp => u64::from(self.fcsr >> 5),
            CSR_FCSR if fp => u64::from(self.fcsr),
            0xc00..=0xc02 => self.instret,
            0xc80..=0xc82 if rv32 => self.instret >> 32,
            0x300 => self.machine.mstatus,
            0x301 => self.misa(),
            0x305 => self.machine.mtvec,
            0x340 => self.machine.mscratch,
            0x341 => self.machine.mepc,
            0x342 => self.machine.mcause,
            0x343 => self.machine.mtval,
            0xf11..=0xf14 => 0,
            _ => return Err(Fault::IllegalCsr { pc, csr }),
        };
        Ok(value)
    }

    /// `csr` must already have passed [`Hart::csr_read`].
    fn csr_write(&mut self, csr: u16, value: u64, pc: u64) -> Result<(), Fault> {
        if csr >> 10 == 0b11 {
            return Err(Fault::IllegalCsr { pc, csr });
        }
        match csr {
            CSR_FFLAGS => self.fcsr = (self.fcsr & !0x1f) | (value as u8 & 0x1f),
            CSR_FRM => self.fcsr = (self.fcsr & 0x1f) | ((value as u8 & 7) << 5),
            CSR_FCSR => self.fcsr = value as u8,
            0x300 => self.machine.mstatus = value,
            0x305 => self.machine.mtvec = value,
            0x340 => self.machine.mscratch = value,
            0x341 => self.machine.mepc = value & !1,
            0x342 => self.machine.mcause = value,
            0x343 => self.machine.mtval = value,
            _ => {}
        }
        Ok(())
    }

    fn misa(&self) -> u64 {
        let mxl = match self.isa.xlen {
            Xlen::Rv32 => 1 << 30,
            Xlen::Rv64 => 2 << 62,
        };
        let letters = [
            (Extension::A, 0),
            (Extension::C, 2),
            (Extension::D, 3),
            (Extension::F, 5),
            (Extension::I, 8),
            (Extension::M, 12),
        ];
        letters
            .iter()
            .filter(|(ext, _)| self.isa.supports(*ext))
            .fold(mxl, |acc, (_, bit)| acc | 1 << bit)
    }

    fn csr_op(&mut self, inst: &Inst, pc: u64) -> Result<(), Fault> {
        let src = match inst.op {
            Op::Csrrwi | Op::Csrrsi | Op::Csrrci => inst.imm as u64,
            _ => self.x[usize::from(inst.rs1)],
        };
        let old = self.csr_read(inst.csr, pc)?;
        let writes = match inst.op {
            Op::Csrrw | Op::Csrrwi => Some(src),
            Op::Csrrs | Op::Csrrsi => (inst.rs1 != 0).then_some(old | src),
            _ => (inst.rs1 != 0).then_some(old & !src),
        };
        if let Some(value) = writes {
            self.csr_write(inst.csr, value, pc)?;
        }
        self.set_x(inst.rd, old);
        Ok(())
    }

    fn amo(&mut self, inst: &Inst, op: AmoOp, word: bool) {
        let addr = self.mask(self.x[usize::from(inst.rs1)]);
        let size = if word { 4 } else { 8 };
        let raw = self.mem.load(addr, size);
        let loaded = if word { sext32(raw) } else { raw };
        let result = op.apply(loaded, self.x[usize::from(inst.rs2)], word);
        self.mem.store(addr, size, result);
        self.invalidate_text(addr, u64::from(size));
        self.set_x(inst.rd, loaded);
    }

    fn lr(&mut self, inst: &Inst, size: u32) {
        let addr = self.mask(self.x[usize::from(inst.rs1)]);
        let raw = self.load(addr, size);
        self.mem.reserve(addr);
        self.set_x(inst.rd, if size == 4 { sext32(raw) } else { raw });
    }

    fn sc(&mut self, inst: &Inst, size: u32) {
        let addr = self.mask(self.x[usize::from(inst.rs1)]);
        let ok = self.mem.take_reservation(addr);
        if ok {
            self.store(addr, size, self.x[usize::from(inst.rs2)]);
        }
        self.set_x(inst.rd, u64::from(!ok));
    }

    fn ecall(&mut self, fx: &mut Effects, pc: u64) -> Result<(), Fault> {
        let number = self.x[17];
        let a0 = self.x[10];
        match number {
            93 => fx.halt = Some(HaltReason::Exit(a0 as i64)),
            10 => fx.halt = Some(HaltReason::Exit(0)),
            64 => {
                let len = self.mask(self.x[12]).min(SYSCALL_OUTPUT_LIMIT);
                let bytes = self.mem.read_bytes(self.mask(self.x[11]), len as usize);
                self.console.extend_from_slice(&bytes);
                self.set_x(10, len);
            }
            1 => self
                .console
                .extend_from_slice((a0 as i64).to_string().as_bytes()),
            4 => {
                let mut addr = self.mask(a0);
                for _ in 0..SYSCALL_OUTPUT_LIMIT {
                    let byte = self.mem.read_u8(addr);
                    if byte == 0 {
                        break;
                    }
                    self.console.push(byte);
                    addr = self.mask(addr.wrapping_add(1));
                }
            }
            11 => self.console.push(a0 as u8),
            _ => {
                return Err(Fault::UnknownSyscall {
                    pc,
                    number: self.mask(number),
                });
            }
        }
        Ok(())
    }

    /// Executes `inst` at `pc`, recording its effects. On `Err` the hart must halt.
    pub(crate) fn execute(&mut self, inst: &Inst, pc: u64, fx: &mut Effects) -> Result<(), Fault> {
        let i = *inst;
        let a = self.x[usize::from(i.rs1)];
        let b = self.x[usize::from(i.rs2)];
        let imm = i.imm as u64;
        let xlen = self.xlen_bits();
        let shift_mask = u64::from(xlen - 1);
        let ua = self.mask(a);
        let ub = self.mask(b);
        let rv32 = self.isa.xlen == Xlen::Rv32;
        let ea = a.wrapping_add(imm);
        let (s1, s2, s3) = (self.s(i.rs1), self.s(i.rs2), self.s(i.rs3));
        let (d1, d2, d3) = (self.d(i.rs1), self.d(i.rs2), self.d(i.rs3));
        let box_ = |(bits, flags): (u64, u8)| (box_s(bits as u32), flags);

        let x_result: u64 = match i.op {
            Op::Lui => sext32(imm << 12),
            Op::Auipc => pc.wrapping_add(sext32(imm << 12)),
            Op::Jal => {
                self.jump(fx, true, pc.wrapping_add(imm));
                fx.fallthrough
            }
            Op::Jalr => {
                self.jump(fx, true, ea & !1);
                fx.fallthrough
            }
            Op::Beq => {
                self.jump(fx, a == b, pc.wrapping_add(imm));
                return Ok(());
            }
            Op::Bne => {
                self.jump(fx, a != b, pc.wrapping_add(imm));
                return Ok(());
            }
            Op::Blt => {
                self.jump(fx, (a as i64) < (b as i64), pc.wrapping_add(imm));
                return Ok(());
            }
            Op::Bge => {
                self.jump(fx, (a as i64) >= (b as i64), pc.wrapping_add(imm));
                return Ok(());
            }
            Op::Bltu => {
                self.jump(fx, ua < ub, pc.wrapping_add(imm));
                return Ok(());
            }
            Op::Bgeu => {
                self.jump(fx, ua >= ub, pc.wrapping_add(imm));
                return Ok(());
            }

            Op::Lb => self.load(ea, 1) as i8 as u64,
            Op::Lh => self.load(ea, 2) as i16 as u64,
            Op::Lw => sext32(self.load(ea, 4)),
            Op::Lbu => self.load(ea, 1),
            Op::Lhu => self.load(ea, 2),
            Op::Lwu => self.load(ea, 4),
            Op::Ld => self.load(ea, 8),
            Op::Sb => {
                self.store(ea, 1, b);
                return Ok(());
            }
            Op::Sh => {
                self.store(ea, 2, b);
                return Ok(());
            }
            Op::Sw => {
                self.store(ea, 4, b);
                return Ok(());
            }
            Op::Sd => {
                self.store(ea, 8, b);
                return Ok(());
            }

            Op::Addi => a.wrapping_add(imm),
            Op::Slti => u64::from((a as i64) < i.imm),
            Op::Sltiu => u64::from(ua < self.mask(imm)),
            Op::Xori => a ^ imm,
            Op::Ori => a | imm,
            Op::Andi => a & imm,
            Op::Slli => a << (imm & shift_mask),
            Op::Srli => ua >> (imm & shift_mask),
            Op::Srai => ((a as i64) >> (imm & shift_mask)) as u64,
            Op::Add => a.wrapping_add(b),
            Op::Sub => a.wrapping_sub(b),
            Op::Sll => a << (b & shift_mask),
            Op::Slt => u64::from((a as i64) < (b as i64)),
            Op::Sltu => u64::from(ua < ub),
            Op::Xor => a ^ b,
            Op::Srl => ua >> (b & shift_mask),
            Op::Sra => ((a as i64) >> (b & shift_mask)) as u64,
            Op::Or => a | b,
            Op::And => a & b,
            Op::Addiw => sext32(a.wrapping_add(imm)),
            Op::Slliw => sext32(a << (imm & 31)),
            Op::Srliw => sext32(u64::from(a as u32 >> (imm & 31))),
            Op::Sraiw => i64::from((a as i32) >> (imm & 31)) as u64,
            Op::Addw => sext32(a.wrapping_add(b)),
            Op::Subw => sext32(a.wrapping_sub(b)),
            Op::Sllw => sext32(a << (b & 31)),
            Op::Srlw => sext32(u64::from(a as u32 >> (b & 31))),
            Op::Sraw => i64::from((a as i32) >> (b & 31)) as u64,

            Op::Fence | Op::FenceTso | Op::Wfi => return Ok(()),
            Op::FenceI => {
                self.flush_decode_cache();
                return Ok(());
            }
            Op::Ecall => return self.ecall(fx, pc),
            Op::Ebreak => {
                fx.halt = Some(HaltReason::Ebreak);
                return Ok(());
            }
            Op::Sret | Op::Mret => {
                return Err(Fault::Unsupported {
                    pc,
                    mnemonic: i.op.mnemonic(),
                });
            }
            Op::Csrrw | Op::Csrrs | Op::Csrrc | Op::Csrrwi | Op::Csrrsi | Op::Csrrci => {
                return self.csr_op(&i, pc);
            }

            Op::Mul => a.wrapping_mul(b),
            Op::Mulh => ((i128::from(a as i64) * i128::from(b as i64)) >> xlen) as u64,
            Op::Mulhsu => ((i128::from(a as i64) * i128::from(ub)) >> xlen) as u64,
            Op::Mulhu => ((u128::from(ua) * u128::from(ub)) >> xlen) as u64,
            Op::Div if b == 0 => u64::MAX,
            Op::Div => (a as i64).wrapping_div(b as i64) as u64,
            Op::Divu if ub == 0 => u64::MAX,
            Op::Divu => ua / ub,
            Op::Rem if b == 0 => a,
            Op::Rem => (a as i64).wrapping_rem(b as i64) as u64,
            Op::Remu if ub == 0 => a,
            Op::Remu => ua % ub,
            Op::Mulw => sext32(a.wrapping_mul(b)),
            Op::Divw if b as u32 == 0 => u64::MAX,
            Op::Divw => i64::from((a as i32).wrapping_div(b as i32)) as u64,
            Op::Divuw if b as u32 == 0 => u64::MAX,
            Op::Divuw => sext32(u64::from(a as u32 / b as u32)),
            Op::Remw if b as u32 == 0 => sext32(a),
            Op::Remw => i64::from((a as i32).wrapping_rem(b as i32)) as u64,
            Op::Remuw if b as u32 == 0 => sext32(a),
            Op::Remuw => sext32(u64::from(a as u32 % b as u32)),

            Op::LrW => {
                self.lr(&i, 4);
                return Ok(());
            }
            Op::LrD => {
                self.lr(&i, 8);
                return Ok(());
            }
            Op::ScW => {
                self.sc(&i, 4);
                return Ok(());
            }
            Op::ScD => {
                self.sc(&i, 8);
                return Ok(());
            }
            Op::AmoswapW => {
                self.amo(&i, AmoOp::Swap, true);
                return Ok(());
            }
            Op::AmoaddW => {
                self.amo(&i, AmoOp::Add, true);
                return Ok(());
            }
            Op::AmoxorW => {
                self.amo(&i, AmoOp::Xor, true);
                return Ok(());
            }
            Op::AmoandW => {
                self.amo(&i, AmoOp::And, true);
                return Ok(());
            }
            Op::AmoorW => {
                self.amo(&i, AmoOp::Or, true);
                return Ok(());
            }
            Op::AmominW => {
                self.amo(&i, AmoOp::Min, true);
                return Ok(());
            }
            Op::AmomaxW => {
                self.amo(&i, AmoOp::Max, true);
                return Ok(());
            }
            Op::AmominuW => {
                self.amo(&i, AmoOp::Minu, true);
                return Ok(());
            }
            Op::AmomaxuW => {
                self.amo(&i, AmoOp::Maxu, true);
                return Ok(());
            }
            Op::AmoswapD => {
                self.amo(&i, AmoOp::Swap, false);
                return Ok(());
            }
            Op::AmoaddD => {
                self.amo(&i, AmoOp::Add, false);
                return Ok(());
            }
            Op::AmoxorD => {
                self.amo(&i, AmoOp::Xor, false);
                return Ok(());
            }
            Op::AmoandD => {
                self.amo(&i, AmoOp::And, false);
                return Ok(());
            }
            Op::AmoorD => {
                self.amo(&i, AmoOp::Or, false);
                return Ok(());
            }
            Op::AmominD => {
                self.amo(&i, AmoOp::Min, false);
                return Ok(());
            }
            Op::AmomaxD => {
                self.amo(&i, AmoOp::Max, false);
                return Ok(());
            }
            Op::AmominuD => {
                self.amo(&i, AmoOp::Minu, false);
                return Ok(());
            }
            Op::AmomaxuD => {
                self.amo(&i, AmoOp::Maxu, false);
                return Ok(());
            }

            Op::Flw => {
                let v = self.load(ea, 4);
                self.set_f(fx, i.rd, box_s(v as u32), 0);
                return Ok(());
            }
            Op::Fld => {
                let v = self.load(ea, 8);
                self.set_f(fx, i.rd, v, 0);
                return Ok(());
            }
            Op::Fsw => {
                self.store(ea, 4, self.f[usize::from(i.rs2)]);
                return Ok(());
            }
            Op::Fsd => {
                self.store(ea, 8, self.f[usize::from(i.rs2)]);
                return Ok(());
            }

            Op::FaddS | Op::FsubS | Op::FmulS | Op::FdivS | Op::FsqrtS => {
                let _ = self.rounding(&i, pc)?;
                let r = box_(fpu::arith(arith_of(i.op), s1, s2));
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FaddD | Op::FsubD | Op::FmulD | Op::FdivD | Op::FsqrtD => {
                let _ = self.rounding(&i, pc)?;
                let r = fpu::arith(arith_of(i.op), d1, d2);
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FmaddS | Op::FmsubS | Op::FnmsubS | Op::FnmaddS => {
                let _ = self.rounding(&i, pc)?;
                let (np, na) = fma_signs(i.op);
                let r = box_(fpu::fma(s1, s2, s3, np, na));
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FmaddD | Op::FmsubD | Op::FnmsubD | Op::FnmaddD => {
                let _ = self.rounding(&i, pc)?;
                let (np, na) = fma_signs(i.op);
                let r = fpu::fma(d1, d2, d3, np, na);
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FsgnjS | Op::FsgnjnS | Op::FsgnjxS => {
                let r = box_s(fpu::sign_inject(sign_op(i.op), s1, s2) as u32);
                self.set_f(fx, i.rd, r, 0);
                return Ok(());
            }
            Op::FsgnjD | Op::FsgnjnD | Op::FsgnjxD => {
                let r = fpu::sign_inject(sign_op(i.op), d1, d2);
                self.set_f(fx, i.rd, r, 0);
                return Ok(());
            }
            Op::FminS | Op::FmaxS => {
                let r = box_(fpu::min_max(s1, s2, i.op == Op::FmaxS));
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FminD | Op::FmaxD => {
                let r = fpu::min_max(d1, d2, i.op == Op::FmaxD);
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FeqS | Op::FltS | Op::FleS => {
                let r = fpu::compare(compare_of(i.op), s1, s2);
                self.set_x_fp(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FeqD | Op::FltD | Op::FleD => {
                let r = fpu::compare(compare_of(i.op), d1, d2);
                self.set_x_fp(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FclassS => fpu::classify(s1),
            Op::FclassD => fpu::classify(d1),
            Op::FcvtWS | Op::FcvtWuS | Op::FcvtLS | Op::FcvtLuS => {
                let rm = self.rounding(&i, pc)?;
                let r = fpu::to_int(s1, int_kind(i.op), rm);
                self.set_x_fp(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FcvtWD | Op::FcvtWuD | Op::FcvtLD | Op::FcvtLuD => {
                let rm = self.rounding(&i, pc)?;
                let r = fpu::to_int(d1, int_kind(i.op), rm);
                self.set_x_fp(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FcvtSW | Op::FcvtSWu | Op::FcvtSL | Op::FcvtSLu => {
                let _ = self.rounding(&i, pc)?;
                let r = box_(fpu::from_int_s(int_kind(i.op).read_reg(a)));
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FcvtDW | Op::FcvtDWu | Op::FcvtDL | Op::FcvtDLu => {
                let _ = self.rounding(&i, pc)?;
                let r = fpu::from_int_d(int_kind(i.op).read_reg(a));
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FcvtSD => {
                let _ = self.rounding(&i, pc)?;
                let r = box_(fpu::d_to_s(d1));
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FcvtDS => {
                let _ = self.rounding(&i, pc)?;
                let r = fpu::s_to_d(s1);
                self.set_f(fx, i.rd, r.0, r.1);
                return Ok(());
            }
            Op::FmvXW => sext32(self.f[usize::from(i.rs1)]),
            Op::FmvWX => {
                self.set_f(fx, i.rd, box_s(a as u32), 0);
                return Ok(());
            }
            Op::FmvXD => self.f[usize::from(i.rs1)],
            Op::FmvDX => {
                self.set_f(fx, i.rd, a, 0);
                return Ok(());
            }

            Op::Sh1add => (a << 1).wrapping_add(b),
            Op::Sh2add => (a << 2).wrapping_add(b),
            Op::Sh3add => (a << 3).wrapping_add(b),
            Op::AddUw => u64::from(a as u32).wrapping_add(b),
            Op::Sh1addUw => (u64::from(a as u32) << 1).wrapping_add(b),
            Op::Sh2addUw => (u64::from(a as u32) << 2).wrapping_add(b),
            Op::Sh3addUw => (u64::from(a as u32) << 3).wrapping_add(b),
            Op::SlliUw => u64::from(a as u32) << (imm & shift_mask),
            Op::Andn => a & !b,
            Op::Orn => a | !b,
            Op::Xnor => !(a ^ b),
            Op::Clz if rv32 => u64::from((a as u32).leading_zeros()),
            Op::Clz => u64::from(a.leading_zeros()),
            Op::Ctz if rv32 => u64::from((a as u32).trailing_zeros()),
            Op::Ctz => u64::from(a.trailing_zeros()),
            Op::Cpop => u64::from(ua.count_ones()),
            Op::Max => (a as i64).max(b as i64) as u64,
            Op::Maxu => ua.max(ub),
            Op::Min => (a as i64).min(b as i64) as u64,
            Op::Minu => ua.min(ub),
            Op::SextB => a as i8 as u64,
            Op::SextH => a as i16 as u64,
            Op::ZextH => a & 0xffff,
            Op::Rol if rv32 => sext32(u64::from((a as u32).rotate_left(b as u32 & 31))),
            Op::Rol => a.rotate_left(b as u32 & 63),
            Op::Ror if rv32 => sext32(u64::from((a as u32).rotate_right(b as u32 & 31))),
            Op::Ror => a.rotate_right(b as u32 & 63),
            Op::Rori if rv32 => sext32(u64::from((a as u32).rotate_right(imm as u32 & 31))),
            Op::Rori => a.rotate_right(imm as u32 & 63),
            Op::OrcB => (0..8).fold(0, |acc, byte| {
                if (ua >> (8 * byte)) & 0xff != 0 {
                    acc | 0xff << (8 * byte)
                } else {
                    acc
                }
            }),
            Op::Rev8 if rv32 => sext32(u64::from((a as u32).swap_bytes())),
            Op::Rev8 => a.swap_bytes(),
            Op::Clzw => u64::from((a as u32).leading_zeros()),
            Op::Ctzw => u64::from((a as u32).trailing_zeros()),
            Op::Cpopw => u64::from((a as u32).count_ones()),
            Op::Rolw => sext32(u64::from((a as u32).rotate_left(b as u32 & 31))),
            Op::Rorw => sext32(u64::from((a as u32).rotate_right(b as u32 & 31))),
            Op::Roriw => sext32(u64::from((a as u32).rotate_right(imm as u32 & 31))),
            Op::Bclr => a & !(1 << (b & shift_mask)),
            Op::Bclri => a & !(1 << (imm & shift_mask)),
            Op::Bext => (ua >> (b & shift_mask)) & 1,
            Op::Bexti => (ua >> (imm & shift_mask)) & 1,
            Op::Binv => a ^ (1 << (b & shift_mask)),
            Op::Binvi => a ^ (1 << (imm & shift_mask)),
            Op::Bset => a | (1 << (b & shift_mask)),
            Op::Bseti => a | (1 << (imm & shift_mask)),
        };
        self.set_x(i.rd, x_result);
        Ok(())
    }

    pub(crate) fn accrue_fflags(&mut self, fx: &Effects) {
        self.fcsr |= fx.fflags;
    }
}

fn arith_of(op: Op) -> Arith {
    match op {
        Op::FaddS | Op::FaddD => Arith::Add,
        Op::FsubS | Op::FsubD => Arith::Sub,
        Op::FmulS | Op::FmulD => Arith::Mul,
        Op::FdivS | Op::FdivD => Arith::Div,
        _ => Arith::Sqrt,
    }
}

fn fma_signs(op: Op) -> (bool, bool) {
    match op {
        Op::FmaddS | Op::FmaddD => (false, false),
        Op::FmsubS | Op::FmsubD => (false, true),
        Op::FnmsubS | Op::FnmsubD => (true, false),
        _ => (true, true),
    }
}

fn sign_op(op: Op) -> SignOp {
    match op {
        Op::FsgnjS | Op::FsgnjD => SignOp::Inject,
        Op::FsgnjnS | Op::FsgnjnD => SignOp::Negate,
        _ => SignOp::Xor,
    }
}

fn compare_of(op: Op) -> Compare {
    match op {
        Op::FeqS | Op::FeqD => Compare::Eq,
        Op::FltS | Op::FltD => Compare::Lt,
        _ => Compare::Le,
    }
}

fn int_kind(op: Op) -> IntKind {
    match op {
        Op::FcvtWS | Op::FcvtWD | Op::FcvtSW | Op::FcvtDW => IntKind::W,
        Op::FcvtWuS | Op::FcvtWuD | Op::FcvtSWu | Op::FcvtDWu => IntKind::Wu,
        Op::FcvtLS | Op::FcvtLD | Op::FcvtSL | Op::FcvtDL => IntKind::L,
        _ => IntKind::Lu,
    }
}

#[cfg(test)]
mod tests;
