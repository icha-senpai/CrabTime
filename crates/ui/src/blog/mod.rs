mod buffer;
mod field;

use crate::{Board, button, panel};
use buffer::Mark;
use crabtime_domain::blog::{BlockKind, Document};
use crabtime_stdb_client::{BlogDraft, PublishedPost};
use field::{Field, SaveDraft};
use gpui::{App, ClickEvent, Context, Entity, FontWeight, Window, div, prelude::*, rgb};

pub(crate) use field::Field as TextField;
pub(super) use field::{SendNote, bind_keys};

#[derive(Clone, Default, PartialEq, Eq)]
struct Form {
    title: String,
    document: Document,
}

pub(super) struct Editor {
    id: u128,
    revision: u64,
    title: Entity<Field>,
    body: Entity<Field>,
    saved: Form,
    pending: Option<(Form, bool)>,
    notice: String,
}

impl Editor {
    pub(super) fn new(cx: &mut Context<Board>) -> Self {
        Self::from_form(uuid::Uuid::new_v4().as_u128(), 0, Form::default(), cx)
    }

    fn from_form(id: u128, revision: u64, mut form: Form, cx: &mut Context<Board>) -> Self {
        let title = cx.new(|cx| Field::title(&form.title, cx));
        let body = cx.new(|cx| Field::body(&form.document, cx));
        cx.observe(&title, |_, _, cx| cx.notify()).detach();
        cx.observe(&body, |_, _, cx| cx.notify()).detach();
        form.document = body.read(cx).document();
        Self {
            id,
            revision,
            title,
            body,
            saved: form,
            pending: None,
            notice: String::new(),
        }
    }

    fn open(row: &BlogDraft, cx: &mut Context<Board>) -> Result<Self, &'static str> {
        let form = Form {
            title: row.title.clone(),
            document: Document::decode(&row.document)?,
        };
        Ok(Self::from_form(row.id, row.revision, form, cx))
    }

    fn form(&self, cx: &gpui::App) -> Form {
        Form {
            title: self.title.read(cx).text().trim().into(),
            document: self.body.read(cx).document(),
        }
    }

    pub(super) fn finish(&mut self, result: Result<(), String>) {
        if let Some((form, publish)) = self.pending.take() {
            match result {
                Ok(()) => {
                    self.saved = form;
                    self.revision += 1;
                    self.notice = if publish {
                        "Published. Readers now see this version.".into()
                    } else {
                        "Draft saved. The public version is unchanged.".into()
                    };
                }
                Err(error) => self.notice = error,
            }
        }
    }
}

impl Board {
    fn write_blog(&mut self, publish: bool, cx: &mut Context<Self>) {
        let Some(client) = &self.client else { return };
        let Some(editor) = &mut self.editor else {
            return;
        };
        if !self.live
            || !self.rows.as_ref().is_some_and(|rows| rows.blog_admin)
            || editor.pending.is_some()
        {
            return;
        }
        let form = editor.form(cx);
        let result = form.document.encode().and_then(|document| {
            let _ = crabtime_domain::blog::title(&form.title)?;
            if publish && (form.title.is_empty() || !form.document.has_text()) {
                return Err("Give the post a title and some text before publishing");
            }
            Ok(document)
        });
        editor.notice = match result {
            Ok(document) => match client.write_post(
                editor.id,
                editor.revision,
                form.title.clone(),
                document,
                publish,
            ) {
                Ok(()) => {
                    editor.pending = Some((form, publish));
                    "Waiting for the server…".into()
                }
                Err(error) => error,
            },
            Err(error) => error.into(),
        };
        cx.notify();
    }

    fn open_draft(&mut self, id: u128, window: &mut Window, cx: &mut Context<Self>) {
        let row = self
            .rows
            .as_ref()
            .and_then(|rows| rows.drafts.iter().find(|draft| draft.id == id));
        if let Some(row) = row {
            match Editor::open(row, cx) {
                Ok(editor) => {
                    let focus = editor.title.read(cx).focus.clone();
                    window.focus(&focus, cx);
                    self.editor = Some(editor);
                }
                Err(error) => {
                    if let Some(editor) = &mut self.editor {
                        editor.notice = error.into();
                    }
                }
            }
        }
        cx.notify();
    }

