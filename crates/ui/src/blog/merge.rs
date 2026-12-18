use super::Form;
use crabtime_domain::blog::{Block, Document, Marks, Span};
use std::{ops::Range, rc::Rc};

struct Edit {
    before: Range<usize>,
    after: Vec<Block>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Conflict {
    Title {
        saved: String,
    },
    Block(usize),
    Inline {
        index: usize,
        mine: String,
        saved: String,
    },
    Structure,
    InvalidDocument,
    Unconfirmed,
}

impl Conflict {
    pub(super) fn explanation(&self) -> String {
        match self {
            Self::Title { saved } => {
                format!("Both versions changed the title. Saved title: “{saved}”.")
            }
            Self::Block(index) => format!(
                "Both versions changed block {} (counted from the version you opened or last synced).",
                index + 1
            ),
            Self::Inline { index, .. } => format!(
                "Both versions changed the same content in block {}.",
                index + 1
            ),
            Self::Structure => "Studio couldn't match up the block changes safely.".into(),
            Self::InvalidDocument => {
                "Combining these changes would leave the post without any blocks.".into()
            }
            Self::Unconfirmed => "Studio couldn't tell which overlapping edits reached the journal before the connection dropped.".into(),
        }
    }

    pub(super) fn excerpts(&self) -> Option<(&str, &str)> {
        match self {
            Self::Inline { mine, saved, .. } => Some((mine, saved)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Prefer {
    Mine,
    Saved,
}

/// Reconcile an interrupted write before doing the usual three-way merge.
/// A submitted replacement already present on the server is not a second,
/// independent insertion. If the latest value matches neither version, don't
/// guess whether it incorporated the interrupted change.
pub(super) fn merge_after_write(
    base: &Form,
    submitted: Option<&Form>,
    local: &Form,
    saved: &Form,
    prefer: Option<Prefer>,
) -> Result<Form, Conflict> {
    let Some(sent) = submitted else {
        return merge(base, local, saved, prefer);
    };
    let title = unconfirmed_base(&base.title, &sent.title, &local.title, &saved.title, prefer)
        .ok_or(Conflict::Unconfirmed)?
        .clone();
    let document = if let Some(doc) = unconfirmed_base(
        &base.document,
        &sent.document,
        &local.document,
        &saved.document,
        None,
    ) {
        doc.clone()
    } else if [sent, local, saved]
        .iter()
        .all(|form| form.document.blocks.len() == base.document.blocks.len())
    {
        let blocks = base
            .document
            .blocks
            .iter()
            .enumerate()
            .map(|(index, block)| {
                unconfirmed_base(
                    block,
                    &sent.document.blocks[index],
                    &local.document.blocks[index],
                    &saved.document.blocks[index],
                    prefer,
                )
                .cloned()
                .ok_or(Conflict::Unconfirmed)
            })
            .collect::<Result<_, _>>()?;
        Rc::new(Document { blocks })
    } else {
        unconfirmed_base(
            &base.document,
            &sent.document,
            &local.document,
            &saved.document,
            prefer,
        )
        .ok_or(Conflict::Unconfirmed)?
        .clone()
    };
    merge(&Form { title, document }, local, saved, prefer)
}

fn unconfirmed_base<'a, T: Eq>(
    base: &'a T,
    sent: &T,
    local: &'a T,
    saved: &'a T,
    prefer: Option<Prefer>,
) -> Option<&'a T> {
    if base == sent {
        Some(base)
    } else if saved == sent || saved == base || saved == local {
        Some(saved)
    } else {
        // Put the losing side in the merge base so that only the chosen side's
        // ambiguous change is applied. Other fields still merge independently.
        prefer.map(|choice| match choice {
            Prefer::Mine => saved,
            Prefer::Saved => local,
        })
    }
}

fn choose<'a, T: Eq>(
    base: &T,
    local: &'a T,
    saved: &'a T,
    prefer: Option<Prefer>,
) -> Option<&'a T> {
    if local == base || local == saved {
        Some(saved)
    } else if saved == base {
        Some(local)
    } else {
        prefer.map(|prefer| {
            if matches!(prefer, Prefer::Mine) {
                local
            } else {
                saved
            }
        })
    }
}

/// Three-way snapshot merge. The server still compares revisions when committing
/// the result. A preference is used only after an editor explicitly resolves a conflict.
pub(super) fn merge(
    base: &Form,
    local: &Form,
    saved: &Form,
    prefer: Option<Prefer>,
) -> Result<Form, Conflict> {
    let title = choose(&base.title, &local.title, &saved.title, prefer)
        .ok_or_else(|| Conflict::Title {
            saved: saved.title.clone(),
        })?
        .clone();
    let document =
        if let Some(document) = choose(&base.document, &local.document, &saved.document, None) {
            document.clone()
        } else {
            match merge_blocks(
                &base.document.blocks,
                &local.document.blocks,
                &saved.document.blocks,
                prefer,
            ) {
                Ok(document) => Rc::new(document),
                Err(error) => match prefer {
                    Some(Prefer::Mine) => local.document.clone(),
                    Some(Prefer::Saved) => saved.document.clone(),
                    None => return Err(error),
                },
            }
        };
    Ok(Form { title, document })
}

fn merge_blocks(
    base: &[Block],
    local: &[Block],
    saved: &[Block],
    prefer: Option<Prefer>,
) -> Result<Document, Conflict> {
    let mut combined = edits(base, local)?;
    'saved: for mut remote in edits(base, saved)? {
        let mut index = 0;
        while index < combined.len() {
            let local = &mut combined[index];
            if local.before == remote.before {
                if local.after == remote.after {
                    continue 'saved;
                }
                if local.before.is_empty() {
                    remote.after.append(&mut local.after);
                    *local = remote;
                    continue 'saved;
                }
                if local.before.len() == 1 && local.after.len() == 1 && remote.after.len() == 1 {
                    let at = local.before.start;
                    local.after[0] =
                        merge_block(&base[at], &local.after[0], &remote.after[0], prefer)
                            .ok_or_else(|| Conflict::Inline {
                                index: at,
                                mine: summary(&local.after[0]),
                                saved: summary(&remote.after[0]),
                            })?;
                    continue 'saved;
                }
            }
            if overlaps(&local.before, &remote.before) {
                match prefer {
                    Some(Prefer::Mine) => continue 'saved,
                    Some(Prefer::Saved) => {
                        combined.remove(index);
                        continue;
                    }
                    None => {
                        return Err(Conflict::Block(local.before.start.max(remote.before.start)));
                    }
                }
            }
            index += 1;
        }
        combined.push(remote);
    }
    combined.sort_by_key(|edit| (edit.before.start, edit.before.end));
    let mut blocks = Vec::new();
    let mut index = 0;
    for Edit { before, after } in combined {
        blocks.extend_from_slice(&base[index..before.start]);
        blocks.extend(after);
        index = before.end;
    }
    blocks.extend_from_slice(&base[index..]);
    if blocks.is_empty() {
        return Err(Conflict::InvalidDocument);
    }
    Ok(Document { blocks })
}

