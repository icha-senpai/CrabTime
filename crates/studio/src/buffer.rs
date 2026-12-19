use crabtime_domain::blog::{Block, BlockKind, Document, ImageAttachment, Marks, RgbColor, Span};
use std::ops::Range;

/// A break owns the format of the paragraph after it. The first paragraph's format
/// is stored separately, so a normal splice can split or join paragraphs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unit {
    Text(char, InlineStyle),
    Break(BlockStyle),
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct BlockStyle {
    pub kind: BlockKind,
    pub depth: usize,
    pub image: Option<usize>,
}

impl BlockStyle {
    pub fn continuation(mut self) -> Self {
        if self.kind.continues_on_enter() {
            self.image = None;
            self
        } else {
            Self::default()
        }
    }
}

impl From<BlockKind> for BlockStyle {
    fn from(kind: BlockKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct InlineStyle {
    pub marks: Marks,
    pub link: Option<usize>,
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
pub struct Buffer {
    pub(super) units: Vec<Unit>,
    first: BlockStyle,
    links: Vec<String>,
    images: Vec<ImageAttachment>,
    pub anchor: usize,
    pub caret: usize,
}

/// Maps carets and selections across a revision. When block counts match,
/// keep positions relative to their block: edits on both sides of a caret
/// must not be treated as one large replacement.
pub struct TextMap {
    first: TextSegment,
    rest: Vec<TextSegment>,
}

impl TextMap {
    pub fn new(before: &[char], after: &[char]) -> Self {
        let mut old_blocks = before.split(|ch| *ch == '\n');
        let mut new_blocks = after.split(|ch| *ch == '\n');
        let block_count = old_blocks.clone().count();
        if block_count <= 1 || block_count != new_blocks.clone().count() {
            return Self {
                first: TextSegment::new(0, 0, before, after),
                rest: Vec::new(),
            };
        }
        let old_head = old_blocks.next().unwrap();
        let new_head = new_blocks.next().unwrap();
        let first = TextSegment::new(0, 0, old_head, new_head);
        let mut old_start = old_head.len() + 1;
        let mut new_start = new_head.len() + 1;
        let mut rest = Vec::with_capacity(block_count - 1);
        for (old, new) in old_blocks.zip(new_blocks) {
            rest.push(TextSegment::new(old_start, new_start, old, new));
            old_start += old.len() + 1;
            new_start += new.len() + 1;
        }
        Self { first, rest }
    }

    pub fn map(&self, at: usize) -> usize {
        self.project(at, false)
    }

    pub fn map_back(&self, at: usize) -> usize {
        self.project(at, true)
    }

    fn project(&self, at: usize, backwards: bool) -> usize {
        let index = self
            .rest
            .partition_point(|segment| segment.start(backwards) <= at);
        let segment = index.checked_sub(1).map_or(&self.first, |i| &self.rest[i]);
        let span = if backwards {
            segment.span.reverse()
        } else {
            segment.span
        };
        segment.start(!backwards) + span.map(at - segment.start(backwards))
    }
}

struct TextSegment {
    before_start: usize,
    after_start: usize,
    span: TextSpan,
}

impl TextSegment {
    fn new(before_start: usize, after_start: usize, before: &[char], after: &[char]) -> Self {
        Self {
            before_start,
            after_start,
            span: TextSpan::new(before, after),
        }
    }

    fn start(&self, backwards: bool) -> usize {
        if backwards {
            self.after_start
        } else {
            self.before_start
        }
    }
}

/// Prefix/suffix mapping within a block, or for the whole field when the
/// structure changed and block indices no longer match.
#[derive(Clone, Copy)]
struct TextSpan {
    prefix: usize,
    before_end: usize,
    after_end: usize,
    before_len: usize,
}

impl TextSpan {
    fn new(before: &[char], after: &[char]) -> Self {
        let prefix = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let suffix = before[prefix..]
            .iter()
            .rev()
            .zip(after[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        Self {
            prefix,
            before_end: before.len() - suffix,
            after_end: after.len() - suffix,
            before_len: before.len(),
        }
    }

    fn map(self, at: usize) -> usize {
        let at = at.min(self.before_len);
        if at <= self.prefix {
            at
        } else if at >= self.before_end {
            self.after_end + (at - self.before_end)
        } else {
            at.min(self.after_end)
        }
    }

    fn reverse(self) -> Self {
        Self {
            before_end: self.after_end,
            after_end: self.before_end,
            before_len: self.after_end + (self.before_len - self.before_end),
            ..self
        }
    }
}

pub fn document_chars(document: &Document) -> Vec<char> {
    let mut text = Vec::new();
    for (index, block) in document.blocks.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.extend(block.spans.iter().flat_map(|span| span.text.chars()));
    }
    text
}

#[derive(Clone, Copy)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
    Strike,
    Highlight,
}

impl Mark {
    pub fn get_mut(self, marks: &mut Marks) -> &mut bool {
        match self {
            Self::Bold => &mut marks.bold,
            Self::Italic => &mut marks.italic,
            Self::Underline => &mut marks.underline,
            Self::Strike => &mut marks.strike,
            Self::Highlight => &mut marks.highlight,
        }
    }

    pub fn set(self, marks: &mut Marks, enable: bool) {
        *self.get_mut(marks) = enable;
        if matches!(self, Self::Highlight) && !enable {
            marks.highlight_color = None;
        }
    }

    fn is_set(self, mut marks: Marks) -> bool {
        *self.get_mut(&mut marks)
            || (matches!(self, Self::Highlight) && marks.highlight_color.is_some())
    }
}

#[derive(Clone, Copy)]
pub(super) enum InputMode {
    Body,
    Line(Option<(usize, &'static str)>),
}

#[derive(Clone, Copy)]
pub enum BlockEdit {
    MoveUp,
    MoveDown,
    Duplicate,
    Delete,
}

#[derive(Clone, Copy)]
pub enum BlockInsert {
    Style(BlockKind),
    Section,
    Callout,
}

/// An inverse edit owns only the text or styling it replaces, not a copy of the post.
pub(super) struct Change {
    delta: Delta,
    first: BlockStyle,
    anchor: usize,
    caret: usize,
}

enum Delta {
    Splice {
        range: Range<usize>,
        units: Vec<Unit>,
    },
    Style(Vec<(usize, Unit)>),
}

impl Change {
    pub fn revert(self, buffer: &mut Buffer) -> Self {
        let delta = match self.delta {
            Delta::Splice { range, units } => {
                let inverse_range = range.start..range.start + units.len();
                let units = buffer.units.splice(range, units).collect();
                Delta::Splice {
                    range: inverse_range,
                    units,
                }
            }
            Delta::Style(mut units) => {
                for (index, previous) in &mut units {
                    std::mem::swap(previous, &mut buffer.units[*index]);
                }
                Delta::Style(units)
            }
        };
        Self {
            delta,
            first: std::mem::replace(&mut buffer.first, self.first),
            anchor: std::mem::replace(&mut buffer.anchor, self.anchor),
            caret: std::mem::replace(&mut buffer.caret, self.caret),
        }
    }
}

impl Buffer {
    pub fn from_title(text: &str) -> Self {
        Self {
            units: text
                .chars()
                .map(|c| Unit::Text(c, InlineStyle::default()))
                .collect(),
            ..Self::default()
        }
    }

    pub fn from_document(document: &Document) -> Self {
        let mut buffer = Self::default();
        for (i, block) in document.blocks.iter().enumerate() {
            let style = BlockStyle {
                kind: block.kind,
                depth: block.depth,
                image: block.image.clone().map(|image| buffer.store_image(image)),
            };
            if i == 0 {
                buffer.first = style;
            } else {
                buffer.units.push(Unit::Break(style));
            }
            for span in &block.spans {
                let style = InlineStyle {
                    marks: span.marks,
                    link: span.link.as_deref().map(|link| buffer.store_link(link)),
                };
                buffer
                    .units
                    .extend(span.text.chars().map(|ch| Unit::Text(ch, style)));
            }
        }
        buffer
    }

    pub fn article(title: &str, document: &Document) -> Self {
        let mut body = Self::from_document(document);
        let old = std::mem::take(&mut body.first);
        body.units.splice(
            0..0,
            title
                .chars()
                .map(|ch| Unit::Text(ch, InlineStyle::default()))
                .chain([Unit::Break(old)]),
        );
        body
    }

    pub fn document(&self) -> Document {
        Document {
            blocks: self
                .paragraphs()
                .map(|(range, block)| {
                    let mut spans: Vec<Span> = Vec::new();
                    let mut previous = None;
                    for &unit in &self.units[range] {
                        let Unit::Text(ch, style) = unit else {
                            continue;
                        };
                        if let Some(span) = spans.last_mut().filter(|_| previous == Some(style)) {
                            span.text.push(ch);
                        } else {
                            spans.push(Span {
                                text: ch.to_string(),
                                marks: style.marks,
                                link: style.link.map(|link| self.links[link].clone()),
                            });
                            previous = Some(style);
                        }
                    }
                    Block {
                        kind: block.kind,
                        depth: block.depth,
                        image: block.image.map(|image| self.images[image].clone()),
                        spans,
                    }
                })
                .collect(),
        }
    }

    pub(super) fn paragraphs(&self) -> impl Iterator<Item = (Range<usize>, BlockStyle)> + '_ {
        let mut start = 0;
        let mut kind = self.first;
        self.units
            .iter()
            .copied()
            .enumerate()
            .chain([(self.units.len(), Unit::Break(BlockStyle::default()))])
            .filter_map(move |(i, unit)| {
                let Unit::Break(next) = unit else { return None };
                let paragraph = (start..i, kind);
                start = i + 1;
                kind = next;
                Some(paragraph)
            })
    }

    pub(super) fn paragraph(&self, at: usize) -> (Range<usize>, BlockStyle) {
        let (start, kind) = self.units[..at]
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, unit)| match unit {
                Unit::Break(kind) => Some((index + 1, *kind)),
                _ => None,
            })
            .unwrap_or((0, self.first));
        let end = self.units[at..]
            .iter()
            .position(|unit| matches!(unit, Unit::Break(_)))
            .map_or(self.units.len(), |offset| at + offset);
        (start..end, kind)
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

    fn selected_points(&self) -> (usize, usize) {
        let selection = self.selection();
        // A range ending exactly at the start of another paragraph doesn't select it.
        let last = if selection.is_empty() {
            selection.end
        } else {
            selection.end - 1
        };
        (selection.start, last)
    }

    fn selected_range(&self) -> Range<usize> {
        let (start, last) = self.selected_points();
        self.paragraph(start).0.start..self.paragraph(last).0.end
    }

    fn selected_paragraphs(&self) -> impl Iterator<Item = (Range<usize>, BlockStyle)> + '_ {
        let (start, last) = self.selected_points();
        self.paragraphs()
            .filter(move |(r, _)| r.end >= start && r.start <= last)
    }

    pub fn selection_kind(&self) -> Option<BlockKind> {
        let mut kinds = self.selected_paragraphs().map(|(_, block)| block.kind);
        let kind = kinds.next()?;
        kinds.all(|other| other == kind).then_some(kind)
    }

    pub(super) fn set_kind(&mut self, kind: BlockKind) -> Option<Change> {
        self.edit_blocks(|mut block| {
            block.kind = kind;
            if !kind.is_list() {
                block.depth = 0;
            }
            block
        })
    }

    pub fn block_summary(&self) -> (usize, bool, bool) {
        let range = self.selected_range();
        (
            1 + self.units[range.clone()]
                .iter()
                .filter(|unit| matches!(unit, Unit::Break(_)))
                .count(),
            range.start != 0,
            range.end < self.units.len(),
        )
    }

    /// The style before the first scalar belongs to that block, not its
    /// preceding neighbor. Replacing a block run must move that style too.
    fn replace_block_run(
        &mut self,
        range: Range<usize>,
        first: BlockStyle,
        units: Vec<Unit>,
    ) -> Change {
        if range.start == 0 {
            let change = self.splice(range, units);
            self.first = first;
            change
        } else {
            let start = range.start - 1;
            let replacement = [Unit::Break(first)].into_iter().chain(units).collect();
            self.splice(start..range.end, replacement)
        }
    }

    pub(super) fn edit_selection_blocks(&mut self, edit: BlockEdit) -> Option<Change> {
        let selected = self.selected_range();
        let (_, style) = self.paragraph(selected.start);
        let anchor = self.anchor.clamp(selected.start, selected.end) - selected.start;
        let caret = self.caret.clamp(selected.start, selected.end) - selected.start;
        let (change, target) = match edit {
            BlockEdit::MoveUp => {
                let (previous, previous_style) = self.paragraph(selected.start.checked_sub(1)?);
                let units = self.units[selected.clone()]
                    .iter()
                    .copied()
                    .chain([Unit::Break(previous_style)])
                    .chain(self.units[previous.clone()].iter().copied())
                    .collect();
                (
                    self.replace_block_run(previous.start..selected.end, style, units),
                    previous.start,
                )
            }
            BlockEdit::MoveDown => {
                if selected.end == self.units.len() {
                    return None;
                }
                let (next, next_style) = self.paragraph(selected.end + 1);
                let units = self.units[next.clone()]
                    .iter()
                    .copied()
                    .chain([Unit::Break(style)])
                    .chain(self.units[selected.clone()].iter().copied())
                    .collect();
                (
                    self.replace_block_run(selected.start..next.end, next_style, units),
                    selected.start + next.len() + 1,
                )
            }
            BlockEdit::Duplicate => {
                let units = [Unit::Break(style)]
                    .into_iter()
                    .chain(self.units[selected.clone()].iter().copied())
                    .collect();
                (
                    self.splice(selected.end..selected.end, units),
                    selected.end + 1,
                )
            }
            BlockEdit::Delete => {
                if selected.start != 0 {
                    return Some(self.splice(selected.start - 1..selected.end, Vec::new()));
                }
                if selected.end < self.units.len() {
                    let (_, next_style) = self.paragraph(selected.end + 1);
                    return Some(self.replace_block_run(
                        0..selected.end + 1,
                        next_style,
                        Vec::new(),
                    ));
                }
                if selected.is_empty() && style == BlockStyle::default() {
                    return None;
                }
                return Some(self.replace_block_run(selected, BlockStyle::default(), Vec::new()));
            }
        };
        self.anchor = target + anchor;
        self.caret = target + caret;
        Some(change)
    }

    pub(super) fn insert_block(&mut self, insert: BlockInsert) -> Change {
        let selected = self.selected_range();
        let (style, units, caret) = match insert {
            BlockInsert::Style(kind) => (BlockStyle::from(kind), Vec::new(), 0),
            BlockInsert::Section => (
                BlockKind::Heading.into(),
                vec![Unit::Break(BlockStyle::default())],
                0,
            ),
            BlockInsert::Callout => {
                let strong = InlineStyle {
                    marks: Marks {
                        bold: true,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let units: Vec<_> = "Note:"
                    .chars()
                    .map(|ch| Unit::Text(ch, strong))
                    .chain([Unit::Text(' ', InlineStyle::default())])
                    .collect();
                (BlockKind::Quote.into(), units, 6)
            }
        };
        let (_, current) = self.paragraph(self.caret);
        let (change, start) =
            if selected.is_empty() && current.image.is_none() && self.selection().is_empty() {
                (
                    self.replace_block_run(selected.clone(), style, units),
                    selected.start,
                )
            } else {
                let units = [Unit::Break(style)].into_iter().chain(units).collect();
                (
                    self.splice(selected.end..selected.end, units),
                    selected.end + 1,
                )
            };
        self.caret = start + caret;
        self.anchor = self.caret;
        change
    }

    pub(super) fn apply_markdown_prefix(&mut self, at: usize) -> Option<Change> {
        let (range, style) = self.paragraph(at);
        if style.kind != BlockKind::Paragraph
            || style.image.is_some()
            || range.len() > BlockKind::HEADINGS.len()
            || range.end != at
        {
            return None;
        }
        let prefix = self.text(range.clone());
        let kind = match prefix.as_str() {
            hashes if !hashes.is_empty() && hashes.bytes().all(|byte| byte == b'#') => {
                *BlockKind::HEADINGS.get(hashes.len() - 1)?
            }
            "-" | "*" | "+" => BlockKind::Bullet,
            "1." => BlockKind::Numbered,
            ">" => BlockKind::Quote,
            "```" => BlockKind::Code,
            _ => return None,
        };
        Some(self.replace_block_run(range, kind.into(), Vec::new()))
    }

    pub(super) fn indent(&mut self, deeper: bool) -> Option<Change> {
        self.edit_blocks(|mut block| {
            if block.kind.is_list() {
                block.depth = if deeper {
                    block.depth.saturating_add(1)
                } else {
                    block.depth.saturating_sub(1)
                };
            }
            block
        })
    }

    fn edit_blocks(&mut self, edit: impl Fn(BlockStyle) -> BlockStyle) -> Option<Change> {
        let starts = self
            .selected_paragraphs()
            .filter_map(|(range, old)| {
                let next = edit(old);
                (next != old).then_some((range.start, next))
            })
            .collect::<Vec<_>>();
        self.change_blocks(starts)
    }

    fn change_blocks(&mut self, starts: Vec<(usize, BlockStyle)>) -> Option<Change> {
        if starts.is_empty() {
            return None;
        }
        let mut units = Vec::new();
        let previous_first = self.first;
        for (start, style) in starts {
            if let Some(i) = start.checked_sub(1) {
                units.push((i, std::mem::replace(&mut self.units[i], Unit::Break(style))));
            } else {
                self.first = style;
            }
        }
        Some(Change {
            delta: Delta::Style(units),
            first: previous_first,
            anchor: self.anchor,
            caret: self.caret,
        })
    }

    pub fn near_caret_marks(&self) -> Marks {
        match self.caret.checked_sub(1).and_then(|i| self.units.get(i)) {
            Some(Unit::Text(_, style)) => style.marks,
            _ => match self.units.get(self.caret) {
                Some(Unit::Text(_, style)) => style.marks,
                _ => Marks::default(),
            },
        }
    }

    pub fn mark_active(&self, mark: Mark, typing: Marks) -> bool {
        let mut marks = self.units[self.selection()]
            .iter()
            .filter_map(|unit| match unit {
                Unit::Text(_, style) => Some(style.marks),
                Unit::Break(_) => None,
            });
        marks.next().map_or(mark.is_set(typing), |first| {
            mark.is_set(first) && marks.all(|m| mark.is_set(m))
        })
    }

    pub(super) fn set_mark(&mut self, mark: Mark, enable: bool) -> Option<Change> {
        self.update_inline(self.selection(), |style| mark.set(&mut style.marks, enable))
    }

    pub(super) fn set_color(
        &mut self,
        target: ColorTarget,
        color: Option<RgbColor>,
    ) -> Option<Change> {
        self.update_inline(self.selection(), |style| {
            target.set(&mut style.marks, color)
        })
    }

    pub fn selection_color(&self, target: ColorTarget, typing: Marks) -> Option<RgbColor> {
        let mut colors = self.units[self.selection()]
            .iter()
            .filter_map(|unit| match unit {
                Unit::Text(_, style) => Some(target.get(style.marks)),
                Unit::Break(_) => None,
            });
        match colors.next() {
            None => target.get(typing),
            Some(first) if colors.all(|color| color == first) => first,
            _ => None,
        }
    }

    pub(super) fn reset_marks(&mut self) -> Option<Change> {
        self.update_inline(self.selection(), |style| *style = InlineStyle::default())
    }

    fn update_inline(
        &mut self,
        range: Range<usize>,
        edit: impl Fn(&mut InlineStyle),
    ) -> Option<Change> {
        let mut units = Vec::new();
        for index in range {
            let previous = self.units[index];
            if let Unit::Text(_, marks) = &mut self.units[index] {
                edit(marks);
                if previous != self.units[index] {
                    units.push((index, previous));
                }
            }
        }
        (!units.is_empty()).then_some(Change {
            delta: Delta::Style(units),
            first: self.first,
            anchor: self.anchor,
            caret: self.caret,
        })
    }

    pub(super) fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        marks: Marks,
        mode: InputMode,
        continuation: impl Into<BlockStyle>,
    ) -> Result<Change, &'static str> {
        let continuation = continuation.into();
        let budget = match mode {
            InputMode::Line(Some((max, message))) => {
                Some((max.saturating_sub(self.units.len() - range.len()), message))
            }
            _ => None,
        };
        let code = matches!(mode, InputMode::Body)
            && (continuation.kind == BlockKind::Code
                || (text.contains('\t') && self.paragraph(range.start).1.kind == BlockKind::Code));
        let link = if range.is_empty() {
            self.inline_at(range.start).link.filter(|link| {
                range.start > 0 && self.inline_at(range.start - 1).link == Some(*link)
            })
        } else {
            self.inline_at(range.start).link
        };
        let style = InlineStyle { marks, link };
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
                '\n' if matches!(mode, InputMode::Body) => inserted.push(Unit::Break(continuation)),
                '\t' if code => inserted.extend([Unit::Text(' ', style); 4]),
                '\t' | '\n' => inserted.push(Unit::Text(' ', style)),
                c if !c.is_control() => inserted.push(Unit::Text(c, style)),
                _ => (),
            }
            if let Some((remaining, message)) = budget
                && inserted.len() > remaining
            {
                return Err(message);
            }
        }
        Ok(self.splice(range, inserted))
    }

