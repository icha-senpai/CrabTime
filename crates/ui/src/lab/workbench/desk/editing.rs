use super::*;
use crabtime_domain::lab::MAX_REVISION_BYTES;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Fragment {
    Component(Component),
    Section(Section),
    Screen(Screen),
}

impl Fragment {
    fn selected(d: &Draft, ids: &[u16]) -> Option<Self> {
        if ids.len() < 2 {
            return Self::selection(d);
        }
        let mut group = d
            .interface
            .screen(d.screen)?
            .sections
            .get(d.selected_section_index()?)?
            .clone();
        group.nodes.retain(|n| ids.contains(&n.id));
        (group.nodes.len() == ids.len()).then_some(Self::Section(group))
    }
    fn selection(d: &Draft) -> Option<Self> {
        if let Some(node) = d.selected_node() {
            return Some(Self::Component(node.component.clone()));
        }
        let screen = d.interface.screen(d.screen)?;
        Some(if let Some(i) = d.selected_section_index() {
            Self::Section(screen.sections[i].clone())
        } else {
            Self::Screen(screen.clone())
        })
    }
    pub(super) fn summary(&self) -> String {
        match self {
            Self::Component(c) => format!("{} · {} · {:?}", c.kind(), c.label(), c.binding()),
            Self::Section(s) => format!("Section · {} components", s.nodes.len()),
            Self::Screen(s) => format!("Screen · {} · {} sections", s.title, s.sections.len()),
        }
    }
    fn encode(&self) -> String {
        format!(
            "crabtime:fragment:1:{}",
            serde_json::to_string(self).unwrap()
        )
    }
    fn decode(text: &str) -> Result<Self, &'static str> {
        let body = text
            .strip_prefix("crabtime:fragment:1:")
            .ok_or("Expected a CrabTime layout fragment")?;
        if body.len() > MAX_REVISION_BYTES {
            return Err("Clipboard fragment too large");
        }
        serde_json::from_str(body).map_err(|_| "Invalid clipboard fragment")
    }
}

impl Draft {
    pub(super) fn select(&mut self, s: EditSelection) -> bool {
        let Some(screen) = self.interface.screen(s.screen) else {
            return false;
        };
        let section = screen.sections.iter().find(|sec| Some(sec.id) == s.section);
        if s.section.is_some() && section.is_none()
            || s.node.is_some()
                && !section.is_some_and(|sec| sec.nodes.iter().any(|n| Some(n.id) == s.node))
        {
            return false;
        }
        self.screen = s.screen;
        self.section = s.section;
        self.node = s.node;
        true
    }

    pub(super) fn paste(&self, part: Fragment, external: bool) -> Result<Self, &'static str> {
        let mut out = self.clone();
        let insert = |out: &mut Draft,
                      mut component: Component,
                      remap: Option<(u16, u16)>|
         -> Result<(), &'static str> {
            if let Component::Button { action, .. } = &mut component
                && let Some((id, appearance)) = action.destination()
            {
                if let Some((from, to)) = remap
                    && from == id
                {
                    *action = Action::open(to, appearance);
                } else if external {
                    return Err(
                        "External navigation requires an explicit destination. Copy its whole screen or add a local button.",
                    );
                }
            }
            if external
                && matches!(
                    component.binding(),
                    Some(
                        Binding::Records(DataSet::Native(_))
                            | Binding::Trigger(Action::Native { .. })
                    )
                )
            {
                return Err(
                    "Native bindings are project-specific. Add the component from the local source instead.",
                );
            }
            let old = out.next_node;
            out.add(component);
            if out.next_node == old {
                return Err("No room for this component");
            }
            Ok(())
        };
        let section = |out: &mut Draft, s: Section, remap| -> Result<(), &'static str> {
            let old = out.section;
            out.add_section();
            if old == out.section {
                return Err("Cannot add another section");
            }
            out.section_mut().unwrap().layout = s.layout;
            for n in s.nodes {
                insert(out, n.component, remap)?;
            }
            out.node = None;
            Ok(())
        };
        match part {
            Fragment::Component(c) => {
                let anchor = out.node;
                insert(&mut out, c, None)?;
                if let Some(anchor) = anchor {
                    let nodes = &mut out.section_mut().unwrap().nodes;
                    if let Some(i) = nodes.iter().position(|n| n.id == anchor) {
                        let added = nodes.pop().unwrap();
                        nodes.insert(i + 1, added);
                    }
                }
            }
            Fragment::Section(s) => section(&mut out, s, None)?,
            Fragment::Screen(s) => {
                let prior = out.screen;
                out.add_screen();
                if out.screen == prior {
                    return Err("Cannot add another screen");
                }
                let id = out.screen;
                out.label(s.title);
                for group in s.sections {
                    section(&mut out, group, Some((s.id, id)))?;
                }
                out.choose_title();
            }
        }
        if external {
            out.interface.encode()?;
        }
        Ok(out)
    }
}

