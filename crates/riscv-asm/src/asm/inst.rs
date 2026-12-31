use riscv_isa::{
    CompressedOp, EncodeError, Extension, Form, ImmRange, Inst, IsaConfig, MnemonicMatch, Op,
    Operand, OperandKind, Reg, Xlen, compress_form, encode, encode_compressed,
};

use super::Assembler;
use super::eval;
use super::item::{BranchItem, Fixup, InstItem, ItemKind, RawItem, Reloc, Stage, Width, is_branch};
use super::li;
use super::operand::{Arg, Class, Imm, Lowered};
use super::pseudo::{self, Expansion, PseudoDef, T};
use crate::diagnostic::{Diagnostic, ErrorKind};
use crate::span::Span;
use crate::syntax::ast::{self, Expr, ExprKind, Ident, ModifierKind};

#[derive(Debug, Clone, Copy)]
enum Candidate {
    Real(MnemonicMatch),
    Pseudo(&'static PseudoDef),
}

impl Assembler<'_> {
    pub(super) fn instruction(&mut self, mnemonic: &Ident, operands: &[ast::Operand]) {
        let name = mnemonic.name.to_ascii_lowercase();
        let candidates: Vec<Candidate> = riscv_isa::lookup(&name)
            .map(Candidate::Real)
            .into_iter()
            .chain(pseudo::lookup(&name).map(Candidate::Pseudo))
            .collect();
        if candidates.is_empty() {
            self.error(unknown_mnemonic(mnemonic));
            return;
        }
        let mut best: Option<Diagnostic> = None;
        for candidate in candidates {
            let result = match candidate {
                Candidate::Real(m) => self.real(m, mnemonic, operands),
                Candidate::Pseudo(def) => self.pseudo(def, mnemonic, operands),
            };
            let Err(diagnostic) = result else {
                return;
            };
            let better = best.as_ref().is_none_or(|b| {
                b.kind == Some(ErrorKind::WrongOperandCount)
                    && diagnostic.kind != Some(ErrorKind::WrongOperandCount)
            });
            if better {
                best = Some(diagnostic);
            }
        }
        if let Some(diagnostic) = best {
            self.error(diagnostic);
        }
    }

    fn lower_all(
        &mut self,
        mnemonic: &Ident,
        classes: &[Class],
        optional_last: bool,
        operands: &[ast::Operand],
    ) -> Result<Vec<Lowered>, Diagnostic> {
        let required = classes.len() - usize::from(optional_last);
        if operands.len() < required || operands.len() > classes.len() {
            let usage = classes
                .iter()
                .map(|c| c.describe())
                .collect::<Vec<_>>()
                .join(", ");
            let expected = if optional_last {
                format!("{required} or {}", classes.len())
            } else {
                required.to_string()
            };
            let (span, what) = if operands.len() < required {
                (mnemonic.span, "too few")
            } else {
                (operands[classes.len()].span(), "too many")
            };
            return Err(Diagnostic::error(
                span,
                format!(
                    "{what} operands for `{}`: expected {expected}, found {}",
                    mnemonic.name,
                    operands.len()
                ),
            )
            .with_kind(ErrorKind::WrongOperandCount)
            .with_help(format!(
                "usage: {} {usage}",
                mnemonic.name.to_ascii_lowercase()
            )));
        }
        operands
            .iter()
            .zip(classes)
            .map(|(operand, class)| self.lower(*class, operand))
            .collect()
    }

    fn real(
        &mut self,
        m: MnemonicMatch,
        mnemonic: &Ident,
        operands: &[ast::Operand],
    ) -> Result<(), Diagnostic> {
        let syntax = m.syntax();
        let classes: Vec<Class> = syntax.iter().map(|k| Class::of(*k)).collect();
        let optional = syntax.last().is_some_and(|k| k.is_optional());
        let args = self.lower_all(mnemonic, &classes, optional, operands)?;
        self.emit_inst(m.form, m.aq, m.rl, &args, mnemonic.span)
            .map_err(|e| *e)
    }

