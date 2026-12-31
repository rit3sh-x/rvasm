use std::ops::Range;

use riscv_asm::{Program, Section};

pub const ROW_BYTES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SectionFilter {
    #[default]
    All,
    One(usize),
}

impl SectionFilter {
    pub fn next(self, sections: usize) -> SectionFilter {
        match self {
            SectionFilter::All if sections > 0 => SectionFilter::One(0),
            SectionFilter::One(i) if i + 1 < sections => SectionFilter::One(i + 1),
            _ => SectionFilter::All,
        }
    }

    fn selects(self, index: usize) -> bool {
        match self {
            SectionFilter::All => true,
            SectionFilter::One(i) => i == index,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DumpRow<'a> {
    Header(&'a Section),
    Bytes { address: u64, bytes: &'a [u8] },
    Zeroed(&'a Section),
}

fn body_rows(section: &Section) -> usize {
    if section.nobits {
        1
    } else {
        section.bytes.len().div_ceil(ROW_BYTES)
    }
}

fn selected(program: &Program, filter: SectionFilter) -> impl Iterator<Item = &Section> {
    program
        .sections
        .iter()
        .enumerate()
        .filter(move |(i, _)| filter.selects(*i))
        .map(|(_, s)| s)
}

pub fn row_count(program: &Program, filter: SectionFilter) -> usize {
    selected(program, filter).map(|s| 1 + body_rows(s)).sum()
}

pub fn rows(program: &Program, filter: SectionFilter, range: Range<usize>) -> Vec<DumpRow<'_>> {
    let mut out = Vec::new();
    let mut index = 0;
    for section in selected(program, filter) {
        let span = 1 + body_rows(section);
        if index + span <= range.start {
            index += span;
            continue;
        }
        for local in 0..span {
            let at = index + local;
            if !range.contains(&at) {
                continue;
            }
            out.push(match local {
                0 => DumpRow::Header(section),
                _ if section.nobits => DumpRow::Zeroed(section),
                _ => {
                    let start = (local - 1) * ROW_BYTES;
                    let end = (start + ROW_BYTES).min(section.bytes.len());
                    DumpRow::Bytes {
                        address: section.address + start as u64,
                        bytes: &section.bytes[start..end],
                    }
                }
            });
        }
        index += span;
        if index >= range.end {
            break;
        }
    }
    out
}

pub fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}
