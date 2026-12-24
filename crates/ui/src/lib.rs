mod after_dark;
mod blog;
mod cards;
mod lab;
mod session;
mod site;
pub mod updates;
mod workspace;
pub use lab::detached::{PopupHost, PopupLaunch, PopupSource, open_popup_view};
pub use workspace::Store as PreferenceStore;

use blog::{Editor, TextField};
use crabtime_stdb_client::{Client, DATABASE, Peer};
use gpui::{
    App, Bounds, ClickEvent, Context, Entity, EventEmitter, ScrollHandle, SharedString, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, point, prelude::*, px, rgb, size,
    svg,
};
use session::{Connection, JournalRows, JournalUpdate, Session};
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
    pub preferences: workspace::Store,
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
    pub popup: Option<PopupHost>,
}

pub fn open(
    cx: &mut App,
    connecting: impl Future<Output = Result<Client, String>> + 'static,
    options: Options,
) {
    cx.set_global(options.preferences);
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
        |_, cx| cx.new(|cx| Shell::new(connecting, options, cx)),
    );
    cx.spawn(async move |cx| -> gpui::Result<()> {
        let handle = result.await?;
        if let Some(listen) = listen {
            let app = cx.clone();
            listen(Box::new(move |route| {
                let _ = handle.update(&mut app.clone(), |shell, _, cx| shell.show(route, cx));
            }));
        }
        Ok(())
    })
    .detach_and_log_err(cx);
    cx.activate(true);
}

struct Navigate(Route);

struct Shell {
    journal: Entity<Journal>,
    lab: Entity<lab::Lab>,
    _session: Entity<Session>,
    route: Option<Route>,
    navigation: Option<Navigation>,
    update_panel: Option<Entity<updates::UpdatePanel>>,
}

impl Shell {
    fn new(
        connecting: impl Future<Output = Result<Client, String>> + 'static,
        options: Options,
        cx: &mut Context<Self>,
    ) -> Self {
        let route = options
            .navigation
            .as_ref()
            .map(|navigation| navigation.initial);
        let connection = Connection::new(options.session_name);
        let journal = cx.new(|cx| {
            Journal::new(
                connection.clone(),
                route,
                options
                    .navigation
                    .as_ref()
                    .map(|navigation| navigation.link),
                options.admin_ready,
                options.picture_picker,
                cx,
            )
        });
        let lab = cx.new(|cx| {
            lab::Lab::new(
                connection.clone(),
                options.diagnostics_folder,
                options.schema_editor,
                options.popup,
                options.trace,
                cx,
            )
        });
        cx.subscribe(&journal, |shell, _, request: &Navigate, cx| {
            shell.navigate(request.0, cx);
        })
        .detach();
        cx.subscribe(&lab, |shell, _, request: &Navigate, cx| {
            shell.navigate(request.0, cx);
        })
        .detach();
        let session = cx.new(|cx| {
            Session::new(
                connection,
                connecting,
                options.save_token,
                options.trace,
                journal.downgrade(),
                lab.downgrade(),
                cx,
            )
        });
        let update_panel = options.updates.map(|backend| {
            let journal = journal.downgrade();
            let lab = lab.downgrade();
            updates::in_app(
                backend,
                Rc::new(move |app| {
                    journal
                        .upgrade()
                        .is_some_and(|journal| journal.read(app).can_restart(app))
                        && lab
                            .upgrade()
                            .is_some_and(|lab| lab.read(app).can_restart(app))
                }),
                cx,
            )
        });
        Self {
            journal,
            lab,
            _session: session,
            route,
            navigation: options.navigation,
            update_panel,
        }
    }

    fn show(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route != Some(route) {
            self.route = Some(route);
            self.journal
                .update(cx, |journal, cx| journal.show(route, cx));
            cx.notify();
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.show(route, cx);
        if let Some(navigation) = &self.navigation {
            (navigation.push)(route);
        }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        #[cfg(target_arch = "wasm32")]
        if self.route != Some(Route::Lab) {
            lab::access::clear();
        }
        div()
            .relative()
            .size_full()
            .when(self.route == Some(Route::Lab), |el| {
                el.child(self.lab.clone())
            })
            .when(self.route != Some(Route::Lab), |el| {
                el.child(self.journal.clone())
            })
            .children(self.update_panel.clone())
    }
}

struct Journal {
    writing: workspace::Writing,
    inspection: lab::verification::NativeFrame,
    inspection_report: Option<lab::verification::NativeReport>,
    connection: Connection,
    rows: Option<JournalRows>,
    search: Entity<TextField>,
    library_search: Entity<TextField>,
    scroll: ScrollHandle,
    notice: String,
    route: Option<Route>,
    link: Option<fn(Route) -> Option<String>>,
    editor: Option<Editor>,
    opening_draft: Option<u128>,
    focus_opened_draft: bool,
    reader: Reader,
    admin_ready: Option<AdminReady>,
    picture_picker: Option<PicturePicker>,
    presence_task: Option<Task<()>>,
    peer_cursors: Vec<Peer>,
    cursor_sent: Option<(u128, u64, usize)>,
    editor_name: String,
    name_editor: Option<Entity<TextField>>,
    name_sent: bool,
}

impl EventEmitter<Navigate> for Journal {}

impl Journal {
    fn new(
        connection: Connection,
        route: Option<Route>,
        link: Option<fn(Route) -> Option<String>>,
        admin_ready: Option<AdminReady>,
        picture_picker: Option<PicturePicker>,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| TextField::search("Search titles and article text…", cx));
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        let library_search = cx.new(|cx| TextField::search("Find a post…", cx));
        cx.observe(&library_search, |_, _, cx| cx.notify()).detach();
        Self {
            writing: workspace::Writing::load(cx),
            inspection: Default::default(),
            inspection_report: None,
            connection,
            picture_picker,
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
            rows: None,
            search,
            library_search,
            scroll: ScrollHandle::new(),
            reader: Reader::default(),
            notice: String::new(),
            route,
            link,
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
        cx.emit(Navigate(route));
    }

