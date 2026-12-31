use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Mnemonic,
    Register,
    Directive,
    Label,
    Number,
    Str,
    Comment,
    Plain,
}

impl Token {
    pub fn style(self) -> Style {
        match self {
            Token::Mnemonic => theme::bold(),
            Token::Register => Style::new().fg(Color::Cyan),
            Token::Directive => Style::new().fg(Color::Blue),
            Token::Label => Style::new().fg(Color::Green).add_modifier(Modifier::BOLD),
            Token::Number | Token::Str => Style::new().fg(Color::Green),
            Token::Comment => theme::dim().add_modifier(Modifier::ITALIC),
            Token::Plain => theme::plain(),
        }
    }
}

const ABI: [&str; 32] = [
    "zero", "ra", "sp", "gp", "tp", "t0", "t1", "t2", "s0", "s1", "a0", "a1", "a2", "a3", "a4",
    "a5", "a6", "a7", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11", "t3", "t4",
    "t5", "t6",
];

const FABI: [&str; 32] = [
    "ft0", "ft1", "ft2", "ft3", "ft4", "ft5", "ft6", "ft7", "fs0", "fs1", "fa0", "fa1", "fa2",
    "fa3", "fa4", "fa5", "fa6", "fa7", "fs2", "fs3", "fs4", "fs5", "fs6", "fs7", "fs8", "fs9",
    "fs10", "fs11", "ft8", "ft9", "ft10", "ft11",
];

pub fn is_register(word: &str) -> bool {
    if word == "fp" || ABI.contains(&word) || FABI.contains(&word) {
        return true;
    }
    let numbered = |prefix: char| {
        word.strip_prefix(prefix).is_some_and(|n| {
            n.parse::<u8>().is_ok_and(|n| n < 32) && !n.starts_with('0') || n == "0"
        })
    };
    numbered('x') || numbered('f')
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$' | '@')
}

pub fn tokenize(line: &str) -> Vec<(Token, String)> {
    let chars: Vec<char> = line.replace('\t', "    ").chars().collect();
    let mut out: Vec<(Token, String)> = Vec::new();
    let mut at = 0;
    let mut seen_mnemonic = false;
    let push = |out: &mut Vec<(Token, String)>, token, text: String| out.push((token, text));
    while at < chars.len() {
        let c = chars[at];
        let start = at;
        if c == '#' {
            push(&mut out, Token::Comment, chars[at..].iter().collect());
            break;
        } else if c == '"' || c == '\'' {
            at += 1;
            while at < chars.len() && chars[at] != c {
                at += if chars[at] == '\\' { 2 } else { 1 };
            }
            at = (at + 1).min(chars.len());
            push(&mut out, Token::Str, chars[start..at].iter().collect());
        } else if is_word(c) {
            while at < chars.len() && is_word(chars[at]) {
                at += 1;
            }
            let word: String = chars[start..at].iter().collect();
            let rest = chars[at..].iter().find(|c| !c.is_whitespace());
            let token = if rest == Some(&':') && !seen_mnemonic {
                at += chars[at..].iter().take_while(|c| c.is_whitespace()).count() + 1;
                Token::Label
            } else if c.is_ascii_digit() {
                Token::Number
            } else if c == '.' && !word[1..].is_empty() {
                seen_mnemonic = true;
                Token::Directive
            } else if is_register(&word) {
                Token::Register
            } else if !seen_mnemonic {
                seen_mnemonic = true;
                Token::Mnemonic
            } else {
                Token::Plain
            };
            let text = if token == Token::Label {
                chars[start..at].iter().collect()
            } else {
                word
            };
            push(&mut out, token, text);
        } else if (c == '-' || c == '+') && chars.get(at + 1).is_some_and(char::is_ascii_digit) {
            at += 1;
            while at < chars.len() && is_word(chars[at]) {
                at += 1;
            }
            push(&mut out, Token::Number, chars[start..at].iter().collect());
        } else {
            while at < chars.len()
                && !is_word(chars[at])
                && !matches!(chars[at], '#' | '"' | '\'')
                && !((chars[at] == '-' || chars[at] == '+')
                    && chars.get(at + 1).is_some_and(char::is_ascii_digit))
            {
                at += 1;
            }
            if at == start {
                at += 1;
            }
            push(&mut out, Token::Plain, chars[start..at].iter().collect());
        }
    }
    out
}

pub fn highlight(line: &str) -> Vec<Span<'static>> {
    tokenize(line)
        .into_iter()
        .map(|(token, text)| Span::styled(text, token.style()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(Token, String)> {
        tokenize(line)
            .into_iter()
            .filter(|(t, _)| *t != Token::Plain)
            .collect()
    }

    #[test]
    fn classifies_an_instruction_line() {
        let t = kinds("loop: addi a0, a0, -8   # step");
        let tokens: Vec<Token> = t.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            tokens,
            [
                Token::Label,
                Token::Mnemonic,
                Token::Register,
                Token::Register,
                Token::Number,
                Token::Comment
            ]
        );
    }

    #[test]
    fn directives_strings_and_numbers() {
        let t = kinds(".asciz \"hi # not a comment\" 0x10");
        assert_eq!(t[0].0, Token::Directive);
        assert_eq!(t[1].0, Token::Str);
        assert_eq!(t[2], (Token::Number, "0x10".into()));
    }

    #[test]
    fn registers_are_recognised() {
        for r in ["x0", "x31", "sp", "fa0", "s11", "fp", "f9"] {
            assert!(is_register(r), "{r}");
        }
        for r in ["x32", "x05", "loop", "a8"] {
            assert!(!is_register(r), "{r}");
        }
    }

    #[test]
    fn tokens_reassemble_to_the_line() {
        let line = "    lw   t2, 0(t0)  # load";
        let joined: String = tokenize(line).into_iter().map(|(_, s)| s).collect();
        assert_eq!(joined, line);
    }
}
