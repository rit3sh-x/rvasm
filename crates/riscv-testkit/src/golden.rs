use std::fmt;
use std::iter::Peekable;
use std::str::FromStr;

use riscv_isa::IsaConfig;

use crate::ParseError;

/// A golden image: `asm/<name>.expected` or `programs/<name>.golden`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Golden {
    pub target: IsaConfig,
    /// The target as the `# target:` line writes it.
    pub target_name: String,
    pub oracle: Oracle,
    pub text: Vec<Insn>,
    /// The non-empty data-side sections, in address order.
    pub blocks: Vec<Block>,
}

/// Who produced a golden: `# oracle: llvm` or `# oracle: manual`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oracle {
    Llvm,
    Manual,
}

impl Oracle {
    const fn name(self) -> &'static str {
        match self {
            Oracle::Llvm => "llvm",
            Oracle::Manual => "manual",
        }
    }
}

/// One `.text` instruction. Its length comes from the encoding: low two bits `11` mean 32-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Insn {
    Compressed(u16),
    Full(u32),
}

impl Insn {
    /// Splits little-endian `.text` bytes into instructions. Panics on a truncated final instruction.
    pub fn split(bytes: &[u8]) -> Vec<Insn> {
        let mut insns = Vec::new();
        let mut rest = bytes;
        while let Some(&first) = rest.first() {
            let insn = if first & 3 == 3 {
                let word = rest.first_chunk::<4>().unwrap_or_else(|| {
                    panic!(
                        "truncated 32-bit instruction at the end of {} bytes",
                        bytes.len()
                    )
                });
                Insn::Full(u32::from_le_bytes(*word))
            } else {
                let half = rest.first_chunk::<2>().unwrap_or_else(|| {
                    panic!(
                        "truncated 16-bit instruction at the end of {} bytes",
                        bytes.len()
                    )
                });
                Insn::Compressed(u16::from_le_bytes(*half))
            };
            rest = &rest[insn.size() as usize..];
            insns.push(insn);
        }
        insns
    }

    /// 2 or 4.
    pub const fn size(self) -> u64 {
        match self {
            Insn::Compressed(_) => 2,
            Insn::Full(_) => 4,
        }
    }

    pub fn to_le_bytes(self) -> Vec<u8> {
        match self {
            Insn::Compressed(half) => half.to_le_bytes().to_vec(),
            Insn::Full(word) => word.to_le_bytes().to_vec(),
        }
    }
}

/// One data-side section block: `[.data]` with byte rows, or `[.bss size=N]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Bytes {
        name: String,
        address: u64,
        bytes: Vec<u8>,
    },
    Bss {
        name: String,
        size: u64,
    },
}

impl Block {
    pub fn name(&self) -> &str {
        match self {
            Block::Bytes { name, .. } | Block::Bss { name, .. } => name,
        }
    }
}

const ROW: usize = 16;

impl Golden {
    /// The `.text` bytes, little-endian, from address 0.
    pub fn text_bytes(&self) -> Vec<u8> {
        self.text
            .iter()
            .flat_map(|insn| insn.to_le_bytes())
            .collect()
    }

    /// The rendering without the two `#` header lines, the shape `riscv_asm::Program::to_hex` produces.
    pub fn body(&self) -> String {
        let mut out = String::new();
        let mut address = 0;
        for insn in &self.text {
            match insn {
                Insn::Compressed(half) => out.push_str(&format!("{address:08x}: {half:04x}\n")),
                Insn::Full(word) => out.push_str(&format!("{address:08x}: {word:08x}\n")),
            }
            address += insn.size();
        }
        for block in &self.blocks {
            match block {
                Block::Bss { name, size } => out.push_str(&format!("[{name} size={size}]\n")),
                Block::Bytes {
                    name,
                    address,
                    bytes,
                } => {
                    out.push_str(&format!("[{name}]\n"));
                    for (row, chunk) in (0u64..).zip(bytes.chunks(ROW)) {
                        out.push_str(&format!("{:08x}:", address + row * ROW as u64));
                        for byte in chunk {
                            out.push_str(&format!(" {byte:02x}"));
                        }
                        out.push('\n');
                    }
                }
            }
        }
        out
    }
}

impl fmt::Display for Golden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "# target: {}", self.target_name)?;
        writeln!(f, "# oracle: {}", self.oracle.name())?;
        f.write_str(&self.body())
    }
}

impl FromStr for Golden {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some(body) = s.strip_suffix('\n') else {
            return Err(at(
                s.split('\n').count(),
                "the file must end with a newline",
            ));
        };
        let mut lines = (1..).zip(body.split('\n')).peekable();

