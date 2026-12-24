use crate::{
    CRAB_MARK, DATABASE, Navigate, Route,
    blog::TextField,
    session::{Connection, SandboxRows},
};
use crabtime_domain::lab::{
    Action, Component, Interface, KIT_VERSION, OpenAs, Theme, Tone, example,
};
use crabtime_stdb_client::{
    LabUpdate, LabWrite, LabWriteError, NativeUpdate, SharedUpdate, WorkbenchUpdate,
};
use gpui::{
    App, Context, Div, Entity, EventEmitter, KeyBinding, ScrollHandle, Window, actions, div, point,
    prelude::*, px, rgb, svg,
};
use std::{collections::VecDeque, path::PathBuf};

#[cfg(target_arch = "wasm32")]
pub(crate) mod access;
mod appearance;
pub mod detached;
pub(crate) mod horizon;
mod horizon_operations;
mod kit;
mod render;
mod sandbox;
mod shared;
pub(crate) mod verification;
mod workbench;
use kit::Tokens;
use render::{
    Condition, Intent, Intents, LayoutData, LayoutMode, NativeProjection, Opened, Projection,
    RecordCommand, Surface, ViewState,
};
use workbench::Workbench;

actions!(
    crabtime_lab,
    [NextControl, PreviousControl, ClosePresentation]
);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, Some("CrabTimeLab")),
        KeyBinding::new("shift-tab", PreviousControl, Some("CrabTimeLab")),
        KeyBinding::new("escape", ClosePresentation, Some("CrabTimeLab")),
    ]);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    Original,
    #[default]
    Published,
    Gallery,
    Compose,
    Shared,
    Horizon,
}

impl Tab {
    pub const ALL: [(&'static str, &'static str, Self); 6] = [
        ("lab-dynamic", "Workspace", Self::Published),
        ("lab-gallery", "Components", Self::Gallery),
        ("lab-compose", "Builder", Self::Compose),
        ("lab-shared", "Shared draft", Self::Shared),
        ("lab-original", "Sandbox", Self::Original),
        ("lab-horizon-os", "Horizon OS", Self::Horizon),
    ];
}

#[derive(Default)]
pub(crate) struct DynamicLab {
    pub tab: Tab,
    ready: bool,
    can_write: bool,
    revision: u64,
    displayed: Option<(u64, Interface)>,
    published_view: ViewState,
    workbench: Workbench,
    pub(crate) shared: shared::SharedBuilder,
    projection: Projection,
    native: NativeProjection,
    modules: Vec<crabtime_stdb_client::ModuleSnapshot>,
    native_ready: bool,
    workflow_ready: bool,
    operator: bool,
    confirmation: Option<RecordCommand>,
    tools_open: bool,
    inspector_open: bool,
    appearance: appearance::Appearance,
    events: VecDeque<String>,
    counter: Option<u64>,
    invalid: Option<&'static str>,
    next_attempt: u64,
    pending: Option<u64>,
    status: String,
    status_tone: Option<Tone>,
    accepted: u64,
    rejected: u64,
    confirmed: u64,
    unconfirmed: u64,
    last_ack_ms: Option<f64>,
    acknowledgements: VecDeque<f64>,
}

impl DynamicLab {
    pub fn observe(&mut self, update: LabUpdate) {
        let LabUpdate::Snapshot {
            published,
            counter,
            can_write,
        } = update
        else {
            self.ready = false;
            self.can_write = false;
            self.confirmation = None;
            self.workbench.interrupt_publication();
            return;
        };
        self.ready = true;
        self.can_write = can_write;
        self.counter = counter;
        let Some(published) = published else {
            self.revision = 0;
            self.displayed = None;
            self.workbench.close_live_project();
            self.published_view = ViewState::default();
            self.confirmation = None;
            self.invalid = None;
            return;
        };
        if self.revision != published.revision {
            self.revision = published.revision;
            self.confirmation = None;
            self.accept_definition(&published.definition);
        }
    }

    fn accept_definition(&mut self, definition: &str) {
        match Interface::decode(definition) {
            Ok(interface) => {
                self.published_view.adopt(&interface);
                self.workbench.observed(self.revision, &interface);
                self.displayed = Some((self.revision, interface));
                self.accepted += 1;
                self.invalid = None;
                self.log(format!(
                    "Subscription displayed layout revision {}",
                    self.revision
                ));
            }
            Err(reason) => {
                self.invalid = Some(reason);
                self.workbench.interrupt_publication();
            }
        }
    }

    pub fn observe_workbench(&mut self, update: WorkbenchUpdate) {
        if !matches!(&update,WorkbenchUpdate::Snapshot(rows) if rows.can_operate) {
            self.workbench.clear_private_forms();
        }
        match update {
            WorkbenchUpdate::Unavailable => {
                self.workflow_ready = false;
                self.confirmation = None;
            }
            WorkbenchUpdate::Snapshot(rows) => {
                self.workflow_ready = true;
                self.operator = rows.can_operate;
                let claimed = rows
                    .incidents
                    .iter()
                    .filter(|row| row.assignee.is_some())
                    .count();
                let approved = rows.requests.iter().filter(|row| row.approved).count();
                self.log(format!(
                    "Workflow subscription: {claimed} assigned, {approved} approved"
                ));
                self.projection = rows.into();
            }
        }
    }

