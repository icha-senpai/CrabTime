use super::{
    Editor, Form,
    buffer::{Buffer, TextMap, document_chars},
    merge::{Conflict, Prefer, merge_after_write},
};
use crate::{Journal, Route};
use crabtime_domain::blog::Document;
use gpui::{Context, Div, Window, div, prelude::*, rgb};
use std::rc::Rc;

const QUIET_TICKS: u8 = 3;
const MAX_DIRTY_TICKS: u8 = 6;

#[derive(Default)]
pub(super) struct DraftSync {
    previous: Option<(u64, u64)>,
    attempted: Option<(u64, u64)>,
    dirty_ticks: u8,
    quiet_ticks: u8,
    projection: Option<(Rc<Document>, Rc<Document>, TextMap)>,
    blocked: Option<(u64, (u64, u64), Conflict)>,
}

impl DraftSync {
    pub(super) fn conflict_at(&self, revision: u64, generations: (u64, u64)) -> Option<&Conflict> {
        self.blocked
            .as_ref()
            .filter(|(at, edits, _)| *at == revision && *edits == generations)
            .map(|(_, _, conflict)| conflict)
    }

    pub(super) fn pause_autosave(&mut self) {
        self.previous = None;
        self.dirty_ticks = 0;
        self.quiet_ticks = 0;
    }

    fn rebase(&mut self, before: (u64, u64), after: (u64, u64)) {
        self.attempted = None;
        self.projection = None;
        self.blocked = None;
        // Incoming writes must not postpone a local autosave forever. A rebase
        // alone isn't a keystroke and doesn't restart the quiet window.
        if self.previous == Some(before) {
            self.previous = Some(after);
        } else {
            self.previous = None;
            self.quiet_ticks = 0;
        }
    }

    fn observe_quiet(&mut self, generations: (u64, u64)) {
        if self.previous.replace(generations) == Some(generations) {
            self.quiet_ticks = (self.quiet_ticks + 1).min(QUIET_TICKS);
        } else {
            self.quiet_ticks = 0;
        }
    }

    fn should_save(&mut self, generations: (u64, u64)) -> bool {
        if self.attempted == Some(generations) {
            // A rejected or unconfirmed write needs a deliberate retry or a new edit.
            return false;
        }
        self.dirty_ticks += 1;
        self.observe_quiet(generations);
        // At a 64 ms cadence, keep the ~200 ms quiet window, but share
        // sustained typing after ~380 ms instead of waiting for a pause.
        if self.quiet_ticks < QUIET_TICKS && self.dirty_ticks < MAX_DIRTY_TICKS {
            return false;
        }
        self.pause_autosave();
        self.attempted = Some(generations);
        true
    }

    fn positions(&mut self, saved: &Rc<Document>, working: &Rc<Document>) -> Option<&TextMap> {
        if saved == working {
            return None;
        }
        if !self.projection.as_ref().is_some_and(|(before, after, _)| {
            Rc::ptr_eq(before, saved) && Rc::ptr_eq(after, working)
        }) {
            let map = TextMap::new(&document_chars(saved), &document_chars(working));
            self.projection = Some((saved.clone(), working.clone(), map));
        }
        self.projection.as_ref().map(|(_, _, map)| map)
    }
}

impl Editor {
    pub(super) fn generations(&self, cx: &gpui::App) -> (u64, u64) {
        (
            self.title.read(cx).generation(),
            self.body.read(cx).generation(),
        )
    }

    fn input_busy(&self, cx: &gpui::App) -> bool {
        self.inspector.is_some()
            || self.picking_picture
            || matches!(self.ribbon, Some(super::toolbar::Ribbon::Color(_)))
            || self.title.read(cx).input_busy()
            || self.body.read(cx).input_busy()
    }

    fn adopt_merged(
        &mut self,
        revision: u64,
        saved: Form,
        working: &Form,
        cx: &mut Context<Journal>,
    ) {
        let before = self.generations(cx);
        self.title
            .update(cx, |field, cx| field.adopt_title(&working.title, cx));
        self.body
            .update(cx, |field, cx| field.adopt_document(&working.document, cx));
        self.saved = saved;
        self.revision = revision;
        self.unconfirmed = None;
        self.draft_sync.rebase(before, self.generations(cx));
        cx.notify();
    }
}

