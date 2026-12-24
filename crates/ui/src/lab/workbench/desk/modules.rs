//! Portable modules are mounted on a screen. The designer and runtime share
//! validated definitions, never a record cache or an editor instance.
use super::shell::{row, stack};
use super::*;
use crabtime_domain::lab::runtime::{
    self, Call, Event, Expr, Fields, Flow, Kind, Module, State, Step, Template, Value,
};
use crabtime_studio::Field;
use gpui::Entity;

#[derive(Default)]
pub(super) struct Runtime {
    pub form: Option<Form>,
    return_to: Option<FocusHandle>,
    restore: bool,
    samples: BTreeMap<String, State>,
    name: Option<Entity<Field>>,
    selected: Option<String>,
    flow: usize,
    expression: Vec<Expr>,
    branch: Option<bool>,
    prior: Vec<Vec<Module>>,
    future: Vec<Vec<Module>>,
    inspect: Option<String>,
    debug: Vec<String>,
    step: usize,
    graph: bool,
    expression_open: bool,
}

pub(super) struct Form {
    layout: Surface,
    module: String,
    record: u64,
    revision: u64,
    inputs: BTreeMap<String, Entity<Field>>,
    reader: bool,
    sending: Option<u64>,
}

#[derive(Clone, Debug)]
pub(super) enum FormAction {
    Open(String, u64),
    Read(String, u64),
    Flag(String),
    Cancel,
    Reload(String, u64),
    Run(Call),
}

#[derive(Clone, Debug)]
pub(super) enum Edit {
    Start(Template),
    Add(Template),
    Install(Module),
    Detach(String),
    Choose(String),
    Copy(String),
    Read,
    Mount,
    Name,
    Field(Kind),
    NewFlow(Event),
    ChooseFlow(usize),
    Admin,
    Append(Step),
    RemoveStep,
    Undo,
    Redo,
    References(String),
    RenameField(String, String),
    ShowFlow(String, usize),
    ToggleGraph,
    ExpressionTools,
    BindInput(String, String),
    DryRun,
    StepTo(usize),
    ApplyDock,
    CaptureDock,
    Blank,
    Rekey,
    Move(bool),
    MoveStep(usize, bool),
    Inspect(String, bool),
    Push(Expr),
    Combine(Operator),
    Clear,
    Assign(String),
    Guard,
    Branch,
    Target(Option<bool>),
    RenameTitle,
    RemoveFlow,
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Operator {
    Add,
    Less,
    Equal,
    And,
    Not,
}

impl Runtime {
    pub(super) fn apply_palette(&self, palette: crabtime_studio::Palette, cx: &mut Context<Lab>) {
        if let Some(name) = &self.name {
            name.update(cx, |field, cx| field.set_palette(palette, cx));
        }
    }
    pub(super) fn has_name(&self) -> bool {
        self.name.is_some()
    }
    pub(super) fn history_block(&self, redo: bool) -> Option<String> {
        if redo {
            self.future
                .is_empty()
                .then(|| "No module edits to redo".into())
        } else {
            self.prior
                .is_empty()
                .then(|| "No module edits to undo".into())
        }
    }
    fn clear_inspection(&mut self) {
        self.inspect = None;
        self.debug.clear();
        self.step = 0;
        self.expression.clear();
        self.branch = None;
    }
    fn simulate(&self, module: &Module, flow: &Flow) -> Vec<String> {
        let mut fixture = State::default();
        if flow.event != Event::Create {
            fixture.revision = 1;
            fixture.rows.insert(1, module.defaults.clone());
        }
        let saved = self.samples.get(&module.key).filter(|s| !s.rows.is_empty());
        let state = saved.unwrap_or(&fixture);
        let (record, input) = if flow.event == Event::Create {
            (0, module.defaults.clone())
        } else if let Some((&id, fields)) = state.rows.first_key_value() {
            (id, fields.clone())
        } else {
            return vec!["No sample record. Run application and create a record first.".into()];
        };
        let source = if saved.is_some() {
            "simulation"
        } else {
            "default values"
        };
        let mut lines = vec![format!(
            "{} · {source} #{record} · r{} · administrator",
            flow.name, state.revision
        )];
        let call = Call {
            module: module.key.clone(),
            flow: flow.name.clone(),
            record,
            expected: state.revision,
            input,
        };
        let result = state.inspect_call(module, &call, true, |s, value| {
            let label = match s {
                Step::If { test, .. } => format!("If {}", describe(test)),
                _ => statement(s),
            };
            lines.push(format!(
                "{label}   →   {}",
                text(value).chars().take(100).collect::<String>()
            ));
        });
        lines.push(match result {
            Ok(next) => format!(
                "Would commit r{} · {} rows. No changes saved.",
                next.revision,
                next.rows.len()
            ),
            Err(reason) => format!("Stopped · {reason}. All proposed changes discarded."),
        });
        lines
    }
    fn index(&self, modules: &[Module]) -> usize {
        modules
            .iter()
            .position(|m| Some(&m.key) == self.selected.as_ref())
            .unwrap_or(0)
    }
    fn remember(&mut self, modules: &[Module]) {
        self.future.clear();
        if self.prior.len() >= 32 {
            self.prior.remove(0);
        }
        self.prior.push(modules.to_vec());
    }
}

impl Desk {
    fn commit_modules(&mut self, modules: Vec<Module>) {
        self.runtime.clear_inspection();
        self.runtime.samples.retain(|key, _| {
            modules
                .iter()
                .any(|m| &m.key == key && self.project.modules.contains(m))
        });
        self.project.modules = modules;
        self.project_dirty = true;
        self.review = None;
        self.generation = self.generation.wrapping_add(1);
    }
}

impl Workbench {
    pub(in crate::lab) fn module_ack(&mut self, id: u64, ok: bool) {
        if let Some(d) = &mut self.live
            && let Some(form) = &mut d.runtime.form
            && form.sending == Some(id)
        {
            if ok {
                d.runtime.form = None;
                d.runtime.restore = true;
            } else {
                form.sending = None;
            }
        }
    }
    pub(in crate::lab) fn clear_private_forms(&mut self) {
        if let Some(d) = &mut self.live {
            d.runtime.restore |= d.runtime.form.is_some();
            d.dialog_origin = None;
            d.runtime.form = None;
            d.pending = None;
        }
    }
}

fn describe(expr: &Expr) -> String {
    match expr {
        Expr::Current(k) => k.clone(),
        Expr::Input(k) => format!("input.{k}"),
        Expr::Literal(v) => text(v),
        Expr::Add(a, b) => format!("({} + {})", describe(a), describe(b)),
        Expr::Equal(a, b) => format!("{} = {}", describe(a), describe(b)),
        Expr::Less(a, b) => format!("{} < {}", describe(a), describe(b)),
        Expr::Not(a) => format!("not ({})", describe(a)),
        Expr::And(a, b) => format!("({}) and ({})", describe(a), describe(b)),
    }
}
fn statement(step: &Step) -> String {
    let branch = |steps: &[Step]| {
        if steps.is_empty() {
            "continue".into()
        } else {
            steps.iter().map(statement).collect::<Vec<_>>().join("; ")
        }
    };
    match step {
        Step::Set(k, e) => format!("{k} ← {}", describe(e)),
        Step::Reject(reason) => format!("Stop: {reason}"),
        Step::If { test, yes, no } => format!(
            "If {} → {} · otherwise {}",
            describe(test),
            branch(yes),
            branch(no)
        ),
    }
}
// Never treat a matching string literal or rejection message as a field.
fn visit_names(steps: &mut [Step], visit: &mut impl FnMut(&mut String)) {
    fn expr(x: &mut Expr, f: &mut impl FnMut(&mut String)) {
        match x {
            Expr::Current(k) | Expr::Input(k) => f(k),
            Expr::Literal(_) => (),
            Expr::Not(a) => expr(a, f),
            Expr::Add(a, b) | Expr::Equal(a, b) | Expr::Less(a, b) | Expr::And(a, b) => {
                expr(a, f);
                expr(b, f);
            }
        }
    }
    for s in steps {
        match s {
            Step::Set(k, x) => {
                visit(k);
                expr(x, visit);
            }
            Step::If { test, yes, no } => {
                expr(test, visit);
                visit_names(yes, visit);
                visit_names(no, visit);
            }
            Step::Reject(_) => (),
        }
    }
}

fn rename_field(module: &mut Module, old: &str, new: &str) -> Result<(), &'static str> {
    if new.trim().is_empty() || module.defaults.contains_key(new) {
        return Err("Enter a new, unique field name first.");
    }
    let mut next = module.clone();
    let value = next.defaults.remove(old).ok_or("Field no longer exists")?;
    next.defaults.insert(new.into(), value);
    for flow in &mut next.flows {
        visit_names(&mut flow.steps, &mut |k| {
            if k == old {
                *k = new.into()
            }
        });
    }
    next.validate()?;
    *module = next;
    Ok(())
}

