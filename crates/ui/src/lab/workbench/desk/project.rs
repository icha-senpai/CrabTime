//! Portable workspaces use V2 layout content and opt-in, trusted
//! presentation tools. This envelope cannot register an executable command.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum Operation {
    Slot(usize),
    Save,
    Open(usize),
    Toggle(Pane),
    Run,
    Exit,
    Copy,
    Read,
    Accept,
    Sort,
    Select(u16),
    Skin(bool),
    Color(usize),
    Type(bool),
    Commands,
    DiscardTools,
}

pub(super) const PROJECTS: [&str; 3] = ["A", "B", "C"];

use crabtime_domain::lab::project::Application;
pub(super) use crabtime_domain::lab::project::{Rule, Tools};
pub(super) fn condition(
    renderer: &crate::lab::render::Renderer<'_>,
    screen: u16,
    source: DataSet,
    rule: Rule,
) -> (bool, String) {
    let (pass, open, total) = renderer.rule_result(screen, source, rule);
    (
        pass,
        format!(
            "{} · {} open of {} · {}",
            rule.label(),
            open,
            total,
            if pass { "Pass" } else { "Blocked" }
        ),
    )
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Package {
    version: u16,
    layout: Interface,
    tools: Tools,
    dock: Dock,
    source: DataSet,
}

impl Package {
    fn validate(&self) -> Result<(), &'static str> {
        if self.layout.project.is_some() {
            return Err("Nested projects are not supported");
        }
        self.layout.publication_payload()?;
        self.application().validate(&self.layout)
    }
    fn application(&self) -> Application {
        Application {
            version: self.version,
            tools: self.tools.clone(),
            dock: self.dock.clone(),
            source: self.source,
        }
    }
    pub fn summary(&self) -> String {
        format!(
            "{} screens · {} theme · {:?} source",
            self.layout.screens.len(),
            self.layout.theme.label(),
            self.source
        )
    }
}

fn key_for(index: usize) -> String {
    format!("local-project-v1-{index}")
}

impl Workbench {
    fn package(&self) -> Result<Package, &'static str> {
        let b = self;
        let draft = b.draft.as_ref().ok_or("Open a layout first")?;
        let mut dock = b.desk.project_dock.clone();
        for pane in Pane::ALL {
            if !b.desk.project.enabled(pane) && !dock.hidden.contains(&pane) {
                dock.place(pane, Place::Hide);
            }
        }
        let mut tools = b.desk.project.clone();
        tools.descending = false;
        tools
            .rules
            .retain(|id, _| draft.interface.action(*id).is_some());
        let package = Package {
            version: 1,
            layout: draft.interface.clone(),
            dock,
            tools,
            source: b.binding,
        };
        package.validate()?;
        Ok(package)
    }

    pub(in crate::lab) fn publication_interface(&self) -> Result<Interface, &'static str> {
        let p = self.package()?;
        let app = (p.tools != Tools::default()).then(|| p.application());
        Ok(Interface {
            project: app,
            ..p.layout
        })
    }
}

