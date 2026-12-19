//! Shaped text in a paragraph, with an optional rectangle excluded from text flow.
use gpui::{Bounds, Pixels, Point, TextRun, Window, WrappedLine, point, px};
use std::{ops::Range, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

pub(super) const PICTURE_GAP: Pixels = px(10.);
const MIN_COLUMN: Pixels = px(125.);
const TRAILING_SPACE: Pixels = px(10.);

pub(super) struct TextPart {
    pub range: Range<usize>,
    pub shape: WrappedLine,
    pub left: Pixels,
    pub right: Pixels,
    pub top: Pixels,
}

impl TextPart {
    pub fn point(&self, index: usize, line_height: Pixels) -> Point<Pixels> {
        let local = index.clamp(self.range.start, self.range.end) - self.range.start;
        let byte = self
            .shape
            .text
            .char_indices()
            .nth(local)
            .map_or(self.shape.text.len(), |(i, _)| i);
        self.shape
            .position_for_index(byte, line_height)
            .unwrap_or_default()
    }

    pub fn bottom(&self, line_height: Pixels) -> Pixels {
        self.top + self.shape.size(line_height).height
    }

    pub fn hit(&self, position: Point<Pixels>, line_height: Pixels) -> usize {
        if self.range.is_empty() {
            return self.range.start;
        }
        let index = self
            .shape
            .closest_index_for_position(
                point(
                    position.x - self.left,
                    (position.y - self.top).clamp(
                        px(0.),
                        (self.bottom(line_height) - self.top - px(0.1)).max(px(0.)),
                    ),
                ),
                line_height,
            )
            .unwrap_or_else(|edge| edge);
        self.range.start + self.shape.text[..index].chars().count()
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct ParagraphGeometry {
    pub width: Option<Pixels>,
    pub inset: Pixels,
    pub line_height: Pixels,
    pub picture: Option<Bounds<Pixels>>,
}

/// Text above and below the exclusion is shaped as one region each. Where
/// both sides fit readable text, fill each visual row from left to right.
pub(super) fn shape_paragraph(
    text: &str,
    runs: Vec<TextRun>,
    font_size: Pixels,
    real_chars: usize,
    geometry: &ParagraphGeometry,
    w: &mut Window,
) -> Option<(Rc<[TextPart]>, Pixels)> {
    let mut source = Shaper::new(text, runs, font_size, real_chars, w);
    let width = geometry.width.unwrap_or(Pixels::MAX);
    let full = geometry.inset..width;
    let line_height = geometry.line_height;
    let Some(mut picture) = geometry.picture else {
        source.take(full, px(0.), geometry.width.is_some(), None)?;
        return Some((source.parts.into(), px(0.)));
    };

    let mut y = px(0.);
    let rows_above = (picture.top() / line_height).floor() as usize;
    if rows_above > 0 && !text.is_empty() {
        let rows = source.take(full.clone(), y, true, Some(rows_above))?;
        y = line_height * rows;
    }
    // Don't leave empty bands if the paragraph is short or later edited.
    if !source.has_text() {
        picture.origin.y = picture.top().min(y);
    }
    let bottom = picture.bottom() + PICTURE_GAP;
    let columns = picture_columns(picture, geometry.inset, width);
    let beside_rows = ((bottom - y) / line_height).ceil().max(0.) as usize;
    match columns.as_slice() {
        [only] if beside_rows > 0 && (source.has_text() || source.parts.is_empty()) => {
            let rows = source.take(only.clone(), y, true, Some(beside_rows))?;
            y += line_height * rows;
        }
        [left, right] => {
            for _ in 0..beside_rows {
                if !source.has_text() && !source.parts.is_empty() {
                    break;
                }
                source.take(left.clone(), y, true, Some(1))?;
                if source.has_text() {
                    source.take(right.clone(), y, true, Some(1))?;
                }
                y += line_height;
            }
        }
        _ => {}
    }
    if source.has_text() || source.parts.is_empty() {
        source.take(full, y.max(bottom), true, None)?;
    }
    Some((source.parts.into(), picture.top()))
}

fn picture_columns(picture: Bounds<Pixels>, inset: Pixels, width: Pixels) -> Vec<Range<Pixels>> {
    [
        inset..(picture.left() - PICTURE_GAP),
        (picture.right() + PICTURE_GAP + inset)..width,
    ]
    .into_iter()
    .filter(|column| column.end - column.start >= MIN_COLUMN)
    .collect()
}

struct Shaper<'a> {
    text: &'a str,
    runs: Vec<(Range<usize>, TextRun)>,
    font_size: Pixels,
    real_chars: usize,
    byte: usize,
    char_index: usize,
    parts: Vec<TextPart>,
    w: &'a mut Window,
}

impl<'a> Shaper<'a> {
    fn new(
        text: &'a str,
        runs: Vec<TextRun>,
        font_size: Pixels,
        real_chars: usize,
        w: &'a mut Window,
    ) -> Self {
        let runs = runs
            .into_iter()
            .scan(0, |start, run| {
                let range = *start..*start + run.len;
                *start = range.end;
                Some((range, run))
            })
            .collect();
        Self {
            text,
            runs,
            font_size,
            real_chars,
            byte: 0,
            char_index: 0,
            parts: Vec::new(),
            w,
        }
    }

    fn has_text(&self) -> bool {
        self.byte < self.text.len()
    }

    fn shape(
        &mut self,
        end: usize,
        wrap: Option<Pixels>,
        max_rows: Option<usize>,
    ) -> Option<WrappedLine> {
        let first = self
            .runs
            .partition_point(|(range, _)| range.end <= self.byte);
        let runs: Vec<_> = self.runs[first..]
            .iter()
            .take_while(|(range, _)| range.start < end)
            .map(|(range, run)| TextRun {
                len: range.end.min(end) - range.start.max(self.byte),
                ..run.clone()
            })
            .collect();
        self.w
            .text_system()
            .shape_text(
                self.text[self.byte..end].into(),
                self.font_size,
                &runs,
                wrap,
                max_rows,
            )
            .ok()?
            .into_iter()
            .next()
    }

    fn take(
        &mut self,
        column: Range<Pixels>,
        top: Pixels,
        wrap: bool,
        max_rows: Option<usize>,
    ) -> Option<usize> {
        let wrap = wrap.then(|| (column.end - column.start - TRAILING_SPACE).max(px(1.)));
        let rest = &self.text[self.byte..];
        // For alternating columns, don't shape the entire remaining paragraph
        // on every row. Increase lookahead until GPUI finds the next break.
        let mut lookahead = max_rows
            .filter(|rows| *rows == 1)
            .and(wrap)
            .map_or(usize::MAX, |width| {
                (width / self.font_size.max(px(1.))).ceil() as usize * 4 + 32
            });
        let (end, shape) = loop {
            let end = if lookahead < rest.len() {
                self.byte
                    + rest
                        .char_indices()
                        .nth(lookahead)
                        .map_or(rest.len(), |(byte, _)| byte)
            } else {
                self.text.len()
            };
            let shape = self.shape(end, wrap, max_rows.map(|rows| rows.saturating_add(1)))?;
            if let Some(boundary) = max_rows.and_then(|rows| shape.wrap_boundaries().get(rows - 1))
            {
                let next =
                    shape.unwrapped_layout.runs[boundary.run_ix].glyphs[boundary.glyph_ix].index;
                let cut = grapheme_cut(rest, next);
                let end = self.byte + cut;
                break (
                    end,
                    self.shape(end, wrap.filter(|_| max_rows != Some(1)), None)?,
                );
            }
            if end == self.text.len() {
                break (end, shape);
            }
            lookahead = lookahead.saturating_mul(2);
        };
        let rows = shape.wrap_boundaries().len() + 1;
        let from = self.char_index;
        self.char_index += self.text[self.byte..end].chars().count();
        self.byte = end;
        self.parts.push(TextPart {
            range: from.min(self.real_chars)..self.char_index.min(self.real_chars),
            shape,
            left: column.start,
            right: column.end,
            top,
        });
        Some(rows)
    }
}

fn grapheme_cut(rest: &str, at: usize) -> usize {
    let mut graphemes = rest.grapheme_indices(true);
    let first = graphemes.next().map_or(0, |(_, cluster)| cluster.len());
    if at == rest.len() {
        at
    } else {
        graphemes
            .take_while(|(i, _)| *i <= at)
            .last()
            .map_or(first, |(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn exclusion_keeps_both_readable_columns_and_drops_narrow_ones() {
        let photo = Bounds::new(point(px(240.), px(28.)), size(px(180.), px(90.)));
        assert_eq!(
            picture_columns(photo, px(0.), px(640.)),
            [px(0.)..px(230.), px(430.)..px(640.)]
        );
        assert_eq!(
            picture_columns(photo, px(22.), px(520.)),
            [px(22.)..px(230.)]
        );
        let photo = Bounds::new(point(px(95.), px(0.)), size(px(120.), px(90.)));
        assert!(picture_columns(photo, px(0.), px(310.)).is_empty());
    }

    #[test]
    fn wrapping_does_not_split_a_unicode_grapheme() {
        let text = "a🧑‍🚀b";
        assert_eq!(grapheme_cut(text, 5), 1);
        assert_eq!(grapheme_cut(text, text.len() - 1), text.len() - 1);
        assert_eq!(grapheme_cut(&text[1..], 4), "🧑‍🚀".len());
    }
}