impl Journal {
    pub(super) fn render_presence(&self, id: u128, revision: u64, cx: &mut Context<Self>) -> Div {
        use crate::{
            after_dark::{MINT, MUTED, PEACH},
            button,
        };
        let can_name = self.connection.live
            && self
                .connection
                .client
                .as_ref()
                .is_some_and(|client| client.editor_names_available());
        let mut peers: Vec<_> = self
            .peer_cursors
            .iter()
            .filter(|peer| peer.cursor.post_id == id)
            .collect();
        peers.sort_by_key(|peer| (peer.name.as_deref(), peer.cursor.connection.to_u128()));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .text_sm()
            .child(format!(
                "Editing with {} {}",
                peers.len(),
                if peers.len() == 1 {
                    "collaborator"
                } else {
                    "collaborators"
                }
            ))
            .children(peers.into_iter().map(|peer| {
                let label = peer_label(peer);
                let aligned = peer.cursor.revision == revision;
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_color(rgb(MUTED))
                    .child(
                        div()
                            .size(gpui::px(7.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(if aligned { MINT } else { PEACH }))
                            .when(aligned, |dot| dot.bg(rgb(MINT))),
                    )
                    .child(label)
            }))
            .when(can_name, |el| {
                if let Some(input) = &self.name_editor {
                    let text = input.read(cx).text();
                    let name = text.trim();
                    el.child(div().min_w_32().child(input.clone()))
                        .child(button(
                            "apply-editor-name",
                            "Apply name",
                            !name.is_empty()
                                && name.chars().count() <= 32
                                && !name.chars().any(char::is_control),
                            cx.listener(|board, _, w, cx| board.finish_editor_name(true, w, cx)),
                        ))
                        .child(button(
                            "cancel-editor-name",
                            "Cancel",
                            true,
                            cx.listener(|board, _, w, cx| board.finish_editor_name(false, w, cx)),
                        ))
                } else {
                    el.child(button(
                        "edit-editor-name",
                        format!("You: {}", self.editor_name),
                        true,
                        cx.listener(|board, _, w, cx| {
                            let input = cx.new(|cx| super::Field::title(&board.editor_name, cx));
                            cx.observe(&input, |_, _, cx| cx.notify()).detach();
                            w.focus(&input.read(cx).focus.clone(), cx);
                            board.name_editor = Some(input);
                            cx.notify();
                        }),
                    ))
                }
            })
    }

    fn finish_editor_name(&mut self, apply: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(input) = self.name_editor.take() {
            if apply {
                self.editor_name = input.read(cx).text().trim().to_owned();
                self.name_sent = false;
            }
            if let Some(editor) = &self.editor {
                window.focus(&editor.body.read(cx).focus.clone(), cx);
            }
            cx.notify();
        }
    }

    pub(super) fn resolve_draft(&mut self, revision: u64, prefer: Prefer, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(row) = self.rows.as_ref().and_then(|rows| {
            rows.open_draft
                .as_ref()
                .filter(|row| row.id == editor.id && row.revision == revision)
        }) else {
            return;
        };
        if !self.connection.live
            || editor.pending.is_some()
            || editor.preview.is_some()
            || editor.input_busy(cx)
            || editor
                .draft_sync
                .conflict_at(revision, editor.generations(cx))
                .is_none()
        {
            return;
        }
        let saved = Form {
            title: row.title.clone(),
            document: Rc::new(Buffer::from_document(&row.document).document()),
        };
        if let Ok(working) = merge_after_write(
            &editor.saved,
            editor.unconfirmed.as_ref(),
            &editor.form(cx),
            &saved,
            Some(prefer),
        ) {
            let dirty = working != saved;
            editor.adopt_merged(revision, saved, &working, cx);
            editor.notice = "Overlapping edits resolved.".into();
            if dirty {
                self.write_blog(false, cx);
            }
        }
    }

    /// Apply incoming changes immediately; only the regular tick sends changes.
    pub(crate) fn sync_draft(&mut self, tick: bool, cx: &mut Context<Self>) {
        if tick
            && self.connection.live
            && let Some(client) = &self.connection.client
        {
            client.repair_draft_watch();
        }
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(rows) = &self.rows else { return };
        let route = self.route.unwrap_or(Route::Studio);
        let in_studio = route == Route::Studio;
        let head = rows.drafts.iter().find(|row| row.id == editor.id);
        let row = rows.open_draft.as_ref().filter(|row| {
            row.id == editor.id && head.is_some_and(|head| head.revision == row.revision)
        });
        if tick && self.connection.live && in_studio && !self.name_sent {
            self.name_sent = self
                .connection
                .client
                .as_ref()
                .is_some_and(|client| client.set_editor_name(self.editor_name.clone()));
        }
        if !matches!(route, Route::Studio | Route::StudioLibrary)
            || !self.connection.live
            || editor.preview.is_some()
        {
            if tick {
                editor.draft_sync.pause_autosave();
                if self.cursor_sent.is_some()
                    && self
                        .connection
                        .client
                        .as_ref()
                        .is_some_and(|client| client.share_cursor(None))
                {
                    self.cursor_sent = None;
                }
            }
            editor
                .body
                .update(cx, |field, cx| field.set_remote_cursors(Vec::new(), cx));
            return;
        }
        let input_busy = editor.input_busy(cx);
        let mut working = editor.form(cx);
        if head.is_none() && editor.revision == 0 && editor.unconfirmed.take().is_some() {
            editor.notice = "The new draft wasn't saved. Your edits are still in Studio.".into();
            cx.notify();
        }
        if let Some(row) = row.filter(|row| {
            row.revision > editor.revision
                || (editor.unconfirmed.is_some() && row.revision == editor.revision)
        }) && editor.pending.is_none()
            && !input_busy
            && !editor
                .draft_sync
                .blocked
                .as_ref()
                .is_some_and(|(revision, generations, _)| {
                    *revision == row.revision && *generations == editor.generations(cx)
                })
        {
            let saved = Form {
                title: row.title.clone(),
                document: Rc::new(Buffer::from_document(&row.document).document()),
            };
            match merge_after_write(
                &editor.saved,
                editor.unconfirmed.as_ref(),
                &working,
                &saved,
                None,
            ) {
                Ok(merged) => {
                    let was_dirty = working != editor.saved;
                    editor.adopt_merged(row.revision, saved, &merged, cx);
                    working = editor.form(cx);
                    editor.notice = if was_dirty {
                        "Merged your edits with the latest saved draft.".into()
                    } else {
                        "Live draft updated by a collaborator.".into()
                    };
                }
                Err(conflict) => {
                    editor.notice.clear();
                    editor.draft_sync.blocked =
                        Some((row.revision, editor.generations(cx), conflict));
                    cx.notify();
                }
            }
        }
        let shared = self
            .connection
            .client
            .as_ref()
            .is_some_and(|client| client.collaboration_available());
        let same_revision = row.is_some_and(|row| row.revision == editor.revision);
        let here = shared && row.is_some_and(|row| editor.revision <= row.revision) && in_studio;
        let aligned = here && same_revision;
        let positions = if aligned && (tick || !self.peer_cursors.is_empty()) {
            editor
                .draft_sync
                .positions(&editor.saved.document, &working.document)
        } else {
            None
        };
        let caret = editor.body.read(cx).caret();
        let share = here.then(|| {
            (
                editor.id,
                editor.revision,
                if aligned {
                    positions.map_or(caret, |map| map.map_back(caret))
                } else {
                    0
                },
            )
        });
        if tick
            && shared
            && self.cursor_sent != share
            && self
                .connection
                .client
                .as_ref()
                .is_some_and(|client| client.share_cursor(share))
        {
            self.cursor_sent = share;
        }
        let peers = if aligned {
            self.peer_cursors
                .iter()
                .filter(|peer| {
                    peer.cursor.post_id == editor.id && peer.cursor.revision == editor.revision
                })
                .filter_map(|peer| {
                    let at = usize::try_from(peer.cursor.caret).ok()?;
                    Some((positions.map_or(at, |map| map.map(at)), peer_label(peer)))
                })
                .collect()
        } else {
            Vec::new()
        };
        editor
            .body
            .update(cx, |field, cx| field.set_remote_cursors(peers, cx));

        if !tick {
            return;
        }
        if !shared || input_busy || editor.unconfirmed.is_some() {
            editor.draft_sync.pause_autosave();
            return;
        }
        if let Some((submitted, _)) = &editor.pending {
            if working != *submitted {
                // Count a pause in edits made after submission, even if the
                // server is still saving. Don't advance the sustained-typing
                // deadline until another write is possible.
                editor.draft_sync.observe_quiet(editor.generations(cx));
            } else {
                editor.draft_sync.pause_autosave();
            }
            return;
        }
        // New post (or an explicit retry) creates the draft. Autosave follows
        // once that draft is confirmed, or when editing a published post.
        let tracked = same_revision
            || (head.is_none()
                && editor.revision == 0
                && rows.published.iter().any(|post| post.id == editor.id));
        if tracked && working != editor.saved {
            let generations = editor.generations(cx);
            if editor.draft_sync.should_save(generations) {
                self.write_blog(false, cx);
            }
        } else {
            editor.draft_sync.pause_autosave();
        }
    }
}

fn peer_label(peer: &crabtime_stdb_client::Peer) -> String {
    let name = peer.name.as_deref().unwrap_or("Editor");
    let fallback = match name {
        "Editor" => "Editor",
        "Browser editor" => "Browser",
        "Desktop editor" => "Desktop",
        _ => return name.to_owned(),
    };
    let connection = peer.cursor.connection.to_hex();
    format!("{fallback} · {}", &connection.as_str()[..4])
}

#[cfg(test)]
mod tests {
    use super::{DraftSync, TextMap};

