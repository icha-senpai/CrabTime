use super::*;
use gpui::{MouseButton, Stateful};
use shell::{row, scroll, stack};

#[derive(Clone, Debug)]
pub(super) enum Drag {
    Insert(Component),
    Move(EditSelection),
}
struct Ghost(String);
impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .rounded_md()
            .bg(rgb(0xfb839d))
            .text_color(rgb(0x24141b))
            .p_2()
            .child(self.0.clone())
    }
}

fn drag(el: Stateful<Div>, value: Drag) -> Stateful<Div> {
    el.on_drag(value, |item, _, _, cx| {
        cx.new(|_| {
            Ghost(match item {
                Drag::Insert(c) => format!("Insert {}", c.kind()),
                Drag::Move(s) => format!("Move #{}", s.node.unwrap_or(0)),
            })
        })
    })
}

impl Lab {
    pub(in crate::lab) fn tool_session(&self) -> u64 {
        self.desk().session
    }
    pub(in crate::lab) fn tool_issue(&mut self, reason: String, cx: &mut Context<Self>) {
        self.desk_mut().note = reason;
        cx.notify();
    }

    fn layer_targets(d: &Draft) -> Vec<(EditSelection, String)> {
        let mut rows = Vec::new();
        for screen in &d.interface.screens {
            let target = EditSelection {
                screen: screen.id,
                section: None,
                node: None,
            };
            rows.push((target, screen.title.clone()));
            for section in &screen.sections {
                for node in &section.nodes {
                    rows.push((
                        EditSelection {
                            section: Some(section.id),
                            node: Some(node.id),
                            ..target
                        },
                        format!("   #{}  {}", node.id, node.component.label()),
                    ));
                }
            }
        }
        rows
    }

    pub(in crate::lab) fn tool_snapshot(
        &self,
        pane: Pane,
    ) -> Option<crate::lab::detached::ToolSnapshot> {
        let d = self.dynamic_lab.workbench.draft.as_ref()?;
        let desk = self.desk();
        if !desk.open || desk.project_mode {
            return None;
        }
        let rows = match pane {
            Pane::Layers => Self::layer_targets(d)
                .into_iter()
                .map(|(_, label)| label)
                .collect(),
            Pane::Inspector => vec![
                d.selection_label(),
                format!(
                    "Screen {} · Section {:?} · Component {:?}",
                    d.screen, d.section, d.node
                ),
                format!(
                    "Binding: {:?}",
                    d.selected_node().and_then(|n| n.component.binding())
                ),
                format!("Theme: {}", d.interface.theme.label()),
            ],
            Pane::Library => self
                .available_parts(d)
                .1
                .iter()
                .map(|c| format!("+ {} · {}", c.kind(), c.label()))
                .collect(),
            Pane::Activity => self.dynamic_lab.events.iter().rev().cloned().collect(),
            Pane::Editor => return None,
        };
        Some(crate::lab::detached::ToolSnapshot {
            pane,
            generation: desk.generation,
            rows,
            selection: (d.screen, d.section, d.node),
            source: self.dynamic_lab.workbench.binding,
        })
    }

    pub(in crate::lab) fn tool_select(
        &mut self,
        pane: Pane,
        request: crate::lab::detached::ToolRequest,
        cx: &mut Context<Self>,
    ) {
        let desk = self.desk();
        if !desk.open
            || desk.project_mode
            || desk.preview
            || desk.generation != request.generation
            || desk.pending.is_some()
            || desk.activity != Activity::Design
        {
            return;
        }
        let Some(d) = &self.dynamic_lab.workbench.draft else {
            return;
        };
        let index = request.index;
        if request.selection != (d.screen, d.section, d.node)
            || request.source != self.dynamic_lab.workbench.binding
        {
            return;
        }
        match pane {
            Pane::Layers => {
                if let Some((target, _)) = Self::layer_targets(d).get(index) {
                    self.pick(*target, cx)
                }
            }
            Pane::Library => {
                if let Some(c) = self.available_parts(d).1.get(index)
                    && !matches!(self.dynamic_lab.workbench.binding, DataSet::Native(_))
                    && let Ok(next) = d.paste(Fragment::Component(c.clone()), false)
                {
                    self.edit_lab_draft(|d| *d = next, true, cx);
                }
            }
            _ => {}
        }
    }

    pub(super) fn sources(&self) -> Vec<DataSet> {
        DataSet::ALL
            .into_iter()
            .chain(
                self.dynamic_lab
                    .native
                    .sources
                    .iter()
                    .map(|s| DataSet::Native(s.id)),
            )
            .collect()
    }
    pub(super) fn drop_item(
        &mut self,
        item: Drag,
        destination: EditSelection,
        cx: &mut Context<Self>,
    ) {
        let Some(mut d) = self.dynamic_lab.workbench.draft.clone() else {
            return;
        };
        if !d.select(destination) {
            return;
        }
        match item {
            Drag::Insert(c) => match d.paste(Fragment::Component(c), false) {
                Ok(next) => d = next,
                Err(reason) => {
                    self.desk_mut().note = reason.into();
                    return;
                }
            },
            Drag::Move(from) => {
                if from.screen != destination.screen || from == destination || !d.select(from) {
                    return;
                }
                let Some(id) = from.node else { return };
                let Some(section) = d.section_mut() else {
                    return;
                };
                let Some(index) = section.nodes.iter().position(|n| n.id == id) else {
                    return;
                };
                let node = section.nodes.remove(index);
                if !d.select(destination) {
                    return;
                }
                let Some(section) = d.section_mut() else {
                    return;
                };
                let index = section
                    .nodes
                    .iter()
                    .position(|n| Some(n.id) == destination.node)
                    .map_or(section.nodes.len(), |i| i + 1);
                section.nodes.insert(index, node);
                d.node = Some(id);
            }
        }
        self.edit_lab_draft(|draft| *draft = d, true, cx);
    }

    fn drop_target(
        &self,
        el: Stateful<Div>,
        target: EditSelection,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let accent = self.desk().profile.kit().accent;
        el.drag_over::<Drag>(move |style, _, _, _| style.border_b_2().border_color(rgb(accent)))
            .on_drop(cx.listener(move |lab, item: &Drag, w, cx| {
                cx.stop_propagation();
                lab.dispatch(Command::Drop(item.clone(), target), w, cx)
            }))
    }

