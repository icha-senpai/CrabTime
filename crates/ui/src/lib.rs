mod after_dark;
mod blog;
mod cards;
mod lab;
mod site;
pub mod updates;

use blog::{Editor, SendNote, TextField};
use crabtime_domain::MAX_NOTE_CHARS;
use crabtime_stdb_client::{Client, DATABASE, Event, HOST, Peer, Rows, Update, VISIBLE_NOTES};
use gpui::{
    App, Bounds, ClickEvent, Context, Entity, ScrollHandle, SharedString, Task, TitlebarOptions,
    Window, WindowBounds, WindowOptions, div, point, prelude::*, px, rgb, size, svg,
};
use site::Reader;
use std::{future::Future, path::PathBuf, rc::Rc, time::Duration};

const CRAB_MARK: &[u8] = include_bytes!("../../../assets/crab.svg");

pub type AdminReady = Box<dyn FnOnce(&App)>;
pub type PicturePicker = fn(u32, &mut App) -> Task<Result<Option<Vec<u8>>, &'static str>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Archive,
    Article(u128),
    Studio,
    StudioLibrary,
    Lab,
}

impl Route {
    pub fn from_fragment(fragment: &str) -> Self {
        match fragment {
            "#/archive" => Self::Archive,
            "#/studio" => Self::Studio,
            "#/studio/library" => Self::StudioLibrary,
            "#/lab" => Self::Lab,
            article => article
                .strip_prefix("#/article/")
                .and_then(|id| u128::from_str_radix(id, 16).ok())
                .filter(|id| *id != 0)
                .map_or(Self::Home, Self::Article),
        }
    }

    pub fn fragment(self) -> String {
        match self {
            Self::Home => "#/".into(),
            Self::Archive => "#/archive".into(),
            Self::Article(id) => format!("#/article/{id:032x}"),
            Self::Studio => "#/studio".into(),
            Self::StudioLibrary => "#/studio/library".into(),
            Self::Lab => "#/lab".into(),
        }
    }
}

pub type RouteListener = Box<dyn Fn(Route)>;

pub struct Navigation {
    pub initial: Route,
    pub push: fn(Route),
    pub listen: fn(RouteListener),
    pub link: fn(Route) -> Option<String>,
}

pub struct Options {
    pub session_name: &'static str,
    pub save_token: Option<fn(&str) -> bool>,
    /// Runs only after the database subscription confirms the caller is an admin.
    pub admin_ready: Option<AdminReady>,
    pub trace: Option<fn(&str)>,
    pub navigation: Option<Navigation>,
    pub updates: Option<updates::UpdateBackend>,
    pub diagnostics_folder: Option<PathBuf>,
    pub picture_picker: Option<PicturePicker>,
    pub schema_editor: Option<fn()>,
}

pub fn open(
    cx: &mut App,
    connecting: impl Future<Output = Result<Client, String>> + 'static,
    options: Options,
) {
    blog::bind_keys(cx);
    lab::bind_keys(cx);
    lab::horizon::load_fonts(cx);
    let listen = options
        .navigation
        .as_ref()
        .map(|navigation| navigation.listen);
    let bounds = Bounds::centered(None, size(px(1080.), px(800.)), cx);
    let result = cx.open_window(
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
    );
    cx.spawn(async move |cx| -> gpui::Result<()> {
        let handle = result.await?;
        if let Some(listen) = listen {
            let app = cx.clone();
            listen(Box::new(move |route| {
                let _ = handle.update(&mut app.clone(), |board, _, cx| board.show(route, cx));
            }));
        }
        Ok(())
    })
    .detach_and_log_err(cx);
    cx.activate(true);
}

