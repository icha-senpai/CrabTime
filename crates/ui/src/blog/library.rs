use crate::{
    Journal, Route,
    after_dark::{MUTED, PEACH, action, label},
    button,
    cards::{self, Teaser},
    panel,
};
use crabtime_stdb_client::DraftHeader;
use gpui::{Context, Div, FontWeight, Window, div, prelude::*, px, rgb};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    PrivateDraft,
    UnpublishedChanges,
    Live,
}

impl State {
    fn badge(self) -> &'static str {
        match self {
            Self::PrivateDraft => "PRIVATE DRAFT",
            Self::UnpublishedChanges => "UNPUBLISHED CHANGES",
            Self::Live => "LIVE",
        }
    }
}

struct Entry<'a> {
    id: u128,
    teaser: Teaser<'a>,
    state: State,
}

fn title_or_untitled(title: &str) -> &str {
    if title.is_empty() {
        "Untitled draft"
    } else {
        title
    }
}

fn edit_label(current: bool, unsaved: bool, saving: bool) -> &'static str {
    match (current, unsaved, saving) {
        (true, _, true) => "Back to saving draft",
        (true, true, false) => "Resume unsaved edits",
        _ => "Open in Studio ↗",
    }
}

fn entries<'a>(
    drafts: &'a [DraftHeader],
    published: impl IntoIterator<Item = (u128, Teaser<'a>)>,
) -> Vec<Entry<'a>> {
    let mut drafts: HashMap<_, _> = drafts.iter().map(|draft| (draft.id, draft)).collect();
    let live: Vec<_> = published
        .into_iter()
        .map(|(id, mut teaser)| {
            let state = if let Some(draft) = drafts.remove(&id) {
                teaser.title = title_or_untitled(&draft.title);
                if draft.revision != draft.published_revision {
                    // Keep the live preview without pretending it represents
                    // the newer private draft.
                    teaser.metadata = "Live version preview";
                    State::UnpublishedChanges
                } else {
                    State::Live
                }
            } else {
                State::Live
            };
            Entry { id, teaser, state }
        })
        .collect();
    let mut private: Vec<_> = drafts.into_values().collect();
    private.sort_by_cached_key(|draft| (draft.title.to_lowercase(), draft.id));
    private
        .into_iter()
        .enumerate()
        .map(|(track, draft)| Entry {
            id: draft.id,
            state: State::PrivateDraft,
            teaser: Teaser {
                title: title_or_untitled(&draft.title),
                metadata: "Only editors can see this draft",
                excerpt: "",
                track,
            },
        })
        .chain(live)
        .collect()
}