    fn can_restart(&self, app: &App) -> bool {
        self.editor
            .as_ref()
            .is_none_or(|editor| editor.can_restart(app))
    }

    fn receive(&mut self, update: JournalUpdate, cx: &mut Context<Self>) {
        if let Some(connection) = update.connection {
            self.connection = connection;
        }
        if update.reset_presence {
            self.cursor_sent = None;
            self.peer_cursors.clear();
            self.name_sent = false;
        }
        if let Some(editor) = &mut self.editor {
            for result in update.writes {
                editor.finish(result);
            }
        }
        if let Some(rows) = update.rows {
            self.observe_rows(rows, cx);
        }
        if let Some(cursors) = update.cursors {
            self.peer_cursors = cursors;
        }
        // Reconcile the working copy only after the new snapshot and write
        // acknowledgements are both visible, especially after a replay.
        self.sync_draft(false, cx);
        cx.notify();
    }

    fn observe_rows(&mut self, rows: JournalRows, cx: &mut Context<Self>) {
        if rows.blog_admin {
            if self.connection.live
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
                            .update(cx, |journal, cx| journal.sync_draft(true, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
            }
        } else {
            if let Some(client) = &self.connection.client {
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

impl Render for Journal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use after_dark::{EDGE, MINT, MUTED, NIGHT, PINK, TEXT, action, label};
        let admin = self.rows.as_ref().is_some_and(|r| r.blog_admin);
        let route = self
            .route
            .unwrap_or(if admin { Route::Studio } else { Route::Home });
        #[cfg(target_arch = "wasm32")]
        if route != Route::Lab {
            self.journal_controls(route, admin, window, cx);
        }
        if let Some(client) = &self.connection.client
            && self.connection.live
            && self.rows.is_some()
            && !matches!(route, Route::Studio | Route::Lab)
        {
            client.read_site();
        }
        if route != Route::Studio || !admin {
            self.inspection_report = None;
        }
        if let Some(report) = &self.inspection_report {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(NIGHT))
                .child(div().p_2().child(button(
                    "studio-inspection-close",
                    "Back to Studio",
                    true,
                    cx.listener(|journal, _, _, cx| {
                        journal.inspection_report = None;
                        cx.notify();
                    }),
                )))
                .child(report.panel())
                .into_any_element();
        }
        if route == Route::Studio && std::mem::take(&mut self.focus_opened_draft) {
            self.focus_draft_title(window, cx);
        }
        if route == Route::Studio && admin && self.writing.quiet && self.editor.is_some() {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .bg(rgb(NIGHT))
                .text_color(rgb(TEXT))
                .child(div().flex_none().p_2().child(button(
                    "leave-focus",
                    "Exit focus mode",
                    true,
                    cx.listener(|journal, _, _, cx| {
                        journal.writing.quiet = false;
                        cx.notify();
                    }),
                )))
                .child(
                    div()
                        .id("focus-writing")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .px_4()
                        .child(self.render_dashboard(window, cx)),
                )
                .into_any_element();
        }
        self.writing.quiet = false;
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
                                    .text_color(rgb(if self.connection.live {
                                        MINT
                                    } else {
                                        MUTED
                                    }))
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div().size(px(5.)).rounded_full().bg(rgb(
                                            if self.connection.live { MINT } else { MUTED },
                                        )),
                                    )
                                    .child(self.connection.status),
                            ),
                    )
                    .when_some(
                        self.connection.issue.clone().or_else(|| {
                            (!self.connection.live && !self.notice.is_empty())
                                .then(|| self.notice.clone())
                        }),
                        |el, notice| el.child(notice),
                    )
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
                        Route::Lab => div().into_any_element(),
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
        page.into_any_element()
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