#[cfg(test)]
mod workflow_tests {
    use super::*;
    #[test]
    fn rename_rewrites_nested_reads_and_writes_but_not_literals() {
        let mut m = Template::Inventory.module(1);
        m.flows[0].steps.push(Step::Set(
            "Name".into(),
            Expr::Literal(Value::Text("Stock".into())),
        ));
        let original = m.clone();
        assert!(rename_field(&mut m, "Stock", "Name").is_err());
        assert_eq!(m, original);
        rename_field(&mut m, "Stock", "Quantity").unwrap();
        m.verify().unwrap();
        assert_eq!(m.flows[0].steps.last(), original.flows[0].steps.last());
        assert!(m.defaults.contains_key("Quantity"));
        rename_field(&mut m, "Quantity", "Stock").unwrap();
        assert_eq!(m, original);
    }
    #[test]
    fn trace_follows_both_paths_without_committing_samples() {
        let m = Template::Inventory.module(1);
        let f = m.flows.iter().find(|f| f.name == "Issue unit").unwrap();
        let mut rt = Runtime::default();
        let mut state = State {
            revision: 1,
            ..Default::default()
        };
        state.rows.insert(1, m.defaults.clone());
        rt.samples.insert(m.key.clone(), state.clone());
        assert!(rt.simulate(&m, f).last().unwrap().contains("Out of stock"));
        assert_eq!(rt.samples[&m.key], state);
        state
            .rows
            .get_mut(&1)
            .unwrap()
            .insert("Stock".into(), Value::Number(1));
        rt.samples.insert(m.key.clone(), state.clone());
        let trace = rt.simulate(&m, f);
        assert!(trace.last().unwrap().contains("Would commit r2"));
        assert!(
            trace
                .iter()
                .any(|s| s.contains("Stock") && s.ends_with("→   0"))
        );
        assert_eq!(rt.samples[&m.key], state);
    }
}

#[derive(Clone)]
struct InputPort {
    module: String,
    field: String,
    kind: Kind,
}
struct PortLabel(String);
impl Render for PortLabel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let kit = Tokens::from(Theme::Operations);
        kit.badge(self.0.clone(), Tone::Accent)
    }
}
fn flow_tree(kit: Tokens, steps: &[Step]) -> Div {
    stack()
        .pl_2()
        .border_l_2()
        .border_color(rgb(kit.border))
        .when(steps.is_empty(), |e| e.child(kit.secondary("Continue")))
        .children(steps.iter().map(|s| {
            match s {
                Step::If { test, yes, no } => stack()
                    .child(kit.caption(format!("IF   {}", describe(test))))
                    .child(kit.badge("True", Tone::Success))
                    .child(flow_tree(kit, yes))
                    .child(kit.badge("False", Tone::Warning))
                    .child(flow_tree(kit, no)),
                Step::Reject(_) => kit.notice(statement(s), Tone::Danger),
                _ => kit.secondary(statement(s)).bg(rgb(kit.inset)).p_2(),
            }
        }))
}

impl Lab {
    fn field_table(&self, m: &Module, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let kit = d.profile.kit();
        let new = d
            .runtime
            .name
            .as_ref()
            .map(|e| e.read(cx).text().trim().to_owned())
            .unwrap_or_default();
        let mut usage: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, flow) in m.flows.iter().enumerate() {
            visit_names(&mut flow.steps.clone(), &mut |k| {
                let list = usage.entry(k.clone()).or_default();
                if list.last() != Some(&i) {
                    list.push(i);
                }
            });
        }
        let mut table = stack()
            .gap_1()
            .child(kit.caption("FIELD   /   TYPE & DEFAULT   /   WORKFLOW REFERENCES"));
        if !new.is_empty() {
            let key = m.key.clone();
            let name = new.clone();
            table = table.child(
                row()
                    .child(
                        self.tool(
                            "parent-port",
                            "Parent link",
                            Command::Module(Edit::Field(Kind::Parent)),
                            false,
                            cx,
                        )
                        .on_drag(
                            InputPort {
                                module: key.clone(),
                                field: new.clone(),
                                kind: Kind::Parent,
                            },
                            |port, _, _, cx| cx.new(|_| PortLabel(port.field.clone())),
                        ),
                    )
                    .child(
                        div()
                            .id("schema-id")
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(kit.border))
                            .child(kit.secondary(format!("Drop here → {}.ID", m.key)))
                            .drag_over::<InputPort>(move |style, _, _, _| {
                                style.border_color(rgb(kit.accent))
                            })
                            .on_drop(cx.listener(move |lab, port: &InputPort, w, cx| {
                                let desk = lab.desk();
                                let current = desk
                                    .project
                                    .modules
                                    .get(desk.runtime.index(&desk.project.modules));
                                if port.kind == Kind::Parent
                                    && port.module == key
                                    && port.field == name
                                    && current.is_some_and(|m| m.key == key)
                                    && desk
                                        .runtime
                                        .name
                                        .as_ref()
                                        .is_some_and(|n| n.read(cx).text().trim() == name)
                                {
                                    lab.dispatch(Command::Module(Edit::Field(Kind::Parent)), w, cx);
                                }
                            })),
                    ),
            );
        }
        for (i, (name, value)) in m.defaults.iter().enumerate() {
            let hits = usage.get(name).map_or(&[][..], Vec::as_slice);
            let active = d.runtime.inspect.as_ref() == Some(name);
            let kind = if value.kind() == Kind::Parent {
                format!("Parent → {}.ID", m.key)
            } else {
                format!(
                    "{:?} · {}",
                    value.kind(),
                    text(value).chars().take(48).collect::<String>()
                )
            };
            table = table.child(
                kit.toolbar()
                    .p_1()
                    .bg(rgb(kit.inset))
                    .child(self.tool(
                        format!("field-{i}"),
                        name.clone(),
                        Command::Module(Edit::References(name.clone())),
                        active,
                        cx,
                    ))
                    .child(kit.secondary(kind))
                    .child(kit.badge(
                        if hits.is_empty() {
                            "Unused".into()
                        } else {
                            format!("{} flows", hits.len())
                        },
                        if hits.is_empty() {
                            Tone::Warning
                        } else {
                            Tone::Neutral
                        },
                    )),
            );
            if active {
                table=table.child(row().children(hits.iter().map(|&j|self.tool(format!("usage-{i}-{j}"),format!("Open {}",m.flows[j].name),Command::Module(Edit::ShowFlow(m.key.clone(),j)),false,cx))))
                    .child(kit.secondary("Rename updates all listed references in this draft. Existing columns are never renamed. Use a new storage key for incompatible changes."))
                    .child(if new.is_empty(){self.tool("name-field","Enter replacement name",Command::Module(Edit::Name),false,cx)}
                        else{self.tool("rename-field",format!("Rename {name} → {new}…"),Command::Module(Edit::RenameField(name.clone(),new.clone())),false,cx)});
            }
        }
        table
    }

    fn flow_inspector(&self, flow: &Flow, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let rt = &d.runtime;
        let kit = d.profile.kit();
        let mut panel = stack().child(
            row()
                .child(self.tool(
                    "graph-toggle",
                    if rt.graph {
                        "Instruction list"
                    } else {
                        "Branch graph"
                    },
                    Command::Module(Edit::ToggleGraph),
                    rt.graph,
                    cx,
                ))
                .child(self.tool(
                    "dry-run",
                    "Trace sample",
                    Command::Module(Edit::DryRun),
                    false,
                    cx,
                ))
                .child(kit.caption("No writes · defaults or first simulation record")),
        );
        if rt.graph {
            panel = panel.child(flow_tree(kit, &flow.steps));
        }
        if flow.steps.is_empty() && matches!(flow.event, Event::Create | Event::Update) {
            panel = panel.child(kit.notice(
                "This workflow has no steps. Choose a field action below to make it runnable.",
                Tone::Warning,
            ));
        }
        if let Some(line) = rt.debug.get(rt.step) {
            panel = panel.child(
                kit.panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(kit.caption(format!(
                        "TRACE   /   {} of {}",
                        rt.step + 1,
                        rt.debug.len()
                    )))
                    .child(kit.secondary(line.clone()))
                    .child(
                        row()
                            .when(rt.step > 0, |e| {
                                e.child(self.tool(
                                    "step-back",
                                    "Previous step",
                                    Command::Module(Edit::StepTo(rt.step - 1)),
                                    false,
                                    cx,
                                ))
                            })
                            .when(rt.step + 1 < rt.debug.len(), |e| {
                                e.child(self.tool(
                                    "step-next",
                                    "Next step",
                                    Command::Module(Edit::StepTo(rt.step + 1)),
                                    true,
                                    cx,
                                ))
                            }),
                    ),
            );
        }
        panel
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::Text(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Flag(b) => b.to_string(),
        Value::Parent(id) => id.to_string(),
        Value::Document(_) => "Rich document".into(),
    }
}
fn values(form: &Form, m: &Module, cx: &App) -> Result<Fields, String> {
    let mut fields = Fields::new();
    for (k, v) in &m.defaults {
        let f = form.inputs[k].read(cx);
        if f.input_busy() {
            return Err("Finish the active edit".into());
        }
        let value = match v {
            Value::Text(_) => Value::Text(f.text()),
            Value::Number(_) => Value::Number(
                f.text()
                    .trim()
                    .parse()
                    .map_err(|_| format!("{k}: enter an integer"))?,
            ),
            Value::Flag(_) => Value::Flag(
                f.text()
                    .trim()
                    .parse()
                    .map_err(|_| format!("{k}: enter true or false"))?,
            ),
            Value::Parent(_) => Value::Parent(
                f.text()
                    .trim()
                    .parse()
                    .map_err(|_| format!("{k}: enter an ID or 0"))?,
            ),
            Value::Document(_) => Value::Document(f.summary().document.encode()?),
        };
        value.check()?;
        fields.insert(k.clone(), value);
    }
    Ok(fields)
}

