mod blog;

use blog::{Editor, Reader, SendNote, TextField};
use crabtime_domain::MAX_NOTE_CHARS;
use crabtime_stdb_client::{Client, DATABASE, Event, HOST, Rows, Update, VISIBLE_NOTES};
use gpui::{
    App, Bounds, ClickEvent, Context, Entity, SharedString, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size, svg,
};
use std::{future::Future, rc::Rc};

const CRAB_MARK: &[u8] = include_bytes!("../../../assets/crab.svg");
const CRAB_RED: u32 = 0xf04b4b;

pub type AdminReady = Box<dyn FnOnce(&App)>;

pub struct Options {
    pub session_name: &'static str,
    pub save_token: Option<fn(&str) -> bool>,
    /// Runs only after the database subscription confirms the caller is an admin.
    pub admin_ready: Option<AdminReady>,
    pub trace: Option<fn(&str)>,
}

pub fn open(
    cx: &mut App,
    connecting: impl Future<Output = Result<Client, String>> + 'static,
    options: Options,
) {
    blog::bind_keys(cx);
    let bounds = Bounds::centered(None, size(px(880.), px(800.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(format!("CrabTime · {DATABASE}").into()),
                ..Default::default()
            }),
            window_min_size: Some(size(px(420.), px(480.))),
            ..Default::default()
        },
        |_, cx| cx.new(|cx| Board::new(connecting, options, cx)),
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Blog,
    Dashboard,
    Lab,
}

struct Board {
    client: Option<Rc<Client>>,
    rows: Option<Rows>,
    draft: Entity<TextField>,
    status: &'static str,
    identity: String,
    session: &'static str,
    live: bool,
    notice: String,
    page: Option<Page>,
    editor: Option<Editor>,
    reader: Reader,
    admin_ready: Option<AdminReady>,
    trace: Option<fn(&str)>,
    _driver: Task<()>,
}

impl Board {
    fn new(
        connecting: impl Future<Output = Result<Client, String>> + 'static,
        options: Options,
        cx: &mut Context<Self>,
    ) -> Self {
        let Options {
            session_name,
            save_token,
            admin_ready,
            trace,
        } = options;

        let driver = cx.spawn(async move |view, cx| {
            let client = match connecting.await {
                Ok(client) => Rc::new(client),
                Err(message) => {
                    let _ = view.update(cx, |board, cx| {
                        board.set_status("Offline");
                        board.notice = message;
                        cx.notify();
                    });
                    return;
                }
            };
            if view
                .update(cx, |board, _| board.client = Some(client.clone()))
                .is_err()
            {
                return;
            }
            loop {
                let update = client.next_update().await;
                let ended = update.ended;
                if view
                    .update(cx, |board, cx| {
                        board.apply(update, save_token, cx);
                        cx.notify();
                    })
                    .is_err()
                    || ended
                {
                    break;
                }
            }
        });

        let draft = cx.new(TextField::note);
        cx.observe(&draft, |_, _, cx| cx.notify()).detach();
        Self {
            session: session_name,
            trace,
            _driver: driver,
            client: None,
            rows: None,
            draft,
            reader: Reader::default(),
            status: "Connecting",
            identity: String::new(),
            live: false,
            notice: String::new(),
            page: None,
            editor: None,
            admin_ready,
        }
    }

    fn set_status(&mut self, status: &'static str) {
        self.live = status == "Live";
        self.status = status;
        if let Some(trace) = self.trace {
            trace(&format!("status={status}"));
        }
    }

    fn apply(
        &mut self,
        update: Update,
        save_token: Option<fn(&str) -> bool>,
        cx: &mut Context<Self>,
    ) {
        for event in update.events {
            match event {
                Event::Authenticated {
                    identity,
                    issued_token,
                } => {
                    if let Some(save) = save_token {
                        self.session = match issued_token {
                            None => "Browser session restored",
                            Some(token) if save(&token) => "Browser session saved",
                            Some(_) => "Browser storage unavailable",
                        };
                    }
                    self.identity = identity;
                    if let Some(trace) = self.trace {
                        trace(&format!("identity={}", self.identity));
                    }
                    self.set_status("Subscribing");
                }
                Event::Replaying { identity } => {
                    if let Some(trace) = self.trace {
                        trace(&format!("reconnected_identity={identity}"));
                    }
                    self.set_status("Syncing");
                }
                Event::Live => self.set_status("Live"),
                Event::Retrying { attempt } => {
                    self.set_status("Reconnecting");
                    // Do not overwrite an unknown write result with retry messages.
                    if let Some(trace) = self.trace {
                        trace(&format!("retry={attempt}"));
                    }
                }
                Event::Offline(message) => {
                    self.notice = message;
                    self.set_status("Offline");
                }
                Event::WriteFinished(Ok(ms)) => {
                    self.notice = format!("Last write confirmed in {ms:.1} ms");
                    if let Some(trace) = self.trace {
                        trace(&format!("write_ms={ms:.3}"));
                    }
                }
                Event::WriteFinished(Err(message)) => self.notice = message,
                Event::BlogWriteFinished(result) => {
                    if let Some(trace) = self.trace {
                        trace(if result.is_ok() {
                            "blog_write=ok"
                        } else {
                            "blog_write=failed"
                        });
                    }
                    if let Some(editor) = &mut self.editor {
                        editor.finish(result);
                    }
                }
            }
        }
        if let Some(rows) = update.rows {
            if let Some(trace) = self.trace {
                trace(&format!(
                    "rows counter={:?} notes={} newest={:?}",
                    rows.counter,
                    rows.note_count,
                    rows.recent_notes.first().map(|row| row.id)
                ));
                trace(&format!(
                    "blog admin={} drafts={} published={}",
                    rows.blog_admin,
                    rows.drafts.len(),
                    rows.published.len()
                ));
            }
            if rows.blog_admin {
                if self.live
                    && let Some(admin_ready) = self.admin_ready.take()
                {
                    admin_ready(cx);
                }
                if self.editor.is_none() {
                    self.editor = Some(Editor::new(cx));
                }
            } else {
                self.editor = None;
                if self.page == Some(Page::Dashboard) {
                    self.page = Some(Page::Blog);
                }
            }
            self.reader.sync(&rows.published, cx);
            self.rows = Some(rows);
        }
    }