impl Lab {
    pub(super) fn pick(&mut self, s: EditSelection, cx: &mut Context<Self>) {
        let mut found = false;
        self.edit_lab_draft(|d| found = d.select(s), true, cx);
        if !found {
            self.desk_mut().note = "The original selection no longer exists".into();
        }
    }
    fn history(&mut self, redo: bool, cx: &mut Context<Self>) {
        let b = &mut self.dynamic_lab.workbench;
        let Some(active) = b.draft.as_mut() else {
            return;
        };
        let (from, to) = if redo {
            (&mut b.desk.redo, &mut b.desk.undo)
        } else {
            (&mut b.desk.undo, &mut b.desk.redo)
        };
        let Some(mut next) = from.pop() else { return };
        next.base = active.base;
        next.next_node = next.next_node.max(active.next_node);
        to.push(std::mem::replace(active, next));
        b.desk.review = None;
        b.desk.generation += 1;
        b.preview_epoch = b.preview_epoch.wrapping_add(1);
        b.preview_view.screen = Some(active.screen);
        b.preview_view.adopt(&active.interface);
        b.samples.confirmation = None;
        self.sync_lab_label(cx);
    }

    fn review_clipboard(&mut self, text: Option<String>) {
        match text
            .as_deref()
            .map(Fragment::decode)
            .unwrap_or_else(|| self.desk().clipboard.clone().ok_or("Clipboard unavailable"))
        {
            Ok(fragment) => self.desk_mut().pending = Some(Command::Import(fragment)),
            Err(reason) => self.desk_mut().note = reason.into(),
        }
    }

