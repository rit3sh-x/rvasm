//! Branch relaxation and address assignment.

use super::eval::{self, Env};
use super::item::{Flags, InputSection, Item, ItemKind, Stage};
use super::symbol::{SymDef, SymbolTable};
use crate::diagnostic::{Diagnostic, ErrorKind};
use crate::program::{Binding, SectionKind};
use crate::span::Span;

#[derive(Debug)]
pub(crate) struct OutputSection {
    pub name: String,
    pub alloc: bool,
    pub kind: SectionKind,
    pub exec: bool,
    pub write: bool,
    pub nobits: bool,
    pub align: u64,
    pub address: u64,
    pub size: u64,
    pub inputs: Vec<usize>,
}

#[derive(Debug)]
pub(crate) struct Placement {
    /// Per input section, the offset of every item plus the end offset.
    pub offsets: Vec<Vec<u64>>,
    /// Per input section, its address.
    pub base: Vec<u64>,
    /// In address order.
    pub outputs: Vec<OutputSection>,
    /// Per input section, the index of its output section.
    pub output_of: Vec<usize>,
}

impl Placement {
    pub fn label_address(&self, section: usize, index: usize) -> u64 {
        self.base[section] + self.offsets[section][index]
    }
}

pub(crate) fn offsets(items: &[Item]) -> Vec<u64> {
    let mut offsets = Vec::with_capacity(items.len() + 1);
    let mut offset = 0;
    for item in items {
        offsets.push(offset);
        offset += item.size(offset);
    }
    offsets.push(offset);
    offsets
}

pub(crate) fn layout(
    sections: &mut [InputSection],
    symbols: &SymbolTable,
    bases: crate::Layout,
) -> Placement {
    for (index, section) in sections.iter_mut().enumerate() {
        relax(index, &mut section.items, symbols);
    }
    let offsets: Vec<Vec<u64>> = sections.iter().map(|s| offsets(&s.items)).collect();
    let (outputs, base, output_of) = place(sections, &offsets, bases);
    Placement {
        offsets,
        base,
        outputs,
        output_of,
    }
}

/// Grows branches whose targets are out of reach until nothing changes, in
/// the order LLVM's `MCAssembler` visits fragments: each relaxation is seen
/// by every later item of the same pass. Stages only grow, so this ends.
fn relax(section: usize, items: &mut [Item], symbols: &SymbolTable) {
    let targets: Vec<Option<(usize, i64)>> = items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Branch(branch) => local_target(&branch.target, section, symbols),
            _ => None,
        })
        .collect();
    for (item, target) in items.iter_mut().zip(&targets) {
        if let ItemKind::Branch(branch) = &mut item.kind
            && target.is_none()
        {
            branch.stage = branch.max_stage();
        }
    }
    loop {
        let mut current = offsets(items);
        let mut changed = false;
        for (index, target) in targets.iter().enumerate() {
            let Some((label, addend)) = *target else {
                continue;
            };
            let ItemKind::Branch(branch) = &mut items[index].kind else {
                continue;
            };
            let distance = current[label] as i64 + addend - current[index] as i64;
            if branch.out_of_range(distance) {
                branch.stage = match branch.stage {
                    Stage::Short => Stage::Full,
                    _ => Stage::Long,
                };
                changed = true;
                current = offsets(items);
            }
        }
        if !changed {
            return;
        }
    }
}

struct LabelsAtZero<'a> {
    name: &'a str,
}

impl Env for LabelsAtZero<'_> {
    fn symbol(&self, name: &str, span: Span) -> Result<i64, Diagnostic> {
        if name == self.name {
            Ok(0)
        } else {
            Err(Diagnostic::error(span, "not a local target")
                .with_kind(ErrorKind::NonConstantExpression))
        }
    }
}

/// When the target is `label + constant` for a local label of this section,
/// LLVM resolves only those during layout and relaxes every other branch to
/// its longest form.
fn local_target(
    target: &crate::syntax::ast::Expr,
    section: usize,
    symbols: &SymbolTable,
) -> Option<(usize, i64)> {
    let linear = eval::linear(target)?;
    let [name] = linear.plus.as_slice() else {
        return None;
    };
    if !linear.minus.is_empty() {
        return None;
    }
    let entry = symbols.get(name)?;
    if entry.binding != Binding::Local {
        return None;
    }
    let Some(SymDef::Label { section: s, index }) = entry.def else {
        return None;
    };
    if s != section {
        return None;
    }
    let addend = eval::eval(target, &LabelsAtZero { name }).ok()?;
    Some((index, addend))
}

