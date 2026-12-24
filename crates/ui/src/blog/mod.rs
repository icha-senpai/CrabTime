mod collaboration;
mod colors;
mod library;
mod merge;
mod toolbar;

use crate::{
    Journal, Route,
    after_dark::{EDGE, INSET, MINT, MUTED, PEACH, action, label},
    button,
    lab::verification::Region,
    panel,
};
use crabtime_domain::blog::{
    BlockKind, Document, DraftPatch, ImageAttachment, ImageSide, https_link, image_type,
};
use crabtime_stdb_client::{BlogWriteError, Draft, PublishedPost};
use crabtime_studio::field;
use field::{CloseMenu, Field, FindInDraft, FindNext, FindPrevious, OpenInsertBlocks, SaveDraft};
use gpui::{ClickEvent, Context, Entity, FontWeight, Window, div, prelude::*, px, rgb};
use std::{ops::Range, rc::Rc, sync::Arc};
use toolbar::{PanelKind, Ribbon};

mod buffer {
    pub(super) use crabtime_studio::{
        BlockEdit, BlockInsert, Buffer, ColorTarget, Mark, TextMap, document_chars,
    };
}

pub(crate) use field::Field as TextField;
pub(super) use field::{SendNote, bind_keys};

#[derive(Clone, Default, PartialEq, Eq)]
struct Form {
    title: String,
    document: Rc<Document>,
}

impl Form {
    fn content_check(&self) -> Result<(), &'static str> {
        if crabtime_domain::blog::title(&self.title)?.is_empty() || !self.document.has_content() {
            return Err("Give the post a title and some content before publishing");
        }
        Ok(())
    }

    fn publication_check(&self, reviewed: &Form) -> Result<(), &'static str> {
        if self != reviewed {
            return Err("The draft changed. Reopen Preview before publishing.");
        }
        self.content_check()
    }
}

struct FindPanel {
    query: Entity<Field>,
    replacement: Entity<Field>,
}

enum Inspector {
    Link {
        range: Range<usize>,
        generation: u64,
        input: Entity<Field>,
    },
    Alt {
        caret: usize,
        generation: u64,
        input: Entity<Field>,
    },
}

