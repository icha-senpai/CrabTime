use super::{
    Lab, Tab, Tokens,
    render::{Condition, EditSelection, LayoutData, LayoutMode, SampleState, Surface, ViewState},
};
use crabtime_domain::lab::{Interface, Layout, Theme, Tone, shared};
use crabtime_stdb_client::{
    LabWriteError, SharedDraftView, SharedUpdate, SharedWrite, collaborator_identity,
};
use gpui::{ClipboardItem, Context, Div, ElementId, div, prelude::*, px};

#[derive(Default)]
pub(crate) struct SharedBuilder {
    snapshot: Option<SharedDraftView>,
    interface: Option<Interface>,
    ready: bool,
    next: u64,
    pending: Option<u64>,
    status: Option<(String, Tone)>,
    section: Option<u16>,
    input: Option<Input>,
    pub(super) preview: ViewState,
    samples: SampleState,
}

#[derive(Clone)]
enum Input {
    Invite,
    Title(String),
    Label { node: u16, before: String },
}

impl SharedBuilder {
    pub(super) fn revision(&self) -> Option<u64> {
        self.snapshot.as_ref().map(|view| view.draft.revision)
    }

    pub(super) fn layout_data<'a>(&'a self, lab: &'a super::DynamicLab) -> Option<LayoutData<'a>> {
        let interface = self.definition()?;
        let projection = if lab.workflow_ready && lab.projection.initialized() {
            &lab.projection
        } else {
            &self.samples.projection
        };
        Some(LayoutData {
            interface,
            projection,
            native: &lab.native,
            mode: LayoutMode {
                surface: Surface::Shared,
                skin: None,
                condition: Condition::Normal,
                can_operate: false,
                can_counter: false,
                simulate: false,
                counter: None,
                confirmation: None,
            },
        })
    }

    pub(super) fn definition(&self) -> Option<&Interface> {
        self.interface.as_ref()
    }

    pub(super) fn can_restart(&self) -> bool {
        self.pending.is_none() && self.input.is_none()
    }

    pub(crate) fn observe(&mut self, update: SharedUpdate) {
        let SharedUpdate::Snapshot(row) = update else {
            self.disconnected();
            return;
        };
        self.ready = true;
        self.interface = row
            .as_ref()
            .and_then(|view| shared::decode(&view.draft.definition).ok());
        self.snapshot = row;
        if let Some(interface) = &self.interface {
            self.preview.adopt(interface);
            if let Some(screen) = interface.screen(interface.home)
                && !screen
                    .sections
                    .iter()
                    .any(|section| Some(section.id) == self.section)
            {
                self.section = screen.sections.first().map(|section| section.id);
            }
        } else {
            self.input = None;
            self.section = None;
            self.preview = ViewState::default();
        }
    }

    pub(crate) fn finished(&mut self, attempt: u64, result: Result<(), LabWriteError>) {
        if self.pending != Some(attempt) {
            return;
        }
        self.pending = None;
        self.status = match result {
            Ok(()) => {
                self.input = None;
                None
            }
            Err(LabWriteError::Rejected(reason)) => Some((reason, Tone::Danger)),
            Err(LabWriteError::Unconfirmed) => Some((
                "Outcome unknown. Check the draft before retrying.".into(),
                Tone::Warning,
            )),
        };
    }

    pub(super) fn disconnected(&mut self) {
        self.ready = false;
        self.snapshot = None;
        self.interface = None;
        self.input = None;
        if let Some(attempt) = self.pending {
            self.finished(attempt, Err(LabWriteError::Unconfirmed));
        }
    }
}

impl Lab {
    fn send_shared(&mut self, write: SharedWrite, cx: &mut Context<Self>) {
        let state = &mut self.dynamic_lab.shared;
        let Some(client) = &self.connection.client else {
            return;
        };
        if !self.connection.live || !state.ready || state.pending.is_some() {
            return;
        }
        state.next += 1;
        let attempt = state.next;
        match client.write_shared(attempt, write) {
            Ok(()) => {
                state.pending = Some(attempt);
                state.status = Some(("Waiting for the server…".into(), Tone::Neutral));
            }
            Err(reason) => state.status = Some((reason, Tone::Danger)),
        }
        cx.notify();
    }