        let (n, line) = lines.next().unwrap_or((1, ""));
        let target_name = line
            .strip_prefix("# target: ")
            .filter(|t| {
                !t.is_empty()
                    && t.bytes()
                        .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
            })
            .ok_or_else(|| at(n, "expected `# target: <lowercase target>`"))?;
        let target = target_name
            .parse::<IsaConfig>()
            .map_err(|e| at(n, &format!("invalid target `{target_name}`: {e}")))?;

        let (n, line) = lines
            .next()
            .ok_or_else(|| at(2, "expected `# oracle: llvm|manual`"))?;
        let oracle = match line {
            "# oracle: llvm" => Oracle::Llvm,
            "# oracle: manual" => Oracle::Manual,
            _ => return Err(at(n, "expected `# oracle: llvm|manual`")),
        };

        let mut text = Vec::new();
        let mut offset = 0;
        while let Some((n, line)) = lines.next_if(|(_, l)| !l.starts_with('[')) {
            let insn = parse_insn(line, offset).map_err(|e| at(n, &e))?;
            offset += insn.size();
            text.push(insn);
        }

        let mut blocks = Vec::new();
        while let Some((n, line)) = lines.next() {
            blocks.push(parse_block(n, line, &mut lines)?);
        }

        Ok(Golden {
            target,
            target_name: target_name.to_owned(),
            oracle,
            text,
            blocks,
        })
    }
}

fn at(line: usize, message: &str) -> ParseError {
    ParseError(format!("line {line}: {message}"))
}

fn hex(s: &str, digits: usize) -> Option<u64> {
    if s.len() == digits && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        u64::from_str_radix(s, 16).ok()
    } else {
        None
    }
}

fn parse_insn(line: &str, offset: u64) -> Result<Insn, String> {
    let shape = "expected `AAAAAAAA: HHHH` or `AAAAAAAA: HHHHHHHH` in lowercase hex";
    let (address, word) = line.split_once(": ").ok_or(shape)?;
    let address = hex(address, 8).ok_or(shape)?;
    if address != offset {
        return Err(format!(
            "address {address:08x} must be {offset:08x}, the next .text offset"
        ));
    }
    if let Some(half) = hex(word, 4) {
        return if half & 3 == 3 {
            Err(format!(
                "{half:04x} ends in binary 11, so it is a 32-bit instruction and needs 8 digits"
            ))
        } else {
            Ok(Insn::Compressed(half as u16))
        };
    }
    let full = hex(word, 8).ok_or(shape)?;
    if full & 3 == 3 {
        Ok(Insn::Full(full as u32))
    } else {
        Err(format!(
            "{full:08x} does not end in binary 11, so it is a 16-bit instruction and needs 4 digits"
        ))
    }
}

fn section_name(name: &str) -> Option<&str> {
    let valid = name.len() > 1
        && name.starts_with('.')
        && !name
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b == b'[' || b == b']');
    valid.then_some(name)
}

fn parse_block<'a>(
    n: usize,
    line: &str,
    lines: &mut Peekable<impl Iterator<Item = (usize, &'a str)>>,
) -> Result<Block, ParseError> {
    let shape = "expected a `[.name]` or `[.name size=N]` section header";
    let inner = line
        .strip_prefix('[')
        .and_then(|l| l.strip_suffix(']'))
        .ok_or_else(|| at(n, shape))?;

    if let Some((name, size)) = inner.split_once(" size=") {
        let name = section_name(name).ok_or_else(|| at(n, shape))?;
        let canonical = !size.is_empty()
            && size.bytes().all(|b| b.is_ascii_digit())
            && (size == "0" || !size.starts_with('0'));
        let size = size
            .parse()
            .ok()
            .filter(|_| canonical)
            .ok_or_else(|| at(n, "the size must be a decimal number without leading zeros"))?;
        return Ok(Block::Bss {
            name: name.to_owned(),
            size,
        });
    }

    let name = section_name(inner).ok_or_else(|| at(n, shape))?;
    let mut address = None;
    let mut bytes = Vec::new();
    while let Some((m, row)) = lines.next_if(|(_, l)| !l.starts_with('[')) {
        let (row_address, row_bytes) = parse_row(row).map_err(|e| at(m, &e))?;
        let start = *address.get_or_insert(row_address);
        if bytes.len() % ROW != 0 {
            return Err(at(
                m - 1,
                &format!("only the last row of {name} may hold fewer than 16 bytes"),
            ));
        }
        let want = start + bytes.len() as u64;
        if row_address != want {
            return Err(at(
                m,
                &format!(
                    "address {row_address:08x} must be {want:08x}, 16 bytes after the previous row"
                ),
            ));
        }
        bytes.extend(row_bytes);
    }
    let address = address.ok_or_else(|| at(n, &format!("{name} has no byte rows")))?;
    Ok(Block::Bytes {
        name: name.to_owned(),
        address,
        bytes,
    })
}