impl Lab {
    pub(super) fn module_canvas(&self, screen: u16, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let kit = d.profile.kit();
        let modules = &d.project.modules;
        stack().children(
            modules
                .iter()
                .enumerate()
                .filter(|(_, m)| m.screen == screen)
                .map(|(i, m)| {
                    let active = i == d.runtime.index(modules);
                    stack()
                        .p_3()
                        .border_1()
                        .border_color(rgb(if active { kit.accent } else { kit.border }))
                        .bg(rgb(kit.surface))
                        .child(
                            kit.toolbar().child(kit.heading(m.title.clone())).child(
                                row()
                                    .child(self.tool(
                                        format!("schema-{i}"),
                                        "Fields",
                                        Command::Module(Edit::Inspect(m.key.clone(), false)),
                                        false,
                                        cx,
                                    ))
                                    .child(self.tool(
                                        format!("logic-{i}"),
                                        "Workflows",
                                        Command::Module(Edit::Inspect(m.key.clone(), true)),
                                        false,
                                        cx,
                                    )),
                            ),
                        )
                        .child(row().children(m.defaults.iter().map(|(k, v)| {
                            kit.badge(format!("{k} · {:?}", v.kind()), Tone::Neutral)
                        })))
                        .child(row().children(m.flows.iter().map(|f| {
                            kit.badge(
                                f.name.clone(),
                                if f.admin { Tone::Warning } else { Tone::Accent },
                            )
                        })))
                }),
        )
    }
    pub(super) fn module_layers(&self, screen: u16, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let modules = &d.project.modules;
        let mut list = stack();
        if modules.iter().any(|m| m.screen == screen) {
            list = list
                .child(d.profile.kit().caption("MODULES"))
                .children(
                    modules
                        .iter()
                        .enumerate()
                        .filter(|(_, m)| m.screen == screen)
                        .map(|(i, m)| {
                            self.tool(
                                format!("module-{i}"),
                                m.title.clone(),
                                Command::Module(Edit::Choose(m.key.clone())),
                                i == d.runtime.index(modules),
                                cx,
                            )
                        }),
                )
                .child(
                    row()
                        .child(self.tool(
                            "module-earlier",
                            "Earlier",
                            Command::Module(Edit::Move(true)),
                            false,
                            cx,
                        ))
                        .child(self.tool(
                            "module-later",
                            "Later",
                            Command::Module(Edit::Move(false)),
                            false,
                            cx,
                        )),
                );
        }
        list
    }
    pub(super) fn reference_apps(&self, cx: &mut Context<Self>) -> Div {
        let kit = self.desk().profile.kit();
        stack()
            .child(
                kit.toolbar()
                    .child(kit.heading("Application starters"))
                    .child(kit.caption("LOCAL SIMULATION   /   NO LIVE WRITES")),
            )
            .children(Template::ALL.chunks(3).map(|group| {
                row().gap_2().children(group.iter().copied().map(|t| {
                    let (hint, color) = match t {
                        Template::Tasks => ("Track owners and completion", kit.success),
                        Template::Inventory => ("Guard a stock transaction", kit.accent),
                        Template::Knowledge => ("Review and release articles", kit.warning),
                        Template::Projects => ("Connect parent and child records", kit.accent),
                        Template::Horizon => ("Compose multiple modules", kit.success),
                        Template::Workbench => ("Arrange reusable tools", kit.warning),
                    };
                    stack()
                        .flex_1()
                        .min_w(px(210.))
                        .gap_1()
                        .rounded_md()
                        .p_2()
                        .bg(rgb(kit.surface))
                        .border_l_2()
                        .border_color(rgb(color))
                        .child(self.tool(
                            format!("template-{t:?}"),
                            t.name(),
                            Command::Module(Edit::Start(t)),
                            false,
                            cx,
                        ))
                        .child(kit.secondary(hint).px_2())
                }))
            }))
    }
    pub(super) fn module_library(&self, _: &Draft, cx: &mut Context<Self>) -> Div {
        stack()
            .child(self.desk().profile.kit().caption("MOUNT MODULE ON SCREEN"))
            .child(row().children(Template::ALL.into_iter().map(|t| {
                self.tool(
                    format!("mount-{t:?}"),
                    t.name(),
                    Command::Module(Edit::Add(t)),
                    false,
                    cx,
                )
            })))
            .child(self.tool(
                "module-import",
                "Paste module…",
                Command::Module(Edit::Read),
                false,
                cx,
            ))
    }
    pub(super) fn dock_authoring(&self, cx: &mut Context<Self>) -> Div {
        if self.dynamic_lab.workbench.draft.is_none() {
            return stack();
        }
        stack()
            .child(
                self.desk()
                    .profile
                    .kit()
                    .caption("DESIGN ↔ APPLICATION   /   PANEL GEOMETRY ONLY"),
            )
            .child(
                row()
                    .child(self.tool(
                        "capture-dock",
                        "Use Design arrangement in application",
                        Command::Module(Edit::CaptureDock),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        "apply-dock",
                        "Apply application arrangement to Design…",
                        Command::Module(Edit::ApplyDock),
                        false,
                        cx,
                    )),
            )
    }
    fn review_module(&mut self, body: Option<String>) {
        match body
            .as_deref()
            .ok_or("Clipboard unavailable")
            .and_then(Module::decode)
        {
            Ok(mut module) => {
                let Some(draft) = &self.dynamic_lab.workbench.draft else {
                    return;
                };
                module.screen = draft.screen;
                self.desk_mut().pending = Some(Command::Module(Edit::Install(module)));
            }
            Err(reason) => self.desk_mut().note = reason.into(),
        }
    }
    pub(super) fn edit_module(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        if let Edit::Start(t) = edit {
            let layout = t.layout();
            let screen = layout.home;
            self.load_lab_draft(layout, cx);
            let d = self.desk_mut();
            let tools = &mut d.project;
            tools.modules.push(t.module(screen));
            if t == Template::Horizon {
                tools.skin = Some(crate::lab::appearance::HORIZON.into());
                tools.modules.push(Template::Inventory.module(screen));
                tools.modules.push(Template::Knowledge.module(screen));
            }
            if t == Template::Workbench {
                tools.navigator = true;
                tools.commands = true;
                tools.inspector = true;
                tools.table = true;
                d.project_dock
                    .place(Pane::Activity, Place::Split(Pane::Editor, true));
            }
            d.project_dirty = true;
            self.goto(Activity::Design, true, cx);
            return;
        }
        let Some(draft) = &self.dynamic_lab.workbench.draft else {
            return;
        };
        let screen = draft.screen;
        let d = self.desk();
        let mut modules = d.project.modules.clone();
        let index = d.runtime.index(&modules);
        let flow_index = d.runtime.flow;
        let name = d
            .runtime
            .name
            .as_ref()
            .map(|e| e.read(cx).text().trim().to_string())
            .unwrap_or_default();
        match edit {
            Edit::Inspect(key, logic) => {
                let rt = &mut self.desk_mut().runtime;
                rt.clear_inspection();
                rt.selected = Some(key);
                rt.flow = modules
                    .get(rt.index(&modules))
                    .and_then(|m| {
                        m.flows.iter().position(|f| {
                            f.steps.is_empty() && matches!(f.event, Event::Create | Event::Update)
                        })
                    })
                    .unwrap_or(0);
                rt.expression.clear();
                rt.branch = None;
                self.goto(
                    if logic {
                        Activity::Logic
                    } else {
                        Activity::Data
                    },
                    true,
                    cx,
                );
                return;
            }
            Edit::Blank => {
                let defaults = Fields::from([("Name".into(), Value::Text(String::new()))]);
                modules.push(Module {
                    key: name.clone(),
                    title: name,
                    version: 1,
                    screen,
                    flows: runtime::standard_flows(&defaults),
                    defaults,
                });
            }
            Edit::Move(earlier) => {
                if let Some(m) = modules.get(index)
                    && m.screen == screen
                {
                    let other = if earlier {
                        modules[..index].iter().rposition(|m| m.screen == screen)
                    } else {
                        modules
                            .iter()
                            .enumerate()
                            .skip(index + 1)
                            .find(|(_, m)| m.screen == screen)
                            .map(|(i, _)| i)
                    };
                    if let Some(other) = other {
                        modules.swap(index, other);
                    }
                }
            }
            Edit::Start(_) => unreachable!(),
            Edit::Read => {
                if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                    self.review_module(Some(text));
                    return;
                }
                let read = cx.read_from_clipboard_async();
                let generation = d.generation;
                cx.spawn_in(window, async move |weak, cx| {
                    let text = read.await.ok().flatten().and_then(|v| v.text());
                    let _ = weak.update_in(cx, |lab, _, cx| {
                        let d = lab.desk();
                        if d.open
                            && !d.project_mode
                            && d.pending.is_none()
                            && d.generation == generation
                        {
                            lab.review_module(text);
                            cx.notify();
                        }
                    });
                })
                .detach();
                return;
            }
            Edit::CaptureDock => {
                let d = self.desk_mut();
                d.project_dock = d
                    .profile
                    .docks
                    .get(&Activity::Design)
                    .cloned()
                    .unwrap_or_default();
                for p in Pane::ALL {
                    if !d.project.enabled(p) && !d.project_dock.hidden.contains(&p) {
                        d.project.toggle(p);
                    }
                }
                d.project_dirty = true;
                d.note =
                    "Design panel positions copied. Review the enabled application tools on Home."
                        .into();
                return;
            }
            Edit::ApplyDock => {
                let d = self.desk_mut();
                if !d.project_dock.valid()
                    || !workspace::save(cx, &slot_key(d.slot, true), &d.profile)
                {
                    d.note = "Cannot checkpoint the current profile. No changes applied.".into();
                    return;
                }
                d.profile
                    .docks
                    .insert(Activity::Design, d.project_dock.clone());
                d.store(cx);
                self.goto(Activity::Design, true, cx);
                return;
            }
            Edit::Name => {
                let field = cx.new(|cx| {
                    Field::search("Field, module key or flow name", cx)
                        .labelled("Definition name")
                        .themed(d.profile.kit().field_palette())
                });
                cx.observe(&field, |_, _, cx| cx.notify()).detach();
                window.focus(&field.read(cx).focus.clone(), cx);
                self.desk_mut().runtime.name = Some(field);
                return;
            }
            Edit::Choose(key) => {
                let rt = &mut self.desk_mut().runtime;
                rt.clear_inspection();
                rt.selected = Some(key);
                rt.flow = 0;
                rt.expression.clear();
                rt.branch = None;
                return;
            }
            Edit::Clear => {
                self.desk_mut().runtime.expression.clear();
                return;
            }
            Edit::Push(x) => {
                if d.runtime.expression.len() < 12 {
                    self.desk_mut().runtime.expression.push(x);
                } else {
                    self.desk_mut().note = "Expression tray full".into();
                }
                return;
            }
            Edit::Combine(op) => {
                let Some(m) = modules.get(index) else { return };
                let mut expr = d.runtime.expression.clone();
                let Some(right) = expr.pop().map(Box::new) else {
                    self.desk_mut().note = "Choose an operand".into();
                    return;
                };
                let combined = if matches!(op, Operator::Not) {
                    Expr::Not(right)
                } else {
                    let Some(left) = expr.pop().map(Box::new) else {
                        self.desk_mut().note = "Choose two operands".into();
                        return;
                    };
                    match op {
                        Operator::Add => Expr::Add(left, right),
                        Operator::Less => Expr::Less(left, right),
                        Operator::Equal => Expr::Equal(left, right),
                        Operator::And => Expr::And(left, right),
                        Operator::Not => unreachable!(),
                    }
                };
                if let Err(e) = combined.kind(&m.defaults) {
                    self.desk_mut().note = e.into();
                    return;
                }
                expr.push(combined);
                self.desk_mut().runtime.expression = expr;
                return;
            }
            Edit::ChooseFlow(i) => {
                let rt = &mut self.desk_mut().runtime;
                rt.clear_inspection();
                rt.flow = i;
                rt.branch = None;
                rt.expression.clear();
                return;
            }
            Edit::Target(side) => {
                self.desk_mut().runtime.branch = side;
                return;
            }
            Edit::Copy(key) => {
                if let Some(module) = modules.iter().find(|m| m.key == key) {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        serde_json::to_string(module).unwrap(),
                    ));
                    self.desk_mut().note = "Copied module definition without records".into();
                }
                return;
            }
            Edit::References(field) => {
                let rt = &mut self.desk_mut().runtime;
                rt.inspect = (rt.inspect.as_ref() != Some(&field)).then_some(field);
                return;
            }
            Edit::ShowFlow(key, i) => {
                let rt = &mut self.desk_mut().runtime;
                rt.selected = Some(key);
                rt.flow = i;
                rt.clear_inspection();
                self.goto(Activity::Logic, true, cx);
                return;
            }
            Edit::ToggleGraph => {
                self.desk_mut().runtime.graph = !d.runtime.graph;
                return;
            }
            Edit::ExpressionTools => {
                self.desk_mut().runtime.expression_open = !d.runtime.expression_open;
                return;
            }
            Edit::StepTo(index) => {
                self.desk_mut().runtime.step = index;
                return;
            }
            Edit::DryRun => {
                let Some(m) = modules.get(index) else { return };
                let Some(flow) = m.flows.get(flow_index) else {
                    return;
                };
                let lines = d.runtime.simulate(m, flow);
                let rt = &mut self.desk_mut().runtime;
                rt.debug = lines;
                rt.step = 0;
                return;
            }
            Edit::Undo | Edit::Redo => {
                let d = &mut self.dynamic_lab.workbench.desk;
                let (from, to) = if matches!(edit, Edit::Undo) {
                    (&mut d.runtime.prior, &mut d.runtime.future)
                } else {
                    (&mut d.runtime.future, &mut d.runtime.prior)
                };
                if let Some(previous) = from.pop() {
                    if let Err(reason) = runtime::validate(&previous, &draft.interface) {
                        from.push(previous);
                        d.note = reason.into();
                        return;
                    }
                    to.push(d.project.modules.clone());
                    d.commit_modules(previous);
                    d.runtime.flow = 0;
                } else {
                    d.note = "No more module history".into();
                }
                return;
            }
            Edit::Detach(key) => modules.retain(|m| m.key != key),
            Edit::Install(module) => modules.push(module),
            Edit::Add(t) => {
                let mut module = t.module(screen);
                let base = module.key.clone();
                for n in 2..=9 {
                    if !modules.iter().any(|m| m.key == module.key) {
                        break;
                    }
                    module.key = format!("{base}-{n}");
                }
                modules.push(module);
            }
            other => {
                let Some(m) = modules.get_mut(index) else {
                    return;
                };
                match other {
                    Edit::RenameField(old, new) => {
                        if let Err(reason) = rename_field(m, &old, &new) {
                            self.desk_mut().note = reason.into();
                            return;
                        }
                    }
                    Edit::Rekey => m.key = name,
                    Edit::RenameTitle => m.title = name,
                    Edit::RemoveFlow => {
                        if flow_index < m.flows.len() {
                            m.flows.remove(flow_index);
                        }
                    }
                    Edit::Mount => m.screen = screen,
                    Edit::Field(kind) => {
                        if m.defaults.contains_key(&name) {
                            self.desk_mut().note = "Field already exists".into();
                            return;
                        }
                        let default = match kind {
                            Kind::Flag => Value::Flag(false),
                            Kind::Number => Value::Number(0),
                            Kind::Text => Value::Text(String::new()),
                            Kind::Parent => Value::Parent(0),
                            Kind::Document => Value::Document(
                                crabtime_domain::blog::Document::default().encode().unwrap(),
                            ),
                        };
                        m.defaults.insert(name.clone(), default);
                        for flow in &mut m.flows {
                            if flow.name == "Create" || flow.name == "Save" {
                                flow.steps
                                    .push(Step::Set(name.clone(), Expr::Input(name.clone())));
                            }
                        }
                    }
                    Edit::NewFlow(event) => m.flows.push(Flow {
                        name,
                        event,
                        admin: true,
                        steps: vec![],
                    }),
                    _ => {
                        let Some(flow) = m.flows.get_mut(flow_index) else {
                            return;
                        };
                        let steps = if let Some(side) = d.runtime.branch
                            && let Some(Step::If { yes, no, .. }) = flow.steps.last_mut()
                        {
                            if side { yes } else { no }
                        } else {
                            &mut flow.steps
                        };
                        match other {
                            Edit::BindInput(target, source) => {
                                if m.defaults.get(&target).map(Value::kind)
                                    != m.defaults.get(&source).map(Value::kind)
                                {
                                    self.desk_mut().note =
                                        "Choose an input with the same field type.".into();
                                    return;
                                }
                                steps.push(Step::Set(target, Expr::Input(source)));
                            }
                            Edit::Admin => flow.admin = !flow.admin,
                            Edit::Append(step) => steps.push(step),
                            Edit::Assign(_) | Edit::Guard | Edit::Branch => {
                                let [expr] = d.runtime.expression.as_slice() else {
                                    self.desk_mut().note = "Build one expression first".into();
                                    return;
                                };
                                steps.push(if let Edit::Assign(field) = other {
                                    Step::Set(field, expr.clone())
                                } else {
                                    Step::If {
                                        test: expr.clone(),
                                        yes: vec![],
                                        no: if matches!(other, Edit::Guard) {
                                            vec![Step::Reject("Condition not met".into())]
                                        } else {
                                            vec![]
                                        },
                                    }
                                });
                            }
                            Edit::RemoveStep => {
                                steps.pop();
                            }
                            Edit::MoveStep(i, earlier) => {
                                if let Some(j) = i.checked_add_signed(if earlier { -1 } else { 1 })
                                    && i < flow.steps.len()
                                    && j < flow.steps.len()
                                {
                                    flow.steps.swap(i, j);
                                }
                            }
                            _ => return,
                        }
                    }
                }
            }
        }
        if let Err(reason) = runtime::validate(&modules, &draft.interface) {
            self.desk_mut().note = reason.into();
            return;
        }
        let d = self.desk_mut();
        if modules != d.project.modules {
            if let Some(m) = modules.get(index)
                && let Some(previous) = d.project.modules.get(index)
            {
                if previous.key != m.key {
                    d.runtime.selected = Some(m.key.clone());
                }
                if m.flows.len() != previous.flows.len() {
                    d.runtime.flow = m.flows.len().saturating_sub(1);
                    d.runtime.branch = None;
                }
            }
            d.runtime.remember(&d.project.modules);
            if modules.len() > d.project.modules.len() {
                d.runtime.selected = modules.last().map(|m| m.key.clone());
                d.runtime.flow = 0;
            }
            d.commit_modules(modules);
            d.runtime.name = None;
            if let Some(focus) = &d.focus {
                window.focus(focus, cx);
            }
            d.note = "Module updated · simulation resets when the definition changes".into();
        }
    }
    pub(super) fn module_designer(
        &self,
        draft: &Draft,
        logic: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = self.desk();
        let kit = d.profile.kit();
        let modules = &d.project.modules;
        let mut panel = stack()
            .child(kit.heading(if logic {
                "Module workflows"
            } else {
                "Module schemas"
            }))
            .child(
                row()
                    .children(modules.iter().enumerate().map(|(i, m)| {
                        self.tool(
                            format!("select-module-{i}"),
                            m.key.clone(),
                            Command::Module(Edit::Choose(m.key.clone())),
                            i == d.runtime.index(modules),
                            cx,
                        )
                    }))
                    .when(!d.runtime.prior.is_empty(), |el| {
                        el.child(self.tool(
                            "undo-module",
                            "Undo module edit",
                            Command::Module(Edit::Undo),
                            false,
                            cx,
                        ))
                    })
                    .when(!d.runtime.future.is_empty(), |el| {
                        el.child(self.tool(
                            "redo-module",
                            "Redo module edit",
                            Command::Module(Edit::Redo),
                            false,
                            cx,
                        ))
                    }),
            );
        panel = panel
            .child(
                row()
                    .child(self.tool(
                        "name-module",
                        "Enter a name",
                        Command::Module(Edit::Name),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        "blank-module",
                        "+ Blank module",
                        Command::Module(Edit::Blank),
                        false,
                        cx,
                    )),
            )
            .children(d.runtime.name.clone())
            .when(d.runtime.name.is_some(),|p|p.child(kit.secondary(if logic{"Type a workflow name, then choose its event. New workflows start as administrator-only."}else{"Type a name, then select a field type. Create and Save receive input bindings automatically."})));
        let Some(m) = modules.get(d.runtime.index(modules)) else {
            return panel.child(self.module_library(draft, cx));
        };
        if d.profile.guidance == Guidance::Advanced || !logic {
            panel = panel
                .child(kit.secondary(format!(
                    "{} · screen #{} · {} fields · {} workflows",
                    m.title,
                    m.screen,
                    m.defaults.len(),
                    m.flows.len()
                )))
                .child(
                    row()
                        .when(d.profile.guidance != Guidance::Guided, |el| {
                            el.child(self.tool(
                                "copy-module",
                                "Copy module JSON",
                                Command::Module(Edit::Copy(m.key.clone())),
                                false,
                                cx,
                            ))
                            .child(self.tool(
                                "mount-here",
                                "Move to selected screen",
                                Command::Module(Edit::Mount),
                                false,
                                cx,
                            ))
                        })
                        .child(self.tool(
                            "detach-module",
                            "Detach…",
                            Command::Module(Edit::Detach(m.key.clone())),
                            false,
                            cx,
                        )),
                )
                .when(d.profile.guidance != Guidance::Guided, |el| {
                    el.child(
                        row()
                            .child(self.tool(
                                "rename-key",
                                "Use name as new storage key",
                                Command::Module(Edit::Rekey),
                                false,
                                cx,
                            ))
                            .child(self.tool(
                                "rename-title",
                                "Apply module title",
                                Command::Module(Edit::RenameTitle),
                                false,
                                cx,
                            )),
                    )
                });
        }
        if !logic {
            panel = panel.child(self.field_table(m, cx));
            return panel.child(kit.caption("ADD NAMED FIELD")).child(row().children([Kind::Text,Kind::Number,Kind::Flag,Kind::Parent,Kind::Document].into_iter().map(|kind|
                self.tool(format!("add-{kind:?}"),format!("{kind:?}"),Command::Module(Edit::Field(kind)),false,cx))))
                .child(kit.secondary("Parent stores a record ID in this module. Added fields backfill defaults. Removing or changing stored types requires a new key."));
        }
        panel = panel
            .child(row().children(m.flows.iter().enumerate().map(|(i, f)| {
                self.tool(
                    format!("flow-select-{i}"),
                    f.name.clone(),
                    Command::Module(Edit::ChooseFlow(i)),
                    i == d.runtime.flow,
                    cx,
                )
            })))
            .child(
                row().children(
                    [Event::Create, Event::Update, Event::Delete, Event::Release]
                        .into_iter()
                        .map(|event| {
                            self.tool(
                                format!("flow-add-{event:?}"),
                                format!("+ {event:?}"),
                                Command::Module(Edit::NewFlow(event)),
                                false,
                                cx,
                            )
                        }),
                ),
            );
        let Some(flow) = m.flows.get(d.runtime.flow) else {
            return panel;
        };
        panel = panel.child(self.flow_inspector(flow, cx));
        panel = panel
            .child(
                row()
                    .child(kit.caption(format!("{:?} → {}", flow.event, flow.name)))
                    .child(self.tool(
                        "flow-access",
                        if flow.admin {
                            "Admin only"
                        } else {
                            "Operators"
                        },
                        Command::Module(Edit::Admin),
                        flow.admin,
                        cx,
                    ))
                    .child(self.tool(
                        "remove-flow",
                        "Remove flow",
                        Command::Module(Edit::RemoveFlow),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        "remove-step",
                        "Remove last step",
                        Command::Module(Edit::RemoveStep),
                        false,
                        cx,
                    )),
            )
            .children(
                flow.steps
                    .iter()
                    .enumerate()
                    .filter(|_| !d.runtime.graph)
                    .map(|(i, s)| {
                        kit.toolbar()
                            .child(kit.secondary(format!("{} → {}", i + 1, statement(s))))
                            .child(
                                row()
                                    .child(self.tool(
                                        format!("before-{i}"),
                                        format!("Step {} up", i + 1),
                                        Command::Module(Edit::MoveStep(i, true)),
                                        false,
                                        cx,
                                    ))
                                    .child(self.tool(
                                        format!("after-{i}"),
                                        format!("Step {} down", i + 1),
                                        Command::Module(Edit::MoveStep(i, false)),
                                        false,
                                        cx,
                                    )),
                            )
                    }),
            );
        if matches!(flow.steps.last(), Some(Step::If { .. })) {
            panel = panel
                .child(kit.caption("APPEND TO LAST BRANCH OR MAIN SEQUENCE"))
                .child(
                    row().children(
                        [(None, "Main"), (Some(true), "Then"), (Some(false), "Else")]
                            .into_iter()
                            .map(|(side, label)| {
                                self.tool(
                                    format!("side-{label}"),
                                    label,
                                    Command::Module(Edit::Target(side)),
                                    d.runtime.branch == side,
                                    cx,
                                )
                            }),
                    ),
                );
        }
        for (i, (name, value)) in m.defaults.iter().enumerate() {
            let mut actions = row().child(self.tool(
                format!("set-{i}"),
                format!("Set {name} from input"),
                Command::Module(Edit::Append(Step::Set(
                    name.clone(),
                    Expr::Input(name.clone()),
                ))),
                false,
                cx,
            ));
            let current = || Box::new(Expr::Current(name.clone()));
            let extra = match value {
                Value::Flag(_) => Some(("Toggle", Step::Set(name.clone(), Expr::Not(current())))),
                Value::Number(_) => Some((
                    "Increment",
                    Step::Set(
                        name.clone(),
                        Expr::Add(current(), Box::new(Expr::Literal(Value::Number(1)))),
                    ),
                )),
                _ => None,
            };
            if let Some((label, step)) = extra {
                actions = actions.child(self.tool(
                    format!("modify-{i}"),
                    label,
                    Command::Module(Edit::Append(step)),
                    false,
                    cx,
                ));
            }
            if value.kind() == Kind::Number {
                let one = Box::new(Expr::Literal(Value::Number(1)));
                let decrement = Step::Set(
                    name.clone(),
                    Expr::Add(current(), Box::new(Expr::Literal(Value::Number(-1)))),
                );
                let guarded = Step::If {
                    test: Expr::Less(current(), one),
                    yes: vec![Step::Reject("Insufficient quantity".into())],
                    no: vec![decrement],
                };
                actions = actions.child(self.tool(
                    format!("consume-{i}"),
                    "If available, consume 1",
                    Command::Module(Edit::Append(guarded)),
                    false,
                    cx,
                ));
            }
            let condition = Expr::Equal(current(), Box::new(Expr::Literal(value.clone())));
            actions = actions.child(self.tool(
                format!("guard-{i}"),
                "Reject default",
                Command::Module(Edit::Append(Step::If {
                    test: condition,
                    yes: vec![Step::Reject("Default not allowed".into())],
                    no: vec![],
                })),
                false,
                cx,
            ));
            panel = panel.child(actions);
        }
        if d.profile.guidance != Guidance::Advanced {
            panel = panel.child(self.tool(
                "expression-tools",
                if d.runtime.expression_open {
                    "Hide expressions"
                } else {
                    "Build expression…"
                },
                Command::Module(Edit::ExpressionTools),
                d.runtime.expression_open,
                cx,
            ));
            if !d.runtime.expression_open {
                return panel;
            }
        }
        let mut tray = stack()
            .p_2()
            .bg(rgb(kit.inset))
            .child(kit.caption("DRAG AN INPUT TO A FIELD TO APPEND AN ASSIGNMENT"))
            .children(m.defaults.iter().enumerate().map(|(i, (key, value))| {
                let port = InputPort {
                    module: m.key.clone(),
                    field: key.clone(),
                    kind: value.kind(),
                };
                let target = port.clone();
                kit.toolbar()
                    .child(
                        self.tool(
                            format!("input-port-{i}"),
                            format!("Input · {key}"),
                            Command::Module(Edit::Push(Expr::Input(key.clone()))),
                            false,
                            cx,
                        )
                        .on_drag(port, |p, _, _, cx| {
                            cx.new(|_| PortLabel(format!("Input · {}", p.field)))
                        }),
                    )
                    .child(
                        div()
                            .id(("field-target", i))
                            .p_2()
                            .border_1()
                            .rounded_md()
                            .border_color(rgb(kit.border))
                            .child(kit.secondary(format!("→ {key} · {:?}", value.kind())))
                            .drag_over::<InputPort>(move |s, _, _, _| {
                                s.border_color(rgb(kit.accent))
                            })
                            .on_drop(cx.listener(move |lab, from: &InputPort, w, cx| {
                                let d = lab.desk();
                                if from.module == target.module
                                    && d.project
                                        .modules
                                        .get(d.runtime.index(&d.project.modules))
                                        .is_some_and(|m| m.key == target.module)
                                {
                                    lab.dispatch(
                                        Command::Module(Edit::BindInput(
                                            target.field.clone(),
                                            from.field.clone(),
                                        )),
                                        w,
                                        cx,
                                    );
                                }
                            })),
                    )
            }))
            .child(kit.caption("EXPRESSION · CHOOSE OPERANDS, THEN AN OPERATOR"))
            .children(
                d.runtime
                    .expression
                    .iter()
                    .map(|e| kit.secondary(describe(e))),
            );
        for (i, k) in m.defaults.keys().enumerate() {
            tray = tray.child(
                row()
                    .child(self.tool(
                        format!("value-{i}"),
                        k.clone(),
                        Command::Module(Edit::Push(Expr::Current(k.clone()))),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        format!("input-{i}"),
                        format!("input.{k}"),
                        Command::Module(Edit::Push(Expr::Input(k.clone()))),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        format!("assign-{i}"),
                        format!("Assign to {k}"),
                        Command::Module(Edit::Assign(k.clone())),
                        false,
                        cx,
                    )),
            );
        }
        let literal = d
            .runtime
            .name
            .as_ref()
            .map(|e| e.read(cx).text())
            .unwrap_or_default();
        let mut literals = row().child(self.tool(
            "literal-string",
            "Use name as text",
            Command::Module(Edit::Push(Expr::Literal(Value::Text(literal.clone())))),
            false,
            cx,
        ));
        if let Ok(n) = literal.parse() {
            literals = literals.child(self.tool(
                "literal-number",
                format!("Use {n}"),
                Command::Module(Edit::Push(Expr::Literal(Value::Number(n)))),
                false,
                cx,
            ));
        }
        panel.child(
            tray.child(literals).child(
                row()
                    .children(
                        [
                            Operator::Add,
                            Operator::Less,
                            Operator::Equal,
                            Operator::And,
                            Operator::Not,
                        ]
                        .into_iter()
                        .map(|op| {
                            self.tool(
                                format!("op-{op:?}"),
                                format!("{op:?}"),
                                Command::Module(Edit::Combine(op)),
                                false,
                                cx,
                            )
                        }),
                    )
                    .child(self.tool(
                        "guard",
                        "Require true",
                        Command::Module(Edit::Guard),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        "branch",
                        "If / else",
                        Command::Module(Edit::Branch),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        "reject",
                        "Reject",
                        Command::Module(Edit::Append(Step::Reject("Rejected by workflow".into()))),
                        false,
                        cx,
                    ))
                    .child(self.tool(
                        "clear-expr",
                        "Clear",
                        Command::Module(Edit::Clear),
                        false,
                        cx,
                    )),
            ),
        )
    }
    pub(super) fn module_review(&self, kit: Tokens) -> Div {
        let d = self.desk();
        let previous = self
            .dynamic_lab
            .displayed
            .as_ref()
            .and_then(|(_, app)| app.project.as_ref());
        let mut panel = stack();
        for m in &d.project.modules {
            if let Err(reason) = m.verify() {
                panel = panel.child(kit.notice(reason, Tone::Danger));
            }
            let samples = d.runtime.samples.get(&m.key);
            let covered = m
                .flows
                .iter()
                .filter(|f| samples.is_some_and(|s| s.trace.iter().any(|t| t.flow == f.name)))
                .count();
            panel = panel.child(kit.caption(format!(
                "{} · {covered}/{} workflows exercised in the last 32 simulated writes",
                m.title,
                m.flows.len()
            )));
            let old =
                previous.and_then(|p| p.tools.modules.iter().find(|other| m.key == other.key));
            let status = match old {
                Some(o) if o.schema() != m.schema() => {
                    "SCHEMA CHANGE · backfill new fields; destructive rollback blocked"
                }
                Some(o) if o == m => "UNCHANGED",
                Some(_) => "UPDATED",
                None => "MOUNT · key may reuse retained records",
            };
            if let Some(o) = old {
                for (field, v) in &m.defaults {
                    if !o.defaults.contains_key(field) {
                        panel = panel.child(
                            kit.notice(format!("{field} · backfill {}", text(v)), Tone::Warning),
                        );
                    }
                }
                for (field, v) in &o.defaults {
                    if m.defaults.get(field).map(Value::kind) != Some(v.kind()) {
                        panel = panel.child(kit.notice(
                            format!("{field} · incompatible with existing records"),
                            Tone::Danger,
                        ));
                    }
                }
            }
            panel = panel
                .child(kit.heading(format!("{} · {status}", m.key)))
                .child(kit.secondary(format!(
                    "Screen #{} · {} fields · {} workflows · {} operator actions",
                    m.screen,
                    m.defaults.len(),
                    m.flows.len(),
                    m.flows.iter().filter(|f| !f.admin).count()
                )))
                .children(m.flows.iter().map(|flow| {
                    kit.secondary(format!(
                        "{} · {:?} · {} · {}",
                        flow.name,
                        flow.event,
                        if flow.admin { "Admin" } else { "Operator" },
                        flow.steps
                            .iter()
                            .map(statement)
                            .collect::<Vec<_>>()
                            .join("; ")
                    ))
                }));
        }
        if let Some(old) = previous {
            for m in &old.tools.modules {
                if !d.project.modules.iter().any(|new| m.key == new.key) {
                    panel = panel.child(kit.notice(
                        format!("Detach {} · records retained", m.key),
                        Tone::Warning,
                    ));
                }
            }
        }
        panel
    }
    pub(super) fn module_history(&self, kit: Tokens) -> Div {
        let mut panel = stack().child(kit.caption("WORKFLOW TRANSITIONS · NO FIELD VALUES"));
        for (key, state) in &self.desk().runtime.samples {
            panel = panel
                .child(kit.heading(format!("{key} · simulation")))
                .children(state.trace.iter().rev().map(|t| {
                    kit.secondary(format!(
                        "r{} · {} · #{} · branches {:?}",
                        t.revision, t.flow, t.record, t.branches
                    ))
                }));
        }
        let lab = &self.dynamic_lab;
        if lab.operator && lab.workflow_ready {
            for snapshot in lab
                .modules
                .iter()
                .filter(|s| s.layout_revision == lab.revision)
            {
                let state = &snapshot.state;
                panel = panel
                    .child(kit.heading(format!(
                        "{} · r{} · {} rows",
                        snapshot.key,
                        state.revision,
                        state.rows.len()
                    )))
                    .children(state.trace.iter().rev().map(|t| {
                        kit.secondary(format!(
                            "r{} · {} · #{} · branches {:?}",
                            t.revision, t.flow, t.record, t.branches
                        ))
                    }));
            }
        }
        panel
    }

    pub(super) fn module_typing(&self, w: &Window, cx: &App) -> bool {
        let rt = &self.desk().runtime;
        rt.name
            .iter()
            .chain(rt.form.iter().flat_map(|f| f.inputs.values()))
            .any(|e| e.read(cx).focus.is_focused(w))
    }
    fn module_state(&self, key: &str) -> Option<std::borrow::Cow<'_, State>> {
        use std::borrow::Cow;
        match self.app_surface() {
            Surface::Live(revision) => {
                let lab = &self.dynamic_lab;
                if !lab.ready || !lab.workflow_ready || !lab.operator || revision != lab.revision {
                    return None;
                }
                let snapshot = lab
                    .modules
                    .iter()
                    .find(|r| r.key == key && r.layout_revision == revision)?;
                Some(Cow::Borrowed(&snapshot.state))
            }
            _ => Some(
                self.desk()
                    .runtime
                    .samples
                    .get(key)
                    .map(Cow::Borrowed)
                    .unwrap_or_else(|| Cow::Owned(State::default())),
            ),
        }
    }
    pub(super) fn form_block(&self, action: &FormAction) -> Option<String> {
        let d = self.desk();
        if !d.project_mode {
            return Some("Run the application first".into());
        }
        if d.runtime.form.as_ref().is_some_and(|f| f.sending.is_some()) {
            return Some("Waiting for the server".into());
        }
        match action {
            FormAction::Reload(module, record)
                if !d.runtime.form.as_ref().is_some_and(|f| {
                    f.module == *module
                        && f.record == *record
                        && !f.reader
                        && f.layout == self.app_surface()
                }) =>
            {
                Some("The form has changed".into())
            }
            FormAction::Open(_, _) | FormAction::Read(_, _) if d.runtime.form.is_some() => {
                Some("Close the current form first".into())
            }
            FormAction::Run(call) => {
                if !d.runtime.form.as_ref().is_some_and(|f| {
                    f.module == call.module
                        && f.record == call.record
                        && f.revision == call.expected
                }) {
                    return Some("Form changed".into());
                }
                if matches!(self.app_surface(), Surface::Live(_))
                    && !self.dynamic_lab.operable(self.connection.live)
                {
                    return Some("Operator access and a live connection are required".into());
                }
                let Some(m) = d.project.modules.iter().find(|m| m.key == call.module) else {
                    return Some("Module removed".into());
                };
                if let Err(reason) = m.verify() {
                    return Some(reason.into());
                }
                let Some(state) = self.module_state(&call.module) else {
                    return Some("Module unavailable".into());
                };
                state
                    .apply(
                        m,
                        call,
                        self.app_surface() == Surface::Draft || self.dynamic_lab.can_write,
                    )
                    .err()
            }
            _ => None,
        }
    }
    pub(in crate::lab) fn restore_form_focus(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let desk = self.desk_mut();
        if std::mem::take(&mut desk.runtime.restore) {
            let target = desk.runtime.return_to.take().or_else(|| desk.focus.clone());
            if let Some(target) = target {
                w.focus(&target, cx);
            }
        }
    }
    pub(super) fn form_action(
        &mut self,
        action: FormAction,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reader = matches!(action, FormAction::Read(..));
        match action {
            FormAction::Cancel => {
                let rt = &mut self.desk_mut().runtime;
                rt.form = None;
                rt.restore = true;
            }
            FormAction::Flag(k) => {
                if let Some(field) = self
                    .desk()
                    .runtime
                    .form
                    .as_ref()
                    .and_then(|f| f.inputs.get(&k))
                {
                    field.update(cx, |f, cx| {
                        f.adopt_title(if f.text() == "true" { "false" } else { "true" }, cx)
                    });
                }
            }
            FormAction::Open(key, id) | FormAction::Read(key, id) | FormAction::Reload(key, id) => {
                let Some(state) = self.module_state(&key) else {
                    return;
                };
                let Some(module) = self.desk().project.modules.iter().find(|m| m.key == key) else {
                    return;
                };
                let Some(fields) = (if reader {
                    state.releases.get(&id).map(|(_, fields)| fields)
                } else if id == 0 {
                    Some(&module.defaults)
                } else {
                    state.rows.get(&id)
                }) else {
                    return;
                };
                let mut inputs = BTreeMap::new();
                let palette = self.desk().profile.kit().field_palette();
                for (k, v) in fields {
                    let field = if let Value::Document(body) = v {
                        let Ok(doc) = crabtime_domain::blog::Document::decode(body) else {
                            return;
                        };
                        cx.new(|cx| {
                            if reader {
                                Field::article(k, &doc, cx)
                            } else {
                                Field::body(&doc, cx).labelled(k).themed(palette)
                            }
                        })
                    } else {
                        cx.new(|cx| {
                            Field::input(&text(v), "Enter value", cx)
                                .labelled(k)
                                .themed(palette)
                        })
                    };
                    cx.observe(&field, |_, _, cx| cx.notify()).detach();
                    inputs.insert(k.clone(), field);
                }
                let first = inputs
                    .iter()
                    .find(|(k, _)| module.defaults[*k].kind() != Kind::Flag)
                    .map(|(_, f)| f.read(cx).focus.clone());
                let form = Form {
                    reader,
                    layout: self.app_surface(),
                    module: key,
                    record: id,
                    revision: state.revision,
                    inputs,
                    sending: None,
                };
                let rt = &mut self.desk_mut().runtime;
                if rt.form.is_none() {
                    rt.return_to = w.focused(cx);
                }
                rt.form = Some(form);
                if !reader && let Some(first) = first {
                    w.focus(&first, cx);
                }
            }
            FormAction::Run(call) => {
                if let Surface::Live(revision) = self.app_surface() {
                    let d = self.desk();
                    let Some(m) = d.project.modules.iter().find(|m| m.key == call.module) else {
                        return;
                    };
                    if !d.runtime.form.as_ref().is_some_and(|f| {
                        f.layout == Surface::Live(revision)
                            && values(f, m, cx).as_ref() == Ok(&call.input)
                    }) {
                        self.desk_mut().note =
                            "Definition or input changed. Review the current form.".into();
                        return;
                    }
                    let attempt = self.queue_lab(revision, LabWrite::Workflow(call), cx);
                    if let Some(f) = &mut self.desk_mut().runtime.form {
                        f.sending = attempt;
                    }
                } else if let Some(m) = self
                    .desk()
                    .project
                    .modules
                    .iter()
                    .find(|m| m.key == call.module)
                    && let Some(state) = self.module_state(&call.module)
                {
                    match state.apply(m, &call, true) {
                        Ok(next) => {
                            let rt = &mut self.desk_mut().runtime;
                            rt.debug.clear();
                            rt.samples.insert(call.module, next);
                            rt.form = None;
                            rt.restore = true;
                        }
                        Err(reason) => self.desk_mut().note = reason,
                    }
                }
            }
        }
    }
    pub(super) fn module_surface(&self, screen: u16, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let kit = d.profile.kit();
        let mut root = stack();
        for m in d.project.modules.iter().filter(|m| m.screen == screen) {
            let key = &m.key;
            let mut card = stack()
                .p_3()
                .bg(rgb(kit.inset))
                .rounded_md()
                .child(kit.heading(m.title.clone()));
            let Some(state) = self.module_state(key) else {
                #[cfg(target_arch = "wasm32")]
                self.access.status.replace(
                    "Operator access and an active module subscription are required.".into(),
                );
                root = root.child(
                    card.child(kit.secondary(
                        "Operator access and an active module subscription are required.",
                    ))
                    .when(
                        d.runtime.form.as_ref().is_some_and(|f| f.module == *key),
                        |e| {
                            e.child(self.tool(
                                "cancel-unavailable",
                                "Discard form",
                                Command::Form(FormAction::Cancel),
                                false,
                                cx,
                            ))
                        },
                    ),
                );
                continue;
            };
            #[cfg(target_arch = "wasm32")]
            self.access.status.borrow_mut().push_str(&format!(
                " {}: {} records, revision {}.",
                m.title,
                state.rows.len(),
                state.revision
            ));
            card = card.child(
                kit.toolbar()
                    .child(kit.caption(format!(
                        "{} RECORDS   /   REV {}",
                        state.rows.len(),
                        state.revision
                    )))
                    .child(self.tool(
                        format!("new-{key}"),
                        "+ New record",
                        Command::Form(FormAction::Open(key.clone(), 0)),
                        false,
                        cx,
                    )),
            );
            if let Some(form) = d.runtime.form.as_ref().filter(|f| f.module == *key) {
                if form.reader {
                    if let Some((revision, fields)) = state.releases.get(&form.record)
                        && form.layout == self.app_surface()
                        && form.revision == state.revision
                    {
                        card = card.child(kit.caption(format!("TEAM COPY · RELEASE {revision}")));
                        for (name, v) in fields {
                            card = if matches!(v, Value::Document(_)) {
                                card.child(form.inputs[name].clone())
                            } else {
                                card.child(kit.secondary(format!("{name}: {}", text(v))))
                            };
                        }
                    } else {
                        card = card.child(
                            kit.secondary("Refresh the team copy to see the latest revision."),
                        );
                    }
                    root = root.child(card.child(self.tool(
                        "close-reader",
                        "Close team copy",
                        Command::Form(FormAction::Cancel),
                        false,
                        cx,
                    )));
                    continue;
                }
                if form.sending.is_some() {
                    root = root.child(card.child(kit.secondary("Waiting for the server…")));
                    continue;
                }
                if form.layout != self.app_surface() {
                    root = root.child(
                        card.child(kit.notice(
                            "The application changed. Copy any edits before reopening this form.",
                            Tone::Warning,
                        ))
                        .children(form.inputs.iter().map(|(name, field)| {
                            stack()
                                .child(kit.caption(name.clone()))
                                .child(field.clone())
                        }))
                        .child(self.tool(
                            "discard-stale",
                            "Discard stale form",
                            Command::Form(FormAction::Cancel),
                            false,
                            cx,
                        )),
                    );
                    continue;
                }
                card = card.child(kit.caption(format!(
                    "{}   /   BASE {}",
                    if form.record == 0 {
                        "New".into()
                    } else {
                        format!("Record #{}", form.record)
                    },
                    form.revision
                )));
                for (k, field) in &form.inputs {
                    if m.defaults[k].kind() == Kind::Flag {
                        let on = field.read(cx).text() == "true";
                        card = card.child(self.tool(
                            format!("flag-{k}"),
                            format!("{k}: {}", if on { "Yes" } else { "No" }),
                            Command::Form(FormAction::Flag(k.clone())),
                            on,
                            cx,
                        ));
                    } else {
                        #[cfg(target_arch = "wasm32")]
                        if d.pending.is_none() {
                            let input = field.read(cx);
                            let focus = input.focus.clone();
                            self.access
                                .add(k, Some(input.text()), true, move |_, w, cx| {
                                    w.focus(&focus, cx)
                                });
                        }
                        card = card
                            .child(kit.caption(format!("{k} · {:?}", m.defaults[k].kind())))
                            .child(field.clone());
                    }
                }
                let mut buttons = row().child(self.tool(
                    "close-form",
                    "Discard form",
                    Command::Form(FormAction::Cancel),
                    false,
                    cx,
                ));
                if !state.unchanged_since(m, form.record, form.revision) {
                    card = card.child(kit.notice(
                        "The saved data changed. Your edits have not been submitted. Compare them below before reloading.",
                        Tone::Warning,
                    ));
                    if let Some(saved) = state
                        .rows
                        .get(&form.record)
                        .or_else(|| (form.record == 0).then_some(&m.defaults))
                    {
                        if let Ok(local) = values(form, m, cx) {
                            for (field, value) in saved {
                                if let Some(mine) = local.get(field)
                                    && mine != value
                                {
                                    let summary = if matches!(value, Value::Document(_)) {
                                        format!("{field} · document differs")
                                    } else {
                                        format!(
                                            "{field} · saved: {}   /   yours: {}",
                                            text(value).chars().take(80).collect::<String>(),
                                            text(mine).chars().take(80).collect::<String>()
                                        )
                                    };
                                    card = card.child(kit.secondary(summary));
                                }
                            }
                        }
                        buttons = buttons.child(self.tool(
                            "reload-form",
                            "Reload record…",
                            Command::Form(FormAction::Reload(key.clone(), form.record)),
                            false,
                            cx,
                        ));
                    } else {
                        card = card.child(kit.secondary(
                            "This record was removed. Copy the edits you need before closing.",
                        ));
                    }
                } else {
                    match values(form, m, cx) {
                        Err(e) => card = card.child(kit.notice(e, Tone::Warning)),
                        Ok(input) => {
                            for (i, f) in
                                m.flows.iter().enumerate().filter(|(_, f)| {
                                    (f.event == Event::Create) == (form.record == 0)
                                })
                            {
                                let cmd = Command::Form(FormAction::Run(Call {
                                    module: key.clone(),
                                    flow: f.name.clone(),
                                    record: form.record,
                                    expected: form.revision,
                                    input: input.clone(),
                                }));
                                if let Some(reason) = self.blocked(&cmd) {
                                    card =
                                        card.child(kit.secondary(format!("{}: {reason}", f.name)));
                                }
                                buttons = buttons.child(self.tool(
                                    format!("execute-{i}"),
                                    f.name.clone(),
                                    cmd,
                                    f.event != Event::Delete,
                                    cx,
                                ));
                            }
                        }
                    }
                }
                card = card.child(buttons);
            }
            for (id, fields) in &state.rows {
                card = card.child(
                    row()
                        .border_b_1()
                        .border_color(rgb(kit.border))
                        .child(self.tool(
                            format!("record-{key}-{id}"),
                            format!("#{id} · Open"),
                            Command::Form(FormAction::Open(key.clone(), *id)),
                            false,
                            cx,
                        ))
                        .when_some(state.releases.get(id), |el, (revision, _)| {
                            el.child(self.tool(
                                format!("release-{key}-{id}"),
                                format!("Read team copy r{revision}"),
                                Command::Form(FormAction::Read(key.clone(), *id)),
                                false,
                                cx,
                            ))
                        })
                        .children(
                            fields
                                .iter()
                                .map(|(k, v)| kit.secondary(format!("{k}: {}", text(v)))),
                        ),
                );
            }
            // A GPUI paint callback, not a browser compositor timestamp.
            if let Some(trace) = self.trace
                && let Surface::Live(layout) = self.app_surface()
                && let Some(index) = self.dynamic_lab.modules.iter().position(|r| r.key == *key)
            {
                let revision = state.revision;
                card = card.relative().child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let visible = bounds.intersect(&window.content_mask().bounds);
                            if visible.size.width > px(0.) && visible.size.height > px(0.) {
                                trace(&format!("module_paint={index}:{layout}:{revision}"));
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
            }
            root = root.child(card);
        }
        if let Some(f) = &d.runtime.form
            && !d
                .project
                .modules
                .iter()
                .any(|m| m.screen == screen && m.key == f.module)
        {
            root = root.child(self.tool(
                "abandon-form",
                "Discard form on another screen",
                Command::Form(FormAction::Cancel),
                false,
                cx,
            ));
        }
        root
    }
}