    fn new_blog_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = Editor::new(cx);
        let focus = editor.title.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.editor = Some(editor);
        cx.notify();
    }

    fn discard_blog_edits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            if editor.revision == 0 {
                self.new_blog_draft(window, cx);
            } else {
                self.open_draft(editor.id, window, cx);
            }
        }
    }

    fn edit_body(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Field, &mut Window, &mut Context<Field>),
    ) {
        if let Some(editor) = &self.editor {
            let focus = editor.body.read(cx).focus.clone();
            window.focus(&focus, cx);
            editor.body.update(cx, |field, cx| edit(field, window, cx));
        }
    }

    pub(super) fn render_dashboard(
        &self,
        _window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut root = div().flex().flex_col().gap_4();
        let Some(editor) = &self.editor else {
            return root.child("The dashboard is unavailable.");
        };
        let drafts = self
            .rows
            .as_ref()
            .map(|r| r.drafts.as_slice())
            .unwrap_or_default();
        let dirty = editor.form(cx) != editor.saved;
        let switching = !dirty && editor.pending.is_none();
        let enabled = self.live && editor.pending.is_none();
        let body = editor.body.read(cx);
        let kind = body.kind();
        let bold = body.mark_active(Mark::Bold);
        let italic = body.mark_active(Mark::Italic);
        let can_undo = body.can_undo();
        let can_redo = body.can_redo();
        let issue = body.issue.or(editor.title.read(cx).issue);
        let selected = drafts.iter().find(|d| d.id == editor.id);
        let status = if dirty {
            "Unsaved edits"
        } else if selected.is_some_and(|r| r.published_revision == r.revision) {
            "Published"
        } else if selected.is_some_and(|r| r.published_revision > 0) {
            "Published · unpublished draft changes"
        } else if selected.is_some() {
            "Private draft saved"
        } else {
            "New draft"
        };
        root = root.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Writing dashboard"),
                )
                .child(button(
                    "new-post",
                    "New draft",
                    switching,
                    cx.listener(|board, _, w, cx| board.new_blog_draft(w, cx)),
                )),
        );
        let saved_posts = panel()
            .flex()
            .flex_col()
            .gap_2()
            .child("Saved posts")
            .when(drafts.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xa9bbcc))
                        .child("No saved drafts yet."),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(drafts.iter().map(|draft| {
                        let id = draft.id;
                        let label = if draft.title.is_empty() {
                            "Untitled draft".into()
                        } else {
                            draft.title.clone()
                        };
                        button(
                            format!("saved-{id:x}"),
                            label,
                            switching,
                            cx.listener(move |board, _, w, cx| board.open_draft(id, w, cx)),
                        )
                    })),
            );
        let toolbar = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_1()
            .children(
                [
                    ("paragraph", "Text", BlockKind::Paragraph),
                    ("heading", "Heading", BlockKind::Heading),
                    ("bullet", "• List", BlockKind::Bullet),
                    ("quote", "Quote", BlockKind::Quote),
                ]
                .into_iter()
                .map(|(id, label, block)| {
                    tool(
                        id,
                        label,
                        kind == Some(block),
                        true,
                        cx.listener(move |b, _, w, cx| {
                            b.edit_body(w, cx, |field, _, cx| {
                                let next = if field.kind() == Some(block) {
                                    BlockKind::Paragraph
                                } else {
                                    block
                                };
                                field.set_kind(next, cx);
                            });
                        }),
                    )
                }),
            )
            .child(tool(
                "bold",
                "Bold",
                bold,
                true,
                cx.listener(|b, _, w, cx| {
                    b.edit_body(w, cx, |field, _, cx| field.toggle(Mark::Bold, cx));
                }),
            ))
            .child(tool(
                "italic",
                "Italic",
                italic,
                true,
                cx.listener(|b, _, w, cx| {
                    b.edit_body(w, cx, |field, _, cx| field.toggle(Mark::Italic, cx));
                }),
            ))
            .child(tool(
                "clear-format",
                "Clear formatting",
                false,
                true,
                cx.listener(|b, _, w, cx| {
                    b.edit_body(w, cx, |field, _, cx| field.clear_formatting(cx));
                }),
            ))
            .child(tool(
                "undo",
                "Undo",
                false,
                can_undo,
                cx.listener(|b, _, w, cx| {
                    b.edit_body(w, cx, |field, w, cx| field.restore(false, w, cx));
                }),
            ))
            .child(tool(
                "redo",
                "Redo",
                false,
                can_redo,
                cx.listener(|b, _, w, cx| {
                    b.edit_body(w, cx, |field, w, cx| field.restore(true, w, cx));
                }),
            ));
        root.child(saved_posts).child(
            panel()
                .flex()
                .flex_col()
                .gap_3()
                .key_context("CrabTimeDashboard")
                .on_action(cx.listener(|board, _: &SaveDraft, _, cx| board.write_blog(false, cx)))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(div().text_sm().text_color(rgb(0xa9bbcc)).child(status))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(button(
                                    "save-draft",
                                    "Save draft",
                                    enabled && (dirty || selected.is_none()),
                                    cx.listener(|board, _, _, cx| board.write_blog(false, cx)),
                                ))
                                .child(button(
                                    "publish-post",
                                    "Publish",
                                    enabled,
                                    cx.listener(|board, _, _, cx| board.write_blog(true, cx)),
                                ))
                                .child(button(
                                    "discard",
                                    "Discard edits",
                                    dirty && editor.pending.is_none(),
                                    cx.listener(|board, _, w, cx| board.discard_blog_edits(w, cx)),
                                )),
                        ),
                )
                .child(
                    div()
                        .text_2xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(editor.title.clone()),
                )
                .child(toolbar)
                .child(editor.body.clone())
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(0xa9bbcc))
                        .child("Ctrl+B / Ctrl+I format text · Ctrl+S saves a private draft"),
                )
                .when_some(issue, |el, issue| {
                    el.child(div().text_sm().text_color(rgb(0xffd190)).child(issue))
                })
                .when(!editor.notice.is_empty(), |el| {
                    el.child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x91dcca))
                            .child(editor.notice.clone()),
                    )
                }),
        )
    }
}