    fn pseudo(
        &mut self,
        def: &'static PseudoDef,
        mnemonic: &Ident,
        operands: &[ast::Operand],
    ) -> Result<(), Diagnostic> {
        let args = self.lower_all(mnemonic, def.operands, false, operands)?;
        let cfg = self.options.cfg;
        if let Some(extension) = def.requires
            && !cfg.supports(extension)
        {
            return Err(extension_error(
                mnemonic.span,
                def.mnemonic,
                extension,
                &cfg,
            ));
        }
        if let Some(required) = def.xlen.required()
            && required != cfg.xlen
        {
            return Err(xlen_error(mnemonic.span, def.mnemonic, required, &cfg));
        }
        self.origin.pseudo = true;
        let result = self.expand(def.expansion, &args, mnemonic.span);
        self.origin.pseudo = false;
        result
    }

    fn expand(
        &mut self,
        expansion: Expansion,
        args: &[Lowered],
        mnemonic: Span,
    ) -> Result<(), Diagnostic> {
        let reg = |r: u8| Lowered {
            arg: Arg::Reg(Reg::new(r).unwrap_or(Reg::ZERO)),
            span: mnemonic,
        };
        match expansion {
            Expansion::Insts(templates) => {
                for template in templates {
                    let built: Vec<Lowered> = template
                        .args
                        .iter()
                        .map(|t| instantiate(*t, args, mnemonic))
                        .collect();
                    self.emit_inst(Form::Base(template.op), false, false, &built, mnemonic)
                        .map_err(|e| *e)?;
                }
                Ok(())
            }
            Expansion::Li => self.li(&args[0], &args[1], mnemonic),
            Expansion::AddressOf => self.pcrel_pair(
                &args[0],
                &args[1],
                |lo| (Op::Addi, vec![args[0].clone(), args[0].clone(), lo]),
                mnemonic,
            ),
            Expansion::LoadSymbol(op) => {
                let tmp = args.get(2).unwrap_or(&args[0]).clone();
                self.pcrel_pair(
                    &tmp,
                    &args[1],
                    |lo| (op, vec![args[0].clone(), mem(lo, &tmp)]),
                    mnemonic,
                )
            }
            Expansion::StoreSymbol(op) => {
                let tmp = args[2].clone();
                self.pcrel_pair(
                    &tmp,
                    &args[1],
                    |lo| (op, vec![args[0].clone(), mem(lo, &tmp)]),
                    mnemonic,
                )
            }
            Expansion::Call => {
                let link = if args.len() == 2 {
                    args[0].clone()
                } else {
                    reg(1)
                };
                let target = args.last().cloned().unwrap_or_else(|| reg(0));
                self.pcrel_pair(
                    &link,
                    &target,
                    |lo| (Op::Jalr, vec![link.clone(), mem(lo, &link)]),
                    mnemonic,
                )
            }
            Expansion::Tail | Expansion::Jump => {
                let tmp = match expansion {
                    Expansion::Tail => reg(6),
                    _ => args[1].clone(),
                };
                self.pcrel_pair(
                    &tmp,
                    &args[0],
                    |lo| (Op::Jalr, vec![reg(0), mem(lo, &tmp)]),
                    mnemonic,
                )
            }
            Expansion::Unimp | Expansion::CUnimp => {
                let compressed = matches!(expansion, Expansion::CUnimp)
                    || self.options.cfg.supports(Extension::C);
                let (bits, size, text) = if compressed {
                    (0x0000, 2, "c.unimp")
                } else {
                    (0xc000_1073, 4, "unimp")
                };
                self.push_item(ItemKind::Raw(RawItem {
                    bits,
                    size,
                    text: text.to_owned(),
                    fixup: None,
                }));
                Ok(())
            }
        }
    }

    /// `auipc reg, %pcrel_hi(target)` followed by the instruction `second`
    /// builds around `%pcrel_lo` of a hidden label on the `auipc`.
    fn pcrel_pair(
        &mut self,
        reg: &Lowered,
        target: &Lowered,
        second: impl FnOnce(Lowered) -> (Op, Vec<Lowered>),
        mnemonic: Span,
    ) -> Result<(), Diagnostic> {
        let Arg::Imm(Imm::Deferred { expr, .. }) = &target.arg else {
            return Err(Diagnostic::error(target.span, "expected a symbol")
                .with_kind(ErrorKind::InvalidOperand));
        };
        let label = self.temporary_label(target.span);
        let hi = Lowered {
            arg: Arg::Imm(Imm::Deferred {
                expr: expr.clone(),
                modifier: Some(ModifierKind::PcrelHi),
            }),
            span: target.span,
        };
        self.emit_inst(
            Form::Base(Op::Auipc),
            false,
            false,
            &[reg.clone(), hi],
            mnemonic,
        )
        .map_err(|e| *e)?;
        let lo = Lowered {
            arg: Arg::Imm(Imm::Deferred {
                expr: Expr {
                    kind: ExprKind::Symbol(label),
                    span: target.span,
                },
                modifier: Some(ModifierKind::PcrelLo),
            }),
            span: target.span,
        };
        let (op, args) = second(lo);
        self.emit_inst(Form::Base(op), false, false, &args, mnemonic)
            .map_err(|e| *e)
    }