    #[test]
    fn autosave_bundles_edits_and_does_not_retry_the_same_snapshot() {
        let mut sync = DraftSync::default();
        for _ in 0..3 {
            assert!(!sync.should_save((1, 1)));
        }
        assert!(sync.should_save((1, 1)));
        assert!(!sync.should_save((1, 1)));
    }

    #[test]
    fn sustained_typing_saves_on_the_sixth_tick_of_each_batch() {
        let mut sync = DraftSync::default();
        for edit in 1..=12 {
            assert_eq!(sync.should_save((1, edit)), edit == 6 || edit == 12);
        }
    }

    #[test]
    fn a_pause_during_a_save_still_counts_after_the_acknowledgement() {
        let mut sync = DraftSync::default();
        for _ in 0..4 {
            sync.observe_quiet((1, 2));
        }
        sync.rebase((1, 2), (1, 3));
        assert!(sync.should_save((1, 3)));
    }

    #[test]
    fn uninterrupted_typing_during_a_save_does_not_advance_the_next_deadline() {
        let mut sync = DraftSync::default();
        for edit in 1..=8 {
            sync.observe_quiet((1, edit));
        }
        for edit in 9..=14 {
            assert_eq!(sync.should_save((1, edit)), edit == 14);
        }
    }

    #[test]
    fn autosave_restarts_its_quiet_window_after_an_interaction() {
        let mut sync = DraftSync::default();
        for _ in 0..3 {
            assert!(!sync.should_save((1, 1)));
        }
        sync.pause_autosave();
        for _ in 0..3 {
            assert!(!sync.should_save((1, 1)));
        }
        assert!(sync.should_save((1, 1)));
    }