    pub fn observe_native(&mut self, update: NativeUpdate) {
        self.native_ready = matches!(update, NativeUpdate::Snapshot(_));
        self.native = match update {
            NativeUpdate::Unavailable => NativeProjection::default(),
            NativeUpdate::Snapshot(rows) => rows.into(),
        };
    }

    pub fn connection_lost(&mut self) {
        self.workbench.clear_private_forms();
        self.modules.clear();
        self.ready = false;
        self.workflow_ready = false;
        self.native = NativeProjection::default();
        self.native_ready = false;
        self.confirmation = None;
        self.workbench.interrupt_publication();
        self.shared.disconnected();
        if let Some(attempt) = self.pending {
            self.finished(attempt, Err(LabWriteError::Unconfirmed));
        }
    }

    pub fn finished(&mut self, attempt: u64, result: Result<f64, LabWriteError>) {
        if self.pending != Some(attempt) {
            return;
        }
        self.pending = None;
        self.workbench.module_ack(attempt, result.is_ok());
        self.workbench.publication_result(attempt, &result);
        self.status = match result {
            Ok(ms) => {
                self.confirmed += 1;
                self.last_ack_ms = Some(ms);
                if ms.is_finite() && ms >= 0. {
                    if self.acknowledgements.len() == 32 {
                        self.acknowledgements.pop_front();
                    }
                    self.acknowledgements.push_back(ms);
                }
                self.status_tone = Some(Tone::Success);
                "Write confirmed.".into()
            }
            Err(LabWriteError::Rejected(reason)) => {
                self.rejected += 1;
                self.status_tone = Some(Tone::Danger);
                reason
            }
            Err(LabWriteError::Unconfirmed) => {
                self.unconfirmed += 1;
                self.status_tone = Some(Tone::Warning);
                "Write outcome unknown. Check the live revision and record before retrying.".into()
            }
        };
        self.log(format!("Write #{attempt}: {}", self.status));
    }

    fn log(&mut self, message: String) {
        const LIMIT: usize = 12;
        if self.events.len() == LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(message);
    }

    fn view_mut(&mut self, surface: Surface) -> Option<&mut ViewState> {
        match surface {
            Surface::Live(revision) => {
                self.confirmation = None;
                self.displayed
                    .as_ref()
                    .filter(|(shown, _)| *shown == revision)
                    .map(|_| &mut self.published_view)
            }
            Surface::Draft => Some(&mut self.workbench.preview_view),
            Surface::Gallery => Some(&mut self.workbench.gallery_view),
            Surface::Shared => Some(&mut self.shared.preview),
        }
    }

    fn definition(&self, surface: Surface) -> Option<&Interface> {
        match surface {
            Surface::Live(revision) => self
                .displayed
                .as_ref()
                .filter(|(shown, _)| *shown == revision)
                .map(|(_, interface)| interface),
            Surface::Shared => self.shared.definition(),
            _ => self.workbench.definition(surface),
        }
    }

    fn view(&self, surface: Surface) -> &ViewState {
        match surface {
            Surface::Live(_) => &self.published_view,
            Surface::Draft => &self.workbench.preview_view,
            Surface::Gallery => &self.workbench.gallery_view,
            Surface::Shared => &self.shared.preview,
        }
    }

    fn writable(&self, journal_live: bool) -> bool {
        self.layout_write_block(journal_live).is_none()
    }

    fn layout_write_block(&self, journal_live: bool) -> Option<&'static str> {
        if !journal_live || !self.ready {
            Some("The layout feed is unavailable. Local editing and preview still work.")
        } else if !self.can_write {
            Some("Read-only session. Open the Windows client as the Lab administrator to publish.")
        } else if self.pending.is_some() {
            Some("Another write is waiting for the server.")
        } else {
            None
        }
    }

    fn operable(&self, journal_live: bool) -> bool {
        journal_live
            && self.ready
            && self.workflow_ready
            && self.operator
            && self.invalid.is_none()
            && self.pending.is_none()
    }
}

pub(super) struct Lab {
    #[cfg(target_arch = "wasm32")]
    access: access::Frame,
    trace: Option<fn(&str)>,
    notes: Entity<TextField>,
    saved_notes: u64,
    command_query: Entity<TextField>,
    verification: verification::Monitor,
    connection: Connection,
    dynamic_lab: DynamicLab,
    horizon: Entity<horizon::Portal>,
    sandbox: Entity<sandbox::Sandbox>,
    lab_label: Entity<TextField>,
    shared_text: Entity<TextField>,
    scroll: ScrollHandle,
    schema_editor: Option<fn()>,
    popup: Option<detached::PopupHost>,
}