struct Board {
    client: Option<Rc<Client>>,
    rows: Option<Rows>,
    draft: Entity<TextField>,
    search: Entity<TextField>,
    library_search: Entity<TextField>,
    lab_label: Entity<TextField>,
    shared_text: Entity<TextField>,
    scroll: ScrollHandle,
    status: &'static str,
    identity: String,
    session: &'static str,
    live: bool,
    notice: String,
    route: Option<Route>,
    navigation: Option<Navigation>,
    editor: Option<Editor>,
    opening_draft: Option<u128>,
    focus_opened_draft: bool,
    reader: Reader,
    admin_ready: Option<AdminReady>,
    trace: Option<fn(&str)>,
    _driver: Task<()>,
    update_panel: Option<Entity<updates::UpdatePanel>>,
    diagnostics_folder: Option<PathBuf>,
    picture_picker: Option<PicturePicker>,
    schema_editor: Option<fn()>,
    presence_task: Option<Task<()>>,
    peer_cursors: Vec<Peer>,
    cursor_sent: Option<(u128, u64, usize)>,
    editor_name: String,
    name_editor: Option<Entity<TextField>>,
    name_sent: bool,
    dynamic_lab: lab::DynamicLab,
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
            navigation,
            updates,
            diagnostics_folder,
            picture_picker,
            schema_editor,
        } = options;

        let update_panel = updates.map(|backend| {
            let board = cx.entity().downgrade();
            updates::in_app(
                backend,
                Rc::new(move |app| {
                    board.upgrade().is_some_and(|board| {
                        let board = board.read(app);
                        board.draft.read(app).text().is_empty()
                            && board
                                .editor
                                .as_ref()
                                .is_none_or(|editor| editor.can_restart(app))
                    })
                }),
                cx,
            )
        });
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
        let search = cx.new(|cx| TextField::search("Search titles and article text…", cx));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        let library_search = cx.new(|cx| TextField::search("Find a post…", cx));
        cx.observe(&library_search, |_, _, cx| cx.notify()).detach();
        let lab_label = cx.new(|cx| TextField::search("Enter a title or label…", cx));
        cx.observe(&lab_label, |_, _, cx| cx.notify()).detach();
        let shared_text = cx.new(|cx| TextField::search("Enter text…", cx));
        cx.observe(&shared_text, |_, _, cx| cx.notify()).detach();
        Self {
            session: session_name,
            trace,
            _driver: driver,
            update_panel,
            diagnostics_folder,
            picture_picker,
            schema_editor,
            presence_task: None,
            peer_cursors: Vec::new(),
            cursor_sent: None,
            editor_name: if cfg!(target_arch = "wasm32") {
                "Browser editor"
            } else {
                "Desktop editor"
            }
            .into(),
            name_editor: None,
            name_sent: false,
            dynamic_lab: lab::DynamicLab::default(),
            client: None,
            rows: None,
            draft,
            search,
            library_search,
            lab_label,
            shared_text,
            scroll: ScrollHandle::new(),
            reader: Reader::default(),
            status: "Connecting",
            identity: String::new(),
            live: false,
            notice: String::new(),
            route: navigation.as_ref().map(|navigation| navigation.initial),
            navigation,
            editor: None,
            opening_draft: None,
            focus_opened_draft: false,
            admin_ready,
        }
    }

    fn show(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route != Some(route) {
            self.route = Some(route);
            self.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.show(route, cx);
        if let Some(navigation) = &self.navigation {
            (navigation.push)(route);
        }
    }

    fn set_status(&mut self, status: &'static str) {
        self.live = status == "Live";
        if !self.live {
            self.cursor_sent = None;
            self.peer_cursors.clear();
            self.name_sent = false;
        }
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
        let redraw = update.rows.is_some()
            || update.cursors.is_some()
            || update.lab.is_some()
            || update.workbench.is_some()
            || update.native.is_some()
            || update.shared.is_some()
            || !update.events.is_empty();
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
                    self.dynamic_lab.connection_lost();
                    // Do not overwrite an unknown write result with retry messages.
                    if let Some(trace) = self.trace {
                        trace(&format!("retry={attempt}"));
                    }
                }
                Event::Offline(message) => {
                    self.notice = message;
                    self.set_status("Offline");
                    self.dynamic_lab.connection_lost();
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
                Event::LabWriteFinished { attempt, result } => {
                    self.dynamic_lab.finished(attempt, result);
                }
                Event::SharedWriteFinished { attempt, result } => {
                    self.dynamic_lab.shared.finished(attempt, result);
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
                if self.presence_task.is_none() {
                    let clock = cx.background_executor().clone();
                    self.presence_task = Some(cx.spawn(async move |view, cx| {
                        loop {
                            clock.timer(Duration::from_millis(64)).await;
                            if view
                                .update(cx, |board, cx| board.sync_draft(true, cx))
                                .is_err()
                            {
                                break;
                            }
                        }
                    }));
                }
            } else {
                if let Some(client) = &self.client {
                    client.watch_draft(None);
                }
                self.editor = None;
                self.opening_draft = None;
                self.presence_task = None;
                self.peer_cursors.clear();
                self.cursor_sent = None;
            }
            self.reader.sync(&rows.published, cx);
            self.rows = Some(rows);
            self.finish_opening_draft(cx);
        }
        if let Some(cursors) = update.cursors {
            self.peer_cursors = cursors;
        }
        if let Some(lab) = update.lab {
            self.dynamic_lab.observe(lab);
        }
        if let Some(workbench) = update.workbench {
            self.dynamic_lab.observe_workbench(workbench);
        }
        if let Some(shared) = update.shared {
            self.dynamic_lab.shared.observe(shared);
        }
        if let Some(native) = update.native {
            self.dynamic_lab.observe_native(native);
        }
        self.sync_draft(false, cx);
        if redraw {
            cx.notify();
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
                    self.draft.update(cx, |draft, cx| draft.clear(window, cx));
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
    after_dark::action(id, label, false, enabled, click)
}

fn panel() -> gpui::Div {
    after_dark::panel()
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use after_dark::{EDGE, MINT, MUTED, NIGHT, PINK, TEXT, action, label};
        let admin = self.rows.as_ref().is_some_and(|r| r.blog_admin);
        let route = self
            .route
            .unwrap_or(if admin { Route::Studio } else { Route::Home });
        if route == Route::Studio && std::mem::take(&mut self.focus_opened_draft) {
            self.focus_draft_title(window, cx);
        }
        if route == Route::Lab {
            return div()
                .relative()
                .size_full()
                .child(self.render_lab_shell(window, cx))
                .children(self.update_panel.clone());
        }
        let compact = window.viewport_size().width < px(700.);
        let nav = |id, text, target, current| {
            action(
                id,
                text,
                current,
                true,
                cx.listener(move |board, _, _, cx| board.navigate(target, cx)),
            )
        };
        let page = div()
            .id("crabtime")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .bg(rgb(NIGHT))
            .text_color(rgb(TEXT))
            .p(px(if compact { 12. } else { 24. }))
            .child(
                div()
                    .mx_auto()
                    .max_w(px(1180.))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .pb_3()
                            .border_b_1()
                            .border_color(rgb(EDGE))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        svg()
                                            .data(CRAB_MARK)
                                            .flex_none()
                                            .size(px(30.))
                                            .text_color(rgb(PINK)),
                                    )
                                    .child(
                                        div()
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .child("CRABTIME"),
                                            )
                                            .child(label("THE AFTER-HOURS JOURNAL")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_2()
                                    .child(nav(
                                        "nav-home",
                                        "Home",
                                        Route::Home,
                                        route == Route::Home,
                                    ))
                                    .child(nav(
                                        "nav-archive",
                                        "Archive",
                                        Route::Archive,
                                        matches!(route, Route::Archive | Route::Article(_)),
                                    ))
                                    .when(admin, |el| {
                                        el.child(nav(
                                            "nav-studio",
                                            "Studio",
                                            Route::Studio,
                                            matches!(route, Route::Studio | Route::StudioLibrary),
                                        ))
                                    })
                                    .child(nav("nav-lab", "Lab", Route::Lab, route == Route::Lab)),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .text_xs()
                                    .border_1()
                                    .border_color(rgb(EDGE))
                                    .text_color(rgb(if self.live { MINT } else { MUTED }))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div().size(px(5.)).rounded_full().bg(rgb(if self.live {
                                            MINT
                                        } else {
                                            MUTED
                                        })),
                                    )
                                    .child(self.status),
                            ),
                    )
                    .when(!self.live && !self.notice.is_empty(), |el| {
                        el.child(self.notice.clone())
                    })
                    .child(match route {
                        Route::Home => self.render_home(window, cx).into_any_element(),
                        Route::Archive => self.render_archive(window, cx).into_any_element(),
                        Route::Article(id) => self.render_article(id, cx).into_any_element(),
                        Route::Studio if admin => {
                            self.render_dashboard(window, cx).into_any_element()
                        }
                        Route::StudioLibrary if admin => {
                            self.render_library(window, cx).into_any_element()
                        }
                        Route::Studio | Route::StudioLibrary => panel()
                            .child("The writing studio requires a verified editor session.")
                            .into_any_element(),
                        Route::Lab => unreachable!("Lab uses a separate shell"),
                    })
                    .child(
                        div()
                            .mt_2()
                            .pt_3()
                            .border_t_1()
                            .border_color(rgb(EDGE))
                            .flex()
                            .flex_wrap()
                            .justify_between()
                            .gap_2()
                            .child(label("CRABTIME  /  END OF SIGNAL"))
                            .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                                "{}  ·  {DATABASE}  ·  {}",
                                updates::build_label(),
                                if admin { "Editor" } else { "Reader" }
                            ))),
                    ),
            );
        div()
            .relative()
            .size_full()
            .child(page)
            .children(self.update_panel.clone())
    }
}

impl Board {
    fn render_original_lab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.rows.as_ref().map_or(0, |rows| rows.note_count);
        let counter = self
            .rows
            .as_ref()
            .and_then(|rows| rows.counter)
            .map_or_else(|| "—".into(), |value| value.to_string());
        div().flex().flex_col().gap_4()
                    .child(div().text_sm().text_color(rgb(0xa9bbcc))
                        .child(format!("Database endpoint: {HOST} · {}", self.session)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_routes_preserve_full_post_ids() {
        for route in [
            Route::Home,
            Route::Archive,
            Route::Article(u128::MAX),
            Route::Studio,
            Route::StudioLibrary,
            Route::Lab,
        ] {
            assert_eq!(Route::from_fragment(&route.fragment()), route);
        }
        assert_eq!(Route::from_fragment("#/article/0"), Route::Home);
        assert_eq!(Route::from_fragment("#/article/not-an-id"), Route::Home);
    }
}