    fn li(&mut self, rd: &Lowered, value: &Lowered, mnemonic: Span) -> Result<(), Diagnostic> {
        let xlen = self.options.cfg.xlen;
        let imm = match &value.arg {
            Arg::Imm(imm) => imm.clone(),
            _ => {
                return Err(Diagnostic::error(value.span, "expected an immediate")
                    .with_kind(ErrorKind::InvalidOperand));
            }
        };
        let addi = |this: &mut Self, imm: Imm| {
            let args = [
                rd.clone(),
                Lowered {
                    arg: Arg::Reg(Reg::ZERO),
                    span: mnemonic,
                },
                Lowered {
                    arg: Arg::Imm(imm),
                    span: value.span,
                },
            ];
            this.emit_inst(Form::Base(Op::Addi), false, false, &args, mnemonic)
                .map_err(|e| *e)
        };
        match imm {
            Imm::Const(v) => {
                if xlen == Xlen::Rv32 && !(-(1i64 << 31)..(1i64 << 32)).contains(&v) {
                    return Err(Diagnostic::error(
                        value.span,
                        format!("immediate {v} does not fit in 32 bits"),
                    )
                    .with_kind(ErrorKind::ImmediateOutOfRange)
                    .with_help("`li` on RV32 takes an integer in [-2147483648, 4294967295]"));
                }
                let mut source = Reg::ZERO;
                let Arg::Reg(dest) = rd.arg else {
                    return Ok(());
                };
                for step in li::sequence(v, xlen) {
                    let imm = Lowered {
                        arg: Arg::Imm(Imm::Const(step.imm)),
                        span: value.span,
                    };
                    let src = Lowered {
                        arg: Arg::Reg(source),
                        span: rd.span,
                    };
                    let args = if step.op == Op::Lui {
                        vec![rd.clone(), imm]
                    } else {
                        vec![rd.clone(), src, imm]
                    };
                    self.emit_inst(Form::Base(step.op), false, false, &args, mnemonic)
                        .map_err(|e| *e)?;
                    source = dest;
                }
                Ok(())
            }
            Imm::Deferred {
                modifier: Some(ModifierKind::Lo | ModifierKind::PcrelLo),
                ..
            } => addi(self, imm),
            Imm::Deferred {
                ref expr,
                modifier: None,
            } if eval::linear(expr).is_some_and(|l| l.plus.len() == 1 && l.minus.len() == 1) => {
                addi(self, imm)
            }
            Imm::Deferred { expr, .. } => {
                let names = expr.symbols();
                let shown = names.first().map_or(String::from("expression"), |n| {
                    format!("`{}`", super::display_name(n))
                });
                Err(Diagnostic::error(
                    value.span,
                    format!("`li` needs a constant, but {shown} is not known at this point"),
                )
                .with_kind(ErrorKind::NonConstantExpression)
                .with_help("use `la` to load the address of a label; constants must be defined with `.equ` before use"))
            }
        }
    }