impl Journal {
    fn return_to_studio(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            let field = editor
                .preview
                .as_ref()
                .map_or(&editor.body, |(preview, _)| preview);
            window.focus(&field.read(cx).focus.clone(), cx);
        }
        self.navigate(Route::Studio, cx);
    }

    fn open_library_entry(&mut self, id: u128, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_some_and(|editor| editor.id == id) {
            self.return_to_studio(window, cx);
        } else if self
            .editor
            .as_ref()
            .is_none_or(|editor| editor.can_restart(cx))
        {
            self.open_entry(id, window, cx);
        }
    }

    pub(crate) fn render_library(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let editor = self.editor.as_ref();
        let library = entries(
            self.rows
                .as_ref()
                .map_or(&[], |rows| rows.drafts.as_slice()),
            self.reader.teasers(),
        );
        let total = library.len();
        let switching = editor.is_none_or(|editor| editor.can_restart(cx));
        let unsaved = editor.is_some_and(|editor| editor.form(cx) != editor.saved);
        let saving = editor.is_some_and(|editor| editor.pending.is_some());
        let query = self.library_search.read(cx).text();
        let normalized = query.trim().to_lowercase();
        let shown = library
            .into_iter()
            .filter(|entry| entry.teaser.title.to_lowercase().contains(&normalized))
            .collect::<Vec<_>>();
        let live_count = shown
            .iter()
            .filter(|entry| entry.state != State::PrivateDraft)
            .count();
        let width = f32::from(window.viewport_size().width);

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                panel()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .min_w(px(0.))
                            .child(label("// THE CONTROL ROOM  /  LIBRARY"))
                            .child(
                                div()
                                    .text_size(px(43.))
                                    .line_height(px(50.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("The library."),
                            )
                            .child(
                                div().text_color(rgb(MUTED))
                                    .child("Your drafts and live posts, all in one place."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(button(
                                "library-back",
                                "← Back to Studio",
                                true,
                                cx.listener(|board, _, w, cx| board.return_to_studio(w, cx)),
                            ))
                            .child(action(
                                "library-new",
                                "+ New post",
                                true,
                                switching,
                                cx.listener(Self::new_blog_draft),
                            )),
                    ),
            )
            .child(
                div().flex().items_center().gap_2()
                    .child(div().flex_1().min_w(px(0.)).child(self.library_search.clone()))
                    .child(button(
                        "clear-library", "Clear", !query.is_empty(),
                        cx.listener(|board, _, window, cx| {
                            board.library_search.update(cx, |search, cx| search.clear(window, cx));
                        }),
                    )),
            )
            .when(!switching, |el| {
                el.child(
                    panel().text_sm().text_color(rgb(PEACH))
                        .child("Your current work is still in Studio. Finish saving or discard your edits there before switching posts."),
                )
            })
            .child(label(format!(
                "{} LIVE  /  {} PRIVATE",
                live_count,
                shown.len() - live_count,
            )))
            .when(shown.is_empty(), |el| {
                el.child(panel().text_color(rgb(MUTED)).child(if total == 0 {
                    "No saved posts yet. Start a new post in Studio."
                } else {
                    "No posts match that title."
                }))
            })
            .child(cards::grid(width, shown.into_iter().map(|entry| {
                let id = entry.id;
                let current = editor.is_some_and(|editor| editor.id == id);
                entry.teaser.card(entry.state.badge(), div()
                    .child(action(
                        format!("edit-library-{id:x}"),
                        edit_label(current, unsaved, saving),
                        current && (unsaved || saving),
                        current || switching,
                        cx.listener(move |board, _, w, cx| board.open_library_entry(id, w, cx)),
                    ))
                    .when(entry.state != State::PrivateDraft, |row| row.child(button(
                        format!("live-library-{id:x}"),
                        "View live",
                        true,
                        cx.listener(move |board, _, _, cx| board.navigate(Route::Article(id), cx)),
                    ))))
            })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(id: u128, title: &str, revision: u64, published_revision: u64) -> DraftHeader {
        DraftHeader {
            id,
            title: title.to_owned(),
            revision,
            published_revision,
        }
    }

    #[test]
    fn opening_a_post_does_not_label_it_as_work_in_progress() {
        assert_eq!(edit_label(true, false, false), "Open in Studio ↗");
        assert_eq!(edit_label(true, true, false), "Resume unsaved edits");
        assert_eq!(edit_label(true, true, true), "Back to saving draft");
        assert_eq!(edit_label(false, true, true), "Open in Studio ↗");
    }

    #[test]
    fn library_merges_each_public_post_with_its_draft_once() {
        let drafts = [
            draft(1, "", 1, 0),
            draft(2, "Edited title", 2, 1),
            draft(3, "Published title", 1, 1),
        ];
        let live = Teaser {
            title: "Published title",
            metadata: "1 MIN READ",
            excerpt: "Published text",
            track: 1,
        };
        let library = entries(&drafts, [(2, live), (3, live), (4, live)]);
        assert_eq!(
            library
                .iter()
                .map(|entry| (entry.id, entry.state))
                .collect::<Vec<_>>(),
            [
                (1, State::PrivateDraft),
                (2, State::UnpublishedChanges),
                (3, State::Live),
                (4, State::Live)
            ]
        );
        assert_eq!(library[0].teaser.title, "Untitled draft");
        assert_eq!(library[1].teaser.title, "Edited title");
        assert_eq!(library[1].teaser.metadata, "Live version preview");
        assert_eq!(library[1].teaser.excerpt, "Published text");
    }
}