    #[test]
    fn frequent_remote_rebases_do_not_starve_a_local_autosave() {
        let mut sync = DraftSync::default();
        for generation in 1..4 {
            assert!(!sync.should_save((1, generation)));
            sync.rebase((1, generation), (1, generation + 1));
        }
        assert!(sync.should_save((1, 4)));
    }

    #[test]
    fn peer_caret_is_projected_across_local_unicode_insertions_in_both_directions() {
        let saved: Vec<_> = "ab🦀de".chars().collect();
        let working: Vec<_> = "abXY🦀de".chars().collect();
        let map = TextMap::new(&saved, &working);
        assert_eq!(map.map(1), 1);
        assert_eq!(map.map(4), 6);
        assert_eq!(map.map_back(6), 4);
        assert_eq!(map.map_back(3), 2);
    }

    #[test]
    fn changes_on_both_sides_do_not_move_the_caret_within_an_unchanged_block() {
        let before: Vec<_> = "First\nMiddle 🦀 typed\nLast".chars().collect();
        let after: Vec<_> = "First changed\nMiddle 🦀 typed\nLast changed"
            .chars()
            .collect();
        let map = TextMap::new(&before, &after);
        // Select the emoji and the text after it, ending exactly at the break.
        assert_eq!(map.map(13), 21);
        assert_eq!(map.map(20), 28);
        assert_eq!(map.map_back(21), 13);
        assert_eq!(map.map_back(28), 20);
    }

    #[test]
    fn caret_mapping_handles_empty_blocks_and_falls_back_for_structural_changes() {
        let before: Vec<_> = "a\n\nb".chars().collect();
        let after: Vec<_> = "aa\n\nbb".chars().collect();
        let map = TextMap::new(&before, &after);
        assert_eq!(map.map(2), 3);
        assert_eq!(map.map_back(3), 2);
        let split: Vec<_> = "a\n\n\nb".chars().collect();
        let map = TextMap::new(&before, &split);
        assert_eq!(map.map(4), 5);
        assert_eq!(map.map_back(5), 4);
    }
}