fn output_name(input: &InputSection) -> String {
    let name = input.name.as_str();
    let under = |prefix: &str| name == prefix || name.starts_with(&format!("{prefix}."));
    for group in [".text", ".data", ".rodata", ".sdata"] {
        if under(group) {
            return group.to_owned();
        }
    }
    if under(".bss") || under(".sbss") || name == super::COMMON {
        return ".bss".to_owned();
    }
    name.to_owned()
}

/// `ld.lld`'s section sort rank, restricted to what an assembled object can
/// contain. Orphan sections are placed next to the script section whose
/// rank shares the most leading bits.
fn sort_rank(name: &str, flags: Flags) -> u32 {
    const NOT_ADDR_SET: u32 = 1 << 27;
    const NOT_ALLOC: u32 = 1 << 26;
    const NOT_SPECIAL: u32 = 1 << 17;
    const WRITE: u32 = 1 << 16;
    const EXEC_WRITE: u32 = 1 << 15;
    const EXEC: u32 = 1 << 14;
    const RODATA: u32 = 1 << 13;
    const LARGE: u32 = 1 << 12;
    const NOT_RELRO: u32 = 1 << 9;
    const NOT_TLS: u32 = 1 << 8;
    const BSS: u32 = 1 << 7;
    const RELRO_NAMES: &[&str] = &[
        ".data.rel.ro",
        ".bss.rel.ro",
        ".ctors",
        ".dtors",
        ".jcr",
        ".eh_frame",
        ".fini_array",
        ".init_array",
        ".preinit_array",
        ".openbsd.randomdata",
        ".dynamic",
    ];
    let mut rank = NOT_ADDR_SET;
    if !flags.alloc {
        return rank | NOT_ALLOC;
    }
    rank |= NOT_SPECIAL;
    if !flags.write && !flags.exec {
        if !flags.nobits {
            rank |= RODATA;
        }
        rank |= LARGE;
    } else if flags.exec {
        rank |= if flags.write { EXEC_WRITE } else { EXEC };
    } else {
        rank |= WRITE;
        if !flags.tls {
            rank |= NOT_TLS;
        }
        if !flags.tls && !RELRO_NAMES.contains(&name) {
            rank |= NOT_RELRO;
        }
    }
    if flags.nobits {
        rank |= BSS;
    }
    if name == ".sdata" || (flags.nobits && name != ".sbss") {
        rank |= 1;
    }
    rank
}

/// Output sections of `crates/riscv-testkit/link.ld`, in script order. The
/// location counter is set to the data base before the first data-side one.
const SCRIPT: &[&str] = &[".text", ".data", ".rodata", ".sdata", ".bss"];

#[derive(Debug, Clone, Copy)]
enum Command {
    Dot(u64),
    Output(usize),
}

/// `findOrphanPos` from lld 18, for a script with `PHDRS`. Only output
/// sections with inputs are in `commands`, which is what lld's proximity
/// and skipping rules reduce to.
fn orphan_position(commands: &[Command], ranks: &[u32], rank: u32) -> usize {
    let proximity = |other: u32| (rank ^ other).leading_zeros();
    let mut best: Option<(usize, u32)> = None;
    for (at, command) in commands.iter().enumerate() {
        if let Command::Output(o) = *command
            && best.is_none_or(|(_, p)| proximity(ranks[o]) > p)
        {
            best = Some((at, proximity(ranks[o])));
        }
    }
    let Some((found, closest)) = best else {
        return commands.len();
    };
    let Command::Output(found_output) = commands[found] else {
        return commands.len();
    };
    let limit = rank.max(ranks[found_output]);
    let mut i = found;
    while let Some(command) = commands.get(i) {
        if let Command::Output(o) = *command
            && (proximity(ranks[o]) != closest || limit < ranks[o])
        {
            break;
        }
        i += 1;
    }
    let after_previous = commands[..i]
        .iter()
        .rposition(|c| matches!(c, Command::Output(_)))
        .map_or(0, |p| p + 1);
    if !commands[after_previous..]
        .iter()
        .any(|c| matches!(c, Command::Output(_)))
    {
        return commands.len();
    }
    after_previous
}