    pub(super) fn edit_command(
        &mut self,
        cmd: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.dynamic_lab.workbench.draft.as_ref() else {
            return;
        };
        let ids = self.desk().selection.clone();
        match cmd {
            Command::Undo(redo) => {
                self.desk_mut().selection.clear();
                self.history(redo, cx)
            }
            Command::Copy | Command::Cut => {
                if let Some(fragment) = Fragment::selected(d, &ids) {
                    cx.write_to_clipboard(ClipboardItem::new_string(fragment.encode()));
                    self.desk_mut().clipboard = Some(fragment);
                    self.desk_mut().note = "Copied selection".into();
                    if matches!(cmd, Command::Cut) {
                        self.edit_command(Command::Remove, window, cx);
                        self.desk_mut().note = "Cut selection · Ctrl+Z to undo".into();
                    }
                }
            }
            Command::Remove if ids.len() > 1 => {
                self.edit_lab_draft(
                    |d| {
                        if let Some(section) = d.section_mut() {
                            section.nodes.retain(|n| !ids.contains(&n.id));
                            d.node = None;
                        }
                    },
                    true,
                    cx,
                );
                self.desk_mut().selection.clear();
            }
            Command::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                    self.review_clipboard(Some(text));
                    return;
                }
                let clipboard = cx.read_from_clipboard_async();
                let generation = self.desk().generation;
                let selection = d.selection();
                cx.spawn_in(window, async move |weak, cx| {
                    let text = clipboard.await.ok().flatten().and_then(|v| v.text());
                    let _ = weak.update_in(cx, |lab, _, cx| {
                        if lab.in_workbench()
                            && !lab.desk().project_mode
                            && lab.desk().pending.is_none()
                            && lab.desk().generation == generation
                            && lab
                                .dynamic_lab
                                .workbench
                                .draft
                                .as_ref()
                                .is_some_and(|d| d.selection() == selection)
                        {
                            lab.review_clipboard(text);
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Command::Import(_) | Command::Add(_) | Command::Duplicate => {
                let external = matches!(cmd, Command::Import(_));
                let inserted = if let Command::Add(c) = &cmd {
                    Some(c.clone())
                } else {
                    None
                };
                let fragment = match cmd {
                    Command::Add(c) => Fragment::Component(c),
                    Command::Import(f) => f,
                    _ => {
                        let Some(f) = Fragment::selected(d, &ids) else {
                            return;
                        };
                        f
                    }
                };
                match d.paste(fragment, external) {
                    Ok(next) => {
                        self.desk_mut().selection.clear();
                        self.edit_lab_draft(|d| *d = next, true, cx);
                        if let Some(c) = inserted {
                            let recent = &mut self.desk_mut().recent;
                            recent.retain(|v| v != &c);
                            recent.insert(0, c);
                            recent.truncate(4);
                        }
                    }
                    Err(reason) => self.desk_mut().note = reason.into(),
                }
            }
            _ => self.edit_lab_draft(
                |draft| match cmd {
                    Command::Section => draft.add_section(),
                    Command::Screen => draft.add_screen(),
                    Command::Home => draft.interface.home = draft.screen,
                    Command::Remove if draft.node.is_some() => draft.remove(),
                    Command::Remove if draft.section.is_some() => draft.remove_section(),
                    Command::Move(earlier) if draft.node.is_some() => draft.order(earlier),
                    Command::Move(earlier) => draft.section_order(earlier),
                    Command::MoveTo(target) => draft.move_node(target),
                    Command::Layout(layout) => {
                        if let Some(section) = draft.section_mut() {
                            section.layout = layout
                        }
                    }
                    Command::Tone(t) => draft.tone(t),
                    Command::Theme(theme) => draft.interface.theme = theme,
                    _ => {}
                },
                true,
                cx,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multi_copy_keeps_layout_order_and_does_not_accept_stale_ids() {
        let mut d = Draft::new(presentation_example(), 1);
        let section = &d.interface.screens[0].sections[0];
        d.section = Some(section.id);
        d.node = Some(section.nodes[0].id);
        let ids = [section.nodes[1].id, section.nodes[0].id];
        let Some(Fragment::Section(group)) = Fragment::selected(&d, &ids) else {
            panic!("missing selection")
        };
        assert_eq!(group.nodes[0].id, ids[1]);
        assert!(Fragment::selected(&d, &[ids[0], u16::MAX]).is_none());
    }
    #[test]
    fn failed_paste_does_not_consume_ids_or_mutate_sections() {
        let mut d = Draft::new(workspace_example(), 6);
        let before = d.interface.clone();
        let id = d.next_node;
        let part = Fragment::Component(Component::Collection {
            label: "External".into(),
            source: DataSet::Native(15),
        });
        assert!(d.paste(part, true).is_err());
        assert_eq!(before, d.interface);
        assert_eq!(id, d.next_node);
        d.next_node = u16::MAX;
        assert!(
            d.paste(
                Fragment::Component(Component::Text {
                    label: "Overflow".into()
                }),
                false
            )
            .is_err()
        );
        assert_eq!(before, d.interface);
    }
    #[test]
    fn insert_after_selection_and_undo_history_are_bounded() {
        let mut d = Draft::new(presentation_example(), 4);
        d.node = Some(1);
        let copy = Fragment::selection(&d).unwrap();
        let next = d.paste(copy, false).unwrap();
        assert_eq!(next.node, Some(8));
        assert_eq!(next.interface.screens[0].sections[0].nodes[1].id, 8);
        let mut desk = Desk::default();
        for _ in 0..72 {
            desk.record(next.clone());
        }
        assert_eq!(desk.undo.len(), 64);
        desk.new_document();
        assert!(desk.undo.is_empty() && desk.redo.is_empty());
    }
    #[test]
    fn screen_copy_remaps_self_links_and_rejects_foreign_targets() {
        let mut d = Draft::new(presentation_example(), 0);
        d.choose_title();
        let original = Fragment::selection(&d).unwrap();
        assert!(d.paste(original, true).is_err());
        d.interface.screens[0].sections[0].nodes[0]
            .component
            .bind(Binding::Trigger(Action::Navigate { screen: 1 }));
        let next = d.paste(Fragment::selection(&d).unwrap(), false).unwrap();
        assert_eq!(
            next.interface.action(8),
            Some(Action::Navigate { screen: 3 })
        );
        assert_eq!(d.interface.screens.len(), 2);
        assert!(next.interface.encode().is_ok());
        assert!(Fragment::decode("plain text").is_err());
    }
}