fn parse_row(row: &str) -> Result<(u64, Vec<u8>), String> {
    let shape = "expected `AAAAAAAA: bb bb ...` with 1 to 16 lowercase hex bytes";
    let (address, rest) = row.split_at_checked(9).ok_or(shape)?;
    let address = address
        .strip_suffix(':')
        .and_then(|a| hex(a, 8))
        .ok_or(shape)?;
    if rest.is_empty() || rest.len() % 3 != 0 || rest.len() / 3 > ROW {
        return Err(shape.to_owned());
    }
    let bytes = rest
        .as_bytes()
        .chunks(3)
        .map(|group| match group {
            [b' ', pair @ ..] => std::str::from_utf8(pair)
                .ok()
                .and_then(|p| hex(p, 2))
                .map(|b| b as u8),
            _ => None,
        })
        .collect::<Option<Vec<u8>>>()
        .ok_or(shape)?;
    Ok((address, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Corpus, fixtures};

    #[test]
    fn every_checked_in_golden_round_trips() {
        let mut count = 0;
        for corpus in [Corpus::Asm, Corpus::Programs] {
            for fixture in fixtures(corpus) {
                let text = std::fs::read_to_string(fixture.golden_path()).unwrap();
                let golden: Golden = text
                    .parse()
                    .unwrap_or_else(|e| panic!("{}: {e}", fixture.golden_path().display()));
                assert_eq!(
                    golden.to_string(),
                    text,
                    "{}",
                    fixture.golden_path().display()
                );
                assert_eq!(golden.target, fixture.target);
                count += 1;
            }
        }
        assert!(count > 0);
    }

    const SAMPLE: &str = "\
# target: rv32imc
# oracle: llvm
00000000: 0529
00000002: 10000597
[.data]
10000000: 00 01 02 03 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f
10000010: 10 11
[.bss size=10]
";

    #[test]
    fn parses_the_documented_shape() {
        let golden: Golden = SAMPLE.parse().unwrap();
        assert_eq!(
            golden.text,
            [Insn::Compressed(0x0529), Insn::Full(0x1000_0597)]
        );
        assert_eq!(golden.text_bytes(), [0x29, 0x05, 0x97, 0x05, 0x00, 0x10]);
        assert_eq!(
            golden.blocks,
            [
                Block::Bytes {
                    name: ".data".into(),
                    address: 0x1000_0000,
                    bytes: (0..18).collect(),
                },
                Block::Bss {
                    name: ".bss".into(),
                    size: 10,
                },
            ]
        );
        assert_eq!(golden.to_string(), SAMPLE);
        assert!(!golden.body().starts_with('#'));
    }

    fn rejects(text: &str, line: usize) {
        let err = text.parse::<Golden>().expect_err(text);
        assert!(
            err.0.starts_with(&format!("line {line}:")),
            "{text:?}: {err}"
        );
    }

    #[test]
    fn rejects_non_canonical_input() {
        rejects(&SAMPLE.replace("0529", "052B"), 3);
        rejects(&SAMPLE.replace("00000002:", "00000004:"), 4);
        rejects(&SAMPLE.replace("00000002: 10000597", "00000002: 0597"), 4);
        rejects(&SAMPLE.replace("0529", "00000529"), 3);
        rejects(&SAMPLE.replace("0e 0f\n", "0e\n"), 6);
        rejects(&SAMPLE.replace("10000010:", "10000020:"), 7);
        rejects(&SAMPLE.replace("[.bss size=10]", "[.bss size=010]"), 8);
        rejects(&SAMPLE.replace("[.data]\n", ""), 5);
        rejects(
            &SAMPLE.replace("10000010: 10 11\n", "10000010: 10 11\n10000020:\n"),
            8,
        );
        rejects(SAMPLE.strip_suffix('\n').unwrap(), 8);
        rejects(&SAMPLE.replace("# target: rv32imc\n", ""), 1);
        rejects(&SAMPLE.replace("# oracle: llvm\n", ""), 2);
        rejects(&SAMPLE.replace("rv32imc", "RV32IMC"), 1);
        rejects(&SAMPLE.replace("[.data]", "[.data]\n"), 6);
        rejects("", 1);
    }

    #[test]
    fn split_follows_the_length_bits() {
        assert_eq!(
            Insn::split(&[0x29, 0x05, 0x97, 0x05, 0x00, 0x10, 0x01, 0x00]),
            [
                Insn::Compressed(0x0529),
                Insn::Full(0x1000_0597),
                Insn::Compressed(0x0001)
            ]
        );
        assert_eq!(Insn::split(&[]), []);
    }

    #[test]
    #[should_panic(expected = "truncated")]
    fn split_panics_on_a_truncated_instruction() {
        let _ = Insn::split(&[0x13, 0x00, 0x00]);
    }
}
