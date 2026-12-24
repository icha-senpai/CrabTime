use crate::{
    blog::{SendNote, TextField},
    button, panel,
    session::{Connection, SandboxRows},
};
use crabtime_domain::MAX_NOTE_CHARS;
use crabtime_stdb_client::{HOST, VISIBLE_NOTES};
use gpui::{App, Context, Entity, Window, div, prelude::*, px, rgb};
use std::path::PathBuf;

pub(super) struct Sandbox {
    connection: Connection,
    rows: Option<SandboxRows>,
    draft: Entity<TextField>,
    diagnostics_folder: Option<PathBuf>,
    notice: String,
}

impl Sandbox {
    pub fn new(
        connection: Connection,
        diagnostics_folder: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        let draft = cx.new(TextField::note);
        cx.observe(&draft, |_, _, cx| cx.notify()).detach();
        Self {
            connection,
            rows: None,
            draft,
            diagnostics_folder,
            notice: String::new(),
        }
    }

    pub fn can_restart(&self, cx: &App) -> bool {
        self.draft.read(cx).text().is_empty()
    }

    pub fn connected(&mut self, connection: Connection, cx: &mut Context<Self>) {
        self.connection = connection;
        cx.notify();
    }

    pub fn observe(&mut self, rows: SandboxRows, cx: &mut Context<Self>) {
        self.rows = Some(rows);
        cx.notify();
    }

    pub fn finished(&mut self, result: Result<f64, String>, cx: &mut Context<Self>) {
        self.notice = match result {
            Ok(ms) => format!("Last write confirmed in {ms:.1} ms"),
            Err(error) => error,
        };
        cx.notify();
    }

    fn write(&mut self, note: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self
            .connection
            .client
            .as_ref()
            .filter(|_| self.connection.live)
        else {
            return;
        };
        let result = if note {
            client.add_note(&self.draft.read(cx).text())
        } else {
            client.increment()
        };
        if note && result.is_ok() {
            self.draft.update(cx, |draft, cx| draft.clear(window, cx));
        }
        self.notice = result.map_or_else(|error| error, |_| "Waiting for server…".into());
        cx.notify();
    }
}

impl Render for Sandbox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.rows.as_ref().map_or(0, |rows| rows.note_count);
        let counter = self
            .rows
            .as_ref()
            .and_then(|rows| rows.counter)
            .map_or_else(|| "—".into(), |value| value.to_string());
        let live = self.connection.live;
        div().flex().flex_col().gap_4()
            .child(div().text_sm().text_color(rgb(0xa9bbcc))
                .child(format!("Database endpoint: {HOST} · {}", self.connection.name)))
            .when_some(self.diagnostics_folder.as_ref(), |el, folder| {
                let folder = folder.clone();
                el.child(panel().flex().items_center().justify_between().flex_wrap().gap_3()
                    .child(div().child("Crash diagnostics").child(
                        div().text_sm().text_color(rgb(0xa9bbcc))
                            .child("Local checkpoints only. Nothing is uploaded.")))
                    .child(button("show-crash-logs", "Show diagnostic logs", true,
                        move |_, _, cx| cx.reveal_path(&folder))))
            })
            .child(panel().flex().justify_between().items_center()
                .child(div().child("Shared counter").child(div().text_3xl().child(counter)))
                .child(button("increment", "+1 Increment", live,
                    cx.listener(|sandbox, _, w, cx| sandbox.write(false, w, cx)))))
            .child(panel().flex().flex_col().gap_2()
                .on_action(cx.listener(|sandbox, _: &SendNote, w, cx| sandbox.write(true, w, cx)))
                .child(format!("Shared notes · {n}"))
                .child(div().flex().gap_2().items_start()
                    .child(div().flex_1().min_w(px(0.)).text_sm().child(self.draft.clone()))
                    .child(button("add-note", "Add note", live,
                        cx.listener(|sandbox, _, w, cx| sandbox.write(true, w, cx)))))
                .when_some(self.draft.read(cx).issue, |el, issue| {
                    el.child(div().text_sm().text_color(rgb(0xffd190)).child(issue))
                })
                .child(div().text_sm().text_color(rgb(0xa9bbcc)).child(if self.notice.is_empty() {
                    format!("Up to {MAX_NOTE_CHARS} characters. Showing the latest {VISIBLE_NOTES} rows.")
                } else { self.notice.clone() }))
                .when(n == 0, |el| el.child(div().text_sm().child("No notes to show.")))
                .children(self.rows.iter().flat_map(|rows| rows.recent_notes.iter()).map(|note| {
                    div().border_t_1().border_color(rgb(0x344353)).pt_2()
                        .child(div().text_sm().text_color(rgb(0xa9bbcc))
                            .child(format!("#{} · {}", note.id, &note.author[..12])))
                        .child(note.text.clone())
                })))
    }
}
