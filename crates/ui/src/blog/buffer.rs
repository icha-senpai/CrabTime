use crabtime_domain::blog::{Block, BlockKind, Document, MAX_BLOCK_CHARS, MAX_BLOCKS, Marks, Span};
use std::ops::Range;

/// A break owns the format of the paragraph after it. The first paragraph's format
/// is stored separately, so a normal splice can split or join paragraphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    Text(char, Marks),
    Break(BlockKind),
}

impl Unit {
    pub fn ch(self) -> char {
        match self {
            Self::Text(c, _) => c,
            Self::Break(_) => '\n',
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Buffer {
    pub units: Vec<Unit>,
    first: BlockKind,
    pub anchor: usize,
    pub caret: usize,
}

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Bold,
    Italic,
}

impl Mark {
    pub fn get_mut(self, marks: &mut Marks) -> &mut bool {
        match self {
            Self::Bold => &mut marks.bold,
            Self::Italic => &mut marks.italic,
        }
    }

    fn is_set(self, mut marks: Marks) -> bool {
        *self.get_mut(&mut marks)
    }
}

impl Buffer {
    pub fn from_title(text: &str) -> Self {
        Self {
            units: text
                .chars()
                .map(|c| Unit::Text(c, Marks::default()))
                .collect(),
            ..Self::default()
        }
    }

    pub fn from_document(document: &Document) -> Self {
        let mut buffer = Self::default();
        for (i, block) in document.blocks.iter().enumerate() {
            if i == 0 {
                buffer.first = block.kind;
            } else {
                buffer.units.push(Unit::Break(block.kind));
            }
            buffer.units.extend(
                block
                    .spans
                    .iter()
                    .flat_map(|span| span.text.chars().map(|c| Unit::Text(c, span.marks))),
            );
        }
        buffer
    }

    pub fn document(&self) -> Document {
        Document {
            blocks: self
                .paragraphs()
                .map(|(range, kind)| {
                    let mut spans: Vec<Span> = Vec::new();
                    for &unit in &self.units[range] {
                        let Unit::Text(ch, marks) = unit else {
                            continue;
                        };
                        if let Some(span) = spans.last_mut().filter(|span| span.marks == marks) {
                            span.text.push(ch);
                        } else {
                            spans.push(Span {
                                text: ch.to_string(),
                                marks,
                            });
                        }
                    }
                    Block { kind, spans }
                })
                .collect(),
        }
    }

    pub fn paragraphs(&self) -> impl Iterator<Item = (Range<usize>, BlockKind)> + '_ {
        let mut start = 0;
        let mut kind = self.first;
        self.units
            .iter()
            .enumerate()
            .chain([(self.units.len(), &Unit::Break(BlockKind::Paragraph))])
            .filter_map(move |(i, unit)| {
                let Unit::Break(next) = unit else { return None };
                let paragraph = (start..i, kind);
                start = i + 1;
                kind = *next;
                Some(paragraph)
            })
    }

    pub fn paragraph(&self, at: usize) -> (Range<usize>, BlockKind) {
        self.paragraphs()
            .find(|(range, _)| at <= range.end)
            .expect("valid caret")
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    pub fn text(&self, range: Range<usize>) -> String {
        self.units[range].iter().map(|unit| unit.ch()).collect()
    }

    pub fn to_utf16(&self, index: usize) -> usize {
        self.units[..index].iter().map(|u| u.ch().len_utf16()).sum()
    }

    pub fn from_utf16(&self, index: usize) -> usize {
        let mut units = 0;
        self.units
            .iter()
            .take_while(|u| {
                if units >= index {
                    return false;
                }
                units += u.ch().len_utf16();
                true
            })
            .count()
    }

    fn selected_paragraphs(&self) -> impl Iterator<Item = (Range<usize>, BlockKind)> + '_ {
        let selection = self.selection();
        // A range ending exactly at the start of another paragraph doesn't select it.
        let last = if selection.is_empty() {
            selection.end
        } else {
            selection.end - 1
        };
        self.paragraphs()
            .filter(move |(r, _)| r.end >= selection.start && r.start <= last)
    }

    pub fn selection_kind(&self) -> Option<BlockKind> {
        let mut kinds = self.selected_paragraphs().map(|(_, kind)| kind);
        let kind = kinds.next()?;
        kinds.all(|other| other == kind).then_some(kind)
    }

    pub fn set_kind(&mut self, kind: BlockKind) {
        let starts: Vec<_> = self
            .selected_paragraphs()
            .map(|(range, _)| range.start)
            .collect();
        for start in starts {
            if let Some(i) = start.checked_sub(1) {
                self.units[i] = Unit::Break(kind);
            } else {
                self.first = kind;
            }
        }
    }

    pub fn near_caret_marks(&self) -> Marks {
        match self.caret.checked_sub(1).and_then(|i| self.units.get(i)) {
            Some(Unit::Text(_, marks)) => *marks,
            _ => match self.units.get(self.caret) {
                Some(Unit::Text(_, marks)) => *marks,
                _ => Marks::default(),
            },
        }
    }

    pub fn mark_active(&self, mark: Mark, typing: Marks) -> bool {
        let mut marks = self.units[self.selection()]
            .iter()
            .filter_map(|unit| match unit {
                Unit::Text(_, marks) => Some(*marks),
                Unit::Break(_) => None,
            });
        marks.next().map_or(mark.is_set(typing), |first| {
            mark.is_set(first) && marks.all(|m| mark.is_set(m))
        })
    }

    pub fn set_mark(&mut self, mark: Mark, enable: bool) {
        let range = self.selection();
        for unit in &mut self.units[range] {
            if let Unit::Text(_, marks) = unit {
                *mark.get_mut(marks) = enable;
            }
        }
    }

    pub fn reset_marks(&mut self) {
        let range = self.selection();
        for unit in &mut self.units[range] {
            if let Unit::Text(_, marks) = unit {
                *marks = Marks::default();
            }
        }
    }

    pub fn replace(
        &self,
        range: Range<usize>,
        text: &str,
        marks: Marks,
        single_line: Option<(usize, &'static str)>,
        continuation: BlockKind,
    ) -> Result<Self, &'static str> {
        let limit = single_line.map_or(MAX_BLOCKS * (MAX_BLOCK_CHARS + 1), |(limit, _)| limit);
        // Take only enough input to test the limit, including for a huge clipboard payload.
        let mut input = text.chars().peekable();
        let mut inserted = Vec::new();
        while let Some(mut c) = input.next() {
            if c == '\r' {
                if input.peek() == Some(&'\n') {
                    input.next();
                }
                c = '\n';
            }
            match c {
                '\n' if single_line.is_none() => inserted.push(Unit::Break(continuation)),
                '\t' | '\n' => inserted.push(Unit::Text(' ', marks)),
                c if !c.is_control() => inserted.push(Unit::Text(c, marks)),
                _ => (),
            }
            if inserted.len() > limit {
                return Err("Pasted text is too long for this field.");
            }
        }
        let at = range.start + inserted.len();
        let mut next = self.clone();
        next.units.splice(range, inserted);
        if let Some((limit, message)) = single_line {
            if next.units.len() > limit {
                return Err(message);
            }
        } else {
            if next.paragraphs().count() > MAX_BLOCKS {
                return Err("A post can have at most 80 paragraphs.");
            }
            if next.paragraphs().any(|(r, _)| r.len() > MAX_BLOCK_CHARS) {
                return Err(
                    "A paragraph can have at most 600 characters. Press Enter to split it.",
                );
            }
        }
        next.anchor = at;
        next.caret = at;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_splits_at_the_caret_and_joins_with_backspace() {
        let mut b = Buffer::from_title("a🦀b");
        b.set_kind(BlockKind::Heading);
        let b = b
            .replace(2..2, "\n", Marks::default(), None, BlockKind::Paragraph)
            .unwrap();
        assert_eq!(b.text(0..b.units.len()), "a🦀\nb");
        assert_eq!(b.caret, 3);
        assert_eq!(
            b.document()
                .blocks
                .iter()
                .map(|p| p.kind)
                .collect::<Vec<_>>(),
            [BlockKind::Heading, BlockKind::Paragraph]
        );
        assert_eq!(b.to_utf16(3), 4);
        assert_eq!(b.from_utf16(4), 3);
        let joined = b
            .replace(2..3, "", Marks::default(), None, BlockKind::Paragraph)
            .unwrap();
        assert_eq!(joined.text(0..joined.units.len()), "a🦀b");
        assert_eq!(joined.document().blocks[0].kind, BlockKind::Heading);
    }

    #[test]
    fn multi_paragraph_formatting_and_paste_preserve_existing_blocks() {
        let b = Buffer::default()
            .replace(
                0..0,
                "one\r\ntwo\rthree",
                Marks::default(),
                None,
                BlockKind::Paragraph,
            )
            .unwrap();
        assert_eq!(b.text(0..b.units.len()), "one\ntwo\nthree");
        let mut b = b;
        b.anchor = 1;
        b.caret = 8;
        b.set_kind(BlockKind::Bullet);
        b.set_mark(Mark::Bold, true);
        assert_eq!(b.selection_kind(), Some(BlockKind::Bullet));
        assert!(b.mark_active(Mark::Bold, Marks::default()));
        let doc = b.document();
        assert_eq!(doc.blocks[0].kind, BlockKind::Bullet);
        assert_eq!(doc.blocks[1].kind, BlockKind::Bullet);
        assert_eq!(doc.blocks[2].kind, BlockKind::Paragraph);
        let reread = Buffer::from_document(&Document::decode(&doc.encode().unwrap()).unwrap());
        assert_eq!(reread.document(), doc);
        assert!(
            b.replace(
                0..0,
                &"🦀".repeat(MAX_BLOCK_CHARS),
                Marks::default(),
                None,
                BlockKind::Paragraph
            )
            .is_err()
        );
    }

    #[test]
    fn single_line_paste_replaces_selection_and_respects_the_field_limit() {
        let buffer = Buffer::from_title("left right");
        let limit = Some((14, "too long"));
        let pasted = buffer
            .replace(
                5..10,
                "🦀\r\nreef",
                Marks::default(),
                limit,
                BlockKind::Paragraph,
            )
            .unwrap();
        assert_eq!(pasted.text(0..pasted.units.len()), "left 🦀 reef");
        assert_eq!(pasted.selection(), 11..11);
        assert_eq!(pasted.paragraphs().count(), 1);
        assert!(
            pasted
                .replace(0..0, "extra", Marks::default(), limit, BlockKind::Paragraph,)
                .is_err()
        );
    }
}