    fn splice(&mut self, range: Range<usize>, inserted: Vec<Unit>) -> Change {
        let at = range.start + inserted.len();
        let inverse_range = range.start..at;
        let units = self.units.splice(range, inserted).collect();
        Change {
            delta: Delta::Splice {
                range: inverse_range,
                units,
            },
            first: self.first,
            anchor: std::mem::replace(&mut self.anchor, at),
            caret: std::mem::replace(&mut self.caret, at),
        }
    }

    pub fn find(&self, query: &str) -> Vec<Range<usize>> {
        if query.is_empty() {
            return Vec::new();
        }
        // Case conversion can expand one scalar (e.g. İ). Only return matches
        // whose two edges map back to complete characters in the original.
        let mut text = String::new();
        let mut boundaries = Vec::with_capacity(self.units.len() + 1);
        for unit in &self.units {
            boundaries.push(text.len());
            text.extend(unit.ch().to_lowercase());
        }
        boundaries.push(text.len());
        let query: String = query.chars().flat_map(char::to_lowercase).collect();
        text.match_indices(&query)
            .filter_map(|(start, matched)| {
                let start_index = boundaries.binary_search(&start).ok()?;
                let end_index = boundaries.binary_search(&(start + matched.len())).ok()?;
                Some(start_index..end_index)
            })
            .collect()
    }