fn summary(block: &Block) -> String {
    let mut text = block.spans.iter().flat_map(|span| span.text.chars());
    let mut summary: String = text.by_ref().take(130).collect();
    if text.next().is_some() {
        summary.push('…');
    }
    if let Some(image) = &block.image {
        summary.push_str(&format!(
            " [Image: {}]",
            image.alt.chars().take(60).collect::<String>()
        ));
    }
    if summary.is_empty() {
        "(Empty block)".into()
    } else {
        summary
    }
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start.max(b.start) < a.end.min(b.end)
        || (a.is_empty() && b.start < a.start && a.start < b.end)
        || (b.is_empty() && a.start < b.start && b.start < a.end)
}

fn merge_block(
    base: &Block,
    local: &Block,
    saved: &Block,
    prefer: Option<Prefer>,
) -> Option<Block> {
    let (kind, depth) = *choose(
        &(base.kind, base.depth),
        &(local.kind, local.depth),
        &(saved.kind, saved.depth),
        prefer,
    )?;
    let image = choose(&base.image, &local.image, &saved.image, prefer)?.clone();
    let spans = if let Some(spans) = choose(&base.spans, &local.spans, &saved.spans, None) {
        spans.clone()
    } else {
        merge_inline(&base.spans, &local.spans, &saved.spans)
            .or_else(|| choose(&base.spans, &local.spans, &saved.spans, prefer).cloned())?
    };
    Some(Block {
        kind,
        depth,
        image,
        spans,
    })
}