    /// Builds, checks and queues one instruction. A deferred pc-relative
    /// operand makes a relaxable branch; other deferred operands a fixup.
    fn emit_inst(
        &mut self,
        form: Form,
        aq: bool,
        rl: bool,
        args: &[Lowered],
        mnemonic: Span,
    ) -> Result<(), Box<Diagnostic>> {
        let m = MnemonicMatch { form, aq, rl };
        let syntax = m.syntax();
        let mut operands = Vec::with_capacity(args.len());
        let mut deferred = None;
        for (kind, lowered) in syntax.iter().zip(args) {
            let mut defer = |imm: &Imm, span: Span| match imm {
                Imm::Const(value) => *value,
                Imm::Deferred { expr, modifier } => {
                    deferred = Some((*kind, expr.clone(), *modifier, span));
                    0
                }
            };
            operands.push(match &lowered.arg {
                Arg::Reg(r) => Operand::Reg(*r),
                Arg::FReg(r) => Operand::FReg(*r),
                Arg::Csr(c) => Operand::Csr(*c),
                Arg::Fence(f) => Operand::Fence(*f),
                Arg::Rm(rm) => Operand::RoundingMode(*rm),
                Arg::Imm(imm) => Operand::Imm(defer(imm, lowered.span)),
                Arg::Mem {
                    offset,
                    offset_span,
                    base,
                    ..
                } => Operand::Mem {
                    offset: defer(offset, *offset_span),
                    base: *base,
                },
            });
        }
        let inst = m.build(&operands).map_err(|e| {
            Box::new(
                Diagnostic::error(mnemonic, e.to_string()).with_kind(ErrorKind::InvalidOperand),
            )
        })?;
        let cfg = self.options.cfg;
        let checked = match form {
            Form::Compressed(cop) => encode_compressed(cop, &inst, &cfg).map(drop),
            Form::Base(_) => encode(&inst, &cfg).map(drop),
        };
        let mnemonic_name = m.mnemonic();
        let report = |e: EncodeError| encode_error(e, syntax, args, mnemonic, mnemonic_name, &cfg);

        let Some((kind, expr, modifier, span)) = deferred else {
            let (inst, width) = match form {
                Form::Compressed(cop) => match checked {
                    Ok(()) => (inst, Width::Compressed(cop)),
                    Err(e) => match hint(cop, &inst) {
                        Some(bits) => {
                            self.push_item(ItemKind::Raw(RawItem {
                                bits: u32::from(bits),
                                size: 2,
                                text: format!(
                                    "{} {}, {}",
                                    cop.mnemonic(),
                                    Reg::new(inst.rd).unwrap_or(Reg::ZERO),
                                    inst.imm
                                ),
                                fixup: None,
                            }));
                            return Ok(());
                        }
                        None => return Err(Box::new(report(e))),
                    },
                },
                Form::Base(_) => match compress_form(&inst, &cfg) {
                    Some(c) => (c.expanded, Width::Compressed(c.cop)),
                    None => {
                        checked.map_err(|e| Box::new(report(e)))?;
                        (inst, Width::Full)
                    }
                },
            };
            self.push_item(ItemKind::Inst(InstItem {
                inst,
                width,
                fixup: None,
                cfg,
                mnemonic,
            }));
            return Ok(());
        };

        if let Err(e) = checked
            && !matches!(e, EncodeError::ImmOutOfRange { .. })
        {
            return Err(Box::new(report(e)));
        }
        if kind.is_pc_relative() && modifier.is_none() {
            let (inst, short, stage) = match form {
                Form::Compressed(cop) => (inst, Some(cop), Stage::Short),
                Form::Base(op) if is_branch(op) || op == Op::Jal => {
                    match compress_form(&inst, &cfg) {
                        Some(c) => (c.expanded, Some(c.cop), Stage::Short),
                        None => (inst, None, Stage::Full),
                    }
                }
                Form::Base(_) => (inst, None, Stage::Full),
            };
            self.push_item(ItemKind::Branch(BranchItem {
                inst,
                short,
                stage,
                target: expr,
                span,
                cfg,
            }));
            return Ok(());
        }
        let reloc = reloc_for(kind, inst.op, modifier, span)?;
        let width = match form {
            Form::Compressed(cop) => Width::Compressed(cop),
            Form::Base(_) => Width::Full,
        };
        self.push_item(ItemKind::Inst(InstItem {
            inst,
            width,
            fixup: Some(Fixup { expr, reloc, span }),
            cfg,
            mnemonic,
        }));
        Ok(())
    }
}

fn mem(offset: Lowered, base: &Lowered) -> Lowered {
    let Arg::Imm(imm) = offset.arg else {
        return offset;
    };
    let reg = match base.arg {
        Arg::Reg(r) => r,
        _ => Reg::ZERO,
    };
    Lowered {
        arg: Arg::Mem {
            offset: imm,
            offset_span: offset.span,
            base: reg,
            base_span: base.span,
        },
        span: offset.span,
    }
}