    pub(super) fn inline_at(&self, at: usize) -> InlineStyle {
        match self.units.get(at) {
            Some(Unit::Text(_, style)) => *style,
            _ => InlineStyle::default(),
        }
    }

    fn store_link(&mut self, link: &str) -> usize {
        self.links
            .iter()
            .position(|value| value == link)
            .unwrap_or_else(|| {
                self.links.push(link.to_owned());
                self.links.len() - 1
            })
    }

    pub fn link_at(&self, at: usize) -> Option<&str> {
        self.inline_at(at).link.map(|id| self.links[id].as_str())
    }

    pub fn link_selection(&self) -> Range<usize> {
        let selection = self.selection();
        if !selection.is_empty() {
            return selection;
        }
        let at = if self.inline_at(self.caret).link.is_some() {
            self.caret
        } else {
            self.caret.saturating_sub(1)
        };
        let Some(link) = self.inline_at(at).link else {
            return selection;
        };
        let start = (0..at)
            .rev()
            .take_while(|index| self.inline_at(*index).link == Some(link))
            .last()
            .unwrap_or(at);
        let end = (at..self.units.len())
            .take_while(|index| self.inline_at(*index).link == Some(link))
            .last()
            .unwrap_or(at)
            + 1;
        start..end
    }

    pub(super) fn set_link(&mut self, range: Range<usize>, url: Option<&str>) -> Option<Change> {
        let link = url.map(|url| self.store_link(url));
        self.update_inline(range, |style| style.link = link)
    }