type Glyph<'a> = (char, Marks, Option<&'a str>);

fn glyphs(spans: &[Span]) -> Vec<Glyph<'_>> {
    spans
        .iter()
        .flat_map(|span| {
            span.text
                .chars()
                .map(|ch| (ch, span.marks, span.link.as_deref()))
        })
        .collect()
}

// One contiguous inline change per snapshot, including marks and links. A
// larger overlapping edit needs review instead of guessing at character intent.
fn inline_change<'a, T: Eq>(base: &[T], edited: &'a [T]) -> (Range<usize>, &'a [T]) {
    let prefix = base.iter().zip(edited).take_while(|(a, b)| a == b).count();
    let suffix = base[prefix..]
        .iter()
        .rev()
        .zip(edited[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (
        prefix..base.len() - suffix,
        &edited[prefix..edited.len() - suffix],
    )
}

fn merge_inline(base: &[Span], local: &[Span], saved: &[Span]) -> Option<Vec<Span>> {
    let (base, local, saved) = (glyphs(base), glyphs(local), glyphs(saved));
    let a = inline_change(&base, &saved);
    let b = inline_change(&base, &local);
    if overlaps(&a.0, &b.0) {
        return None;
    }
    // Stable sort keeps saved insertions first at a shared caret.
    let mut edits = [a, b];
    edits.sort_by_key(|(range, _)| (range.start, range.end));
    let mut spans: Vec<Span> = Vec::new();
    let mut index = 0;
    for (before, after) in edits.into_iter().chain([(base.len()..base.len(), &[][..])]) {
        for &(ch, marks, link) in base[index..before.start].iter().chain(after) {
            match spans.last_mut() {
                Some(span) if span.marks == marks && span.link.as_deref() == link => {
                    span.text.push(ch)
                }
                _ => spans.push(Span {
                    text: ch.into(),
                    link: link.map(str::to_owned),
                    marks,
                }),
            }
        }
        index = before.end;
    }
    Some(spans)
}

fn edits(base: &[Block], target: &[Block]) -> Result<Vec<Edit>, Conflict> {
    // Blocks have no persisted IDs. Use minimum edit distance and reject a tie
    // rather than guess which of two identical blocks changed. Bound work on the
    // UI thread; the single-writer fast paths above don't need the alignment.
    let width = target.len() + 1;
    let cells = (base.len() + 1).saturating_mul(width);
    if cells > 1_000_000 {
        return Err(Conflict::Structure);
    }
    let mut cost = vec![0u32; cells];
    let mut steps = vec![0u8; cells];
    const DIAGONAL: u8 = 1;
    const DELETE: u8 = 2;
    const INSERT: u8 = 4;
    for i in (0..=base.len()).rev() {
        for j in (0..=target.len()).rev() {
            if i == base.len() && j == target.len() {
                continue;
            }
            let k = i * width + j;
            let candidates = [
                (i < base.len() && j < target.len())
                    .then(|| cost[k + width + 1] + u32::from(base[i] != target[j])),
                (i < base.len()).then(|| cost[k + width] + 1),
                (j < target.len()).then(|| cost[k + 1] + 1),
            ];
            let best = candidates.iter().flatten().copied().min().unwrap();
            cost[k] = best;
            for (flag, candidate) in [DIAGONAL, DELETE, INSERT].into_iter().zip(candidates) {
                if candidate == Some(best) {
                    steps[k] |= flag;
                }
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut result = Vec::new();
    while i < base.len() || j < target.len() {
        match steps[i * width + j] {
            DIAGONAL => {
                if base[i] != target[j] {
                    result.push(Edit {
                        before: i..i + 1,
                        after: vec![target[j].clone()],
                    });
                }
                i += 1;
                j += 1;
            }
            DELETE => {
                let start = i;
                while steps[i * width + j] == DELETE {
                    i += 1;
                }
                result.push(Edit {
                    before: start..i,
                    after: Vec::new(),
                });
            }
            INSERT => {
                let start = j;
                while steps[i * width + j] == INSERT {
                    j += 1;
                }
                result.push(Edit {
                    before: i..i,
                    after: target[start..j].to_vec(),
                });
            }
            _ => return Err(Conflict::Structure),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabtime_domain::blog::{ImageAttachment, ImageSide};
    use std::sync::Arc;

    fn form(lines: &[&str]) -> Form {
        Form {
            title: "Test post".into(),
            document: Rc::new(Document {
                blocks: lines
                    .iter()
                    .map(|line| Block {
                        spans: vec![Span {
                            text: (*line).into(),
                            link: None,
                            marks: Marks::default(),
                        }],
                        ..Block::default()
                    })
                    .collect(),
            }),
        }
    }

    fn text(form: &Form, index: usize) -> String {
        form.document.blocks[index]
            .spans
            .iter()
            .map(|span| span.text.as_str())
            .collect()
    }

    #[test]
    fn six_editors_extend_one_shared_snapshot_without_losing_other_blocks() {
        let base = form(&["One", "Two", "Three", "Four", "Five", "Six"]);
        let mut saved = base.clone();
        for index in 0..6 {
            let mut local = base.clone();
            Rc::make_mut(&mut local.document).blocks[index].spans[0]
                .text
                .push_str(" edited");
            saved = merge(&base, &local, &saved, None).unwrap();
        }
        assert!(
            saved
                .document
                .blocks
                .iter()
                .all(|block| block.spans[0].text.ends_with(" edited"))
        );
    }

    #[test]
    fn reconnect_adds_only_the_tail_of_a_write_already_saved_by_the_server() {
        let base = form(&["Section 1", "Section 2", "Section 3"]);
        let sent = form(&["Section 1 Aa Ab Ac Ad", "Section 2", "Section 3"]);
        let local = form(&[
            "Section 1 Aa Ab Ac Ad Ae Af",
            "Section 2",
            "Section 3 later",
        ]);
        for saved in [
            form(&["Section 1 Aa Ab Ac Ad", "Section 2 peer edit", "Section 3"]),
            form(&["Section 1", "Section 2 peer edit", "Section 3"]),
        ] {
            let merged = merge_after_write(&base, Some(&sent), &local, &saved, None).unwrap();
            assert_eq!(text(&merged, 0), "Section 1 Aa Ab Ac Ad Ae Af");
            assert_eq!(text(&merged, 1), "Section 2 peer edit");
            assert_eq!(text(&merged, 2), "Section 3 later");
        }
    }

    #[test]
    fn reconnect_does_not_guess_when_the_saved_block_matches_neither_version() {
        let base = form(&["Start", "Second", "Third"]);
        let sent = form(&["Start sent", "Second", "Third"]);
        let local = form(&["Start sent and typed", "Second local edit", "Third"]);
        let saved = form(&["Start sent plus other edits", "Second", "Third remote edit"]);
        assert!(matches!(
            merge_after_write(&base, Some(&sent), &local, &saved, None),
            Err(Conflict::Unconfirmed)
        ));
        let merged =
            merge_after_write(&base, Some(&sent), &local, &saved, Some(Prefer::Saved)).unwrap();
        assert_eq!(text(&merged, 0), "Start sent plus other edits");
        assert_eq!(text(&merged, 1), "Second local edit");
        assert_eq!(text(&merged, 2), "Third remote edit");
    }

    #[test]
    fn edits_to_same_paragraph_keep_unicode_links_and_marks() {
        let base = form(&["Crab 🦀 patrol"]);
        let mut local = form(&["Night"]);
        let spans = &mut Rc::make_mut(&mut local.document).blocks[0].spans;
        spans[0].marks.bold = true;
        spans.push(Span {
            text: " 🦀 patrol".into(),
            marks: Marks::default(),
            link: None,
        });
        let mut saved = form(&["Crab 🦀 "]);
        Rc::make_mut(&mut saved.document).blocks[0]
            .spans
            .push(Span {
                text: "shift".into(),
                marks: Marks::default(),
                link: Some("https://example.org".into()),
            });
        let merged = merge(&base, &local, &saved, None).unwrap();
        assert_eq!(text(&merged, 0), "Night 🦀 shift");
        assert!(merged.document.blocks[0].spans[0].marks.bold);
        assert_eq!(
            merged.document.blocks[0].spans[2].link.as_deref(),
            Some("https://example.org")
        );
    }

    #[test]
    fn concurrent_insertions_at_one_caret_keep_saved_then_local_text() {
        let result = merge(
            &form(&["[]"]),
            &form(&["[mine]"]),
            &form(&["[theirs]"]),
            None,
        )
        .unwrap();
        assert_eq!(text(&result, 0), "[theirsmine]");
    }

    #[test]
    fn moving_a_picture_between_blocks_merges_with_text_in_both() {
        let mut base = form(&["Cover", "Body"]);
        Rc::make_mut(&mut base.document).blocks[0].image = Some(ImageAttachment {
            bytes: Arc::new(b"\x89PNG\r\n\x1a\n".to_vec()),
            side: ImageSide::Left,
            alt: "A crab".into(),
            width_percent: 40,
        });
        let mut local = base.clone();
        let blocks = &mut Rc::make_mut(&mut local.document).blocks;
        blocks[1].image = blocks[0].image.take();
        let mut saved = base.clone();
        let blocks = &mut Rc::make_mut(&mut saved.document).blocks;
        blocks[0].spans[0].text.push_str(" caption");
        blocks[1].spans[0].text.push_str(" copy");
        let merged = merge(&base, &local, &saved, None).unwrap();
        assert!(merged.document.blocks[0].image.is_none());
        assert_eq!(
            merged.document.blocks[1].image,
            base.document.blocks[0].image
        );
        assert_eq!(text(&merged, 0), "Cover caption");
        assert_eq!(text(&merged, 1), "Body copy");
    }

    #[test]
    fn resolving_an_overlap_keeps_other_edits_in_the_same_document() {
        let base = form(&["Before", "Middle", "After"]);
        let local = form(&["Mine before", "Red", "After"]);
        let saved = form(&["Before", "Blue", "Saved after"]);
        assert!(matches!(
            merge(&base, &local, &saved, None),
            Err(Conflict::Inline { index: 1, .. })
        ));
        for (prefer, middle) in [(Prefer::Mine, "Red"), (Prefer::Saved, "Blue")] {
            let merged = merge(&base, &local, &saved, Some(prefer)).unwrap();
            assert_eq!(text(&merged, 0), "Mine before");
            assert_eq!(text(&merged, 1), middle);
            assert_eq!(text(&merged, 2), "Saved after");
        }
    }

    #[test]
    fn ambiguous_deletion_of_repeated_blocks_is_not_guessed() {
        assert!(matches!(
            merge(
                &form(&["Same", "Same"]),
                &form(&["Same"]),
                &form(&["Changed", "Same"]),
                None,
            ),
            Err(Conflict::Structure)
        ));
    }
}
