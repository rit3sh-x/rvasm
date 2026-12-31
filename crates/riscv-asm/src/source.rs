use crate::span::Span;

/// A 1-based line and column pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Position {
    pub line: usize,
    pub column: usize,
    pub char_column: usize,
}

/// The start and end positions of a span. `end` is exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceRange {
    pub start: Position,
    pub end: Position,
}

/// One named source text plus a line index for offset-to-position lookups.
#[derive(Debug, Clone)]
pub struct SourceMap {
    name: String,
    text: String,
    line_starts: Vec<usize>,
}

impl SourceMap {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self {
            name: name.into(),
            text,
            line_starts,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// The 0-based index of the line containing `offset`.
    pub fn line_index(&self, offset: usize) -> usize {
        let offset = self.clamp(offset);
        match self.line_starts.binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index - 1,
        }
    }

    /// The byte span of the 1-based `line`, without its `\n` or `\r\n`
    /// terminator. Out-of-range lines yield an empty span at the end.
    pub fn line_span(&self, line: usize) -> Span {
        let Some(&start) = self.line_starts.get(line.wrapping_sub(1)) else {
            return Span::empty(self.text.len());
        };
        let mut end = self
            .line_starts
            .get(line)
            .map_or(self.text.len(), |&next| next - 1);
        if self.text[start..end].ends_with('\r') {
            end -= 1;
        }
        Span::new(start, end)
    }

    /// The text of the 1-based `line`, without its terminator.
    pub fn line_text(&self, line: usize) -> &str {
        &self.text[self.line_span(line).range()]
    }

    /// The position of a byte offset. Offsets past the end clamp to the end;
    /// offsets inside a multi-byte character clamp to its first byte.
    pub fn position(&self, offset: usize) -> Position {
        let offset = self.clamp(offset);
        let index = self.line_index(offset);
        let prefix = &self.text[self.line_starts[index]..offset];
        Position {
            line: index + 1,
            column: prefix.encode_utf16().count() + 1,
            char_column: prefix.chars().count() + 1,
        }
    }

    pub fn range(&self, span: Span) -> SourceRange {
        SourceRange {
            start: self.position(span.start),
            end: self.position(span.end),
        }
    }

    pub(crate) fn clamp(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(line: usize, column: usize, char_column: usize) -> Position {
        Position {
            line,
            column,
            char_column,
        }
    }

    #[test]
    fn positions_count_utf16_and_chars() {
        let map = SourceMap::new("t.s", "ab\n# é😀\r\nxyz");
        let cases = [
            (0, pos(1, 1, 1)),
            (2, pos(1, 3, 3)),
            (3, pos(2, 1, 1)),
            (5, pos(2, 3, 3)),
            (7, pos(2, 4, 4)),
            (11, pos(2, 6, 5)),
            (13, pos(3, 1, 1)),
            (16, pos(3, 4, 4)),
            (99, pos(3, 4, 4)),
            (8, pos(2, 4, 4)),
        ];
        for (offset, expected) in cases {
            assert_eq!(map.position(offset), expected, "offset {offset}");
        }
    }

    #[test]
    fn line_text_strips_terminators() {
        let map = SourceMap::new("t.s", "one\r\ntwo\n\nfour");
        assert_eq!(map.line_count(), 4);
        assert_eq!(map.line_text(1), "one");
        assert_eq!(map.line_text(2), "two");
        assert_eq!(map.line_text(3), "");
        assert_eq!(map.line_text(4), "four");
        assert_eq!(map.line_text(5), "");
        assert_eq!(map.line_text(0), "");
    }
}