    fn store_image(&mut self, image: ImageAttachment) -> usize {
        self.images.push(image);
        self.images.len() - 1
    }

    pub fn image(&self, id: usize) -> &ImageAttachment {
        &self.images[id]
    }

    pub fn paragraph_image(&self) -> Option<&ImageAttachment> {
        self.paragraph(self.caret).1.image.map(|id| self.image(id))
    }

    pub(super) fn set_image(&mut self, image: Option<ImageAttachment>) -> Option<Change> {
        self.set_image_at(self.caret, image)
    }

    pub(super) fn set_image_at(
        &mut self,
        at: usize,
        image: Option<ImageAttachment>,
    ) -> Option<Change> {
        let (range, mut style) = self.paragraph(at);
        if style.image.map(|id| self.image(id)) == image.as_ref() {
            return None;
        }
        style.image = image.map(|image| self.store_image(image));
        self.change_blocks(vec![(range.start, style)])
    }

    pub(super) fn move_image(
        &mut self,
        from: usize,
        to: usize,
        image: ImageAttachment,
    ) -> Option<Change> {
        let (source, mut old) = self.paragraph(from);
        let (target, mut new) = self.paragraph(to);
        if source.start == target.start {
            return self.set_image_at(from, Some(image));
        }
        if old.image.is_none() || new.image.is_some() {
            return None;
        }
        old.image = None;
        new.image = Some(self.store_image(image));
        self.change_blocks(vec![(source.start, old), (target.start, new)])
    }