fn next_match(ranges: &[Range<usize>], selection: Range<usize>, backwards: bool) -> Option<usize> {
    if ranges.is_empty() {
        return None;
    }
    if backwards {
        let before = ranges.partition_point(|range| range.end <= selection.start);
        Some(before.checked_sub(1).unwrap_or(ranges.len() - 1))
    } else {
        let after = ranges.partition_point(|range| range.start < selection.end);
        Some(if after < ranges.len() { after } else { 0 })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteKind {
    Snapshot,
    Patch,
    Publish,
}

pub(super) struct Editor {
    id: u128,
    revision: u64,
    title: Entity<Field>,
    body: Entity<Field>,
    saved: Form,
    pending: Option<(Form, WriteKind)>,
    unconfirmed: Option<Form>,
    preview: Option<(Entity<Field>, Form)>,
    find: Option<FindPanel>,
    outline: bool,
    ribbon: Option<Ribbon>,
    inspector: Option<Inspector>,
    picking_picture: bool,
    picture_issue: Option<&'static str>,
    notice: String,
    draft_sync: collaboration::DraftSync,
}

impl Editor {
    pub(super) fn new(cx: &mut Context<Journal>) -> Self {
        Self::from_form(uuid::Uuid::new_v4().as_u128(), 0, Form::default(), cx)
    }

    fn from_form(id: u128, revision: u64, mut form: Form, cx: &mut Context<Journal>) -> Self {
        let title = cx.new(|cx| Field::title(&form.title, cx));
        let body = cx.new(|cx| Field::body(&form.document, cx));
        cx.observe(&title, |_, _, cx| cx.notify()).detach();
        cx.observe(&body, |_, _, cx| cx.notify()).detach();
        form.document = body.read(cx).summary().document.clone();
        Self {
            id,
            revision,
            title,
            body,
            saved: form,
            pending: None,
            unconfirmed: None,
            preview: None,
            find: None,
            outline: false,
            ribbon: None,
            inspector: None,
            picking_picture: false,
            picture_issue: None,
            notice: String::new(),
            draft_sync: collaboration::DraftSync::default(),
        }
    }

    fn open(row: &Draft, cx: &mut Context<Journal>) -> Self {
        let form = Form {
            title: row.title.clone(),
            document: Rc::new(row.document.clone()),
        };
        Self::from_form(row.id, row.revision, form, cx)
    }

    fn open_published(
        row: &PublishedPost,
        cx: &mut Context<Journal>,
    ) -> Result<Self, &'static str> {
        let form = Form {
            title: row.title.clone(),
            document: Rc::new(Document::decode(&row.document)?),
        };
        Ok(Self::from_form(row.id, 0, form, cx))
    }

    fn form(&self, cx: &gpui::App) -> Form {
        Form {
            title: self.title.read(cx).text().trim().into(),
            document: self.body.read(cx).summary().document.clone(),
        }
    }

    pub(crate) fn can_restart(&self, cx: &gpui::App) -> bool {
        self.pending.is_none()
            && self.unconfirmed.is_none()
            && self.inspector.is_none()
            && !self.picking_picture
            && !self.title.read(cx).input_busy()
            && !self.body.read(cx).input_busy()
            && self.form(cx) == self.saved
    }

    pub(super) fn finish(&mut self, result: Result<(), BlogWriteError>) {
        if let Some((form, kind)) = self.pending.take() {
            match result {
                Ok(()) => {
                    let created = self.revision == 0 && kind == WriteKind::Snapshot;
                    self.saved = form;
                    if kind != WriteKind::Patch {
                        self.revision += 1;
                    }
                    // A patch can skip revisions. Keep the submitted form as
                    // the base for any further typing; sync_draft adopts the
                    // authoritative row delivered with this acknowledgment.
                    if kind == WriteKind::Publish {
                        self.preview = None;
                    }
                    self.notice = if kind == WriteKind::Publish {
                        "Published. Readers now see this version.".into()
                    } else if created {
                        "This draft is available to editors in Library.".into()
                    } else {
                        "Draft saved. The public version is unchanged.".into()
                    };
                }
                Err(BlogWriteError::Unconfirmed) => {
                    self.unconfirmed = Some(form);
                    self.notice = "Save not confirmed. Studio will compare it with the journal before saving again.".into();
                }
                Err(BlogWriteError::Rejected(error)) => {
                    self.notice = if error.contains("Invalid blog document")
                        && form.document.blocks.iter().any(|block| {
                            block
                                .image
                                .as_ref()
                                .is_some_and(|image| matches!(image.side, ImageSide::Free(_)))
                        }) {
                        "The journal needs the updated module to save custom image placements. Your edits are still here.".into()
                    } else {
                        error
                    };
                }
            }
        }
    }
}

impl Journal {
    fn write_blog(&mut self, publish: bool, cx: &mut Context<Self>) {
        let Some(client) = &self.connection.client else {
            return;
        };
        let Some(editor) = &mut self.editor else {
            return;
        };
        if !self.connection.live
            || !self.rows.as_ref().is_some_and(|rows| rows.blog_admin)
            || self.rows.as_ref().is_some_and(|rows| {
                rows.drafts
                    .iter()
                    .any(|row| row.id == editor.id && row.revision != editor.revision)
            })
            || editor.pending.is_some()
            || editor.unconfirmed.is_some()
            || (publish && editor.preview.is_none())
        {
            return;
        }
        let form = editor.form(cx);
        let patch = (!publish && editor.revision > 0 && client.draft_patches_available())
            .then(|| {
                DraftPatch::between(
                    &editor.saved.title,
                    &editor.saved.document,
                    &form.title,
                    &form.document,
                )
            })
            .flatten();
        let kind = if publish {
            WriteKind::Publish
        } else if patch.is_some() {
            WriteKind::Patch
        } else {
            WriteKind::Snapshot
        };
        let result = (|| -> Result<(), String> {
            if publish {
                let (_, reviewed) = editor.preview.as_ref().ok_or("Open Preview first")?;
                form.publication_check(reviewed)?;
            } else {
                crabtime_domain::blog::title(&form.title)?;
            }
            if let Some(patch) = patch {
                client.patch_draft(editor.id, editor.revision, patch.encode()?)
            } else {
                client.write_post(
                    editor.id,
                    editor.revision,
                    form.title.clone(),
                    form.document.encode()?,
                    publish,
                )
            }
        })();
        editor.notice = match result {
            Ok(()) => {
                editor.pending = Some((form, kind));
                editor.draft_sync.pause_autosave();
                "Waiting for the server…".into()
            }
            Err(error) => error,
        };
        cx.notify();
    }

    fn open_entry(&mut self, id: u128, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(rows) = &self.rows {
            let opened = if let Some(header) = rows.drafts.iter().find(|draft| draft.id == id) {
                let Some(client) = &self.connection.client else {
                    return;
                };
                client.watch_draft(Some(id));
                if let Some(draft) = client.cached_draft(header) {
                    Some(Ok(Editor::open(&draft, cx)))
                } else {
                    self.opening_draft = Some(id);
                    self.editor = None;
                    self.navigate(Route::Studio, cx);
                    cx.notify();
                    return;
                }
            } else {
                rows.published
                    .iter()
                    .find(|post| post.id == id)
                    .map(|post| Editor::open_published(post, cx))
            };
            match opened {
                Some(Ok(editor)) => {
                    if let Some(client) = &self.connection.client {
                        client.watch_draft(Some(id));
                    }
                    let focus = editor.title.read(cx).focus.clone();
                    window.focus(&focus, cx);
                    self.opening_draft = None;
                    self.editor = Some(editor);
                    self.navigate(Route::Studio, cx);
                }
                Some(Err(error)) => {
                    if let Some(editor) = &mut self.editor {
                        editor.notice = error.into();
                    } else {
                        self.notice = error.into();
                    }
                }
                None => {}
            }
        }
        cx.notify();
    }

    pub(super) fn finish_opening_draft(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.opening_draft else { return };
        let Some(draft) = self
            .rows
            .as_ref()
            .and_then(|rows| rows.open_draft.as_ref())
            .filter(|draft| draft.id == id)
        else {
            return;
        };
        self.editor = Some(Editor::open(draft, cx));
        self.opening_draft = None;
        self.focus_opened_draft = true;
    }

    pub(super) fn focus_draft_title(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            window.focus(&editor.title.read(cx).focus.clone(), cx);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn journal_controls(
        &self,
        route: Route,
        admin: bool,
        w: &Window,
        cx: &Context<Self>,
    ) {
        let frame = crate::lab::access::Frame::<Self>::default();
        frame
            .status
            .replace(format!("{route:?} · {}", self.connection.status));
        if self.inspection_report.is_some() {
            frame.add("Back to Studio", None, true, |j, _, cx| {
                j.inspection_report = None;
                cx.notify();
            });
        } else {
            for (label, destination) in [
                ("Home", Route::Home),
                ("Archive", Route::Archive),
                ("Lab", Route::Lab),
                ("Studio", Route::Studio),
                ("Library", Route::StudioLibrary),
            ] {
                if admin || !matches!(destination, Route::Studio | Route::StudioLibrary) {
                    frame.add(label, None, true, move |j, _, cx| {
                        j.navigate(destination, cx)
                    });
                }
            }
            if let Some(rows) = &self.rows {
                if matches!(route, Route::Home | Route::Archive) {
                    for article in &rows.published {
                        let id = article.id;
                        frame.add(&article.title, None, true, move |j, _, cx| {
                            j.navigate(Route::Article(id), cx)
                        });
                    }
                }
                if admin && matches!(route, Route::Studio | Route::StudioLibrary) {
                    let switching = self.editor.as_ref().is_none_or(|e| e.can_restart(cx));
                    frame.add("New post", None, switching, |j, w, cx| {
                        j.new_blog_draft(&ClickEvent::default(), w, cx)
                    });
                    if route == Route::StudioLibrary {
                        for draft in &rows.drafts {
                            let id = draft.id;
                            frame.add(
                                &format!("Edit {}", draft.title),
                                None,
                                switching,
                                move |j, w, cx| {
                                    if j.editor.as_ref().is_none_or(|e| e.can_restart(cx)) {
                                        j.open_entry(id, w, cx);
                                    }
                                },
                            );
                        }
                    } else if let Some(editor) = &self.editor {
                        for (name, field) in
                            [("Title", &editor.title), ("Article body", &editor.body)]
                        {
                            let focus = field.read(cx).focus.clone();
                            frame.add(name, Some(field.read(cx).text()), true, move |_, w, cx| {
                                w.focus(&focus, cx)
                            });
                        }
                    }
                }
            }
        }
        frame.finish(w, cx);
    }

    fn new_blog_draft(&mut self, click: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        if click.click_count() > 1
            || self
                .editor
                .as_ref()
                .is_some_and(|editor| !editor.can_restart(cx))
        {
            return;
        }
        let editor = Editor::new(cx);
        if let Some(client) = &self.connection.client {
            client.watch_draft(Some(editor.id));
        }
        let focus = editor.title.read(cx).focus.clone();
        window.focus(&focus, cx);
        self.opening_draft = None;
        self.editor = Some(editor);
        self.navigate(Route::Studio, cx);
        self.write_blog(false, cx);
        cx.notify();
    }

    fn discard_blog_edits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &self.editor {
            if self.rows.as_ref().is_some_and(|rows| {
                rows.drafts.iter().any(|row| row.id == editor.id)
                    || rows.published.iter().any(|row| row.id == editor.id)
            }) {
                self.open_entry(editor.id, window, cx);
            } else {
                if let Some(client) = &self.connection.client {
                    client.watch_draft(None);
                }
                self.editor = None;
                cx.notify();
            }
        }
    }

    fn preview_blog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            if editor.preview.take().is_some() {
                let focus = editor.body.read(cx).focus.clone();
                window.focus(&focus, cx);
            } else {
                let form = editor.form(cx);
                let title = if form.title.is_empty() {
                    "Untitled post"
                } else {
                    &form.title
                };
                let preview = cx.new(|cx| Field::article(title, &form.document, cx));
                editor.preview = Some((preview, form));
            }
            cx.notify();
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

    fn open_inspector(&mut self, link: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let body = editor.body.read(cx);
        let generation = body.generation();
        if link {
            let (range, url) = body.link_selection();
            if range.is_empty() {
                editor.notice = "Select text to turn it into a link.".into();
                cx.notify();
                return;
            }
            let url = url.unwrap_or_default().to_owned();
            let input = cx.new(|cx| Field::input(&url, "https://…", cx));
            window.focus(&input.read(cx).focus.clone(), cx);
            editor.inspector = Some(Inspector::Link {
                range,
                generation,
                input,
            });
        } else if let Some(image) = body.paragraph_image() {
            let caret = body.caret();
            let alt = image.alt.clone();
            let input = cx.new(|cx| Field::input(&alt, "Describe the image…", cx));
            window.focus(&input.read(cx).focus.clone(), cx);
            editor.inspector = Some(Inspector::Alt {
                caret,
                generation,
                input,
            });
        }
        cx.notify();
    }

    fn commit_inspector(&mut self, remove_link: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(inspector) = editor.inspector.take() else {
            return;
        };
        let generation = match &inspector {
            Inspector::Link { generation, .. } | Inspector::Alt { generation, .. } => *generation,
        };
        if editor.body.read(cx).generation() != generation {
            editor.notice = "The post changed. Open the link or image controls again.".into();
            cx.notify();
            return;
        }
        let error = match &inspector {
            Inspector::Link { range, input, .. } => {
                let url = input.read(cx).text();
                if remove_link || https_link(url.trim()) {
                    editor.body.update(cx, |field, cx| {
                        field.set_link(range.clone(), (!remove_link).then_some(url.trim()), cx)
                    });
                    None
                } else {
                    Some("Enter an HTTPS URL without credentials.")
                }
            }
            Inspector::Alt { caret, input, .. } => {
                let alt = input.read(cx).text().trim().to_owned();
                if alt.is_empty() {
                    Some("Describe the image before applying.")
                } else {
                    editor.body.update(cx, |field, cx| {
                        field.reveal_range(*caret..*caret, window, cx);
                        if let Some(mut image) = field.paragraph_image().cloned() {
                            image.alt = alt;
                            field.set_image(Some(image), cx);
                        }
                    });
                    None
                }
            }
        };
        if let Some(error) = error {
            editor.inspector = Some(inspector);
            editor.notice = error.into();
        } else {
            editor.notice.clear();
            window.focus(&editor.body.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    fn choose_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crabtime_domain::blog::MAX_IMAGE_BYTES as MAX_BYTES;
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.picking_picture {
            return;
        }
        let field = editor.body.clone();
        let caret = field.read(cx).caret();
        let generation = field.read(cx).generation();
        editor.picking_picture = true;
        editor.picture_issue = None;
        cx.notify();
        let picker = if let Some(picker) = self.picture_picker {
            picker(MAX_BYTES, cx)
        } else {
            let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Embed a PNG, JPEG or WebP".into()),
            });
            let executor = cx.background_executor().clone();
            cx.spawn(async move |_, _| {
                let paths = paths
                    .await
                    .map_err(|_| "Could not open the file picker.")?
                    .map_err(|_| "Could not open the file picker.")?;
                let Some(path) = paths.into_iter().flatten().next() else {
                    return Ok(None);
                };
                executor
                    .spawn(async move {
                        use std::io::Read as _;
                        let file =
                            std::fs::File::open(path).map_err(|_| "Could not read that image.")?;
                        let mut bytes = Vec::new();
                        file.take(u64::from(MAX_BYTES) + 1)
                            .read_to_end(&mut bytes)
                            .map_err(|_| "Could not read that image.")?;
                        Ok(Some(bytes))
                    })
                    .await
            })
        };
        cx.spawn_in(window, async move |view, cx| {
            let result = picker.await.and_then(|bytes| {
                bytes
                    .map(|bytes| {
                        if bytes.len() > MAX_BYTES as usize {
                            return Err("Choose an image no larger than 2 MiB.");
                        }
                        image_type(&bytes).ok_or("Choose a PNG, JPEG or WebP image.")?;
                        Ok(Arc::new(bytes))
                    })
                    .transpose()
            });
            let _ = view.update_in(cx, |board, window, cx| {
                let Some(editor) = board.editor.as_mut().filter(|editor| editor.body == field)
                else {
                    return;
                };
                editor.picking_picture = false;
                if editor.preview.is_some() || matches!(result, Ok(None)) {
                    return;
                }
                if field.read(cx).generation() != generation {
                    editor.picture_issue =
                        Some("The post changed while the file was open. Choose the image again.");
                    cx.notify();
                    return;
                }
                match result {
                    Ok(Some(bytes)) => {
                        field.update(cx, |field, cx| {
                            field.reveal_range(caret..caret, window, cx);
                            let mut image = field.paragraph_image().cloned().unwrap_or_else(|| {
                                ImageAttachment {
                                    bytes: bytes.clone(),
                                    alt: "Attached image".into(),
                                    side: ImageSide::Right,
                                    width_percent: 40,
                                }
                            });
                            image.bytes = bytes;
                            field.set_image(Some(image), cx);
                        });
                        board.open_inspector(false, window, cx);
                    }
                    Err(error) => {
                        editor.picture_issue = Some(error);
                        cx.notify();
                    }
                    Ok(None) => {}
                }
            });
        })
        .detach();
    }

    fn change_image(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(ImageAttachment) -> Option<ImageAttachment>,
    ) {
        self.edit_body(window, cx, |field, _, cx| {
            if let Some(image) = field.paragraph_image().cloned() {
                field.set_image(change(image), cx);
            }
        });
    }

    fn focus_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self
            .editor
            .as_mut()
            .filter(|editor| editor.preview.is_none())
        else {
            return;
        };
        let find = editor.find.get_or_insert_with(|| {
            let query = cx.new(Field::find_field);
            let replacement = cx.new(|cx| Field::search("Replace with…", cx));
            cx.observe(&query, |_, _, cx| cx.notify()).detach();
            FindPanel { query, replacement }
        });
        window.focus(&find.query.read(cx).focus.clone(), cx);
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.find = None;
            window.focus(&editor.body.read(cx).focus.clone(), cx);
            cx.notify();
        }
    }

    fn find_step(&mut self, backwards: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self
            .editor
            .as_ref()
            .filter(|editor| editor.preview.is_none())
        else {
            return;
        };
        let Some(find) = &editor.find else {
            self.focus_find(window, cx);
            return;
        };
        let body = editor.body.read(cx);
        let ranges = body.find_ranges(&find.query.read(cx).text());
        if let Some(index) = next_match(&ranges, body.selected_range(), backwards) {
            self.edit_body(window, cx, |field, window, cx| {
                field.reveal_range(ranges[index].clone(), window, cx)
            });
        }
    }

    fn replace_found(&self, all: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self
            .editor
            .as_ref()
            .filter(|editor| editor.preview.is_none())
        else {
            return;
        };
        let Some(find) = &editor.find else { return };
        let body = editor.body.read(cx);
        let matches = body.find_ranges(&find.query.read(cx).text());
        let ranges = if all {
            &matches[..]
        } else {
            let selection = body.selected_range();
            let current = matches
                .binary_search_by_key(&selection.start, |range| range.start)
                .ok()
                .filter(|index| matches[*index] == selection);
            let Some(index) = current.or_else(|| next_match(&matches, selection, false)) else {
                return;
            };
            &matches[index..=index]
        };
        let replacement = find.replacement.read(cx).text();
        self.edit_body(window, cx, |field, window, cx| {
            field.replace_found(ranges, &replacement, window, cx)
        });
    }

    fn render_find(&self, editor: &Editor, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let find = editor.find.as_ref()?;
        let query = find.query.read(cx).text();
        let count = editor.body.read(cx).find_ranges(&query).len();
        let status = if query.is_empty() {
            "Type a search phrase".into()
        } else if count == 1 {
            "1 match".into()
        } else {
            format!("{count} matches")
        };
        Some(
            div()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(EDGE))
                .bg(rgb(INSET))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(label("FIND & REPLACE"))
                        .child(button(
                            "find-close",
                            "Close",
                            true,
                            cx.listener(|b, _, w, cx| b.close_find(w, cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(div().flex_1().min_w(px(155.)).child(find.query.clone()))
                        .child(button(
                            "find-prev",
                            "Previous",
                            count > 0,
                            cx.listener(|b, _, w, cx| b.find_step(true, w, cx)),
                        ))
                        .child(button(
                            "find-next",
                            "Next",
                            count > 0,
                            cx.listener(|b, _, w, cx| b.find_step(false, w, cx)),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(155.))
                                .child(find.replacement.clone()),
                        )
                        .child(button(
                            "replace-one",
                            "Replace",
                            count > 0,
                            cx.listener(|b, _, w, cx| b.replace_found(false, w, cx)),
                        ))
                        .child(button(
                            "replace-all",
                            "Replace all",
                            count > 0,
                            cx.listener(|b, _, w, cx| b.replace_found(true, w, cx)),
                        )),
                )
                .child(div().text_xs().text_color(rgb(MUTED)).child(status)),
        )
    }

    fn render_outline(
        headings: Vec<(Range<usize>, BlockKind, String)>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("draft-outline")
            .max_h(px(172.))
            .overflow_y_scroll()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(INSET))
            .flex()
            .flex_col()
            .gap_1()
            .child(label("POST OUTLINE"))
            .when(headings.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(rgb(MUTED))
                        .child("Add headings or subheadings to jump between sections."),
                )
            })
            .children(headings.into_iter().map(|(range, kind, text)| {
                let start = range.start;
                let level = kind.heading_level().unwrap_or(1);
                div()
                    .text_sm()
                    .id(format!("jump-heading-{start}"))
                    .pl(px(8. + (level - 1) as f32 * 12.))
                    .pr_2()
                    .py_1()
                    .tab_index(0)
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(0x422343)))
                    .on_click(cx.listener(move |board, _, window, cx| {
                        board.edit_body(window, cx, |field, window, cx| {
                            field.reveal_range(start..start, window, cx);
                        })
                    }))
                    .child(format!(
                        "H{level}  {}",
                        if text.is_empty() {
                            "Untitled section"
                        } else {
                            &text
                        }
                    ))
            }))
    }

    pub(super) fn render_dashboard(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let quiet = self.writing.quiet;
        self.inspection.begin(
            "Studio",
            window,
            if quiet {
                &[]
            } else {
                &[Region::Library, Region::NewPost]
            },
        );
        let switching = self
            .editor
            .as_ref()
            .is_none_or(|editor| editor.can_restart(cx));
        let root = crate::after_dark::article_column()
            .flex()
            .flex_col()
            .gap_4()
            .when(!quiet, |root| {
                root.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Studio"),
                        )
                        .when(self.editor.is_some(), |el| {
                            el.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_1()
                                    .child(button(
                                        "studio-quiet",
                                        "Focus",
                                        true,
                                        cx.listener(|journal, _, _, cx| {
                                            journal.writing.quiet = true;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(button(
                                        "studio-width",
                                        if self.writing.narrow {
                                            "Wide page"
                                        } else {
                                            "Reading width"
                                        },
                                        true,
                                        cx.listener(|journal, _, _, cx| {
                                            journal.writing.narrow = !journal.writing.narrow;
                                            journal.save_writing_settings(cx);
                                        }),
                                    ))
                                    .child(button(
                                        "studio-font",
                                        if self.writing.large {
                                            "Normal text"
                                        } else {
                                            "Large text"
                                        },
                                        true,
                                        cx.listener(|journal, _, _, cx| {
                                            journal.writing.large = !journal.writing.large;
                                            journal.save_writing_settings(cx);
                                        }),
                                    ))
                                    .child(button(
                                        "studio-details",
                                        if self.writing.properties {
                                            "Hide details"
                                        } else {
                                            "Article details"
                                        },
                                        true,
                                        cx.listener(|journal, _, _, cx| {
                                            journal.writing.properties =
                                                !journal.writing.properties;
                                            journal.save_writing_settings(cx);
                                        }),
                                    )),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(button(
                                    "studio-verify",
                                    "Verify",
                                    true,
                                    cx.listener(|journal, _, _, cx| {
                                        let mut report = journal.inspection.snapshot();
                                        if let Some(editor) = &journal.editor {
                                            let form = editor.form(cx);
                                            let roundtrip = form
                                                .document
                                                .encode()
                                                .and_then(|wire| Document::decode(&wire))
                                                .and_then(|decoded| {
                                                    (decoded == *form.document).then_some(()).ok_or(
                                                        "Document changed during serialization",
                                                    )
                                                });
                                            report.check("Document round-trip", roundtrip);
                                            report
                                                .check("Publishable content", form.content_check());
                                            if let Some((_, reviewed)) = &editor.preview {
                                                report.check(
                                                    "Matches reviewed preview",
                                                    (reviewed == &form)
                                                        .then_some(())
                                                        .ok_or("Preview is stale"),
                                                );
                                            }
                                        }
                                        journal.inspection_report = Some(report);
                                        cx.notify();
                                    }),
                                ))
                                .child(self.inspection.control(
                                    Region::Library,
                                    Some(true),
                                    button(
                                        "open-library",
                                        "Library ↗",
                                        true,
                                        cx.listener(|board, _, _, cx| {
                                            board.navigate(Route::StudioLibrary, cx)
                                        }),
                                    ),
                                ))
                                .child(self.inspection.control(
                                    Region::NewPost,
                                    Some(switching),
                                    action(
                                        "new-post",
                                        "+ New post",
                                        true,
                                        switching,
                                        cx.listener(Self::new_blog_draft),
                                    ),
                                )),
                        ),
                )
            });
        let Some(editor) = &self.editor else {
            return root.child(
                panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label(if self.opening_draft.is_some() {
                        "LOADING DRAFT"
                    } else {
                        "NO POST OPEN"
                    }))
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child(
                        if self.opening_draft.is_some() {
                            "Opening the saved draft…"
                        } else {
                            "Ready when you are."
                        },
                    ))
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .child(if self.opening_draft.is_some() {
                                "Waiting for the complete saved revision."
                            } else {
                                "Start a new post or pick one from the Library."
                            }),
                    ),
            );
        };
        let drafts = self
            .rows
            .as_ref()
            .map_or(&[][..], |rows| rows.drafts.as_slice());
        let published = self
            .rows
            .as_ref()
            .map_or(&[][..], |rows| rows.published.as_slice());
        let form = editor.form(cx);
        let dirty = form != editor.saved || editor.unconfirmed.is_some();
        let selected = drafts.iter().find(|d| d.id == editor.id);
        let on_site = selected.is_some_and(|row| row.published_revision > 0)
            || published.iter().any(|row| row.id == editor.id);
        let not_shared = editor.revision == 0 && selected.is_none() && !on_site;
        let creating = not_shared && editor.pending.is_some();
        let stale = selected.is_some_and(|row| row.revision != editor.revision);
        let conflict = selected.and_then(|row| {
            editor
                .draft_sync
                .conflict_at(row.revision, editor.generations(cx))
        });
        let enabled = self.connection.live
            && editor.pending.is_none()
            && editor.unconfirmed.is_none()
            && !stale;
        let body = editor.body.read(cx);
        let issue = body.issue.or(editor.title.read(cx).issue);
        let status = if conflict.is_some() {
            "Edits overlap"
        } else if editor.unconfirmed.is_some() {
            "Checking last save"
        } else if creating {
            "Creating draft…"
        } else if not_shared {
            "Not shared yet"
        } else if stale {
            "Saved version changed elsewhere"
        } else if dirty {
            "Unsaved edits"
        } else if on_site && selected.is_none_or(|r| r.published_revision == r.revision) {
            "Published"
        } else if selected.is_some_and(|r| r.published_revision > 0) {
            "Published · unpublished draft changes"
        } else if selected.is_some() {
            "Private draft saved"
        } else {
            "New draft"
        };
        let words = body.summary().words;
        let show_tools = !quiet || editor.ribbon.is_some();
        let previewing = editor.preview.is_some();
        self.inspection.expect(&[Region::Save, Region::Preview]);
        self.inspection.expect(if previewing {
            &[Region::Publish, Region::Reader]
        } else {
            &[Region::Title, Region::Toolbar, Region::Body]
        });
        let preview_current = editor
            .preview
            .as_ref()
            .is_none_or(|(_, reviewed)| *reviewed == form);
        self.inspection.check(
            "Connected, current revision and no pending save",
            enabled
                .then_some(())
                .ok_or("Disconnected, stale revision or outstanding save"),
        );
        let headings = (editor.outline && !previewing && !quiet).then(|| body.headings().collect());
        let props = self.writing.properties && !quiet;
        let properties = props.then(|| {
            let images: Vec<_> = form
                .document
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(index, block)| block.image.as_ref().map(|image| (index, image)))
                .collect();
            panel()
                .flex()
                .flex_col()
                .gap_2()
                .min_w(px(0.))
                .child(label("ARTICLE"))
                .child(status.to_owned())
                .child(label("REVISION"))
                .child(format!(
                    "Draft {}  /  Public {}",
                    editor.revision,
                    selected.map_or(0, |row| row.published_revision)
                ))
                .child(label("EDITOR SESSION"))
                .child(if self.editor_name.is_empty() {
                    "Unnamed editor".to_string()
                } else {
                    self.editor_name.clone()
                })
                .child(label("MEDIA"))
                .child(format!("{} embedded images", images.len()))
                .children(images.into_iter().map(|(i, image)| {
                    div().text_sm().text_color(rgb(MUTED)).child(format!(
                        "Block {}  /  {}%  /  {}",
                        i + 1,
                        image.width_percent,
                        image.alt
                    ))
                }))
                .when(!previewing, |el| {
                    el.child(button(
                        "media-add",
                        "Choose image",
                        true,
                        cx.listener(|j, _, w, cx| j.choose_picture(w, cx)),
                    ))
                })
        });
        let reading_width = if self.writing.narrow || quiet {
            760.
        } else {
            1120.
        };
        let article = || {
            crate::after_dark::article_type().when(self.writing.large, |el| {
                el.text_size(px(22.)).line_height(px(34.))
            })
        };
        let publishable = form.content_check().is_ok();
        let inspector = editor.inspector.as_ref().map(|inspector| {
            let (input, name, link) = match inspector {
                Inspector::Link { input, .. } => (input, "EDIT LINK", true),
                Inspector::Alt { input, .. } => (input, "IMAGE DESCRIPTION", false),
            };
            div()
                .p_3()
                .border_1()
                .border_color(rgb(EDGE))
                .rounded_md()
                .flex()
                .flex_col()
                .gap_2()
                .child(label(name))
                .child(input.clone())
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(action(
                            "inspector-apply",
                            "Apply",
                            true,
                            true,
                            cx.listener(|b, _, w, cx| b.commit_inspector(false, w, cx)),
                        ))
                        .when(link, |el| {
                            el.child(button(
                                "unlink",
                                "Remove link",
                                true,
                                cx.listener(|b, _, w, cx| b.commit_inspector(true, w, cx)),
                            ))
                        })
                        .child(button(
                            "inspector-cancel",
                            "Cancel",
                            true,
                            cx.listener(|b, _, w, cx| {
                                if let Some(e) = &mut b.editor {
                                    e.inspector = None;
                                    w.focus(&e.body.read(cx).focus.clone(), cx);
                                }
                                cx.notify();
                            }),
                        )),
                )
        });
        let editor_panel = panel()
            .flex_1().min_w(px(0.)).w_full()
            .flex().flex_col().gap_3()
            .key_context("CrabTimeDashboard")
            .on_action(cx.listener(|board, _: &SaveDraft, _, cx| board.write_blog(false, cx)))
            .on_action(cx.listener(|board, _: &FindInDraft, w, cx| board.focus_find(w, cx)))
            .on_action(cx.listener(|board, _: &OpenInsertBlocks, w, cx| {
                board.toggle_ribbon(PanelKind::Insert, w, cx)
            }))
            .on_action(cx.listener(|board, _: &CloseMenu, w, cx| {
                if !board.close_ribbon(w, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|board, _: &FindNext, w, cx| board.find_step(false, w, cx)))
            .on_action(cx.listener(|board, _: &FindPrevious, w, cx| board.find_step(true, w, cx)))
            .child(
                div().flex().justify_between().items_center().flex_wrap().gap_2()
                    .child(div().flex().flex_col().gap_1()
                        .child(label(status.to_uppercase()))
                        .when(not_shared && !creating && editor.unconfirmed.is_none(), |el| {
                            el.child(div().text_xs().text_color(rgb(MUTED)).child(if self.connection.live {
                                "Retry sharing to add this draft to Library."
                            } else {
                                "Reconnect, then retry sharing. Your work is still in Studio."
                            }))
                        })
                        .when(selected.is_some() || on_site, |el| el.child(div().text_xs().text_color(rgb(MUTED))
                            .child(if self.connection.client.as_ref().is_some_and(|client| client.collaboration_available()) {
                                "Live private draft · publish separately"
                            } else {
                                "Live draft needs the updated journal module"
                            }))))
                    .child(
                        div().flex().flex_wrap().gap_2()
                            .child(self.inspection.control(Region::Save, Some(enabled && (dirty || not_shared)), button(
                                "save-draft", if creating { "Creating draft…" } else if not_shared { "Retry sharing" } else { "Save private draft" },
                                enabled && (dirty || not_shared),
                                cx.listener(|board, _, _, cx| board.write_blog(false, cx)),
                            )))
                            .child(self.inspection.control(Region::Preview, Some(editor.pending.is_none()), button(
                                "preview-post", if previewing { "Back to editing" } else { "Preview" },
                                editor.pending.is_none(),
                                cx.listener(|board, _, window, cx| board.preview_blog(window, cx)),
                            )))
                            .when(previewing, |el| el.child(self.inspection.control(Region::Publish, Some(enabled && publishable && preview_current), action(
                                "publish-post", "Publish now ↗", true, enabled && publishable && preview_current,
                                cx.listener(|board, _, _, cx| board.write_blog(true, cx)),
                            ))))
                            .child(button(
                                "discard", if stale && !dirty { "Reload saved" } else { "Discard edits" },
                                (dirty || stale) && editor.pending.is_none(),
                                cx.listener(|board, _, w, cx| board.discard_blog_edits(w, cx)),
                            ))
                            .when(on_site, |el| {
                                let id = editor.id;
                                el.child(button("view-published", "View live", true,
                                    cx.listener(move |board, _, _, cx| board.navigate(Route::Article(id), cx))))
                            }),
                    ),
            )
            .when_some(selected.filter(|_| self.connection.live), |el, row| {
                el.child(self.render_presence(editor.id, row.revision, cx))
            })
            .when_some(conflict.filter(|_| dirty && !previewing), |el, conflict| {
                let revision = selected.unwrap().revision;
                el.child(div().p_3().border_1().border_color(rgb(EDGE)).rounded_md()
                    .flex().flex_col().gap_2()
                    .child(label("REVIEW OVERLAPPING EDITS"))
                    .child(conflict.explanation())
                    .when_some(conflict.excerpts(), |el, (mine, saved)| {
                        el.child(div().text_sm().child(format!("Yours: {mine}")))
                            .child(div().text_sm().child(format!("Saved: {saved}")))
                    })
                    .child(div().text_sm().text_color(rgb(MUTED))
                        .child("Choose one version for all overlaps. Studio keeps edits it can match. If block order can’t be matched, it uses the chosen version’s entire body. Nothing is published."))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(button("resolve-mine", "Keep my version", self.connection.live,
                            cx.listener(move |b, _, _, cx| b.resolve_draft(revision, merge::Prefer::Mine, cx))))
                        .child(button("resolve-saved", "Use saved version", self.connection.live,
                            cx.listener(move |b, _, _, cx| b.resolve_draft(revision, merge::Prefer::Saved, cx))))))
            })
            .when(!previewing, |el| el
                .child(self.inspection.region(Region::Title, div().child(label("POST TITLE"))
                    .child(div().mt_1().text_2xl().font_weight(FontWeight::SEMIBOLD).child(editor.title.clone()))))
                .when(show_tools,|el|el.child(self.inspection.region(Region::Toolbar, Self::render_editor_tools(editor, window, cx))))
                .when_some(editor.picture_issue, |el, issue| el.child(div().text_sm().text_color(rgb(PEACH)).child(issue)))
                .when_some(inspector, |el, inspector| el.child(inspector))
                .when_some(self.render_find(editor, cx), |el, find| el.child(find))
                .child(self.inspection.region(Region::Body, article().child(editor.body.clone()))))
            .when_some(editor.preview.clone(), |el, (preview, _)| el.child(
                div().flex().flex_col().gap_3()
                    .child(label("READER PREVIEW  /  NOT PUBLIC"))
                    .child(if !preview_current {
                        "The draft changed. Reopen Preview before publishing."
                    } else if publishable {
                        "Check this version before publishing. Saving privately leaves the public version unchanged."
                    } else {
                        "Add a title and some content before publishing."
                    })
                    .child(self.inspection.region(Region::Reader, article().child(preview)))))
            .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                "{words} {}  /  {} {}  /  {} min read",
                if words == 1 { "word" } else { "words" },
                form.document.blocks.len(),
                if form.document.blocks.len() == 1 { "block" } else { "blocks" },
                words.div_ceil(220),
            )))
            .when_some(issue, |el, issue| el.child(div().text_sm().text_color(rgb(PEACH)).child(issue)))
            .when(!editor.notice.is_empty(), |el| {
                el.child(div().text_sm().text_color(rgb(MINT)).child(editor.notice.clone()))
            });
        let wide = window.viewport_size().width >= px(1060.);
        root.child(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap_3()
                .when(!wide, |el| el.flex_col())
                .when_some(headings, |el, items| {
                    el.child(
                        div()
                            .when(wide, |v| v.w(px(185.)).flex_none())
                            .when(!wide, |v| v.w_full())
                            .child(Self::render_outline(items, cx)),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .min_w(px(0.))
                        .max_w(px(reading_width))
                        .mx_auto()
                        .when(wide, |e| e.flex_1())
                        .child(editor_panel),
                )
                .when_some(properties, |el, panel| {
                    el.child(
                        div()
                            .when(wide, |v| v.w(px(215.)).flex_none())
                            .when(!wide, |v| v.w_full())
                            .child(panel),
                    )
                }),
        )
    }

    fn save_writing_settings(&mut self, cx: &mut Context<Self>) {
        if !crate::workspace::save(cx, "writing-v1", &self.writing) {
            self.notice = "Writing preferences could not be saved.".into();
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{Form, next_match};

    #[test]
    fn publishing_requires_the_exact_preview_even_when_both_versions_are_valid() {
        let mut form = Form {
            title: "Initial".into(),
            ..Form::default()
        };
        std::rc::Rc::make_mut(&mut form.document).blocks = vec![crabtime_domain::blog::Block {
            spans: vec![crabtime_domain::blog::Span {
                text: "Body".into(),
                link: None,
                marks: Default::default(),
            }],
            ..Default::default()
        }];
        let preview = form.clone();
        assert!(form.publication_check(&preview).is_ok());
        form.title.push('!');
        assert!(form.publication_check(&preview).is_err());
        form = preview.clone();
        std::rc::Rc::make_mut(&mut form.document).blocks[0].spans[0]
            .text
            .push('!');
        assert!(form.publication_check(&preview).is_err());
    }

    #[test]
    fn find_navigation_wraps_and_visits_adjacent_matches() {
        let ranges = [2..5, 5..8, 12..15];
        assert_eq!(next_match(&ranges, 2..5, false), Some(1));
        assert_eq!(next_match(&ranges, 5..8, true), Some(0));
        assert_eq!(next_match(&ranges, 12..15, false), Some(0));
        assert_eq!(next_match(&ranges, 2..5, true), Some(2));
        assert_eq!(next_match(&[], 0..0, false), None);
    }
}