impl EventEmitter<Navigate> for Lab {}

impl Render for Lab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(client) = &self.connection.client
            && self.connection.live
        {
            if self.dynamic_lab.tab == Tab::Original {
                client.open_sandbox();
            } else {
                client.open_workspace();
            }
        }
        if !self.verification.is_open() {
            self.begin_inspection();
        }
        if self.in_workbench() {
            self.restore_form_focus(window, cx);
            #[cfg(target_arch = "wasm32")]
            self.access.status.replace(format!(
                "{} {}",
                self.connection.status, self.dynamic_lab.status
            ));
            let view = self.render_workbench(window, cx).into_any_element();
            #[cfg(target_arch = "wasm32")]
            self.access.finish(window, cx);
            view
        } else {
            #[cfg(target_arch = "wasm32")]
            {
                self.access.status.replace(self.connection.status.into());
                for (_, label, tab) in Tab::ALL {
                    self.access.add(label, None, true, move |lab, _, cx| {
                        lab.open_lab_tab(tab, cx)
                    });
                }
                if self.dynamic_lab.tab == Tab::Published && !self.verification.is_open() {
                    self.access.add("Workbench", None, true, |lab, w, cx| {
                        lab.enter_workbench(w, cx)
                    });
                    if self
                        .dynamic_lab
                        .displayed
                        .as_ref()
                        .is_some_and(|(_, layout)| layout.project.is_some())
                    {
                        self.access
                            .add("Open application", None, true, |lab, w, cx| {
                                lab.open_live_project(w, cx)
                            });
                    }
                }
                self.access.finish(window, cx);
            }
            self.render_lab_shell(window, cx).into_any_element()
        }
    }
}