    fn write(&mut self, note: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.client.as_ref().filter(|_| self.live) else {
            return;
        };
        let result = if note {
            client.add_note(&self.draft.read(cx).text())
        } else {
            client.increment()
        };
        match result {
            Ok(()) => {
                if note {
                    self.draft
                        .update(cx, |draft, cx| draft.clear_note(window, cx));
                }
                self.notice = "Waiting for server…".into();
            }
            Err(error) => self.notice = error,
        }
        cx.notify();
    }
}

fn button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_none()
        .px_4()
        .py_2()
        .rounded_md()
        .text_sm()
        .text_color(rgb(0xf8fafc))
        .bg(rgb(if enabled { 0x1f625a } else { 0x343d4a }))
        .when(enabled, |el| {
            el.cursor_pointer()
                .hover(|style| style.bg(rgb(0x277b70)))
                .on_click(click)
        })
        .child(label.into())
}

fn panel() -> gpui::Div {
    div()
        .rounded_lg()
        .border_1()
        .border_color(rgb(0x344353))
        .bg(rgb(0x1b2634))
        .p_4()
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let admin = self.rows.as_ref().is_some_and(|r| r.blog_admin);
        let page = self
            .page
            .unwrap_or(if admin { Page::Dashboard } else { Page::Blog });
        div()
            .id("crabtime")
            .size_full()
            .overflow_y_scroll()
            .bg(rgb(0x111926))
            .text_color(rgb(0xeaf1f8))
            .p_5()
            .child(
                div()
                    .mx_auto()
                    .max_w(px(820.))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_2xl()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(
                                        svg()
                                            .data(CRAB_MARK)
                                            .flex_none()
                                            .size(px(28.))
                                            .text_color(rgb(CRAB_RED)),
                                    )
                                    .child("CrabTime"),
                            )
                            .child(
                                div()
                                    .rounded_md()
                                    .px_3()
                                    .py_1()
                                    .text_sm()
                                    .bg(rgb(if self.live { 0x1f625a } else { 0x3f4253 }))
                                    .child(self.status),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(button(
                                "nav-blog",
                                "Read blog",
                                page != Page::Blog,
                                cx.listener(|board, _, _, cx| {
                                    board.page = Some(Page::Blog);
                                    cx.notify();
                                }),
                            ))
                            .when(admin, |el| {
                                el.child(button(
                                    "nav-dashboard",
                                    "Dashboard",
                                    page != Page::Dashboard,
                                    cx.listener(|board, _, _, cx| {
                                        board.page = Some(Page::Dashboard);
                                        cx.notify();
                                    }),
                                ))
                            })
                            .child(button(
                                "nav-lab",
                                "Counter & notes",
                                page != Page::Lab,
                                cx.listener(|board, _, _, cx| {
                                    board.page = Some(Page::Lab);
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xa9bbcc))
                            .child(format!(
                                "{} · {DATABASE} · {}",
                                if admin { "Blog admin" } else { "Reader" },
                                self.session
                            ))
                            .when(!self.identity.is_empty(), |el| {
                                el.child(format!(" · {}", &self.identity[..12]))
                            }),
                    )
                    .when(!self.live && !self.notice.is_empty(), |el| {
                        el.child(self.notice.clone())
                    })
                    .child(match page {
                        Page::Blog => self.reader.render().into_any_element(),
                        Page::Dashboard if admin => {
                            self.render_dashboard(window, cx).into_any_element()
                        }
                        _ => self.render_lab(cx).into_any_element(),
                    }),
            )
    }
}

impl Board {
    fn render_lab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.rows.as_ref().map_or(0, |rows| rows.note_count);
        let counter = self
            .rows
            .as_ref()
            .and_then(|rows| rows.counter)
            .map_or_else(|| "—".into(), |value| value.to_string());
        div().flex().flex_col().gap_4()
                    .child(div().text_sm().text_color(rgb(0xa9bbcc))
                        .child(format!("Database endpoint: {HOST}")))
                    .child(panel().flex().justify_between().items_center()
                        .child(div().child("Shared counter").child(div().text_3xl().child(counter)))
                        .child(button("increment", "+1 Increment", self.live,
                            cx.listener(|board, _, w, cx| board.write(false, w, cx)))))
                    .child(panel().flex().flex_col().gap_2()
                        .on_action(cx.listener(|board, _: &SendNote, w, cx| board.write(true, w, cx)))
                        .child(format!("Shared notes · {n}"))
                        .child(div().flex().gap_2().items_start()
                            .child(div().flex_1().min_w(px(0.)).text_sm().child(self.draft.clone()))
                            .child(button("add-note", "Add note", self.live,
                                cx.listener(|board, _, w, cx| board.write(true, w, cx)))))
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