fn instantiate(t: T, args: &[Lowered], mnemonic: Span) -> Lowered {
    let at = |arg| Lowered {
        arg,
        span: mnemonic,
    };
    let reg = |r: u8| Reg::new(r).unwrap_or(Reg::ZERO);
    match t {
        T::Src(i) => args[i].clone(),
        T::Reg(r) => at(Arg::Reg(reg(r))),
        T::Imm(v) => at(Arg::Imm(Imm::Const(v))),
        T::Csr(c) => at(Arg::Csr(c)),
        T::Fence(bits) => at(Arg::Fence(
            riscv_isa::FenceSet::new(bits).unwrap_or(riscv_isa::FenceSet::IORW),
        )),
        T::Mem { offset, base } => {
            let offset = match offset {
                Some(i) => args[i].clone(),
                None => at(Arg::Imm(Imm::Const(0))),
            };
            mem(offset, &args[base])
        }
        T::MemReg(r) => mem(at(Arg::Imm(Imm::Const(0))), &at(Arg::Reg(reg(r)))),
    }
}

/// HINT encodings LLVM accepts that `riscv-isa` rejects as reserved.
fn hint(cop: CompressedOp, inst: &Inst) -> Option<u16> {
    (cop == CompressedOp::CAddi && inst.imm == 0 && inst.rd != 0)
        .then(|| 0x0001 | (u16::from(inst.rd) << 7))
}

fn reloc_for(
    kind: OperandKind,
    op: Op,
    modifier: Option<ModifierKind>,
    span: Span,
) -> Result<Reloc, Box<Diagnostic>> {
    let store = matches!(op.def().format, riscv_isa::Format::S { .. });
    let low = matches!(kind, OperandKind::Imm12 | OperandKind::MemOffset);
    Ok(match (modifier, kind) {
        (None, _) => Reloc::Imm,
        (Some(ModifierKind::Hi), OperandKind::UImm20) => Reloc::Hi20,
        (Some(ModifierKind::PcrelHi), OperandKind::UImm20) => Reloc::PcrelHi20,
        (Some(ModifierKind::Lo), _) if low && store => Reloc::Lo12S,
        (Some(ModifierKind::Lo), _) if low => Reloc::Lo12I,
        (Some(ModifierKind::PcrelLo), _) if low && store => Reloc::PcrelLo12S,
        (Some(ModifierKind::PcrelLo), _) if low => Reloc::PcrelLo12I,
        (Some(m), _) => {
            return Err(Box::new(
                Diagnostic::error(span, format!("`{m}` cannot be used for this operand of `{}`", op.mnemonic()))
                    .with_kind(ErrorKind::InvalidRelocation)
                    .with_help("`%hi`/`%pcrel_hi` go on `lui`/`auipc`; `%lo`/`%pcrel_lo` on 12-bit immediates and load/store offsets"),
            ));
        }
    })
}

pub(super) fn extension_name(extension: Extension) -> String {
    let name = extension.name();
    if extension.is_single_letter() {
        name.to_ascii_uppercase()
    } else {
        let mut chars = name.chars();
        chars
            .next()
            .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
            .unwrap_or_default()
    }
}

pub(super) fn extension_error(
    span: Span,
    mnemonic: &str,
    extension: Extension,
    cfg: &IsaConfig,
) -> Diagnostic {
    let suggestion = IsaConfig::new(cfg.xlen, cfg.extensions.with(extension));
    Diagnostic::error(
        span,
        format!(
            "`{mnemonic}` requires the {} extension",
            extension_name(extension)
        ),
    )
    .with_kind(ErrorKind::ExtensionNotEnabled)
    .with_help(format!(
        "the target `{cfg}` does not include it; `{suggestion}` would"
    ))
}

fn xlen_error(span: Span, mnemonic: &str, required: Xlen, cfg: &IsaConfig) -> Diagnostic {
    let suggestion = IsaConfig::new(required, cfg.extensions);
    Diagnostic::error(
        span,
        format!("`{mnemonic}` is only available on {required}"),
    )
    .with_kind(ErrorKind::XlenMismatch)
    .with_help(format!(
        "the target `{cfg}` is {}; `{suggestion}` would accept it",
        cfg.xlen
    ))
}

fn arg_span(
    syntax: &[OperandKind],
    args: &[Lowered],
    pick: impl Fn(OperandKind) -> bool,
    register: bool,
) -> Option<Span> {
    syntax
        .iter()
        .zip(args)
        .find(|(k, _)| pick(**k))
        .map(|(_, l)| match &l.arg {
            Arg::Mem {
                base_span,
                offset_span,
                ..
            } => {
                if register {
                    *base_span
                } else {
                    *offset_span
                }
            }
            _ => l.span,
        })
}

