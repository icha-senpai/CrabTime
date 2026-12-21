use crate::{Board, CRAB_MARK, DATABASE, Route};
use crabtime_domain::lab::{Action, Interface, KIT_VERSION, Theme, Tone, example};
use crabtime_stdb_client::{LabUpdate, LabWrite, LabWriteError, NativeUpdate, WorkbenchUpdate};
use gpui::{App, Context, Div, KeyBinding, Window, actions, div, point, prelude::*, px, rgb, svg};
use std::collections::VecDeque;

mod appearance;
pub(crate) mod horizon;
mod kit;
mod render;
mod shared;
mod workbench;
use kit::Tokens;
use render::{
    Condition, NativeProjection, Projection, RecordCommand, Renderer, Surface, ViewState,
};
use workbench::Workbench;

actions!(crabtime_lab, [NextControl, PreviousControl]);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", NextControl, Some("CrabTimeLab")),
        KeyBinding::new("shift-tab", PreviousControl, Some("CrabTimeLab")),
    ]);
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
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
    horizon: horizon::Portal,
    projection: Projection,
    native: NativeProjection,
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
        self.native = match update {
            NativeUpdate::Unavailable => NativeProjection::default(),
            NativeUpdate::Snapshot(rows) => rows.into(),
        };
    }

    pub fn connection_lost(&mut self) {
        self.ready = false;
        self.workflow_ready = false;
        self.native = NativeProjection::default();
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
        self.workbench.publication_result(attempt, &result);
        self.status = match result {
            Ok(ms) => {
                self.confirmed += 1;
                self.last_ack_ms = Some(ms);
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

impl Board {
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
        let tabs =
            div()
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
                }));
        let session = div()
            .flex()
            .items_center()
            .gap_2()
            .child(kit.badge(
                self.status,
                if self.live {
                    Tone::Success
                } else {
                    Tone::Warning
                },
            ))
            .child(kit.tab(
                "lab-back-to-journal",
                "Journal",
                false,
                cx.listener(|board, _, _, cx| board.navigate(Route::Home, cx)),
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
            .key_context("CrabTimeLab")
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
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
            .child(
                div()
                    .id("lab-content")
                    .flex_1()
                    .min_h(px(0.))
                    .when(!split_builder, |el| {
                        el.overflow_y_scroll().track_scroll(&self.scroll)
                    })
                    .when(split_builder, |el| el.overflow_hidden())
                    .when(self.dynamic_lab.tab != Tab::Horizon, |el| {
                        el.px(pad).py(px(if compact { 14. } else { 20. }))
                    })
                    .child(
                        div()
                            .w_full()
                            .when(self.dynamic_lab.tab != Tab::Horizon, |el| {
                                el.max_w(px(1400.))
                            })
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .when(split_builder, |el| el.h_full().min_h(px(0.)))
                            .when(
                                !self.live
                                    && !self.notice.is_empty()
                                    && self.dynamic_lab.tab != Tab::Horizon,
                                |el| el.child(kit.notice(self.notice.clone(), Tone::Warning)),
                            )
                            .child(match self.dynamic_lab.tab {
                                Tab::Original => self.render_original_lab(cx).into_any_element(),
                                Tab::Published => self.render_dynamic_lab(cx).into_any_element(),
                                Tab::Gallery => {
                                    self.render_lab_gallery(wide, cx).into_any_element()
                                }
                                Tab::Compose => {
                                    self.render_lab_compose(wide, cx).into_any_element()
                                }
                                Tab::Shared => self.render_shared_builder(cx).into_any_element(),
                                Tab::Horizon => self.render_horizon(window, cx).into_any_element(),
                            }),
                    ),
            )
    }

    fn open_lab_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.dynamic_lab.tab = tab;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    pub(crate) fn render_dynamic_lab(&self, cx: &mut Context<Self>) -> Div {
        let lab = &self.dynamic_lab;
        let kit = Tokens::from(Theme::Operations);
        let writable = lab.writable(self.live);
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
            workspace = workspace.child(
                Renderer {
                    surface: Surface::Live(*shown),
                    theme: interface.theme,
                    skin: lab.appearance.tokens(),
                    view: &lab.published_view,
                    projection: &lab.projection,
                    native: &lab.native,
                    condition: if lab.workflow_ready {
                        Condition::Normal
                    } else {
                        Condition::Offline
                    },
                    can_operate: *shown == revision
                        && lab.operable(self.live)
                        && !lab.appearance.previewing(),
                    can_counter: *shown == revision && writable && !lab.appearance.previewing(),
                    counter: lab.counter,
                    confirmation: lab.confirmation,
                }
                .interface(interface, cx),
            );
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
        if command.layout != self.dynamic_lab.revision
            || !self.dynamic_lab.operable(self.live)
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
        self.send_lab(
            command.layout,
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
            LabWrite::Record { .. } => lab.operable(self.live) && !lab.appearance.previewing(),
            LabWrite::Invoke(_) => lab.writable(self.live) && !lab.appearance.previewing(),
            _ => lab.writable(self.live),
        };
        let Some(client) = self
            .client
            .as_ref()
            .filter(|_| revision == lab.revision && allowed)
        else {
            return None;
        };
        lab.next_attempt += 1;
        let attempt = lab.next_attempt;
        let label = match &write {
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