fn tool(
    id: &'static str,
    label: &'static str,
    active: bool,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(if active { 0x54c3ad } else { 0x3c4e61 }))
        .bg(rgb(if active { 0x1f625a } else { 0x182432 }))
        .text_color(rgb(if enabled { 0xeaf1f8 } else { 0x8391a1 }))
        .text_sm()
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(rgb(if active { 0x277b70 } else { 0x2c4054 })))
                .on_click(click)
        })
        .child(label)
}

#[derive(Default)]
pub(super) struct Reader {
    articles: Vec<(PublishedPost, Option<Entity<Field>>)>,
}

impl Reader {
    pub fn sync(&mut self, posts: &[PublishedPost], cx: &mut Context<Board>) {
        let mut previous: std::collections::HashMap<_, _> = self
            .articles
            .drain(..)
            .map(|article| (article.0.id, article))
            .collect();
        for post in posts {
            if let Some(article) = previous.remove(&post.id).filter(|(row, _)| row == post) {
                // Keep the selection through unrelated subscription updates.
                self.articles.push(article);
                continue;
            }
            let view = Document::decode(&post.document)
                .ok()
                .map(|doc| cx.new(|cx| Field::article(&post.title, &doc, cx)));
            self.articles.push((post.clone(), view));
        }
    }

    pub fn render(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x91dcca))
                            .child("CRABTIME JOURNAL"),
                    )
                    .child(
                        div()
                            .text_3xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Fresh from the tidepool"),
                    )
                    .child(
                        div()
                            .text_color(rgb(0xa9bbcc))
                            .child("Published posts appear here as soon as they go live."),
                    ),
            )
            .when(self.articles.is_empty(), |el| {
                el.child(panel().child("No posts have been published yet."))
            })
            .children(self.articles.iter().map(|(post, article)| {
                panel()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0x91dcca))
                            .child("PUBLISHED POST"),
                    )
                    .child(match article {
                        Some(article) => article.clone().into_any_element(),
                        None => div()
                            .child(post.title.clone())
                            .child(div().child("This post uses an unsupported document format."))
                            .into_any_element(),
                    })
            }))
    }
}