    fn shared_input(&mut self, input: Input, cx: &mut Context<Self>) {
        let text = match &input {
            Input::Invite => "",
            Input::Title(before) | Input::Label { before, .. } => before,
        };
        self.shared_text
            .update(cx, |field, cx| field.adopt_title(text, cx));
        self.dynamic_lab.shared.input = Some(input);
        self.dynamic_lab.shared.status = None;
        cx.notify();
    }

    fn apply_shared_input(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.dynamic_lab.shared.input.clone() else {
            return;
        };
        let value = self.shared_text.read(cx).text();
        let value = value.trim().to_owned();
        let write = match input {
            Input::Invite => match collaborator_identity(&value) {
                Ok(identity) => SharedWrite::Invite {
                    identity,
                    grant: true,
                },
                Err(reason) => {
                    self.dynamic_lab.shared.status = Some((reason.into(), Tone::Warning));
                    cx.notify();
                    return;
                }
            },
            Input::Title(before) => SharedWrite::Edit(shared::Edit::SetTitle {
                before,
                title: value,
            }),
            Input::Label { node, before } => SharedWrite::Edit(shared::Edit::SetLabel {
                node,
                before,
                label: value,
            }),
        };
        self.send_shared(write, cx);
    }

    pub(super) fn render_shared_builder(&self, cx: &mut Context<Self>) -> Div {
        let kit = Tokens::from(Theme::Operations);
        let lab = &self.dynamic_lab;
        let state = &lab.shared;
        let enabled = self.connection.live && state.ready && state.pending.is_none();
        let identity = self.connection.identity.clone();
        let heading = kit
            .toolbar()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(kit.title("Shared draft"))
                    .child(kit.secondary("Build together. Review before publishing.")),
            )
            .when(!self.connection.identity.is_empty(), |el| {
                el.child(kit.control(
                    "shared-copy-identity",
                    "Copy my public identity",
                    Tone::Neutral,
                    false,
                    true,
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(identity.clone()))
                    },
                ))
            });
        let mut page = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(heading)
            .when_some(state.status.as_ref(), |el, (message, tone)| {
                el.child(kit.notice(message.clone(), *tone))
            });
        let (Some(view), Some(interface)) = (&state.snapshot, &state.interface) else {
            return page.child(kit.panel().flex().flex_col().gap_3()
                .child(kit.heading(if state.ready { "No draft visible" } else { "Waiting for shared drafts" }))
                .child(kit.secondary(if lab.can_write && state.ready {
                    "Start a private draft and invite another CrabTime identity or agent."
                } else {
                    "A layout administrator can invite you using your public identity. Keep this client open."
                }))
                .when(lab.can_write && state.ready, |el| el.child(div().child(kit.control(
                    "shared-start", "Start blank draft", Tone::Accent, false, enabled,
                    cx.listener(|board, _, _, cx| board.send_shared(SharedWrite::Start, cx)),
                )))));
        };
        let draft = &view.draft;
        let revision = draft.revision;
        let can_edit = enabled && draft.published.is_none();
        let Some(screen) = interface.screen(interface.home) else {
            return page;
        };
        let selected = screen
            .sections
            .iter()
            .find(|section| Some(section.id) == state.section);
        let readiness = interface
            .publication_payload()
            .and_then(|_| lab.native.validate(interface));
        page =
            page.child(
                kit.toolbar()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(kit.badge(format!("Draft rev {revision}"), Tone::Neutral))
                            .child(kit.caption(format!("Started from layout rev {}", draft.base)))
                            .child(kit.badge(
                                if view.can_publish {
                                    "Layout admin"
                                } else {
                                    "Invited collaborator"
                                },
                                Tone::Neutral,
                            ))
                            .when(draft.in_review, |el| {
                                el.child(kit.badge("Ready for review", Tone::Success))
                            })
                            .when_some(draft.published, |el, value| {
                                el.child(kit.badge(
                                    format!("Published as layout rev {value}"),
                                    Tone::Success,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .when(view.can_publish && draft.published.is_none(), |el| {
                                el.child(kit.control(
                                    "shared-invite",
                                    "Invite collaborator",
                                    Tone::Neutral,
                                    false,
                                    can_edit,
                                    cx.listener(|board, _, _, cx| {
                                        board.shared_input(Input::Invite, cx)
                                    }),
                                ))
                            })
                            .when(draft.published.is_none() && !draft.in_review, |el| {
                                el.child(kit.control(
                                    "shared-review",
                                    "Request review",
                                    Tone::Neutral,
                                    false,
                                    can_edit && readiness.is_ok(),
                                    cx.listener(move |board, _, _, cx| {
                                        board.send_shared(SharedWrite::Review(revision), cx)
                                    }),
                                ))
                            })
                            .when(view.can_publish && draft.in_review, |el| {
                                el.child(kit.control(
                                    "shared-publish",
                                    "Publish reviewed layout",
                                    Tone::Accent,
                                    false,
                                    can_edit && readiness.is_ok() && draft.base == lab.revision,
                                    cx.listener(move |board, _, _, cx| {
                                        board.send_shared(SharedWrite::Publish(revision), cx)
                                    }),
                                ))
                            })
                            .when(draft.published.is_some(), |el| {
                                el.child(kit.control(
                                    "shared-open-live",
                                    "Open workspace",
                                    Tone::Accent,
                                    false,
                                    true,
                                    cx.listener(|board, _, _, cx| {
                                        board.open_lab_tab(Tab::Published, cx)
                                    }),
                                ))
                            }),
                    ),
            );
        if draft.published.is_none()
            && let Err(reason) = readiness
        {
            page = page.child(kit.notice(format!("Before review: {reason}."), Tone::Warning));
        }
        if draft.in_review && draft.base != lab.revision && lab.ready {
            page = page.child(kit.notice("The live layout advanced after this draft started. This proof never overwrites a newer layout.", Tone::Warning));
        }
        if view.can_publish && draft.published.is_none() && !draft.collaborators.is_empty() {
            page = page.child(
                kit.panel()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(kit.caption("DRAFT ACCESS"))
                    .children(draft.collaborators.iter().copied().enumerate().map(
                        |(index, identity)| {
                            let hex = identity.to_hex();
                            kit.control(
                                key(&format!("shared-revoke-{index}")),
                                format!("Revoke {}", &hex.as_str()[..12]),
                                Tone::Neutral,
                                false,
                                can_edit,
                                cx.listener(move |board, _, _, cx| {
                                    board.send_shared(
                                        SharedWrite::Invite {
                                            identity,
                                            grant: false,
                                        },
                                        cx,
                                    );
                                }),
                            )
                        },
                    )),
            );
        }
        if let Some(input) = &state.input {
            let (label, apply) = match input {
                Input::Invite => ("Collaborator’s public identity", "Grant draft access"),
                Input::Title(_) => ("Screen title", "Save title"),
                Input::Label { .. } => ("Component label", "Save label"),
            };
            page = page.child(
                kit.panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(kit.heading(label))
                    .child(self.shared_text.clone())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(kit.control(
                                "shared-apply",
                                apply,
                                Tone::Accent,
                                false,
                                can_edit,
                                cx.listener(|board, _, _, cx| board.apply_shared_input(cx)),
                            ))
                            .child(kit.control(
                                "shared-cancel",
                                "Cancel",
                                Tone::Neutral,
                                false,
                                state.pending.is_none(),
                                cx.listener(|board, _, _, cx| {
                                    board.dynamic_lab.shared.input = None;
                                    cx.notify();
                                }),
                            )),
                    ),
            );
        }
        let title = screen.title.clone();
        let mut controls = kit
            .panel()
            .flex()
            .flex_col()
            .gap_3()
            .child(kit.heading("Edit the draft"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(kit.control(
                        "shared-title",
                        "Rename screen",
                        Tone::Neutral,
                        false,
                        can_edit,
                        cx.listener(move |board, _, _, cx| {
                            board.shared_input(Input::Title(title.clone()), cx)
                        }),
                    ))
                    .child(kit.control(
                        "shared-section",
                        "+ Section",
                        Tone::Neutral,
                        false,
                        can_edit,
                        cx.listener(|board, _, _, cx| {
                            board.send_shared(
                                SharedWrite::Edit(shared::Edit::AddSection {
                                    layout: Layout::Stack,
                                }),
                                cx,
                            )
                        }),
                    )),
            )
            .child(div().flex().flex_wrap().gap_2().children(
                screen.sections.iter().enumerate().map(|(index, section)| {
                    let id = section.id;
                    kit.tab(
                        key(&format!("shared-section-{id}")),
                        format!("Section {}", index + 1),
                        state.section == Some(id),
                        cx.listener(move |board, _, _, cx| {
                            board.dynamic_lab.shared.section = Some(id);
                            cx.notify();
                        }),
                    )
                }),
            ));
        if let Some(section) = selected {
            let id = section.id;
            let before = section.layout;
            controls = controls
                .child(kit.caption("ADD TO SECTION"))
                .child(div().flex().flex_wrap().gap_2().children(
                    shared::PALETTE.into_iter().filter_map(|name| {
                        let component = shared::palette(name)?;
                        Some(kit.control(
                            key(&format!("shared-add-{name}")),
                            component.kind(),
                            Tone::Neutral,
                            false,
                            can_edit,
                            cx.listener(move |board, _, _, cx| {
                                board.send_shared(
                                    SharedWrite::Edit(shared::Edit::Add {
                                        section: id,
                                        component: component.clone(),
                                    }),
                                    cx,
                                );
                            }),
                        ))
                    }),
                ))
                .child(kit.caption("SECTION LAYOUT"))
                .child(
                    div().flex().flex_wrap().gap_2().children(
                        [
                            (Layout::Stack, "Stack"),
                            (Layout::Row, "Row"),
                            (Layout::Split, "Split"),
                            (Layout::Grid, "Grid"),
                        ]
                        .into_iter()
                        .map(|(layout, label)| {
                            kit.control(
                                key(&format!("shared-layout-{label}")),
                                label,
                                Tone::Neutral,
                                layout == before,
                                can_edit && layout != before,
                                cx.listener(move |board, _, _, cx| {
                                    board.send_shared(
                                        SharedWrite::Edit(shared::Edit::SetLayout {
                                            section: id,
                                            before,
                                            layout,
                                        }),
                                        cx,
                                    );
                                }),
                            )
                        }),
                    ),
                )
                .when(!section.nodes.is_empty(), |el| {
                    el.child(kit.caption("RENAME A COMPONENT"))
                })
                .children(section.nodes.iter().map(|node| {
                    let id = node.id;
                    let label = node.component.label().to_owned();
                    kit.control(
                        key(&format!("shared-label-{id}")),
                        label.clone(),
                        Tone::Neutral,
                        false,
                        can_edit,
                        cx.listener(move |board, _, _, cx| {
                            board.shared_input(
                                Input::Label {
                                    node: id,
                                    before: label.clone(),
                                },
                                cx,
                            )
                        }),
                    )
                }));
        }
        page.child(self.shared_body(kit, controls, cx))
    }

    fn shared_body(&self, kit: Tokens, controls: Div, cx: &mut Context<Self>) -> Div {
        let state = &self.dynamic_lab.shared;
        let (Some(view), Some(interface)) = (&state.snapshot, &state.interface) else {
            return controls;
        };
        let edited = if let Some(Input::Label { node, .. }) = state.input.as_ref() {
            Some(*node)
        } else {
            None
        };
        let selection = EditSelection {
            screen: interface.home,
            section: state.section,
            node: edited,
        };
        let layout = state
            .layout_data(&self.dynamic_lab)
            .expect("shared layout was checked above");
        let preview = layout
            .renderer(&state.preview, Self::layout_intents(cx))
            .inspect(&self.verification.frame)
            .editor_interface(interface, selection);
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .items_start()
                    .child(
                        div()
                            .w(px(316.))
                            .max_w(gpui::relative(1.))
                            .flex_none()
                            .child(controls),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(300.))
                            .max_w(gpui::relative(1.))
                            .child(kit.caption("SHARED PREVIEW · READ ONLY"))
                            .child(preview),
                    ),
            )
            .child(
                kit.panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(kit.heading("Recent edits"))
                    .children(view.draft.history.iter().rev().map(|edit| {
                        let author = edit.author.to_hex();
                        let who = if edit.author == view.draft.owner {
                            "Admin"
                        } else {
                            "Collaborator"
                        };
                        kit.secondary(format!(
                            "r{} · {who} {} · {}",
                            edit.revision,
                            &author.as_str()[..12],
                            edit.summary
                        ))
                    })),
            )
    }
}

fn key(name: &str) -> ElementId {
    ElementId::Name(name.to_owned().into())
}