pub(super) fn encode_error(
    error: EncodeError,
    syntax: &[OperandKind],
    args: &[Lowered],
    mnemonic: Span,
    name: &str,
    cfg: &IsaConfig,
) -> Diagnostic {
    match error {
        EncodeError::UnsupportedExtension { extension, .. } => {
            extension_error(mnemonic, name, extension, cfg)
        }
        EncodeError::WrongXlen { required, .. } => xlen_error(mnemonic, name, required, cfg),
        EncodeError::ImmOutOfRange { value, range, .. } => {
            let span = arg_span(
                syntax,
                args,
                |k| k.reg_field().is_none() || k == OperandKind::MemOffset,
                false,
            )
            .unwrap_or(mnemonic);
            imm_error(span, value, &range, name)
        }
        EncodeError::CsrOutOfRange { value, .. } => {
            let span = arg_span(syntax, args, |k| k == OperandKind::Csr, false).unwrap_or(mnemonic);
            Diagnostic::error(span, format!("CSR number {value} is out of range"))
                .with_kind(ErrorKind::UnknownCsr)
        }
        EncodeError::RegisterConstraint { field, .. }
        | EncodeError::InvalidRegister { field, .. } => {
            let span =
                arg_span(syntax, args, |k| k.reg_field() == Some(field), true).unwrap_or(mnemonic);
            Diagnostic::error(span, error.to_string()).with_kind(ErrorKind::InvalidOperand)
        }
        EncodeError::UnusedField { .. } | EncodeError::OpMismatch { .. } => {
            Diagnostic::error(mnemonic, error.to_string()).with_kind(ErrorKind::InvalidOperand)
        }
    }
}

pub(super) fn imm_error(span: Span, value: i64, range: &ImmRange, name: &str) -> Diagnostic {
    let misaligned = matches!(*range, ImmRange::Interval { min, max, align, .. }
        if align > 1 && (min..=max).contains(&value) && value % i64::from(align) != 0);
    let (kind, message) = if misaligned {
        (
            ErrorKind::MisalignedOffset,
            format!("immediate {value} is not suitably aligned for `{name}`"),
        )
    } else {
        (
            ErrorKind::ImmediateOutOfRange,
            format!("immediate {value} is out of range for `{name}`"),
        )
    };
    Diagnostic::error(span, message)
        .with_kind(kind)
        .with_help(range.to_string())
}

fn unknown_mnemonic(mnemonic: &Ident) -> Diagnostic {
    let name = mnemonic.name.to_ascii_lowercase();
    let known = riscv_isa::table()
        .iter()
        .map(|d| d.mnemonic)
        .chain(riscv_isa::compressed_table().iter().map(|d| d.mnemonic))
        .chain(pseudo::mnemonics());
    let mut scored: Vec<(usize, &str)> = known
        .map(|k| (edit_distance(&name, k), k))
        .filter(|(d, k)| *d <= 2.max(k.len() / 3) && *d < name.len().max(1))
        .collect();
    scored.sort();
    scored.dedup_by(|a, b| a.1 == b.1);
    let best = scored.first().map(|s| s.0);
    let suggestions: Vec<String> = scored
        .iter()
        .take_while(|s| Some(s.0) == best)
        .take(3)
        .map(|s| format!("`{}`", s.1))
        .collect();
    let diagnostic = Diagnostic::error(
        mnemonic.span,
        format!("unknown instruction `{}`", mnemonic.name),
    )
    .with_kind(ErrorKind::UnknownMnemonic);
    match suggestions.as_slice() {
        [] => diagnostic,
        [one] => diagnostic.with_help(format!("did you mean {one}?")),
        many => diagnostic.with_help(format!("did you mean one of {}?", many.join(", "))),
    }
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitute = previous + usize::from(ca != *cb);
            previous = row[j + 1];
            row[j + 1] = substitute.min(row[j] + 1).min(previous + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::edit_distance;

    #[test]
    fn edit_distances() {
        assert_eq!(edit_distance("addx", "add"), 1);
        assert_eq!(edit_distance("addx", "addi"), 1);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
    }
}