impl Lab {
    fn layout_data(&self, surface: Surface) -> Option<LayoutData<'_>> {
        let lab = &self.dynamic_lab;
        match surface {
            Surface::Live(revision) => Some(LayoutData {
                interface: lab.definition(surface)?,
                projection: &lab.projection,
                native: &lab.native,
                mode: LayoutMode {
                    surface,
                    skin: lab.appearance.tokens(),
                    condition: if lab.workflow_ready {
                        Condition::Normal
                    } else {
                        Condition::Offline
                    },
                    can_operate: revision == lab.revision
                        && lab.operable(self.connection.live)
                        && !lab.appearance.previewing(),
                    can_counter: revision == lab.revision
                        && lab.writable(self.connection.live)
                        && !lab.appearance.previewing(),
                    simulate: false,
                    counter: lab.counter,
                    confirmation: lab.confirmation,
                },
            }),
            Surface::Shared => lab.shared.layout_data(lab),
            _ => lab.workbench.layout_data(lab, surface),
        }
    }

    fn active_surface(&self) -> Option<Surface> {
        Some(match self.dynamic_lab.tab {
            Tab::Published => Surface::Live(self.dynamic_lab.displayed.as_ref()?.0),
            Tab::Compose => Surface::Draft,
            Tab::Gallery => Surface::Gallery,
            Tab::Shared => Surface::Shared,
            Tab::Original | Tab::Horizon => return None,
        })
    }

    fn layout_intents(cx: &Context<Self>) -> Intents {
        let lab = cx.entity().downgrade();
        Intents::new(move |surface, intent, _, cx| {
            let _ = lab.update(cx, |lab, cx| lab.layout_intent(surface, intent, cx));
        })
    }

    fn layout_intent(&mut self, surface: Surface, intent: Intent, cx: &mut Context<Self>) {
        let before = self.layout_data(surface).map(|data| data.mode);
        let attempts = self.dynamic_lab.next_attempt;
        self.apply_intent(surface, intent, cx);
        if let Some(before) = before
            && let Some(after) = self.layout_data(surface).map(|data| data.mode)
        {
            self.verification.observe_intent(
                intent,
                before,
                after,
                attempts != self.dynamic_lab.next_attempt,
                self.dynamic_lab.workbench.preview_epoch,
            );
        }
    }

    fn apply_intent(&mut self, surface: Surface, intent: Intent, cx: &mut Context<Self>) {
        match intent {
            Intent::Navigate(target) => {
                if self
                    .dynamic_lab
                    .definition(surface)
                    .is_some_and(|interface| {
                        interface.chrome.screen_tabs && interface.screen(target).is_some()
                    })
                {
                    let origin = self.dynamic_lab.view(surface).screen;
                    if let Some(origin) = origin
                        && let Some(view) = self.dynamic_lab.view_mut(surface)
                    {
                        view.carry_selection(origin, target);
                    }
                    self.navigate_lab_preview(surface, target, cx);
                }
            }
            Intent::Filter {
                screen,
                source,
                filter,
            } => {
                if let Some(sample) = self.dynamic_lab.workbench.sample_mut(surface) {
                    sample.confirmation = None;
                }
                if let Some(view) = self.dynamic_lab.view_mut(surface) {
                    view.filter(screen, source, filter);
                }
            }
            Intent::Select {
                screen,
                source,
                record,
            } => {
                if let Some(sample) = self.dynamic_lab.workbench.sample_mut(surface) {
                    sample.confirmation = None;
                }
                if let Some(view) = self.dynamic_lab.view_mut(surface) {
                    view.select(screen, source, record);
                }
            }
            Intent::Activate {
                screen,
                node,
                action,
                record,
            } => {
                let Some(interface) = self.dynamic_lab.definition(surface) else {
                    return;
                };
                if !interface.screen(screen).is_some_and(|screen| {
                    screen.sections.iter().flat_map(|section| &section.nodes).any(|candidate| {
                        candidate.id == node && matches!(candidate.component, Component::Button { action: existing, .. } if existing == action)
                    })
                }) {
                    return; // A detached or queued intent may refer to an older definition.
                }
                if let Some((target, appearance)) = action.destination() {
                    if interface.screen(target).is_none() {
                        return;
                    }
                    let mode = appearance.resolve(cfg!(target_arch = "wasm32"));
                    match mode {
                        OpenAs::Page => {
                            if let Some(view) = self.dynamic_lab.view_mut(surface) {
                                view.carry_selection(screen, target);
                            }
                            self.navigate_lab_preview(surface, target, cx);
                        }
                        OpenAs::SeparateWindow => {
                            self.open_layout_window(surface, screen, target, cx)
                        }
                        _ => {
                            if let Some(view) = self.dynamic_lab.view_mut(surface) {
                                view.open(Opened {
                                    origin: (screen, node),
                                    screen: target,
                                    mode,
                                });
                            }
                        }
                    }
                } else if let Surface::Live(revision) = surface {
                    if matches!(action, Action::Increment | Action::Reset) {
                        self.send_lab(revision, LabWrite::Invoke(node), cx);
                    } else if let Some((record, record_revision)) = record {
                        self.request_record(
                            RecordCommand {
                                surface,
                                node,
                                record,
                                record_revision,
                                action,
                            },
                            cx,
                        );
                    }
                } else if let Some(sample) = self.dynamic_lab.workbench.sample_mut(surface) {
                    if matches!(action, Action::Increment | Action::Reset) {
                        sample.counter_action(action);
                    } else if let Some((record, record_revision)) = record {
                        let command = RecordCommand {
                            surface,
                            node,
                            record,
                            record_revision,
                            action,
                        };
                        if action == Action::ApproveRequest {
                            sample.confirmation = Some(command);
                        } else {
                            let error = sample.record_action(command).err();
                            if let Some(view) = self.dynamic_lab.view_mut(surface) {
                                view.issue = error.map(str::to_owned);
                            }
                        }
                    }
                }
            }
            Intent::Confirm(command) if self.dynamic_lab.confirmation == Some(command) => {
                self.dynamic_lab.confirmation = None;
                self.commit_record(command, cx);
            }
            Intent::Confirm(command) => {
                if let Some(sample) = self.dynamic_lab.workbench.sample_mut(surface)
                    && sample.confirmation == Some(command)
                {
                    sample.confirmation = None;
                    let error = sample.record_action(command).err();
                    if let Some(view) = self.dynamic_lab.view_mut(surface) {
                        view.issue = error.map(str::to_owned);
                    }
                }
            }
            Intent::CancelConfirmation => match surface {
                Surface::Live(_) => self.dynamic_lab.confirmation = None,
                _ => {
                    if let Some(sample) = self.dynamic_lab.workbench.sample_mut(surface) {
                        sample.confirmation = None;
                    }
                }
            },
            Intent::Dismiss => {
                if let Some(view) = self.dynamic_lab.view_mut(surface) {
                    view.opened = None;
                    view.issue = None;
                }
            }
        }
        cx.notify();
    }

    pub fn new(
        connection: Connection,
        diagnostics_folder: Option<PathBuf>,
        schema_editor: Option<fn()>,
        popup: Option<detached::PopupHost>,
        trace: Option<fn(&str)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let lab_label = cx.new(|cx| TextField::search("Enter a title or label…", cx));
        let command_query = cx.new(|cx| {
            TextField::search("Search…", cx).themed(crabtime_studio::Palette {
                surface: 0x101216,
                border: 0x343a45,
                muted: 0x9aa4b6,
                accent: 0xfb839d,
                ..Default::default()
            })
        });
        cx.observe(&command_query, |lab, _, cx| {
            lab.query_changed();
            cx.notify()
        })
        .detach();
        let notes = cx.new(|cx| {
            TextField::body(&Default::default(), cx)
                .with_body_placeholder("Write a local project brief…")
        });
        cx.observe(&notes, |_, _, cx| cx.notify()).detach();
        let saved_notes = notes.read(cx).generation();
        cx.observe(&lab_label, |_, _, cx| cx.notify()).detach();
        let shared_text = cx.new(|cx| TextField::search("Enter text…", cx));
        cx.observe(&shared_text, |_, _, cx| cx.notify()).detach();
        Self {
            #[cfg(target_arch = "wasm32")]
            access: Default::default(),
            trace,
            notes,
            saved_notes,
            command_query,
            verification: verification::Monitor::default(),
            horizon: cx.new(|_| horizon::Portal::new(horizon::Operation::default())),
            sandbox: cx.new(|cx| sandbox::Sandbox::new(connection.clone(), diagnostics_folder, cx)),
            connection,
            dynamic_lab: DynamicLab::default(),
            lab_label,
            shared_text,
            scroll: ScrollHandle::new(),
            schema_editor,
            popup,
        }
    }

    pub fn can_restart(&self, app: &App) -> bool {
        self.notes.read(app).generation() == self.saved_notes
            && !self.notes.read(app).input_busy()
            && self.sandbox.read(app).can_restart(app)
            && self.dynamic_lab.pending.is_none()
            && self.dynamic_lab.shared.can_restart()
            && self.dynamic_lab.workbench.can_restart(
                self.dynamic_lab
                    .displayed
                    .as_ref()
                    .map(|(_, interface)| interface),
            )
    }

    pub fn connected(&mut self, connection: Connection, lost: bool, cx: &mut Context<Self>) {
        self.sandbox
            .update(cx, |sandbox, cx| sandbox.connected(connection.clone(), cx));
        self.connection = connection;
        if lost {
            self.dynamic_lab.connection_lost();
            self.verification.sync_shared(None);
        }
        cx.notify();
    }

    pub fn observe_sandbox(&mut self, rows: SandboxRows, cx: &mut Context<Self>) {
        self.sandbox
            .update(cx, |sandbox, cx| sandbox.observe(rows, cx));
    }

    pub fn sandbox_finished(&mut self, result: Result<f64, String>, cx: &mut Context<Self>) {
        self.sandbox
            .update(cx, |sandbox, cx| sandbox.finished(result, cx));
    }

    pub fn workspace_finished(
        &mut self,
        attempt: u64,
        result: Result<f64, LabWriteError>,
        cx: &mut Context<Self>,
    ) {
        self.dynamic_lab.finished(attempt, result);
        cx.notify();
    }

    pub fn shared_finished(
        &mut self,
        attempt: u64,
        result: Result<(), LabWriteError>,
        cx: &mut Context<Self>,
    ) {
        self.dynamic_lab.shared.finished(attempt, result);
        cx.notify();
    }

    pub fn observe_workspace(
        &mut self,
        lab: Option<LabUpdate>,
        workbench: Option<WorkbenchUpdate>,
        native: Option<NativeUpdate>,
        modules: Option<Vec<crabtime_stdb_client::ModuleSnapshot>>,
        shared: Option<SharedUpdate>,
        cx: &mut Context<Self>,
    ) {
        if let Some(lab) = lab {
            self.dynamic_lab.observe(lab);
        }
        if let Some(workbench) = workbench {
            self.dynamic_lab.observe_workbench(workbench);
        }
        if let Some(native) = native {
            self.dynamic_lab.observe_native(native);
        }
        if let Some(rows) = modules {
            if let Some(trace) = self.trace {
                trace(&format!("modules={}", rows.len()));
                for (index, row) in rows.iter().enumerate() {
                    if row.changed_bytes > 0 {
                        trace(&format!(
                            "module_update={index}:{}:{}",
                            row.layout_revision, row.state.revision
                        ));
                    }
                }
            }
            if rows.is_empty() {
                self.dynamic_lab.workbench.clear_private_forms();
            }
            self.dynamic_lab.modules = rows;
        }
        if let Some(shared) = shared {
            self.dynamic_lab.shared.observe(shared);
            self.verification
                .sync_shared(self.dynamic_lab.shared.revision());
        }
        cx.notify();
    }

    pub(crate) fn render_lab_shell(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let kit = Tokens::from(Theme::Operations);
        let compact = window.viewport_size().width < px(720.);
        let wide =
            window.viewport_size().width >= px(1000.) && window.viewport_size().height >= px(580.);
        let split_builder =
            wide && self.dynamic_lab.tab == Tab::Compose && self.dynamic_lab.workbench.has_draft();
        let pad = px(if compact { 12. } else { 24. });
        let brand = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                svg()
                    .data(CRAB_MARK)
                    .size(px(24.))
                    .text_color(rgb(kit.text)),
            )
            .child(kit.heading("CrabTime Lab"));
        let tabs = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .children(Tab::ALL.into_iter().map(|(id, label, tab)| {
                kit.tab(
                    id,
                    label,
                    self.dynamic_lab.tab == tab,
                    cx.listener(move |board, _, _, cx| board.open_lab_tab(tab, cx)),
                )
            }))
            .when(self.can_verify() || self.verification.is_open(), |tabs| {
                tabs.child(kit.tab(
                    "lab-verify",
                    if self.verification.is_open() {
                        "Back to layout"
                    } else {
                        "Verify"
                    },
                    self.verification.is_open(),
                    cx.listener(|lab, _, _, cx| lab.toggle_verification(cx)),
                ))
            });
        let session = div()
            .flex()
            .items_center()
            .gap_2()
            .child(kit.badge(
                self.connection.status,
                if self.connection.live {
                    Tone::Success
                } else {
                    Tone::Warning
                },
            ))
            .child(kit.tab(
                "lab-back-to-journal",
                "Journal",
                false,
                cx.listener(|_, _, _, cx| cx.emit(Navigate(Route::Home))),
            ));
        let nav = if compact {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(kit.toolbar().child(brand).child(session))
                .child(tabs)
        } else {
            kit.toolbar().child(brand).child(tabs).child(session)
        };

        div()
            .id("crabtime-lab")
            .relative()
            .key_context("CrabTimeLab")
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|lab, _: &ClosePresentation, _, cx| {
                if let Some(surface) = lab.active_surface() {
                    lab.layout_intent(surface, Intent::Dismiss, cx);
                }
            }))
            .size_full()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .bg(rgb(kit.canvas))
            .text_color(rgb(kit.text))
            .child(
                div()
                    .flex_none()
                    .border_b_1()
                    .border_color(rgb(kit.border))
                    .px(pad)
                    .py_2()
                    .child(div().w_full().max_w(px(1400.)).mx_auto().child(nav)),
            )
            .when_some(
                self.verification
                    .panel(kit, cx, |lab| &mut lab.verification),
                |el, panel| el.child(panel),
            )
            .when(!self.verification.is_open(), |el| {
                el.child(
                    div()
                        .id("lab-content")
                        .flex_1()
                        .min_h(px(0.))
                        .when(
                            !split_builder && self.dynamic_lab.tab != Tab::Horizon,
                            |el| el.overflow_y_scroll().track_scroll(&self.scroll),
                        )
                        .when(split_builder, |el| el.overflow_hidden())
                        .when(self.dynamic_lab.tab != Tab::Horizon, |el| {
                            el.px(pad).py(px(if compact { 14. } else { 20. }))
                        })
                        .child(
                            div()
                                .w_full()
                                .when(self.dynamic_lab.tab == Tab::Horizon, |el| {
                                    el.h_full().min_h(px(0.))
                                })
                                .when(self.dynamic_lab.tab != Tab::Horizon, |el| {
                                    el.max_w(px(1400.))
                                })
                                .mx_auto()
                                .flex()
                                .flex_col()
                                .gap_4()
                                .when(split_builder, |el| el.h_full().min_h(px(0.)))
                                .when_some(
                                    self.connection
                                        .issue
                                        .as_ref()
                                        .filter(|_| self.dynamic_lab.tab != Tab::Horizon),
                                    |el, issue| el.child(kit.notice(issue.clone(), Tone::Warning)),
                                )
                                .child(match self.dynamic_lab.tab {
                                    Tab::Original => self.sandbox.clone().into_any_element(),
                                    Tab::Published => {
                                        self.render_dynamic_lab(cx).into_any_element()
                                    }
                                    Tab::Gallery => {
                                        self.render_lab_gallery(wide, cx).into_any_element()
                                    }
                                    Tab::Compose => {
                                        self.render_lab_compose(wide, cx).into_any_element()
                                    }
                                    Tab::Shared => {
                                        self.render_shared_builder(cx).into_any_element()
                                    }
                                    Tab::Horizon => self.horizon.clone().into_any_element(),
                                }),
                        ),
                )
            })
            .children(
                self.active_surface()
                    .filter(|_| !self.verification.is_open())
                    .and_then(|surface| {
                        let data = self.layout_data(surface)?;
                        data.renderer(self.dynamic_lab.view(surface), Self::layout_intents(cx))
                            .inspect(&self.verification.frame)
                            .overlay(data.interface)
                    }),
            )
    }

    fn open_lab_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.verification.close();
        self.dynamic_lab.tab = tab;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    pub(crate) fn render_dynamic_lab(&self, cx: &mut Context<Self>) -> Div {
        let lab = &self.dynamic_lab;
        let kit = Tokens::from(Theme::Operations);
        let writable = lab.writable(self.connection.live);
        let revision = lab.revision;
        let display = lab.displayed.as_ref();
        let can_manage = lab.ready && lab.can_write;
        let role = if can_manage {
            "Layout admin"
        } else if lab.workflow_ready && lab.operator {
            "Operator"
        } else {
            "Read-only"
        };
        let mut workspace = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                kit.toolbar()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap_2()
                            .child(kit.control(
                                "open-workbench",
                                "Workbench",
                                Tone::Accent,
                                false,
                                true,
                                cx.listener(|lab, _, window, cx| lab.enter_workbench(window, cx)),
                            ))
                            .when(
                                display.is_some_and(|(_, layout)| layout.project.is_some()),
                                |el| {
                                    el.child(kit.control(
                                        "open-live-app",
                                        "Open application",
                                        Tone::Accent,
                                        false,
                                        true,
                                        cx.listener(|lab, _, window, cx| {
                                            lab.open_live_project(window, cx)
                                        }),
                                    ))
                                },
                            )
                            .child(kit.caption("PUBLISHED"))
                            .child(kit.badge(role, Tone::Neutral))
                            .when_some(display, |el, (shown, _)| {
                                el.child(kit.caption(format!("Rev {shown}")))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_wrap()
                            .gap_2()
                            .when(can_manage, |el| {
                                el.child(kit.tab(
                                    "lab-layout-tools",
                                    "Layout tools",
                                    lab.tools_open,
                                    cx.listener(|board, _, _, cx| {
                                        board.dynamic_lab.tools_open =
                                            !board.dynamic_lab.tools_open;
                                        cx.notify();
                                    }),
                                ))
                            })
                            .child(kit.tab(
                                "lab-inspector-toggle",
                                "Inspector",
                                lab.inspector_open,
                                cx.listener(|board, _, _, cx| {
                                    board.dynamic_lab.inspector_open =
                                        !board.dynamic_lab.inspector_open;
                                    cx.notify();
                                }),
                            ))
                            .when(display.is_some(), |el| {
                                el.child(kit.tab(
                                    "lab-appearance-toggle",
                                    "Appearance",
                                    lab.appearance.open,
                                    cx.listener(|board, _, _, cx| {
                                        board.dynamic_lab.appearance.toggle();
                                        cx.notify();
                                    }),
                                ))
                            }),
                    ),
            )
            .when(can_manage && lab.tools_open, |el| {
                el.child(
                    kit.panel()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(kit.control(
                            "dynamic-open-compose",
                            "Open builder",
                            Tone::Accent,
                            false,
                            true,
                            cx.listener(|board, _, _, cx| board.open_lab_tab(Tab::Compose, cx)),
                        ))
                        .child(kit.control(
                            "dynamic-rollback",
                            "Restore previous layout",
                            Tone::Neutral,
                            false,
                            writable && revision > 1,
                            cx.listener(move |board, _, _, cx| {
                                if revision > 1 {
                                    board.send_lab(revision, LabWrite::Rollback(revision - 1), cx);
                                }
                            }),
                        ))
                        .child(kit.control(
                            "dynamic-publish-starter",
                            "Publish starter",
                            Tone::Neutral,
                            false,
                            writable,
                            cx.listener(move |board, _, _, cx| {
                                board.send_lab(revision, LabWrite::Publish(example(false)), cx);
                            }),
                        ))
                        .child(kit.control(
                            "dynamic-publish-alternate",
                            "Publish alternate",
                            Tone::Neutral,
                            false,
                            writable,
                            cx.listener(move |board, _, _, cx| {
                                board.send_lab(revision, LabWrite::Publish(example(true)), cx);
                            }),
                        )),
                )
            })
            .when(lab.inspector_open, |el| {
                el.child(self.render_lab_inspector(kit))
            })
            .when(lab.appearance.open && display.is_some(), |el| {
                el.child(self.render_appearance(kit, cx))
            })
            .when_some(lab.invalid, |el, issue| {
                el.child(kit.notice(
                    format!("Revision {revision} could not be displayed: {issue}."),
                    Tone::Danger,
                ))
            })
            .when(
                lab.status_tone.is_some_and(|tone| tone != Tone::Success),
                |el| {
                    el.child(
                        kit.notice(lab.status.clone(), lab.status_tone.unwrap_or(Tone::Neutral)),
                    )
                },
            );
        if let Some((shown, interface)) = display {
            let tokens: Tokens = interface.theme.into();
            if interface.version == KIT_VERSION && !lab.workflow_ready {
                workspace = workspace.child(tokens.notice("Workflow data is unavailable. Layouts can still be inspected; record actions are disabled.", Tone::Warning));
            }
            if let Some(layout) = self.layout_data(Surface::Live(*shown)) {
                workspace = workspace.child(
                    layout
                        .renderer(&lab.published_view, Self::layout_intents(cx))
                        .inspect(&self.verification.frame)
                        .interface(interface),
                );
            }
        } else if lab.invalid.is_none() {
            let (title, description) = if lab.ready {
                (
                    "Nothing published yet",
                    "Build a workspace or load one of the sample patterns to get started.",
                )
            } else {
                (
                    "Waiting for the workspace",
                    "There is no layout feed yet. The component gallery and local drafts still work.",
                )
            };
            workspace = workspace.child(
                kit.panel()
                    .p_6()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(kit.title(title))
                    .child(kit.secondary(description))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(kit.control(
                                "workspace-start-builder",
                                "Open builder",
                                Tone::Accent,
                                false,
                                true,
                                cx.listener(|board, _, _, cx| board.open_lab_tab(Tab::Compose, cx)),
                            ))
                            .child(kit.control(
                                "workspace-open-gallery",
                                "Browse components",
                                Tone::Neutral,
                                false,
                                true,
                                cx.listener(|board, _, _, cx| board.open_lab_tab(Tab::Gallery, cx)),
                            )),
                    ),
            );
        }
        workspace
    }

    fn render_lab_inspector(&self, kit: Tokens) -> Div {
        let lab = &self.dynamic_lab;
        kit.panel()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                kit.toolbar()
                    .child(kit.heading("Session inspector"))
                    .child(kit.caption(DATABASE)),
            )
            .child(kit.secondary(format!(
                "{} valid revisions · {} confirmed · {} rejected · {} unconfirmed · last ack {}",
                lab.accepted, lab.confirmed, lab.rejected, lab.unconfirmed,
                lab.last_ack_ms.map_or_else(|| "—".into(), |ms| format!("{ms:.1} ms"))
            )))
            .children(
                lab.events
                    .iter()
                    .rev()
                    .take(6)
                    .cloned()
                    .map(|event| kit.secondary(event)),
            )
    }

    fn request_record(&mut self, command: RecordCommand, cx: &mut Context<Self>) {
        if command.surface != Surface::Live(self.dynamic_lab.revision)
            || !self.dynamic_lab.operable(self.connection.live)
            || self.dynamic_lab.appearance.previewing()
        {
            return;
        }
        if command.action == Action::ApproveRequest {
            self.dynamic_lab.confirmation = Some(command);
            cx.notify();
        } else {
            self.commit_record(command, cx);
        }
    }

    fn commit_record(&mut self, command: RecordCommand, cx: &mut Context<Self>) {
        let Surface::Live(layout) = command.surface else {
            return;
        };
        self.send_lab(
            layout,
            LabWrite::Record {
                node: command.node,
                id: command.record,
                revision: command.record_revision,
            },
            cx,
        );
    }

    fn send_lab(&mut self, revision: u64, write: LabWrite, cx: &mut Context<Self>) {
        let _ = self.queue_lab(revision, write, cx);
    }

    fn queue_lab(&mut self, revision: u64, write: LabWrite, cx: &mut Context<Self>) -> Option<u64> {
        let lab = &mut self.dynamic_lab;
        let allowed = match write {
            LabWrite::Workflow(_) | LabWrite::Record { .. } => {
                lab.operable(self.connection.live) && !lab.appearance.previewing()
            }
            LabWrite::Invoke(_) => {
                lab.writable(self.connection.live) && !lab.appearance.previewing()
            }
            _ => lab.writable(self.connection.live),
        };
        let Some(client) = self
            .connection
            .client
            .as_ref()
            .filter(|_| revision == lab.revision && allowed)
        else {
            return None;
        };
        lab.next_attempt += 1;
        let attempt = lab.next_attempt;
        if let LabWrite::Workflow(call) = &write
            && let Some(trace) = self.trace
        {
            trace(&format!(
                "module_dispatch={attempt}:{revision}:{}",
                call.expected
            ));
        }
        let label = match &write {
            LabWrite::Workflow(_) => "run application workflow".into(),
            LabWrite::Publish(_) => "publish layout".into(),
            LabWrite::Rollback(target) => format!("restore revision {target}"),
            LabWrite::Invoke(node) => format!("invoke counter control #{node}"),
            LabWrite::Record { node, id, revision } => {
                format!("invoke control #{node} on record #{id} at revision {revision}")
            }
        };
        let sent = match client.write_lab(attempt, revision, write) {
            Ok(()) => {
                lab.pending = Some(attempt);
                lab.status = "Waiting for the server…".into();
                lab.status_tone = Some(Tone::Neutral);
                lab.log(format!("Write #{attempt} at layout {revision}: {label}"));
                Some(attempt)
            }
            Err(error) => {
                lab.status = error;
                lab.status_tone = Some(Tone::Danger);
                None
            }
        };
        cx.notify();
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_selected_screen_and_last_valid_definition() {
        let mut lab = DynamicLab {
            revision: 1,
            ..DynamicLab::default()
        };
        lab.accept_definition(&example(false));
        lab.published_view.screen = Some(2);
        lab.revision = 2;
        lab.accept_definition(&example(true));
        assert_eq!(lab.published_view.screen, Some(2));
        lab.revision = 3;
        lab.accept_definition("broken");
        assert_eq!(lab.displayed.as_ref().unwrap().0, 2);
        assert!(lab.invalid.is_some());
        lab.revision = 4;
        lab.accept_definition(&example(false));
        assert_eq!(lab.displayed.as_ref().unwrap().0, 4);
        assert!(lab.invalid.is_none());
    }

    #[test]
    fn disconnect_marks_pending_write_unknown_and_ignores_late_results() {
        let mut lab = DynamicLab {
            ready: true,
            can_write: true,
            pending: Some(1),
            ..DynamicLab::default()
        };
        lab.connection_lost();
        assert!(!lab.writable(true));
        lab.finished(1, Ok(10.0));
        assert_eq!(lab.unconfirmed, 1);
        assert_eq!(lab.confirmed, 0);
    }
}