impl Lab {
    fn package(&self) -> Result<Package, &'static str> {
        self.dynamic_lab.workbench.package()
    }

    pub(super) fn project_allowed(&self, cmd: &Command) -> bool {
        matches!(
            cmd,
            Command::Project(
                Operation::Exit | Operation::Sort | Operation::Select(_) | Operation::Commands
            ) | Command::Form(_)
                | Command::Confirm
                | Command::Panel(_)
                | Command::Options(_)
                | Command::Place(..)
                | Command::Resize(..)
                | Command::DockTab(..)
                | Command::Solo(_)
                | Command::Detach
                | Command::Cancel
                | Command::Journal
                | Command::Legacy(_)
                | Command::Palette(false)
        )
    }

    pub(super) fn project_block(&self, op: &Operation) -> Option<String> {
        match op {
            Operation::Run => self
                .dynamic_lab
                .workbench
                .publication_interface()
                .and_then(|app| app.publication_payload())
                .err()
                .map(str::to_owned),
            Operation::Save | Operation::Copy => self.package().err().map(str::to_owned),
            Operation::Open(_) | Operation::Accept
                if self.dynamic_lab.workbench.publication.is_sending() =>
            {
                Some("Wait for publication".into())
            }
            _ => None,
        }
    }

    fn inspect_import(&mut self, text: Option<String>) {
        let result = (|| {
            let text = text.ok_or("No project on the clipboard")?;
            if text.len() > 65536 {
                return Err("Project too large");
            }
            let body = text
                .strip_prefix("crabtime:project:1:")
                .ok_or("Expected a Workbench project")?;
            let p: Package = serde_json::from_str(body).map_err(|_| "Invalid project")?;
            p.validate()?;
            // Never bind foreign IDs to locally installed native sources by accident.
            if matches!(p.source, DataSet::Native(_))
                || p.layout.validate_native(|_| false, |_, _| false).is_err()
            {
                return Err("Foreign native bindings cannot be resolved automatically");
            }
            Ok(p)
        })();
        match result {
            Ok(p) => {
                self.desk_mut().imported = Some(p);
                self.desk_mut().pending = Some(Command::Project(Operation::Accept));
            }
            Err(e) => self.desk_mut().note = e.into(),
        }
    }

    pub(super) fn project_action(&mut self, op: Operation, w: &mut Window, cx: &mut Context<Self>) {
        use Operation::*;
        if matches!(op, Toggle(_) | Skin(_) | Type(_) | Color(_)) {
            self.desk_mut().project_dirty = true;
        }
        match op {
            DiscardTools => {
                let d = self.desk_mut();
                d.runtime = Default::default();
                d.generation = d.generation.wrapping_add(1);
                d.project = Default::default();
                d.project_dock = Default::default();
                d.project_dirty = false;
            }
            Commands => {
                self.desk_mut().solo = Some(Pane::Library);
                self.command_query.update(cx, |f, cx| f.clear(w, cx));
                w.focus(&self.command_query.read(cx).focus.clone(), cx);
            }
            Type(large) => self.desk_mut().project.large = large,
            Skin(enable) => {
                self.desk_mut().project.skin =
                    enable.then(|| crate::lab::appearance::HORIZON.to_string());
            }
            Color(i) => {
                let Some(body) = &self.desk().project.skin else {
                    return;
                };
                let mut data: serde_json::Value =
                    serde_json::from_str(body).expect("validated skin");
                let Some((_, color)) = ACCENTS.get(i) else {
                    return;
                };
                data["palette"]["accent"] = serde_json::Value::String(color.to_string());
                let edited = data.to_string();
                match crate::lab::appearance::Skin::decode(&edited) {
                    Ok(_) => self.desk_mut().project.skin = Some(edited),
                    Err(reason) => self.desk_mut().note = reason,
                }
            }
            Slot(index) => self.desk_mut().project_slot = index,
            Save => {
                if let Ok(p) = self.package() {
                    let index = self.desk().project_slot;
                    let saved = workspace::save(cx, &key_for(index), &p);
                    if saved {
                        self.desk_mut().project_dirty = false;
                    }
                    self.desk_mut().note = if saved {
                        format!("Saved local project {}", PROJECTS[index])
                    } else {
                        "Cannot save local project".into()
                    };
                }
            }
            Open(_) | Accept => {
                let package = if let Open(index) = op {
                    self.desk_mut().project_slot = index;
                    workspace::read(cx, &key_for(index))
                } else {
                    self.desk_mut().imported.take()
                };
                let Some(p) = package.filter(|p: &Package| p.validate().is_ok()) else {
                    self.desk_mut().note = "Project unavailable. Your draft is unchanged.".into();
                    return;
                };
                self.load_lab_draft(p.layout, cx);
                let b = &mut self.dynamic_lab.workbench;
                b.binding = p.source;
                b.desk.project = p.tools;
                b.desk.project_dock = p.dock;
                b.desk.project_dirty = matches!(op, Accept);
                self.goto(Activity::Design, true, cx);
            }
            Toggle(pane) => {
                let d = self.desk_mut();
                d.project.toggle(pane);
                let place = if !d.project.enabled(pane) {
                    Place::Hide
                } else {
                    match pane {
                        Pane::Layers => Place::Left,
                        Pane::Library if d.project_dock.root.contains(Pane::Layers) => {
                            Place::Tab(Pane::Layers)
                        }
                        Pane::Library => Place::Left,
                        _ => Place::Split(Pane::Editor, pane == Pane::Activity),
                    }
                };
                d.project_dock.place(pane, place);
            }
            Run => {
                let Ok(p) = self.package() else { return };
                let origin = self.desk().activity;
                self.goto(Activity::Design, false, cx);
                self.command_query
                    .update(cx, |field, cx| field.clear(w, cx));
                let b = &mut self.dynamic_lab.workbench;
                b.desk.preview = false;
                b.desk.project_mode = true;
                b.desk.run_origin = Some(origin);
                b.desk.project_dock = p.dock;
                b.preview_view.screen = Some(p.layout.home);
                b.preview_view.opened = None;
            }
            Exit => {
                self.command_query
                    .update(cx, |field, cx| field.clear(w, cx));
                let b = &mut self.dynamic_lab.workbench;
                if b.live.take().is_some() {
                    return;
                }
                b.desk.project_mode = false;
                b.desk.solo = None;
                b.desk.narrow = None;
                b.desk.configure = None;
                b.preview_view.screen = b.draft.as_ref().map(|d| d.screen);
                b.preview_view.opened = None;
                if let Some(origin) = b.desk.run_origin.take() {
                    self.goto(origin, false, cx);
                }
            }
            Copy => {
                if let Ok(p) = self.package() {
                    let data = serde_json::to_string(&p).unwrap();
                    cx.write_to_clipboard(ClipboardItem::new_string(format!(
                        "crabtime:project:1:{data}"
                    )));
                    self.desk_mut().note =
                        "Copied the layout and project tools, not records".into();
                }
            }
            Read => {
                if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                    self.inspect_import(Some(text));
                    return;
                }
                let read = cx.read_from_clipboard_async();
                cx.spawn_in(w, async move |weak, cx| {
                    let text = read.await.ok().flatten().and_then(|item| item.text());
                    let _ = weak.update_in(cx, |lab, _, cx| {
                        if lab.in_workbench()
                            && lab.desk().activity == Activity::Home
                            && lab.desk().pending.is_none()
                        {
                            lab.inspect_import(text);
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
            Sort => self.desk_mut().project.descending = !self.desk().project.descending,
            Select(record) => {
                let surface = self.app_surface();
                let source = self.app_source();
                if let Some(view) = self.dynamic_lab.view_mut(surface)
                    && let Some(screen) = view.screen
                {
                    view.select(screen, source, record);
                }
            }
        }
    }

    pub(super) fn project_controls(&self, cx: &mut Context<Self>) -> Div {
        let kit = self.desk().profile.kit();
        let d = self.desk();
        let mut panel=shell::stack().gap_2().child(kit.heading("Local projects"))
            .child(kit.secondary("Only save non-sensitive designs. Local slots include authored labels, not records or credentials."))
            .child(shell::row().children(PROJECTS.iter().enumerate().filter_map(|(i,name)|{
                let p:Package=workspace::read(cx,&key_for(i))?;
                p.validate().ok()?;
                Some(self.tool(format!("open-{i}"),format!("Open {name} · {}",p.summary()),Command::Project(Operation::Open(i)),false,cx))
            })).child(self.tool("read-project","Paste project…",Command::Project(Operation::Read),false,cx)));
        if self.dynamic_lab.workbench.draft.is_some() {
            panel=panel.child(kit.caption("APPLICATION TOOLS   /   INCLUDED IN PUBLISH"))
                .child(shell::row().children(Pane::ALL.into_iter().filter(|p|*p!=Pane::Editor).map(|p|
                    self.tool(format!("enable-{p:?}"),Tools::name(p),Command::Project(Operation::Toggle(p)),d.project.enabled(p),cx))))
                .child(kit.secondary("Arrange panels in Run application. Save a private device copy or use Publish to share the application with connected clients."))
                .child(shell::row().children(PROJECTS.iter().enumerate().map(|(i,name)|self.tool(format!("select-project-{i}"),*name,Command::Project(Operation::Slot(i)),d.project_slot==i,cx)))
                    .child(self.tool("save-local","Save slot…",Command::Project(Operation::Save),false,cx))
                    .child(self.tool("copy-local","Copy project",Command::Project(Operation::Copy),false,cx))
                    .when(d.project_dirty,|el|el.child(self.tool("discard-local-tools","Discard tools…",Command::Project(Operation::DiscardTools),false,cx)))
                    .child(self.tool("run-local","Run application",Command::Project(Operation::Run),true,cx)));
        }
        panel
    }

    fn app_source(&self) -> DataSet {
        self.dynamic_lab
            .definition(self.app_surface())
            .and_then(|i| i.project.as_ref())
            .map_or(self.dynamic_lab.workbench.binding, |p| p.source)
    }

    pub(super) fn project_pane(&self, pane: Pane, cx: &mut Context<Self>) -> Div {
        let desk = self.desk();
        let kit = desk.profile.kit();
        let surface = self.app_surface();
        let source = self.app_source();
        let Some(data) = self.layout_data(surface) else {
            return shell::stack().child("Application unavailable");
        };
        let view = self.dynamic_lab.view(surface);
        let mut renderer = data.renderer(view, Self::layout_intents(cx));
        if let Some(body) = &desk.project.skin
            && renderer.skin.is_none()
            && let Ok(skin) = crate::lab::appearance::Skin::decode(body)
        {
            renderer.skin = Some(skin.tokens);
        }
        let current = view.screen.unwrap_or(data.interface.home);
        renderer.project = Some((&desk.project, source));
        if pane == Pane::Editor {
            return shell::stack()
                .child(self.module_surface(current, cx))
                .child(
                    renderer
                        .inspect(&self.verification.frame)
                        .interface(data.interface),
                );
        }
        let mut panel = shell::stack().child(kit.caption(Tools::name(pane).to_uppercase()));
        if pane == Pane::Layers || pane == Pane::Library {
            return if pane == Pane::Layers {
                panel.children(data.interface.screens.iter().map(|s| {
                    let id = s.id;
                    kit.tab(
                        key(format!("application-{id}")),
                        s.title.clone(),
                        current == id,
                        cx.listener(move |lab, _, _, cx| {
                            lab.navigate_lab_preview(surface, id, cx);
                        }),
                    )
                }))
            } else {
                let Some(screen) = data.interface.screen(current) else {
                    return panel;
                };
                let query = self.command_query.read(cx).text().to_lowercase();
                panel = panel.child(self.command_query.clone());
                let buttons = screen.sections.iter().flat_map(|g| &g.nodes).filter(|n| {
                    matches!(n.component, Component::Button { .. })
                        && n.component.label().to_lowercase().contains(&query)
                });
                if buttons.clone().next().is_none() {
                    panel = panel.child(kit.secondary("No actions on this screen"));
                }
                panel.child(
                    shell::stack()
                        .id("project-actions")
                        .children(buttons.map(|n| {
                            let mut entry =
                                shell::stack().gap_1().child(renderer.component(current, n));
                            if let Some(&rule) = desk.project.rules.get(&n.id) {
                                let source = data
                                    .interface
                                    .action(n.id)
                                    .and_then(Action::source)
                                    .unwrap_or(source);
                                let (ok, reason) = condition(&renderer, current, source, rule);
                                if !ok {
                                    entry = entry.child(kit.secondary(reason));
                                }
                            }
                            entry
                        })),
                )
            };
        }
        let mut rows = renderer.rows(source).iter().collect::<Vec<_>>();
        let selected = view
            .selected(current)
            .into_iter()
            .find(|(s, _)| *s == source)
            .map(|(_, id)| id);
        if pane == Pane::Inspector {
            return if let Some(record) = rows.iter().find(|r| Some(r.id) == selected) {
                panel
                    .child(kit.heading(record.title.clone()))
                    .child(kit.caption(format!("#{} · revision {}", record.id, record.revision)))
                    .child(kit.secondary(record.detail.clone()))
            } else {
                panel.child(kit.secondary("Choose a row in the record table or collection."))
            };
        }
        rows.sort_by_key(|r| r.id);
        if desk.project.descending {
            rows.reverse();
        }
        panel
            .child(self.tool(
                "sort-rows",
                if desk.project.descending {
                    "ID descending"
                } else {
                    "ID ascending"
                },
                Command::Project(Operation::Sort),
                false,
                cx,
            ))
            .when(rows.is_empty(), |el| {
                el.child(kit.secondary("No rows available"))
            })
            .children(rows.into_iter().map(|r| {
                self.tool(
                    format!("select-row-{}", r.id),
                    format!("#{}    {}", r.id, r.title),
                    Command::Project(Operation::Select(r.id)),
                    selected == Some(r.id),
                    cx,
                )
            }))
    }
}

pub(super) const ACCENTS: [(&str, &str); 4] = [
    ("Amber", "#ffcf77"),
    ("Cyan", "#80deed"),
    ("Pink", "#ff9ab1"),
    ("Mint", "#9de1c5"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_tools_round_trip_without_host_preferences_or_sort_state() {
        let mut b = Workbench {
            draft: Some(Draft::new(workspace_example(), 0)),
            ..Default::default()
        };
        assert!(b.publication_interface().unwrap().project.is_none());
        b.desk.project.table = true;
        b.desk.project.descending = true;
        b.desk.project.large = true;
        b.desk.project.skin = Some(crate::lab::appearance::HORIZON.into());
        b.desk
            .project_dock
            .place(Pane::Activity, Place::Split(Pane::Editor, true));
        let app = b.publication_interface().unwrap();
        let wire = app.publication_payload().unwrap();
        assert_eq!(Interface::decode(&wire).unwrap(), app);
        assert!(!wire.contains("descending"));
        assert!(!wire.contains("shortcuts"));
        let mut copy = app.clone();
        let settings = copy.project.take().unwrap();
        let mut peer = Workbench {
            draft: Some(Draft::new(copy, 1)),
            ..Default::default()
        };
        peer.desk.load_tools(settings);
        assert_eq!(peer.publication_interface().unwrap(), app);
        peer.desk.project.large = false;
        assert_ne!(peer.publication_interface().unwrap(), app);
        assert!(!peer.can_restart(Some(&app)));
    }
    #[test]
    fn conditions_never_pass_vacuously() {
        for rule in Rule::ALL {
            assert!(!rule.matches(0, 0, false));
        }
        assert!(!Rule::AtLeastTwo.matches(2, 1, true));
        assert!(Rule::AtLeastTwo.matches(2, 2, false));
        assert!(Rule::AllDone.matches(2, 0, false));
    }
    #[test]
    fn imported_project_cannot_hide_recovery_or_declare_host_commands() {
        let mut package = Package {
            version: 1,
            layout: workspace_example(),
            tools: Tools::default(),
            dock: Dock::default(),
            source: DataSet::Incidents,
        };
        assert!(package.validate().is_err());
        for pane in Pane::ALL {
            if pane != Pane::Editor {
                package.dock.place(pane, Place::Hide);
            }
        }
        assert!(package.validate().is_ok());
        let mut wire = serde_json::to_value(&package).unwrap();
        wire["tools"]["publish"] = true.into();
        assert!(serde_json::from_value::<Package>(wire).is_err());
        package.tools.skin = Some("{}".into());
        assert!(package.validate().is_err());
        package.tools.skin = None;
        package.dock.hidden.push(Pane::Editor);
        assert!(package.validate().is_err());
    }
}
