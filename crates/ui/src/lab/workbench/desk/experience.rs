//! Editing and navigation operate on the current draft, never on published rows.
use super::*;
use gpui::ClickEvent;
use shell::{row, stack};

pub(super) const SETTINGS: [&str; 4] = ["Appearance", "Workspace", "Shortcuts", "Control states"];

impl Lab {
    pub(super) fn begin_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self
            .dynamic_lab
            .workbench
            .draft
            .as_ref()
            .map(Draft::selection)
        else {
            return;
        };
        self.goto(Activity::Design, true, cx);
        self.sync_lab_label(cx);
        self.desk_mut().inline = Some(target);
        self.desk_mut().narrow = Some(Pane::Editor);
        self.desk_mut().dock_mut().activate(Pane::Editor);
        self.lab_label.update(cx, |f, cx| {
            w.focus(&f.focus, cx);
            f.select_all(w, cx);
        });
    }
    pub(super) fn end_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.desk_mut().inline = None;
        if let Some(f) = &self.desk().focus {
            w.focus(f, cx);
        }
    }
    pub(super) fn apply_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.lab_label.read(cx).input_busy() {
            return;
        }
        let label = self.lab_label.read(cx).text().trim().to_owned();
        if crabtime_domain::lab::validate_label(&label).is_err() {
            self.desk_mut().note = "Enter 1–160 characters without line breaks.".into();
            return;
        }
        if let Some(target) = self.desk().inline
            && self
                .dynamic_lab
                .workbench
                .draft
                .as_ref()
                .map(Draft::selection)
                != Some(target)
        {
            self.desk_mut().note = "Selection changed. Cancel and reopen the label.".into();
            return;
        }
        self.edit_lab_draft(|d| d.label(label), true, cx);
        self.end_text(w, cx);
    }
    pub(super) fn click_layer(
        &mut self,
        target: EditSelection,
        event: &ClickEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keys = event.modifiers();
        if keys.shift || keys.control || keys.platform {
            self.dispatch(Command::Extend(target, keys.shift), w, cx);
        } else {
            self.dispatch(Command::Pick(target), w, cx);
            if event.click_count() == 2 {
                self.dispatch(Command::EditText, w, cx);
            }
        }
    }
    pub(super) fn extend_selection(
        &mut self,
        target: EditSelection,
        range: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.dynamic_lab.workbench.draft.as_ref() else {
            return;
        };
        if d.screen != target.screen || d.section != target.section || d.node.is_none() {
            self.desk_mut().selection.clear();
            self.pick(target, cx);
            return;
        }
        let Some(id) = target.node else { return };
        let anchor = d.node.unwrap();
        let Some(index) = d.selected_section_index() else {
            return;
        };
        let nodes = &d.interface.screen(d.screen).unwrap().sections[index].nodes;
        let mut ids = self.desk().selection.clone();
        if range {
            let pos = |id| nodes.iter().position(|n| n.id == id);
            let (Some(a), Some(b)) = (pos(anchor), pos(id)) else {
                return;
            };
            ids = nodes[a.min(b)..=a.max(b)].iter().map(|n| n.id).collect();
        } else {
            if !ids.contains(&anchor) {
                ids.push(anchor);
            }
            if id != anchor {
                if ids.contains(&id) {
                    ids.retain(|&n| n != id);
                } else {
                    ids.push(id);
                }
            }
        }
        self.desk_mut().selection = ids;
    }
    pub(super) fn select_siblings(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.dynamic_lab.workbench.draft.as_ref() else {
            return;
        };
        let Some(index) = d.selected_section_index() else {
            return;
        };
        let ids: Vec<_> = d.interface.screen(d.screen).unwrap().sections[index]
            .nodes
            .iter()
            .map(|n| n.id)
            .collect();
        if let Some(&id) = ids.first() {
            self.pick(
                EditSelection {
                    node: Some(id),
                    ..d.selection()
                },
                cx,
            );
            self.desk_mut().selection = ids;
        }
    }
    pub(super) fn group_selection(&mut self, layout: Layout, cx: &mut Context<Self>) {
        let ids = self.desk().selection.clone();
        let Some(mut d) = self.dynamic_lab.workbench.draft.clone() else {
            return;
        };
        let Some(section) = d.section_mut() else {
            return;
        };
        let nodes: Vec<_> = section
            .nodes
            .iter()
            .filter(|n| ids.contains(&n.id))
            .cloned()
            .collect();
        if nodes.len() != ids.len() || nodes.len() < 2 {
            return;
        }
        if nodes.len() == section.nodes.len() {
            section.layout = layout;
        } else {
            section.nodes.retain(|n| !ids.contains(&n.id));
            let old = d.section;
            d.add_section();
            if old == d.section {
                self.desk_mut().note =
                    "No room for another section. The selection is unchanged.".into();
                return;
            }
            let group = d.section_mut().unwrap();
            group.layout = layout;
            group.nodes = nodes;
        }
        d.node = None;
        self.edit_lab_draft(|draft| *draft = d, true, cx);
        self.desk_mut().selection.clear();
    }
    pub(super) fn close_screen_tab(&mut self, id: u16, cx: &mut Context<Self>) {
        let Some(d) = self.dynamic_lab.workbench.draft.as_ref() else {
            return;
        };
        let active = d.screen == id;
        let fallback = self
            .desk()
            .tabs
            .iter()
            .rev()
            .copied()
            .find(|&i| i != id && d.interface.screen(i).is_some())
            .or_else(|| {
                d.interface
                    .screens
                    .iter()
                    .find(|s| s.id != id)
                    .map(|s| s.id)
            });
        self.desk_mut().tabs.retain(|i| *i != id);
        if active && let Some(screen) = fallback {
            self.desk_mut().selection.clear();
            self.pick(
                EditSelection {
                    screen,
                    section: None,
                    node: None,
                },
                cx,
            );
        }
    }
    pub(super) fn screen_tabs(&self, draft: &Draft, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        row().px_2().py_1().children(
            draft
                .interface
                .screens
                .iter()
                .filter(|s| s.id == draft.screen || d.tabs.contains(&s.id))
                .map(|s| {
                    row()
                        .gap_0()
                        .child(self.tool(
                            format!("doc-{}", s.id),
                            s.title.clone(),
                            Command::Pick(EditSelection {
                                screen: s.id,
                                section: None,
                                node: None,
                            }),
                            draft.screen == s.id,
                            cx,
                        ))
                        .child(
                            self.tool(
                                format!("close-doc-{}", s.id),
                                format!("Close {}", s.title),
                                Command::CloseTab(s.id),
                                false,
                                cx,
                            )
                            .text_xs(),
                        )
                }),
        )
    }
    pub(super) fn guidance(&self, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        row().children(
            [Guidance::Guided, Guidance::Standard, Guidance::Advanced].map(|level| {
                self.tool(
                    format!("guide-{level:?}"),
                    format!("{level:?}"),
                    Command::Guidance(level),
                    d.profile.guidance == level,
                    cx,
                )
            }),
        )
    }
    pub(super) fn tutorial(&self, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let kit = d.profile.kit();
        let draft = self.dynamic_lab.workbench.draft.is_some();
        let modules = !d.project.modules.is_empty();
        let (hint, label, cmd) = if !draft {
            (
                "Start a private task list. Your first record will only exist in the simulator.",
                "Create task manager",
                Command::Module(modules::Edit::Start(
                    crabtime_domain::lab::runtime::Template::Tasks,
                )),
            )
        } else if !modules {
            (
                "A layout describes what you see. Add a module to store records and define actions.",
                "Add tasks",
                Command::Module(modules::Edit::Add(
                    crabtime_domain::lab::runtime::Template::Tasks,
                )),
            )
        } else {
            match d.activity {
                Activity::Data => (
                    "Choose Enter a name, type Points, then Number. Inspect where the new input is used.",
                    "Next: behavior",
                    Command::Go(Activity::Logic),
                ),
                Activity::Logic => (
                    "Create an Update named Spend. Choose If available, consume 1 under Points. Test the rejection path.",
                    "Run application",
                    Command::Project(project::Operation::Run),
                ),
                Activity::Verify => (
                    "Resolve the issues here before sharing. Review the definition and permissions; nothing publishes automatically.",
                    "Review publication",
                    Command::Go(Activity::Publish),
                ),
                _ => (
                    "Double-click a component to rename it. Add a numeric field to the generated form next.",
                    "Next: fields",
                    Command::Go(Activity::Data),
                ),
            }
        };
        kit.toolbar()
            .bg(rgb(kit.inset))
            .p_2()
            .child(kit.secondary(hint).flex_1().min_w(px(160.)))
            .child(self.tool("guide-next", label, cmd, true, cx))
            .child(self.tool(
                "guide-end",
                "End guide",
                Command::Guidance(Guidance::Standard),
                false,
                cx,
            ))
    }
    pub(super) fn experience_checks(&self, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let kit = d.profile.kit();
        let mut panel=stack().child(kit.heading("Experience checks"))
            .child(kit.secondary("Local draft · structural checks only. Test keyboard, display and task completion on both hosts before scoring."));
        let mut scanned = 0;
        let mut findings = 0;
        if let Some(draft) = &self.dynamic_lab.workbench.draft {
            for screen in &draft.interface.screens {
                let mut labels = std::collections::BTreeSet::new();
                for group in &screen.sections {
                    for node in &group.nodes {
                        scanned += 1;
                        let label = node.component.label();
                        let reason=if label.chars().count()>60{Some("Check wrapping at phone width")}
                            else if matches!(node.component,Component::Button{..})&&!labels.insert(label.trim().to_lowercase()){Some("Give this repeated action a distinct label")}
                            else if node.component.required_collection().is_some_and(|src|!screen.sections.iter().flat_map(|s|&s.nodes).any(|n|matches!(n.component,Component::Collection{source,..} if source==src))){Some("Add the required collection in Properties")}
                            else{None};
                        if let Some(reason) = reason {
                            findings += 1;
                            panel = panel.child(self.tool(
                                format!("issue-{}", node.id),
                                format!("{} · #{} · {reason}", screen.title, node.id),
                                Command::Pick(EditSelection {
                                    screen: screen.id,
                                    section: Some(group.id),
                                    node: Some(node.id),
                                }),
                                false,
                                cx,
                            ));
                        }
                    }
                }
            }
        }
        for module in &d.project.modules {
            if let Err(e) = module.verify() {
                findings += 1;
                panel = panel.child(self.tool(
                    format!("fix-{}", module.key),
                    format!("{} · {e} · Open Logic", module.title),
                    Command::Module(modules::Edit::Inspect(module.key.clone(), true)),
                    false,
                    cx,
                ));
            }
        }
        let summary = format!(
            "{scanned} controls · {} modules · {findings} findings",
            d.project.modules.len()
        );
        panel = panel.child(kit.notice(
            summary,
            if findings > 0 {
                Tone::Warning
            } else {
                Tone::Success
            },
        ));
        if let [.., before, now] = d.evidence.as_slice() {
            panel = panel.child(kit.secondary(format!(
                "Previous verification → current · failures {:+} · unverified {:+} · verified {:+}",
                now.failed as i32 - before.failed as i32,
                now.missing as i32 - before.missing as i32,
                now.passed as i32 - before.passed as i32
            )));
        }
        panel.child(self.run_history(kit))
    }
}