    pub(super) fn home_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.desk().profile.kit();
        let b = &self.dynamic_lab.workbench;
        let mut main = stack()
            .w_full()
            .max_w(px(1020.))
            .mx_auto()
            .p_5()
            .gap_4()
            .child(
                kit.toolbar()
                    .child(kit.caption("CRABTIME    /    WORKBENCH"))
                    .child(self.guidance(cx)),
            )
            .child(kit.title(if b.draft.is_some() {
                "Continue building"
            } else {
                "What would you like to build?"
            }))
            .child(kit.secondary(format!(
                "{DATABASE}   ·   {}   ·   {}   ·   Published revision {}",
                self.connection.status,
                if self.dynamic_lab.can_write {
                    "Layout admin"
                } else {
                    "Local authoring"
                },
                self.dynamic_lab.revision
            )));
        if self.desk().profile.guidance == Guidance::Advanced {
            main = main.child(
                kit.toolbar()
                    .child(kit.caption(format!(
                        "{}  /  {}  /  {} verification snapshots",
                        self.connection.status,
                        DATABASE,
                        self.desk().evidence.len()
                    )))
                    .child(self.tool(
                        "advanced-monitor",
                        "Inspect runtime",
                        Command::Go(Activity::Monitor),
                        false,
                        cx,
                    )),
            );
        }
        if let Some(d) = &b.draft {
            main = main.child(
                kit.toolbar()
                    .bg(rgb(kit.surface))
                    .p_3()
                    .child(
                        stack()
                            .child(
                                kit.heading(
                                    d.interface
                                        .screen(d.screen)
                                        .map_or("Draft", |s| s.title.as_str())
                                        .to_string(),
                                ),
                            )
                            .child(kit.secondary(format!(
                                "Local draft  ·  {} screens  ·  base r{}",
                                d.interface.screens.len(),
                                d.base
                            ))),
                    )
                    .child(self.tool(
                        "resume",
                        "Resume design",
                        Command::Go(Activity::Design),
                        true,
                        cx,
                    )),
            );
        }
        main = main
            .child(kit.heading("Start a local draft"))
            .child(
                row().items_stretch().gap_3().children(
                    [
                        ("Blank layout", "Build from an empty screen."),
                        ("Sample workspace", "Triage, approvals and dashboard."),
                        ("Presentation test", "One destination, five surfaces."),
                        ("Published layout", "Edit a copy of the current revision."),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, hint))| {
                        let cmd = Command::Start(i);
                        stack()
                            .flex_1()
                            .min_w(px(200.))
                            .p_3()
                            .rounded_md()
                            .bg(rgb(kit.surface))
                            .border_1().border_color(rgb(kit.border))
                            .child(kit.caption(["EMPTY","EXAMPLE","EXPERIMENT","LIVE COPY"][i]))
                            .child(kit.secondary(self.blocked(&cmd).unwrap_or_else(|| hint.into())).flex_1())
                            .child(self.tool(format!("start-{i}"), name, cmd, i == 0, cx))
                    }),
                ),
            )
            .child(self.reference_apps(cx))
            .child(self.project_controls(cx))
            .when(self.desk().profile.guidance!=Guidance::Guided,|main|main.child(kit.heading("Other workspaces"))
            .child(
                row().children(
                    [
                        (Tab::Published, "Live workspace"),
                        (Tab::Compose, "Classic Builder"),
                        (Tab::Gallery, "Components"),
                        (Tab::Shared, "Shared draft + agents"),
                        (Tab::Horizon, "Horizon OS"),
                        (Tab::Original, "Sandbox"),
                    ]
                    .into_iter()
                    .map(|(tab, name)| self.tool(name, name, Command::Legacy(tab), false, cx)),
                ),
            ))
            .child(kit.secondary(
                "Classic Builder shares your local draft. Shared draft is separate. Publish opens a review, not an immediate deployment.",
            ));
        let dirty = self.saved_notes != self.notes.read(cx).generation();
        main = main.child(
            row()
                .child(self.tool(
                    "brief",
                    if self.desk().brief {
                        "Close writing panel"
                    } else {
                        "Workspace brief"
                    },
                    Command::Brief,
                    self.desk().brief,
                    cx,
                ))
                .child(kit.secondary(if dirty {
                    "Unsaved brief · save or discard before restart"
                } else {
                    "Local to this device and database · never published"
                })),
        );
        if self.desk().brief {
            let field = self.notes.read(cx);
            let marks = [
                ("Bold", crabtime_studio::Mark::Bold),
                ("Italic", crabtime_studio::Mark::Italic),
                ("Underline", crabtime_studio::Mark::Underline),
            ];
            main = main
                .child(
                    kit.toolbar()
                        .child(row().children(marks.into_iter().map(|(label, mark)| {
                            kit.tab(
                                label,
                                label,
                                field.mark_active(mark),
                                cx.listener(move |lab, _, w, cx| {
                                    lab.notes.update(cx, |field, cx| {
                                        w.focus(&field.focus, cx);
                                        field.toggle(mark, cx);
                                    });
                                }),
                            )
                        })))
                        .child(
                            row()
                                .child(self.tool(
                                    "save-brief",
                                    "Save brief…",
                                    Command::SaveBrief,
                                    false,
                                    cx,
                                ))
                                .child(self.tool(
                                    "discard-brief",
                                    "Discard edits…",
                                    Command::DiscardBrief,
                                    false,
                                    cx,
                                )),
                        ),
                )
                .child(self.notes.clone());
        }
        scroll("desk-home".into(), main)
    }

    pub(super) fn settings_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let d = self.desk();
        let kit = d.profile.kit();
        scroll("settings-scroll".into(),stack().p_5().max_w(px(900.)).mx_auto().gap_4()
            .child(kit.title("Workspace preferences"))
            .child(row().children(experience::SETTINGS.into_iter().enumerate().map(|(i,name)|self.tool(format!("settings-{i}"),name,Command::SettingsSection(i),d.settings_section==i,cx))))
            .when(d.settings_section==0,|el|el
            .child(kit.caption("WORKBENCH THEME   /   LOCAL ONLY"))
            .child(row().children([Appearance::Graphite,Appearance::Paper,Appearance::Contrast].map(|mode|self.tool(format!("appearance-{mode:?}"),format!("{mode:?}"),Command::Appearance(mode),d.profile.appearance==mode,cx))))
            .child(self.guidance(cx)))
            .when(d.settings_section==1,|el|el
            .child(self.dock_authoring(cx))
            .child(kit.caption("LOCAL PROFILE"))
            .child(row().children(SLOTS.iter().enumerate().map(|(i,name)|self.tool(*name,*name,Command::Profile(i),d.slot==i,cx))))
            .child(kit.secondary("Save a checkpoint before rearranging panels. Restore and reset affect the workstation, never application data."))
            .child(row().child(self.tool("save","Save arrangement",Command::Save,true,cx))
                .child(self.tool("restore","Restore saved",Command::Restore,false,cx))
                .child(self.tool("reset","Reset profile",Command::Reset,false,cx))))
            .when(d.settings_section==0,|el|el
            .child(kit.caption("CONTROL DENSITY"))
            .child(row().children([Density::Compact,Density::Standard,Density::Comfortable].into_iter()
                .map(|density|self.tool(format!("{density:?}"),format!("{density:?}"),Command::Density(density),density==d.profile.density,cx))))
            .child(kit.caption("ACCENT"))
            .child(row().child(self.tool("accent",if d.profile.blue{"Use theme accent"}else{"Use blue accent"},Command::Accent,true,cx))))
            .when(d.settings_section==2,|el|el
            .child(kit.caption("KEYBOARD"))
            .child(row().child(self.tool("keyset",if d.profile.alternate_keys{"Palette: Ctrl Shift K"}else{"Palette: Ctrl K"},Command::Keys,false,cx)))
            .child(kit.secondary("Design   /   Insert  /     Duplicate  Ctrl D     Copy  Ctrl C     Paste  Ctrl V     Undo  Ctrl Z     Redo  Ctrl Y"))
            .child(kit.secondary("Resize a divider by dragging or with the arrow keys. Use panel menus to split, float or regroup tools."))
            .child(kit.caption("WORKSPACE SHORTCUTS   /   CTRL SHIFT + NUMBER"))
            .children(Activity::ALL.into_iter().map(|activity|{
                let assigned=d.profile.shortcuts.get(&activity).copied().unwrap_or(0);
                kit.toolbar().child(activity.label()).child(row().children((0..=9).map(|number|{
                    self.tool(format!("bind-{activity:?}-{number}"),if number==0{"Off".into()}else{number.to_string()},
                        Command::BindActivity(activity,number),assigned==number,cx)
                })))
            }))
            ).when(d.settings_section==3,|el|el.child(kit.caption("CONTROL STATES   /   TAB TO CHECK FOCUS"))
            .child(row()
                .child(self.tool("sample-default","Open Home",Command::Go(Activity::Home),false,cx))
                .child(self.tool("sample-selected","Settings",Command::Go(Activity::Settings),true,cx))
                .child(self.tool("sample-undo","Undo",Command::Undo(false),false,cx)))
            .child(row().children([("Ready",Tone::Success),("Pending",Tone::Warning),("Invalid",Tone::Danger),("Unavailable",Tone::Neutral)]
                .into_iter().map(|(label,tone)|kit.badge(label,tone))))))
    }

    pub(super) fn pane(&self, pane: Pane, cx: &mut Context<Self>) -> AnyElement {
        let desk = self.desk();
        let kit = desk.profile.kit();
        if desk.project_mode {
            return scroll(
                format!("app-{pane:?}"),
                self.project_pane(pane, cx).p(px(kit.space)),
            )
            .into_any_element();
        }
        let Some(d) = &self.dynamic_lab.workbench.draft else {
            return div().into_any_element();
        };
        let content = match pane {
            Pane::Editor => match desk.activity {
                Activity::Data => self.data_panel(d, cx),
                Activity::Logic => self.logic_panel(d, cx),
                Activity::Style => self.style_panel(d, cx),
                _ => return self.canvas_panel(d, cx).into_any_element(),
            },
            Pane::Layers => self.layers_panel(d, cx),
            Pane::Library => self.library_panel(d, cx),
            Pane::Inspector => self.properties_panel(d, cx),
            Pane::Activity => self.render_lab_inspector(kit),
        };
        scroll(
            format!("desk-{pane:?}-{:?}", desk.activity),
            content.p(px(kit.space)),
        )
        .into_any_element()
    }

    fn layers_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let kit = self.desk().profile.kit();
        let mut tree =
            stack()
                .gap_1()
                .child(kit.toolbar().child(kit.caption("SCREENS")).child(self.tool(
                    "new-screen",
                    "+ Screen",
                    Command::Screen,
                    false,
                    cx,
                )));
        for screen in &d.interface.screens {
            let target = EditSelection {
                screen: screen.id,
                section: None,
                node: None,
            };
            let name = format!(
                "{}{}",
                if screen.id == d.interface.home {
                    "*  "
                } else {
                    ""
                },
                screen.title
            );
            tree = tree.child(
                self.tool(
                    format!("screen-{}", screen.id),
                    name,
                    Command::Pick(target),
                    screen.id == d.screen,
                    cx,
                )
                .w_full(),
            );
        }
        tree = tree.child(
            kit.toolbar()
                .mt_3()
                .child(kit.caption("LAYERS"))
                .child(self.tool("new-section", "+ Section", Command::Section, false, cx)),
        );
        let Some(screen) = d.interface.screen(d.screen) else {
            return tree;
        };
        for section in &screen.sections {
            let s = EditSelection {
                screen: screen.id,
                section: Some(section.id),
                node: None,
            };
            let title = self.tool(
                format!("section-{}", section.id),
                format!("{:?}  /  {}", section.layout, section.id),
                Command::Pick(s),
                s == d.selection(),
                cx,
            );
            tree = tree.child(self.drop_target(title, s, cx));
            for n in &section.nodes {
                let target = EditSelection {
                    node: Some(n.id),
                    ..s
                };
                let title = format!("{}   {}", n.id, n.component.label());
                let layer = self
                    .tool(
                        format!("layer-{}", n.id),
                        title,
                        Command::Pick(target),
                        target == d.selection() || self.desk().selection.contains(&n.id),
                        cx,
                    )
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden();
                tree = tree.child(
                    div()
                        .flex()
                        .pl_2()
                        .items_center()
                        .child(self.drop_target(drag(layer, Drag::Move(target)), target, cx))
                        .child(
                            self.tool(
                                format!("insert-{}", n.id),
                                "+",
                                Command::InsertAt(target),
                                false,
                                cx,
                            )
                            .aria_label("Insert after component"),
                        ),
                );
            }
            if section.nodes.is_empty() {
                tree = tree.child(kit.secondary("Drop a component here"));
            }
        }
        if screen.sections.is_empty() {
            tree = tree.child(kit.secondary("Insert a component to create a section."));
        }
        tree.child(self.module_layers(d.screen, cx))
    }

    fn source_tools(&self, cx: &mut Context<Self>) -> Div {
        let lab = &self.dynamic_lab;
        row().children(self.sources().into_iter().map(|s| {
            self.tool(
                format!("source-{s:?}"),
                lab.native.name(s).to_string(),
                Command::Source(s),
                s == lab.workbench.binding,
                cx,
            )
        }))
    }

    fn library_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let kit = self.desk().profile.kit();
        let mut list = stack()
            .child(self.module_library(d, cx))
            .child(kit.caption("BINDING"))
            .child(self.source_tools(cx))
            .child(self.tool(
                "find-component",
                "Search components   /",
                Command::Palette(true),
                false,
                cx,
            ));
        if !self.desk().recent.is_empty() {
            list = list.child(kit.caption("RECENT")).children(
                self.desk().recent.iter().enumerate().map(|(i, c)| {
                    self.tool(
                        format!("recent-{i}"),
                        c.kind(),
                        Command::Add(c.clone()),
                        false,
                        cx,
                    )
                }),
            );
        }
        let mut last = "";
        for (i, part) in self.available_parts(d).1.into_iter().enumerate() {
            let (group, mark) = match part {
                Component::Heading { .. } => ("CONTENT", "H"),
                Component::Text { .. } => ("CONTENT", "T"),
                Component::Badge { .. } => ("CONTENT", "B"),
                Component::Notice { .. } => ("CONTENT", "!"),
                Component::Metric { .. } => ("METRICS", "42"),
                Component::Button { .. } => ("ACTIONS", "→"),
                Component::Progress { .. } => ("DATA", "%"),
                _ => ("DATA", "#"),
            };
            if last != group {
                list = list.child(kit.caption(group).mt_2());
                last = group;
            }
            let label = if matches!(part, Component::Metric { .. } | Component::Button { .. }) {
                part.label()
            } else {
                part.kind()
            };
            list = list.child(drag(
                self.tool(
                    format!("component-{i}"),
                    format!("{mark}    {label}"),
                    Command::Add(part.clone()),
                    false,
                    cx,
                ),
                Drag::Insert(part),
            ));
        }
        list
    }

    fn properties_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let desk = self.desk();
        let kit = desk.profile.kit();
        let mut panel = stack().gap_3().child(
            kit.toolbar()
                .child(kit.caption("PROPERTIES"))
                .child(self.tool("pin", "Pin", Command::Pin, desk.pinned.is_some(), cx)),
        );
        if let Some(s) = desk.pinned
            && s != d.selection()
        {
            let mut pinned = d.clone();
            return if pinned.select(s) {
                panel
                    .child(kit.heading(pinned.selection_label()))
                    .child(kit.secondary("Pinned · select this item to edit"))
                    .child(self.tool("pin-reveal", "Reveal", Command::Pick(s), false, cx))
            } else {
                panel.child(kit.notice(
                    "Pinned item was removed. Unpin to follow selection.",
                    Tone::Warning,
                ))
            };
        }
        if desk.selection.len() > 1 {
            return panel
                .child(kit.heading(format!("{} selected", desk.selection.len())))
                .child(kit.secondary(
                    "Group in layout order. A partial selection moves to a new section.",
                ))
                .child(row().children(
                    [Layout::Stack, Layout::Row, Layout::Grid, Layout::Split].map(|layout| {
                        self.tool(
                            format!("group-{layout:?}"),
                            format!("{layout:?}"),
                            Command::Group(layout),
                            false,
                            cx,
                        )
                    }),
                ))
                .child(
                    row()
                        .child(self.tool("copy-group", "Copy", Command::Copy, false, cx))
                        .child(self.tool(
                            "duplicate-group",
                            "Duplicate",
                            Command::Duplicate,
                            false,
                            cx,
                        ))
                        .child(self.tool("delete-group", "Remove", Command::Remove, false, cx)),
                );
        }
        if desk.inline.is_none() && (d.section.is_none() || d.node.is_some()) {
            panel = panel
                .child(kit.heading(d.selected_node().map_or("Screen", |n| n.component.kind())))
                .child(kit.caption(if d.node.is_some() { "LABEL" } else { "TITLE" }))
                .child(self.lab_label.clone())
                .child(
                    row()
                        .child(self.tool("apply-label", "Apply text", Command::Rename, false, cx))
                        .when(d.section.is_none(), |r| {
                            r.child(self.tool(
                                "home",
                                "Make home",
                                Command::Home,
                                d.screen == d.interface.home,
                                cx,
                            ))
                        }),
                );
        }
        if let Some(n) = d.selected_node() {
            let groups = &d.interface.screen(d.screen).unwrap().sections;
            if groups.len() > 1 {
                panel =
                    panel
                        .child(kit.caption("MOVE TO SECTION"))
                        .child(row().children(
                            groups.iter().filter(|g| Some(g.id) != d.section).map(|g| {
                                self.tool(
                                    format!("to-{}", g.id),
                                    format!("#{}", g.id),
                                    Command::MoveTo(g.id),
                                    false,
                                    cx,
                                )
                            }),
                        ));
            }
            if let Some(binding) = n.component.binding() {
                panel = panel
                    .child(kit.caption(format!("{binding:?}")))
                    .child(self.tool(
                        "show-binding",
                        if desk.binding_open {
                            "Hide binding"
                        } else {
                            "Edit binding…"
                        },
                        Command::BindingPanel,
                        false,
                        cx,
                    ))
                    .when(desk.binding_open, |el| {
                        el.child(self.lab_binding_properties(kit, &d.interface, binding, cx))
                    });
            }
            if let Some(tone) = n.component.tone() {
                panel = panel.child(kit.caption("VARIANT")).child(row().children(
                    Tone::ALL.into_iter().map(|v| {
                        self.tool(
                            format!("tone-{v:?}"),
                            v.label(),
                            Command::Tone(v),
                            v == tone,
                            cx,
                        )
                    }),
                ));
            }
        } else if let Some(index) = d.selected_section_index() {
            let section = &d.interface.screen(d.screen).unwrap().sections[index];
            panel = panel
                .child(kit.heading(format!("Section {}", section.id)))
                .child(kit.caption("FLOW"))
                .child(
                    row().children(
                        [Layout::Stack, Layout::Row, Layout::Split, Layout::Grid]
                            .into_iter()
                            .map(|l| {
                                self.tool(
                                    format!("layout-{l:?}"),
                                    format!("{l:?}"),
                                    Command::Layout(l),
                                    section.layout == l,
                                    cx,
                                )
                            }),
                    ),
                );
        }
        panel = panel.child(kit.caption("EDIT")).child(
            row()
                .child(self.tool("duplicate", "Duplicate", Command::Duplicate, false, cx))
                .child(self.tool("copy", "Copy", Command::Copy, false, cx))
                .child(self.tool("paste", "Paste", Command::Paste, false, cx)),
        );
        if d.section.is_some() {
            panel = panel.child(
                row()
                    .child(self.tool("earlier", "Earlier", Command::Move(true), false, cx))
                    .child(self.tool("later", "Later", Command::Move(false), false, cx))
                    .child(
                        self.tool("remove", "Remove", Command::Remove, false, cx)
                            .text_color(rgb(kit.danger)),
                    ),
            );
        }
        if let Some((screen, node, source)) = d.missing_collection() {
            let id = screen.id;
            panel = panel
                .child(kit.notice(
                    format!("#{} needs a {} collection", node.id, source.name()),
                    Tone::Warning,
                ))
                .child(kit.control(
                    "desk-repair",
                    "Add matching collection",
                    Tone::Accent,
                    false,
                    true,
                    cx.listener(move |lab, _, _, cx| {
                        lab.edit_lab_draft(|d| d.add_missing_collection(id, source), true, cx);
                    }),
                ));
        }
        panel.child(self.tool("details","Dependencies and history",Command::Details,desk.details,cx))
            .when(desk.details,|el|{
                let mut more=stack().child(kit.caption("IMPLEMENTATION")).child(kit.secondary("crates/ui/src/lab/render.rs"))
                    .child(kit.secondary(format!("Local edits: {}   /   Redo: {}",desk.undo.len(),desk.redo.len())));
                if let Some(node)=d.selected_node(){
                    more=more.child(kit.secondary(format!("Node #{} · {:?}",node.id,node.component.binding())));
                    if let Some(required)=node.component.required_collection(){
                        more=more.child(kit.secondary(format!("Requires {required:?} collection and a matching selection for record actions.")));
                    }
                }
                el.child(more)
            })
            .child(self.tool("advanced",if desk.advanced{"Hide workspace rules"}else{"Workspace rules…"},Command::Advanced,false,cx))
            .when(desk.advanced,|e|e.child(self.chrome_properties(kit,d,cx)))
    }

    fn canvas_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let desk = self.desk();
        let kit = desk.profile.kit();
        let bench = &self.dynamic_lab.workbench;
        let data = self.layout_data(Surface::Draft).unwrap();
        let outline = d.selection();
        let view = &bench.preview_view;
        let weak = cx.entity().downgrade();
        let interactive = desk.preview;
        let intents = if interactive {
            Self::layout_intents(cx)
        } else {
            Intents::new(move |_, intent, _, cx| {
                if let Intent::Navigate(screen) = intent {
                    let _ = weak.update(cx, |lab, cx| {
                        lab.pick(
                            EditSelection {
                                screen,
                                section: None,
                                node: None,
                            },
                            cx,
                        )
                    });
                }
            })
        };
        let decorate = |target: EditSelection, child: AnyElement| {
            let id = target.node.unwrap();
            let layer = div()
                .id(key(format!("design-hit-{id}")))
                .absolute()
                .inset_0()
                .occlude()
                .cursor_pointer()
                .border_1()
                .border_color(if target == outline || desk.selection.contains(&id) {
                    rgb(kit.accent)
                } else {
                    gpui::rgba(0)
                })
                .hover(|s| s.border_color(rgb(kit.accent)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |lab, _, w, cx| {
                        lab.dispatch(Command::Context(target), w, cx);
                    }),
                )
                .on_click(
                    cx.listener(move |lab, event, w, cx| lab.click_layer(target, event, w, cx)),
                );
            div()
                .relative()
                .min_w(px(0.))
                .child(child)
                .child(self.drop_target(drag(layer, Drag::Move(target)), target, cx))
                .into_any_element()
        };
        let mut renderer = data
            .renderer(view, intents)
            .inspect(&self.verification.frame);
        renderer.project = Some((&desk.project, bench.binding));
        if let Some(body) = &desk.project.skin
            && let Ok(skin) = crate::lab::appearance::Skin::decode(body)
        {
            renderer.skin = Some(skin.tokens);
        }
        let content = if interactive {
            renderer.interface(data.interface)
        } else {
            renderer.design(&decorate).interface(data.interface)
        };
        let width = desk.viewport;
        let zoom = 100 + desk.zoom as i16 * 10;
        let tools = row()
            .px_2()
            .py_1()
            .flex_none()
            .children(
                [
                    (None, "Fit"),
                    (Some(390), "Phone"),
                    (Some(768), "Tablet"),
                    (Some(1280), "Desktop"),
                ]
                .into_iter()
                .map(|(value, label)| {
                    self.tool(label, label, Command::Width(value), width == value, cx)
                }),
            )
            .child(self.tool("zoom-out", "−", Command::Zoom(-1), false, cx))
            .child(self.tool(
                "reset-zoom",
                format!("Width {zoom}%"),
                Command::ResetZoom,
                false,
                cx,
            ))
            .child(self.tool("zoom-in", "+", Command::Zoom(1), false, cx))
            .when_some(width, |el, w| {
                el.child(self.tool("width-less", "−1", Command::WidthDelta(-1), false, cx))
                    .child(kit.caption(format!("{} px", u32::from(w) * zoom as u32 / 100)))
                    .child(self.tool("width-more", "+1", Command::WidthDelta(1), false, cx))
            })
            .child(self.tool(
                "sample",
                "Samples",
                Command::Live(false),
                bench.preview_data == PreviewData::Samples,
                cx,
            ))
            .child(self.tool(
                "live",
                "Live rows",
                Command::Live(true),
                bench.preview_data == PreviewData::Live,
                cx,
            ))
            .when(!interactive, |el| {
                el.child(self.tool(
                    "text-direct",
                    "+ Text",
                    Command::Add(Component::Text {
                        label: "Text".into(),
                    }),
                    false,
                    cx,
                ))
            });
        let frame = stack()
            .mx_auto()
            .flex_none()
            .when(!interactive && width.is_some(), |e| {
                e.child(
                    div()
                        .id("resize-artboard")
                        .w_full()
                        .flex()
                        .justify_end()
                        .cursor_col_resize()
                        .border_b_1()
                        .border_color(rgb(kit.border))
                        .hover(|s| s.border_color(rgb(kit.accent)))
                        .child(kit.caption("Drag to resize  ↔"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |lab, e: &gpui::MouseDownEvent, _, cx| {
                                let desk = lab.desk_mut();
                                let initial = (u32::from(width.unwrap()) * zoom as u32 / 100)
                                    .clamp(280, 3840)
                                    as u16;
                                desk.viewport = Some(initial);
                                desk.zoom = 0;
                                desk.resizing_canvas = Some((e.position.x.into(), initial));
                                cx.notify();
                            }),
                        ),
                )
            })
            .when(desk.project.large, |e| {
                e.text_size(px(19.)).line_height(px(28.))
            })
            .when_some(width, |e, width| {
                e.w(px(f32::from(width) * zoom as f32 / 100.))
            })
            .when(width.is_none(), |e| e.w(gpui::relative(zoom as f32 / 100.)))
            .when(!desk.project.modules.is_empty(), |el| {
                el.child(self.module_canvas(view.screen.unwrap_or(d.screen), cx))
            })
            .child(content)
            .when(!interactive, |e| {
                e.child(
                    self.drop_target(
                        self.tool(
                            "end-insert",
                            "+ Insert component",
                            Command::Palette(true),
                            false,
                            cx,
                        )
                        .w_full(),
                        outline,
                        cx,
                    ),
                )
            });
        stack()
            .gap_0()
            .flex_1()
            .min_h(px(0.))
            .bg(rgb(kit.canvas))
            .when(!interactive && d.interface.screens.len() > 1, |el| {
                el.child(self.screen_tabs(d, cx))
            })
            .when(desk.inline.is_some(), |el| {
                el.child(
                    stack()
                        .p_2()
                        .bg(rgb(kit.surface))
                        .child(kit.caption("EDIT LABEL   /   ENTER TO APPLY   ·   ESC TO CANCEL"))
                        .child(self.lab_label.clone())
                        .child(
                            row()
                                .child(self.tool(
                                    "inline-apply",
                                    "Apply text",
                                    Command::Rename,
                                    true,
                                    cx,
                                ))
                                .child(self.tool(
                                    "inline-cancel",
                                    "Cancel edit",
                                    Command::CancelText,
                                    false,
                                    cx,
                                )),
                        ),
                )
            })
            .child(tools)
            .when(
                desk.profile.guidance == Guidance::Advanced && !interactive,
                |el| {
                    el.child(
                        kit.caption(format!(
                            "{}   /   {}   /   Ctrl-click to select · Shift-click for range",
                            d.interface
                                .screen(d.screen)
                                .map_or("", |s| s.title.as_str()),
                            d.selection_label()
                        ))
                        .px_2(),
                    )
                },
            )
            .child(
                div()
                    .id("desk-canvas")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_scroll()
                    .p_3()
                    .child(frame),
            )
    }

    fn data_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let kit = self.desk().profile.kit();
        let b = &self.dynamic_lab.workbench;
        let source = b.binding;
        let data = self.layout_data(Surface::Draft).unwrap();
        let renderer = data.renderer(&b.preview_view, Self::layout_intents(cx));
        let records = renderer.rows(source);
        let mut panel = stack()
            .child(self.module_designer(d, false, cx))
            .child(kit.heading("Data sources"))
            .child(self.source_tools(cx))
            .child(
                row()
                    .child(self.tool(
                        "data-samples",
                        "Samples",
                        Command::Live(false),
                        data.mode.simulate,
                        cx,
                    ))
                    .child(self.tool(
                        "data-live",
                        "Live rows",
                        Command::Live(true),
                        !data.mode.simulate,
                        cx,
                    ))
                    .child(self.tool("schema", "Schema designer", Command::Schema, false, cx)),
            );
        if self.schema_editor.is_none() {
            panel = panel
                .child(kit.secondary("Schema changes require the disposable browser publisher."));
        }
        panel = panel.child(kit.caption(format!(
            "{source:?}   /   {:?}   /   {} ROWS",
            data.mode.condition,
            records.len()
        )));
        if records.is_empty() {
            panel = panel.child(kit.secondary(
                if data.mode.simulate && matches!(source, DataSet::Native(_)) {
                    "Native sources require Live rows"
                } else {
                    "No subscribed records here."
                },
            ));
        }
        let selected = b.preview_view.selected(d.screen);
        panel = panel.children(records.iter().map(|r| {
            let active = selected.contains(&(source, r.id));
            stack()
                .gap_1()
                .border_b_1()
                .border_color(rgb(kit.border))
                .py_2()
                .child(
                    kit.toolbar()
                        .child(self.tool(
                            format!("data-{}", r.id),
                            format!("#{}   {}", r.id, r.title),
                            Command::InspectRecord(r.id),
                            active,
                            cx,
                        ))
                        .child(kit.caption(format!(
                            "REV {}   /   {}",
                            r.revision,
                            if r.done { "DONE" } else { "OPEN" }
                        ))),
                )
                .when(active, |el| el.child(kit.secondary(r.detail.clone())))
        }));
        panel = panel.child(kit.caption("BOUND CONTROLS   /   SELECT TO INSPECT"));
        for screen in &d.interface.screens {
            for section in &screen.sections {
                for node in &section.nodes {
                    let binding = match node.component.binding() {
                        Some(Binding::Records(s)) => Some(s),
                        Some(Binding::Trigger(a)) => a.source(),
                        Some(Binding::Measure(m)) => Some(m.source()),
                        _ => None,
                    };
                    if binding != Some(source) {
                        continue;
                    }
                    let target = EditSelection {
                        screen: screen.id,
                        section: Some(section.id),
                        node: Some(node.id),
                    };
                    panel = panel.child(self.tool(
                        format!("consumer-{}", node.id),
                        format!(
                            "{} → {} · {}",
                            screen.title,
                            node.component.kind(),
                            node.component.label()
                        ),
                        Command::Pick(target),
                        d.selection() == target,
                        cx,
                    ));
                }
            }
        }
        panel
    }

    fn logic_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        let kit = self.desk().profile.kit();
        let mut panel=stack().child(self.module_designer(d,true,cx)).child(kit.toolbar().child(kit.heading("Action flow"))
            .child(self.tool("logic-mode",if self.desk().graph_mode{"Ordered list"}else{"Graph"},Command::GraphMode,false,cx)))
            .child(kit.secondary("Select a trigger to inspect it, then choose a destination to connect. Record actions use the Inspector."));
        if let Some(from) = self.desk().flow_source {
            panel = panel
                .child(kit.caption(format!("CONNECT #{} TO", from.node.unwrap_or_default())))
                .child(row().children(d.interface.screens.iter().map(|s| {
                    self.tool(
                        format!("connect-{}", s.id),
                        s.title.clone(),
                        Command::Destination(s.id),
                        false,
                        cx,
                    )
                })));
        }
        for screen in &d.interface.screens {
            panel = panel.child(kit.caption(screen.title.clone()));
            for group in &screen.sections {
                for n in &group.nodes {
                    if let Component::Button { action, .. } = n.component {
                        let target = EditSelection {
                            screen: screen.id,
                            section: Some(group.id),
                            node: Some(n.id),
                        };
                        let steps = if let Some((dest, p)) = action.destination() {
                            format!(
                                "→ {} → screen #{dest}",
                                p.resolve(cfg!(target_arch = "wasm32")).label()
                            )
                        } else if let Some(source) = action.source() {
                            format!(
                                "→ {source:?} selection → {} → server revision check",
                                action.label()
                            )
                        } else {
                            format!("→ {} → counter", action.label())
                        };
                        let trigger = self.tool(
                            format!("flow-{}", n.id),
                            n.component.label().to_string(),
                            Command::Connect(target),
                            d.node == target.node,
                            cx,
                        );
                        if self.desk().graph_mode {
                            let mut flow =
                                row().gap_2().child(trigger.border_color(rgb(kit.accent)));
                            if let Some(rule) = self.desk().project.rules.get(&n.id) {
                                flow = flow
                                    .child(kit.caption("→"))
                                    .child(kit.badge(rule.label(), Tone::Warning));
                            }
                            if let Some((id, presentation)) = action.destination() {
                                let label = d
                                    .interface
                                    .screen(id)
                                    .map(|s| s.title.clone())
                                    .unwrap_or_else(|| format!("Missing #{id}"));
                                let link = EditSelection {
                                    screen: id,
                                    section: None,
                                    node: None,
                                };
                                flow = flow
                                    .child(kit.caption(format!(
                                        "→ {} →",
                                        presentation.resolve(cfg!(target_arch = "wasm32")).label()
                                    )))
                                    .child(
                                        self.tool(
                                            format!("edge-{}", n.id),
                                            label,
                                            Command::Pick(link),
                                            false,
                                            cx,
                                        )
                                        .border_color(rgb(kit.border)),
                                    );
                            } else {
                                if let Some(source) = action.source() {
                                    let name = self.dynamic_lab.native.name(source).to_string();
                                    flow = flow.child(kit.caption("→")).child(self.tool(
                                        format!("source-edge-{}", n.id),
                                        name,
                                        Command::Source(source),
                                        false,
                                        cx,
                                    ));
                                }
                                flow = flow
                                    .child(kit.caption("→"))
                                    .child(kit.badge(action.label(), Tone::Accent))
                                    .child(kit.caption("→"))
                                    .child(kit.badge("Server validation", Tone::Neutral));
                            }
                            panel = panel.child(flow);
                        } else {
                            panel = panel.child(row().child(trigger).child(kit.secondary(steps)));
                        }
                        if d.node == Some(n.id) {
                            let current = self.desk().project.rules.get(&n.id).copied();
                            let source = action
                                .source()
                                .unwrap_or(self.dynamic_lab.workbench.binding);
                            panel = panel
                                .child(
                                    kit.caption(format!("APPLICATION CONDITION   /   {source:?}")),
                                )
                                .child(
                                    row()
                                        .child(self.tool(
                                            "no-condition",
                                            "No extra condition",
                                            Command::Condition(n.id, None),
                                            current.is_none(),
                                            cx,
                                        ))
                                        .children(project::Rule::ALL.into_iter().map(|rule| {
                                            self.tool(
                                                format!("condition-{rule:?}"),
                                                rule.label(),
                                                Command::Condition(n.id, Some(rule)),
                                                current == Some(rule),
                                                cx,
                                            )
                                        })),
                                );
                            if let Some(rule) = current {
                                let data = self.layout_data(Surface::Draft).unwrap();
                                let renderer = data.renderer(
                                    &self.dynamic_lab.workbench.preview_view,
                                    Self::layout_intents(cx),
                                );
                                let (ok, detail) =
                                    project::condition(&renderer, screen.id, source, rule);
                                panel = panel.child(kit.notice(
                                    detail,
                                    if ok { Tone::Success } else { Tone::Warning },
                                ));
                            }
                            let source = action.source();
                            let selected =
                                self.dynamic_lab.workbench.preview_view.selected(screen.id);
                            let detail = if let Some(source) = source {
                                let ready = selected.iter().any(|(s, _)| *s == source);
                                if ready {
                                    "Record selected · eligibility is checked again on activation"
                                } else {
                                    "Disabled until a matching record is selected"
                                }
                            } else if action.destination().is_some() {
                                "Navigation is local · no server mutation"
                            } else {
                                "Counter actions require a layout administrator in the live workspace"
                            };
                            panel = panel.child(kit.secondary(detail));
                        }
                    }
                }
            }
        }
        panel.child(kit.caption("OUTCOMES")).child(kit.secondary("Accepted → wait for matching subscription. Rejected → retain input. Unknown → reconcile before retry."))
    }

    fn style_panel(&self, d: &Draft, cx: &mut Context<Self>) -> Div {
        use project::Operation;
        let kit = self.desk().profile.kit();
        let tools = &self.desk().project;
        let skin = tools
            .skin
            .as_deref()
            .and_then(|body| crate::lab::appearance::Skin::decode(body).ok());
        let theme = skin
            .as_ref()
            .map_or_else(|| Tokens::from(d.interface.theme), |s| s.tokens);
        stack()
            .child(kit.heading("Application theme"))
            .child(row().children(Theme::ALL.into_iter().map(|t| {
                self.tool(
                    format!("style-{t:?}"),
                    t.label(),
                    Command::Theme(t),
                    d.interface.theme == t,
                    cx,
                )
            })))
            .child(kit.secondary(format!(
                "{} screens inherit this theme. The application skin overrides these colors.",
                d.interface.screens.len()
            )))
            .child(kit.caption("APPLICATION APPEARANCE   /   INCLUDED IN PUBLISH"))
            .child(
                row()
                    .child(self.tool(
                        "theme-base",
                        "Use base colors",
                        Command::Project(Operation::Skin(false)),
                        skin.is_none(),
                        cx,
                    ))
                    .child(self.tool(
                        "theme-horizon",
                        "Horizon skin",
                        Command::Project(Operation::Skin(true)),
                        skin.is_some(),
                        cx,
                    ))
                    .child(self.tool(
                        "theme-type",
                        "Large body text",
                        Command::Project(Operation::Type(!tools.large)),
                        tools.large,
                        cx,
                    )),
            )
            .when(skin.is_some(), |el| {
                el.child(kit.caption("ACCENT")).child(
                    row().children(project::ACCENTS.into_iter().enumerate().map(
                        |(i, (label, color))| {
                            self.tool(
                                format!("color-{i}"),
                                label,
                                Command::Project(Operation::Color(i)),
                                format!("#{:06x}", theme.accent) == color,
                                cx,
                            )
                        },
                    )),
                )
            })
            .children(
                [
                    ("Canvas", theme.canvas),
                    ("Surface", theme.surface),
                    ("Text", theme.text),
                    ("Muted", theme.muted),
                    ("Accent", theme.accent),
                    ("Success", theme.success),
                    ("Warning", theme.warning),
                    ("Danger", theme.danger),
                ]
                .into_iter()
                .map(|(name, color)| {
                    kit.toolbar()
                        .child(
                            row()
                                .child(div().size(px(24.)).rounded_sm().bg(rgb(color)))
                                .child(name),
                        )
                        .child(kit.secondary(format!("#{color:06X}")))
                }),
            )
            .child(
                theme
                    .canvas()
                    .child(theme.heading("Component states"))
                    .child(
                        row().children(
                            Tone::ALL
                                .into_iter()
                                .map(|tone| theme.badge(tone.label(), tone)),
                        ),
                    ),
            )
    }

    pub(super) fn monitor_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.desk().profile.kit();
        let lab = &self.dynamic_lab;
        let max = lab.acknowledgements.iter().copied().fold(1.0, f64::max);
        scroll("events".into(),stack().p_4().max_w(px(1040.)).mx_auto()
            .child(self.module_history(kit))
            .child(kit.toolbar().child(kit.title("Session activity")).child(self.tool("workspace","Inspect workspace",Command::Legacy(Tab::Published),false,cx)))
            .child(kit.secondary(format!("{} revisions applied  /  {} confirmed  /  {} rejected  /  {} uncertain  /  Last response {}",
                lab.accepted,lab.confirmed,lab.rejected,lab.unconfirmed,lab.last_ack_ms.map_or("not measured".into(),|ms|format!("{ms:.1} ms")))))
            .child(kit.caption("WRITE ACKNOWLEDGEMENTS   /   LATEST 32   /   MS"))
            .child(row().items_end().children(lab.acknowledgements.iter().map(|ms|{
                stack().gap_1().items_center().child(div().bg(rgb(kit.accent)).w(px(16.)).h(px((ms/max*70.).max(1.) as f32)))
                    .child(kit.caption(format!("{ms:.1}")))
            })))
            .when(lab.acknowledgements.is_empty(),|el|el.child(kit.secondary("No completed writes measured this session.")))
            .child(kit.caption("EVENTS   /   NEWEST FIRST"))
            .children(lab.events.iter().rev().enumerate().map(|(index,e)|row().py_1().child(kit.caption(format!("{:02}",lab.events.len()-index))).child(kit.secondary(e.clone()))))
            .child(kit.secondary("Caller acknowledgements are not peer observations. Frame and network timings are not measured here.")))
    }

    pub(super) fn publish_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.desk().profile.kit();
        let lab = &self.dynamic_lab;
        let mut panel = stack()
            .max_w(px(960.))
            .mx_auto()
            .p_5()
            .gap_4()
            .child(kit.title("Review layout"))
            .child(kit.caption(format!(
                "TARGET   /   {DATABASE}   /   CURRENT REVISION {}",
                lab.revision
            )));
        let block = self.blocked(&Command::Publish);
        panel = panel.child(self.module_review(kit));
        if let Some(d) = &lab.workbench.draft {
            if let Some((reviewed, _)) = &self.desk().review
                && let Some(app) = &reviewed.project
            {
                let names = Pane::ALL
                    .into_iter()
                    .filter(|p| app.tools.enabled(*p))
                    .map(project::Tools::name)
                    .collect::<Vec<_>>()
                    .join(", ");
                panel = panel
                    .child(kit.heading(names))
                    .child(kit.secondary(format!(
                        "Source: {:?} · {} conditions · {} · {} text",
                        app.source,
                        app.tools.rules.len(),
                        if app.tools.skin.is_some() {
                            "Project skin"
                        } else {
                            "Base theme"
                        },
                        if app.tools.large { "Large" } else { "Standard" }
                    )))
                    .children(app.tools.rules.iter().map(|(id, rule)| {
                        kit.secondary(format!("Button #{id}: {}", rule.label()))
                    }));
            }
            let previous = lab.displayed.as_ref().map(|(_, app)| app);
            panel = panel
                .child(kit.heading(format!(
                    "{} · {} screens · base r{}",
                    d.interface.theme.label(),
                    d.interface.screens.len(),
                    d.base
                )))
                .children(d.interface.screens.iter().map(|s| {
                    let state = match previous.and_then(|p| p.screen(s.id)) {
                        None => "NEW",
                        Some(old) if old == s => "UNCHANGED",
                        _ => "MODIFIED",
                    };
                    kit.toolbar()
                        .child(s.title.clone())
                        .child(kit.caption(format!("{} sections   /   {state}", s.sections.len())))
                }));
            if let Some(previous) = previous {
                for old in &previous.screens {
                    if d.interface.screen(old.id).is_none() {
                        panel = panel
                            .child(kit.notice(format!("Removed: {}", old.title), Tone::Warning));
                    }
                }
            }
        }
        panel = panel.child(self.run_history(kit));
        if let Some(reason) = block {
            panel = panel.child(kit.notice(reason, Tone::Warning));
        }
        panel = panel.child(
            row()
                .child(self.tool(
                    "review-verify",
                    "Inspect in Design",
                    Command::Go(Activity::Design),
                    false,
                    cx,
                ))
                .child(self.tool(
                    "commit-layout",
                    "Publish application…",
                    Command::Publish,
                    true,
                    cx,
                ))
                .child(self.tool(
                    "recovery",
                    "Workspace and recovery",
                    Command::Legacy(Tab::Published),
                    false,
                    cx,
                )),
        );
        panel = match &lab.workbench.publication {
            Publication::Failed(reason) => panel.child(kit.notice(reason.clone(), Tone::Danger)),
            Publication::Waiting {
                interrupted: true, ..
            } => panel.child(kit.notice(
                "Unknown outcome · check the live revision before retrying",
                Tone::Warning,
            )),
            Publication::Live(rev) => {
                panel.child(kit.notice(format!("Observed published revision {rev}"), Tone::Success))
            }
            _ => panel,
        };
        scroll("review-scroll".into(),panel.child(kit.secondary("Publishes the layout, application tools, arrangement, conditions and styling. Briefs and workstation preferences stay private to this device. Rollback does not rewind records.")))
    }

    pub(super) fn run_history(&self, kit: Tokens) -> Div {
        let desk = self.desk();
        stack().child(kit.caption("RECENT LOCAL CHECKS   /   NEWEST FIRST"))
            .when(desk.evidence.last().is_none_or(|e|e.generation!=desk.generation),|e|e.child(kit.secondary("No current run. Server publication checks are always required.")))
            .children(desk.evidence.iter().rev().take(4).enumerate().map(|(index,Run{generation,failed,missing,passed})|{
                let total=(failed+missing+passed).max(1) as f32;
                kit.toolbar().child(kit.secondary(format!("Edit {generation} · {}   /   {failed} failed   {missing} unverified   {passed} verified",
                    if *generation==desk.generation && index==0{"Latest"}else{"Historical"})))
                    .child(div().flex().w(px(150.)).h(px(6.)).children([(*failed,kit.danger),(*missing,kit.warning),(*passed,kit.success)]
                        .into_iter().map(|(n,color)|div().h_full().w(gpui::relative(n as f32/total)).bg(rgb(color)))))
            }))
    }

    pub(super) fn verify_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let d = self.desk();
        let kit = d.profile.kit();
        let checks: Vec<_> = self.verification.results().collect();
        let names = ["All", "Failed", "Unverified", "Verified"];
        let visible: Vec<_> = checks
            .iter()
            .filter(|c| d.filter == 0 || c.0 == names[d.filter])
            .collect();
        let mut panel = stack()
            .max_w(px(1080.))
            .mx_auto()
            .p_4()
            .child(
                kit.toolbar()
                    .child(kit.title("Verification"))
                    .child(self.tool(
                        "experience",
                        "Experience",
                        Command::Experience,
                        d.experience,
                        cx,
                    ))
                    .child(
                        row()
                            .child(self.tool(
                                "report-details",
                                "Dependencies and frame",
                                Command::ReportOnly,
                                false,
                                cx,
                            ))
                            .child(self.tool(
                                "copy-results",
                                "Copy report JSON",
                                Command::Export,
                                false,
                                cx,
                            )),
                    ),
            )
            .child(
                row().children(names.into_iter().enumerate().map(|(i, name)| {
                    let count = checks.iter().filter(|c| i == 0 || c.0 == name).count();
                    self.tool(
                        format!("filter-{i}"),
                        format!("{name}  {count}"),
                        Command::CheckFilter(i),
                        i == d.filter,
                        cx,
                    )
                })),
            );
        if d.experience {
            return scroll(
                "experience-results".into(),
                panel.child(self.experience_checks(cx)),
            );
        }
        if let Some((status, rule, evidence, location)) = visible.get(d.result).copied() {
            panel = panel.child(
                kit.panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(kit.caption(format!("{status}   /   {rule}")))
                    .child(evidence.to_string())
                    .child(
                        row()
                            .when_some(*location, |el, s| {
                                el.child(self.tool(
                                    "locate",
                                    "Locate in Design",
                                    Command::Pick(s),
                                    true,
                                    cx,
                                ))
                            })
                            .child(self.tool(
                                "recheck",
                                "Back to Design",
                                Command::Go(Activity::Design),
                                false,
                                cx,
                            )),
                    ),
            );
        }
        panel=panel.child(kit.secondary("Snapshot of the last surface. Open Design and verify again to collect fresh paint evidence."))
            .children(visible.into_iter().enumerate().map(|(i,(status,rule,evidence,_))|{
                row().border_b_1().border_color(rgb(kit.border)).child(self.tool(format!("check-{i}"),format!("{status}   /   {rule}"),Command::Result(i),i==d.result,cx))
                    .child(kit.secondary(evidence.to_string()).flex_1().min_w(px(140.)))
            }));
        scroll(
            "checks".into(),
            panel
                .child(self.module_review(kit))
                .child(self.run_history(kit)),
        )
    }
}