    pub(super) fn replace_matches(
        &mut self,
        ranges: &[Range<usize>],
        text: &str,
    ) -> Option<Change> {
        let region = ranges.first()?.start..ranges.last()?.end;
        let replacement: Vec<_> = text
            .chars()
            .filter(|character| !character.is_control())
            .collect();
        let mut cursor = region.start;
        let mut edited = Vec::new();
        for range in ranges {
            edited.extend_from_slice(&self.units[cursor..range.start]);
            let style = self.inline_at(range.start);
            edited.extend(
                replacement
                    .iter()
                    .map(|character| Unit::Text(*character, style)),
            );
            cursor = range.end;
        }
        Some(self.splice(region, edited))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ColorTarget {
    Text,
    Highlight,
}

impl ColorTarget {
    pub const LEGACY_HIGHLIGHT: RgbColor = RgbColor::from_rgb(0x683b24);

    fn get(self, marks: Marks) -> Option<RgbColor> {
        match self {
            Self::Text => marks.text_color,
            Self::Highlight => marks
                .highlight_color
                .or(marks.highlight.then_some(Self::LEGACY_HIGHLIGHT)),
        }
    }

    pub fn set(self, marks: &mut Marks, color: Option<RgbColor>) {
        match self {
            Self::Text => marks.text_color = color,
            Self::Highlight => {
                marks.highlight = false;
                marks.highlight_color = color;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_colors_apply_and_reset_independently_with_undo() {
        let mut buffer = Buffer::from_title("abc");
        buffer.anchor = 1;
        buffer.caret = 3;
        let text = RgbColor::from_rgb(0x123456);
        let highlight = RgbColor::from_rgb(0xfedcba);
        let _ = buffer.set_mark(Mark::Bold, true).unwrap();
        let _ = buffer.set_color(ColorTarget::Text, Some(text)).unwrap();
        let _ = buffer
            .set_color(ColorTarget::Highlight, Some(highlight))
            .unwrap();
        assert!(buffer.mark_active(Mark::Highlight, Marks::default()));
        assert_eq!(
            buffer.selection_color(ColorTarget::Text, Marks::default()),
            Some(text)
        );
        assert_eq!(buffer.inline_at(0).marks, Marks::default());
        let undo = buffer.set_color(ColorTarget::Highlight, None).unwrap();
        let after = buffer.inline_at(1).marks;
        assert!(after.bold);
        assert_eq!(after.text_color, Some(text));
        assert!(!buffer.mark_active(Mark::Highlight, Marks::default()));
        let _ = undo.revert(&mut buffer);
        assert_eq!(
            buffer.selection_color(ColorTarget::Highlight, Marks::default()),
            Some(highlight)
        );
        let _ = buffer.set_mark(Mark::Highlight, false).unwrap();
        assert!(!buffer.mark_active(Mark::Highlight, Marks::default()));
    }

    fn block_edit_fixture() -> Document {
        Document {
            blocks: vec![
                Block {
                    kind: BlockKind::Heading,
                    spans: vec![Span {
                        text: "🦀 heading".into(),
                        link: None,
                        marks: Marks::default(),
                    }],
                    ..Block::default()
                },
                Block {
                    kind: BlockKind::Bullet,
                    depth: 1,
                    spans: vec![Span {
                        text: "Picture link".into(),
                        link: Some("https://example.org".into()),
                        marks: Marks {
                            bold: true,
                            ..Default::default()
                        },
                    }],
                    image: Some(ImageAttachment {
                        bytes: std::sync::Arc::new(b"\x89PNG\r\n\x1a\n".to_vec()),
                        alt: "A photo".into(),
                        side: crabtime_domain::blog::ImageSide::Left,
                        width_percent: 35,
                    }),
                },
                Block {
                    kind: BlockKind::Code,
                    spans: vec![Span {
                        text: "let x = 1;".into(),
                        link: None,
                        marks: Marks::default(),
                    }],
                    ..Block::default()
                },
            ],
        }
    }

    #[test]
    fn moving_blocks_preserves_styles_media_and_reverse_selection_through_undo() {
        let original = block_edit_fixture();
        let mut buffer = Buffer::from_document(&original);
        let ranges: Vec<_> = buffer.paragraphs().map(|(range, _)| range).collect();
        buffer.anchor = ranges[2].end;
        buffer.caret = ranges[1].start + 1;
        let before = buffer.clone();
        assert_eq!(buffer.block_summary(), (2, true, false));
        let undo = buffer.edit_selection_blocks(BlockEdit::MoveUp).unwrap();
        let moved = buffer.document();
        assert_eq!(
            moved.blocks,
            [
                original.blocks[1].clone(),
                original.blocks[2].clone(),
                original.blocks[0].clone()
            ]
        );
        assert_eq!(buffer.caret, 1);
        assert!(buffer.anchor > buffer.caret);
        assert!(buffer.edit_selection_blocks(BlockEdit::MoveUp).is_none());
        let redo = undo.revert(&mut buffer);
        assert!(buffer == before);
        let _ = redo.revert(&mut buffer);
        assert_eq!(buffer.document(), moved);
        buffer.edit_selection_blocks(BlockEdit::MoveDown).unwrap();
        assert_eq!(buffer.document(), original);
    }

    #[test]
    fn duplicate_and_delete_touch_only_the_selected_blocks() {
        let original = block_edit_fixture();
        let mut buffer = Buffer::from_document(&original);
        let (middle, _) = buffer.paragraphs().nth(1).unwrap();
        let (next, _) = buffer.paragraphs().nth(2).unwrap();
        buffer.anchor = middle.start;
        buffer.caret = next.start; // The block starting at the selection end is excluded.
        assert_eq!(buffer.block_summary(), (1, true, true));
        let undo = buffer.edit_selection_blocks(BlockEdit::Duplicate).unwrap();
        let doubled = buffer.document();
        assert_eq!(doubled.blocks[1], original.blocks[1]);
        assert_eq!(doubled.blocks[2], original.blocks[1]);
        assert_eq!(doubled.blocks[3], original.blocks[2]);
        let redo = undo.revert(&mut buffer);
        assert_eq!(buffer.document(), original);
        let _ = redo.revert(&mut buffer);
        buffer.edit_selection_blocks(BlockEdit::Delete).unwrap();
        assert_eq!(buffer.document(), original);
        buffer.anchor = 0;
        buffer.caret = 0;
        buffer.edit_selection_blocks(BlockEdit::Delete).unwrap();
        assert_eq!(buffer.document().blocks, original.blocks[1..]);
    }

    #[test]
    fn insert_presets_and_markdown_use_existing_formats_without_replacing_content() {
        let original = block_edit_fixture();
        let mut buffer = Buffer::from_document(&original);
        let heading_end = buffer.paragraph(0).0.end;
        buffer.caret = 1;
        buffer.anchor = 1;
        let undo = buffer.insert_block(BlockInsert::Section);
        assert_eq!(buffer.document().blocks[0], original.blocks[0]);
        assert_eq!(buffer.document().blocks[1].kind, BlockKind::Heading);
        assert_eq!(buffer.document().blocks[2].kind, BlockKind::Paragraph);
        assert_eq!(buffer.caret, heading_end + 1);
        let _ = undo.revert(&mut buffer);
        assert_eq!(buffer.document(), original);
        let mut blank = Buffer::default();
        let _ = blank.insert_block(BlockInsert::Callout);
        assert_eq!(blank.document().blocks.len(), 1);
        assert_eq!(blank.document().blocks[0].kind, BlockKind::Quote);
        assert!(blank.document().blocks[0].spans[0].marks.bold);
        assert_eq!(blank.caret, "Note: ".len());
        let mut typed = Buffer::from_title("##");
        typed.caret = 2;
        typed.anchor = 2;
        assert!(typed.apply_markdown_prefix(1).is_none());
        let undo = typed.apply_markdown_prefix(2).unwrap();
        assert_eq!(typed.document().blocks[0].kind, BlockKind::Subheading);
        assert_eq!(typed.caret, 0);
        undo.revert(&mut typed);
        assert_eq!(typed.text(0..2), "##");
    }

    #[test]
    fn moving_an_image_between_paragraphs_is_undoable_and_cannot_replace_another() {
        let mut buffer = Buffer::default();
        buffer
            .replace(
                0..0,
                "First\nSecond",
                Marks::default(),
                InputMode::Body,
                BlockKind::Paragraph,
            )
            .unwrap();
        let mut image = ImageAttachment {
            bytes: std::sync::Arc::default(),
            alt: "Starting image".into(),
            side: crabtime_domain::blog::ImageSide::Right,
            width_percent: 40,
        };
        buffer.set_image_at(0, Some(image.clone())).unwrap();
        let mut other = image.clone();
        other.alt = "Existing image".into();
        buffer.set_image_at(6, Some(other)).unwrap();
        assert!(buffer.move_image(0, 6, image.clone()).is_none());
        buffer.set_image_at(6, None).unwrap();
        let before = buffer.document();
        image.side = crabtime_domain::blog::ImageSide::Free(crabtime_domain::blog::ImagePosition {
            horizontal: 3500,
            vertical: 1300,
        });
        let undo = buffer.move_image(0, 6, image.clone()).unwrap();
        assert!(buffer.document().blocks[0].image.is_none());
        assert_eq!(buffer.document().blocks[1].image.as_ref(), Some(&image));
        let _ = undo.revert(&mut buffer);
        assert_eq!(buffer.document(), before);
    }

    #[test]
    fn enter_splits_at_the_caret_and_joins_with_backspace() {
        let mut b = Buffer::from_title("a🦀b");
        let _ = b.set_kind(BlockKind::Heading);
        b.replace(
            2..2,
            "\n",
            Marks::default(),
            InputMode::Body,
            BlockKind::Paragraph,
        )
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
        b.replace(
            2..3,
            "",
            Marks::default(),
            InputMode::Body,
            BlockKind::Paragraph,
        )
        .unwrap();
        assert_eq!(b.text(0..b.units.len()), "a🦀b");
        assert_eq!(b.document().blocks[0].kind, BlockKind::Heading);
    }

    #[test]
    fn multi_paragraph_formatting_and_paste_preserve_existing_blocks() {
        let mut b = Buffer::default();
        b.replace(
            0..0,
            "one\r\ntwo\rthree",
            Marks::default(),
            InputMode::Body,
            BlockKind::Paragraph,
        )
        .unwrap();
        assert_eq!(b.text(0..b.units.len()), "one\ntwo\nthree");
        b.anchor = 1;
        b.caret = 8;
        let style = b.set_kind(BlockKind::Bullet).unwrap();
        let bold = b.set_mark(Mark::Bold, true).unwrap();
        assert_eq!(b.selection_kind(), Some(BlockKind::Bullet));
        assert!(b.mark_active(Mark::Bold, Marks::default()));
        let doc = b.document();
        assert_eq!(doc.blocks[0].kind, BlockKind::Bullet);
        assert_eq!(doc.blocks[1].kind, BlockKind::Bullet);
        assert_eq!(doc.blocks[2].kind, BlockKind::Paragraph);
        let reread = Buffer::from_document(&Document::decode(&doc.encode().unwrap()).unwrap());
        assert_eq!(reread.document(), doc);
        let redo_bold = bold.revert(&mut b);
        let redo_style = style.revert(&mut b);
        assert_eq!(b.selection_kind(), Some(BlockKind::Paragraph));
        let _ = redo_style.revert(&mut b);
        let _ = redo_bold.revert(&mut b);
        assert_eq!(b.document(), doc);
    }

    #[test]
    fn single_line_paste_replaces_selection_and_respects_the_field_limit() {
        let mut buffer = Buffer::from_title("left right");
        let limit = InputMode::Line(Some((14, "too long")));
        buffer
            .replace(
                5..10,
                "🦀\r\nreef",
                Marks::default(),
                limit,
                BlockKind::Paragraph,
            )
            .unwrap();
        assert_eq!(buffer.text(0..buffer.units.len()), "left 🦀 reef");
        assert_eq!(buffer.selection(), 11..11);
        assert_eq!(buffer.paragraphs().count(), 1);
        assert!(
            buffer
                .replace(0..0, "extra", Marks::default(), limit, BlockKind::Paragraph,)
                .is_err()
        );
    }

    #[test]
    fn long_paste_undo_and_redo_restore_exact_text_and_selection() {
        let mut buffer = Buffer::from_title("Start 🦀 end");
        buffer.anchor = 9;
        buffer.caret = 6;
        let original = buffer.clone();
        let long = ("🚀".repeat(960) + "\n").repeat(125);
        let change = buffer
            .replace(
                buffer.selection(),
                &long,
                Marks::default(),
                InputMode::Body,
                BlockKind::Code,
            )
            .unwrap();
        assert!(buffer.document().encode().unwrap().len() > 64 * 1024);
        let pasted = buffer.clone();
        let redo = change.revert(&mut buffer);
        assert!(buffer == original);
        let _ = redo.revert(&mut buffer);
        assert!(buffer == pasted);
    }

    #[test]
    fn case_insensitive_find_returns_original_scalar_offsets() {
        let buffer = Buffer::from_title("🦀 İ reef REEF");
        assert!(buffer.find("i").is_empty());
        assert_eq!(buffer.find("İ"), vec![2..3]);
        assert_eq!(buffer.find("Reef"), vec![4..8, 9..13]);
    }

    #[test]
    fn replace_all_preserves_styling_and_can_be_undone_as_one_edit() {
        let mut buffer = Buffer::from_title("Red red RED");
        buffer.anchor = 4;
        buffer.caret = 7;
        let _ = buffer.set_mark(Mark::Highlight, true);
        let original = buffer.clone();
        let change = buffer.replace_matches(&buffer.find("red"), "Neon").unwrap();
        assert_eq!(buffer.text(0..buffer.units.len()), "Neon Neon Neon");
        assert!(buffer.inline_at(5).marks.highlight);
        let _ = change.revert(&mut buffer);
        assert!(buffer == original);
    }

    #[test]
    fn linked_nested_paragraph_with_image_survives_editor_round_trip() {
        use crabtime_domain::blog::ImageSide;
        use std::sync::Arc;
        let doc = Document {
            blocks: vec![Block {
                kind: BlockKind::Numbered,
                depth: 2,
                image: Some(ImageAttachment {
                    bytes: Arc::new(b"\x89PNG\r\n\x1a\n".to_vec()),
                    alt: "A crab".into(),
                    side: ImageSide::Left,
                    width_percent: 35,
                }),
                spans: vec![Span {
                    text: "A linked caption".into(),
                    link: Some("https://example.org".into()),
                    marks: Marks::default(),
                }],
            }],
        };
        let doc = Document::decode(&doc.encode().unwrap()).unwrap();
        let mut buffer = Buffer::from_document(&doc);
        let change = buffer.indent(false).unwrap();
        assert_eq!(buffer.document().blocks[0].depth, 1);
        let _ = change.revert(&mut buffer);
        assert_eq!(buffer.link_selection(), 0..16);
        assert_eq!(buffer.document(), doc);
    }

    #[test]
    fn continuing_an_image_paragraph_does_not_continue_the_image() {
        let mut buffer = Buffer::from_title("Beside");
        let _ = buffer.set_kind(BlockKind::Bullet);
        let _ = buffer.indent(true);
        let _ = buffer.set_image(Some(ImageAttachment {
            bytes: b"\x89PNG\r\n\x1a\n".to_vec().into(),
            alt: "Photo".into(),
            side: crabtime_domain::blog::ImageSide::Right,
            width_percent: 40,
        }));
        let end = buffer.units.len();
        let next = buffer.paragraph(end).1.continuation();
        buffer
            .replace(
                end..end,
                "\nUnderneath",
                Marks::default(),
                InputMode::Body,
                next,
            )
            .unwrap();
        let doc = buffer.document();
        assert!(doc.blocks[0].image.is_some());
        assert!(doc.blocks[1].image.is_none());
        assert_eq!(doc.blocks[1].kind, BlockKind::Bullet);
        assert_eq!(doc.blocks[1].depth, 1);
        assert_eq!(doc.blocks[1].spans[0].text, "Underneath");
    }
}