fn place(
    sections: &[InputSection],
    offsets: &[Vec<u64>],
    bases: crate::Layout,
) -> (Vec<OutputSection>, Vec<u64>, Vec<usize>) {
    let mut outputs: Vec<OutputSection> = Vec::new();
    let mut flags: Vec<Flags> = Vec::new();
    for (index, input) in sections.iter().enumerate() {
        let name = output_name(input);
        match outputs.iter().position(|o| o.name == name) {
            Some(o) => {
                outputs[o].inputs.push(index);
                let f = &mut flags[o];
                f.alloc |= input.flags.alloc;
                f.write |= input.flags.write;
                f.exec |= input.flags.exec;
                f.tls |= input.flags.tls;
                f.nobits &= input.flags.nobits;
            }
            None => {
                let kind = if name == input.name {
                    input.kind
                } else {
                    super::default_section(&name).0
                };
                outputs.push(OutputSection {
                    alloc: false,
                    exec: false,
                    write: false,
                    nobits: false,
                    align: 1,
                    name,
                    kind,
                    address: 0,
                    size: 0,
                    inputs: vec![index],
                });
                flags.push(input.flags);
            }
        }
    }
    for (output, f) in outputs.iter_mut().zip(flags.iter_mut()) {
        if output.name == ".bss" {
            // lld's copy-relocation section `.bss` is always an input of
            // this output section.
            f.alloc = true;
            f.write = true;
        }
        output.alloc = f.alloc;
        output.exec = f.exec;
        output.write = f.write;
        output.nobits = f.nobits;
    }
    let ranks: Vec<u32> = outputs
        .iter()
        .zip(&flags)
        .map(|(o, &f)| sort_rank(&o.name, f))
        .collect();

    let mut commands = Vec::new();
    for (position, name) in SCRIPT.iter().enumerate() {
        if position == 1 {
            commands.push(Command::Dot(bases.data_base()));
        }
        if let Some(o) = outputs.iter().position(|o| o.name == *name) {
            commands.push(Command::Output(o));
        }
    }
    let mut orphans: Vec<usize> = (0..outputs.len())
        .filter(|&o| outputs[o].alloc && !SCRIPT.contains(&outputs[o].name.as_str()))
        .collect();
    orphans.sort_by_key(|&o| ranks[o]);
    for group in orphans.chunk_by(|&a, &b| ranks[a] == ranks[b]) {
        let at = orphan_position(&commands, &ranks, ranks[group[0]]);
        let _ = commands.splice(at..at, group.iter().map(|&o| Command::Output(o)));
    }
    commands.extend(
        (0..outputs.len())
            .filter(|&o| !outputs[o].alloc)
            .map(Command::Output),
    );

    let mut base = vec![0; sections.len()];
    let mut output_of = vec![0; sections.len()];
    let mut cursor = bases.text_base();
    let mut placed = Vec::with_capacity(outputs.len());
    let mut slots: Vec<Option<OutputSection>> = outputs.into_iter().map(Some).collect();
    for command in commands {
        let (output, f) = match command {
            Command::Dot(address) => {
                cursor = cursor.max(address);
                continue;
            }
            Command::Output(o) => (slots[o].take(), flags[o]),
        };
        let Some(mut output) = output else {
            continue;
        };
        let before = cursor;
        if !output.alloc {
            for &input in &output.inputs {
                output_of[input] = placed.len();
            }
            placed.push(output);
            continue;
        }
        if output.name == ".bss" {
            output
                .inputs
                .sort_by_key(|&i| match sections[i].name.as_str() {
                    n if n.starts_with(".sbss") => 0,
                    super::COMMON => 2,
                    _ => 1,
                });
        }
        let align = output
            .inputs
            .iter()
            .map(|&i| sections[i].align)
            .max()
            .unwrap_or(1);
        cursor = cursor.next_multiple_of(align);
        output.address = cursor;
        output.align = align;
        for &input in &output.inputs {
            cursor = cursor.next_multiple_of(sections[input].align);
            base[input] = cursor;
            output_of[input] = placed.len();
            cursor += offsets[input].last().copied().unwrap_or(0);
        }
        output.size = cursor - output.address;
        if f.tls && f.nobits {
            cursor = before;
        }
        placed.push(output);
    }
    (placed, base, output_of)
}
