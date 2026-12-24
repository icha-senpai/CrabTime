use super::kit::Tokens;
use super::verification::RenderState;
use crabtime_domain::lab::project::{Rule, Tools};
use crabtime_domain::lab::{
    Action, Binding, Component, DataSet, Interface, Layout, Metric, Node, OpenAs, Theme, Tone,
};
use crabtime_stdb_client::{NativeRows, WorkbenchRows};
use gpui::{AnyElement, App, ClickEvent, Div, ElementId, Window, div, prelude::*, px, rgb, rgba};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Condition {
    #[default]
    Normal,
    Loading,
    Empty,
    Offline,
    Conflict,
}

impl Condition {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Loading,
        Self::Empty,
        Self::Offline,
        Self::Conflict,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "Live",
            Self::Loading => "Loading",
            Self::Empty => "Empty",
            Self::Offline => "Offline",
            Self::Conflict => "Conflict",
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Filter {
    #[default]
    All,
    Open,
    Done,
}

impl Filter {
    fn label(self, source: DataSet) -> &'static str {
        match (self, source) {
            (Self::All, _) => "All",
            (Self::Open, DataSet::Incidents) => "Unassigned",
            (Self::Done, DataSet::Incidents) => "Assigned",
            (Self::Open, DataSet::Inventory) => "Pending",
            (Self::Done, DataSet::Inventory) => "Approved",
            (Self::Open, DataSet::Native(_)) => "Open",
            (Self::Done, DataSet::Native(_)) => "Done",
        }
    }

    fn includes(self, record: &Record) -> bool {
        match self {
            Self::All => true,
            Self::Open => !record.done,
            Self::Done => record.done,
        }
    }
}

#[derive(Default)]
pub(super) struct ViewState {
    pub screen: Option<u16>,
    records: BTreeMap<(u16, DataSet), Selection>,
    pub opened: Option<Opened>,
    pub issue: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Opened {
    pub origin: (u16, u16),
    pub screen: u16,
    pub mode: OpenAs,
}

#[derive(Default)]
struct Selection {
    id: Option<u16>,
    filter: Filter,
}

impl ViewState {
    pub fn filter(&mut self, screen: u16, source: DataSet, filter: Filter) {
        self.records.entry((screen, source)).or_default().filter = filter;
    }

    pub fn select(&mut self, screen: u16, source: DataSet, record: u16) {
        self.records.entry((screen, source)).or_default().id = Some(record);
    }

    pub fn open(&mut self, opened: Opened) {
        self.issue = None;
        if self.opened == Some(opened) {
            self.opened = None;
        } else {
            self.carry_selection(opened.origin.0, opened.screen);
            self.opened = Some(opened);
        }
    }

    pub fn selected(&self, screen: u16) -> Vec<(DataSet, u16)> {
        self.records
            .iter()
            .filter_map(|(&(id, source), selection)| {
                (id == screen).then_some((source, selection.id?))
            })
            .collect()
    }

    pub fn carry_selection(&mut self, origin: u16, target: u16) {
        for (source, record) in self.selected(origin) {
            self.select(target, source, record);
        }
    }
}

impl ViewState {
    pub fn adopt(&mut self, interface: &Interface) {
        if self
            .screen
            .is_none_or(|screen| interface.screen(screen).is_none())
        {
            self.screen = Some(interface.home);
        }
        self.records
            .retain(|(id, _), _| interface.screen(*id).is_some());
        if self.opened.is_some_and(|opened| {
            interface.screen(opened.screen).is_none()
                || interface.screen(opened.origin.0).is_none_or(|screen| {
                    !screen.sections.iter().flat_map(|section| &section.nodes)
                        .any(|node| node.id == opened.origin.1
                            && matches!(node.component, Component::Button { action, .. }
                                if action.destination().is_some_and(|(target, appearance)|
                                    target == opened.screen
                                        && appearance.resolve(cfg!(target_arch = "wasm32")) == opened.mode)))
                })
        }) {
            self.opened = None;
        }
    }

    fn record<'a>(&self, screen: u16, source: DataSet, rows: &'a [Record]) -> Option<&'a Record> {
        let id = self.records.get(&(screen, source))?.id?;
        rows.iter().find(|row| row.id == id)
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Projection {
    incidents: Vec<Record>,
    requests: Vec<Record>,
    stock: Option<u16>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Record {
    pub id: u16,
    pub revision: u64,
    pub title: String,
    pub detail: String,
    pub done: bool,
    urgent: bool,
    meta: String,
    status: Option<String>,
    quantity: Option<u16>,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct NativeProjection {
    pub sources: Vec<NativeSource>,
    records: BTreeMap<u16, Vec<Record>>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct NativeSource {
    pub id: u16,
    pub label: String,
    pub action_id: u16,
    pub action_label: String,
}

impl From<NativeRows> for NativeProjection {
    fn from(rows: NativeRows) -> Self {
        let mut records = BTreeMap::<_, Vec<_>>::new();
        for row in rows.records {
            records.entry(row.source).or_default().push(Record {
                id: row.id,
                revision: row.revision,
                title: row.title,
                detail: row.detail,
                done: row.done,
                urgent: false,
                meta: row.summary,
                status: Some(row.status),
                quantity: None,
            });
        }
        Self {
            sources: rows
                .sources
                .into_iter()
                .map(|row| NativeSource {
                    id: row.id,
                    label: row.label,
                    action_id: row.action_id,
                    action_label: row.action_label,
                })
                .collect(),
            records,
        }
    }
}

impl NativeProjection {
    pub fn source(&self, id: u16) -> Option<&NativeSource> {
        self.sources.iter().find(|source| source.id == id)
    }

    pub fn name(&self, source: DataSet) -> &str {
        if let DataSet::Native(id) = source
            && let Some(source) = self.source(id)
        {
            return &source.label;
        }
        source.name()
    }

    pub fn action(&self, source: u16, action: u16) -> bool {
        self.source(source)
            .is_some_and(|row| row.action_id == action)
    }

    pub fn validate(&self, interface: &Interface) -> Result<(), &'static str> {
        interface.validate_native(
            |id| self.source(id).is_some(),
            |id, action| self.action(id, action),
        )
    }
}

impl From<WorkbenchRows> for Projection {
    fn from(rows: WorkbenchRows) -> Self {
        let incidents = rows
            .incidents
            .into_iter()
            .map(|row| {
                let meta = row
                    .assignee
                    .map(|id| format!("Assigned to {}", &id.to_hex().as_str()[..12]))
                    .unwrap_or_else(|| "No owner yet".into());
                Record {
                    id: row.id,
                    revision: row.revision,
                    title: row.title,
                    detail: row.detail,
                    done: row.assignee.is_some(),
                    urgent: row.urgent,
                    meta,
                    status: None,
                    quantity: None,
                }
            })
            .collect();
        let requests = rows
            .requests
            .into_iter()
            .map(|row| Record {
                id: row.id,
                revision: row.revision,
                title: row.title,
                detail: row.detail,
                done: row.approved,
                urgent: false,
                meta: format!("{} units requested", row.quantity),
                status: None,
                quantity: Some(row.quantity),
            })
            .collect();
        Self {
            incidents,
            requests,
            stock: rows.stock,
        }
    }
}

impl Projection {
    pub fn initialized(&self) -> bool {
        self.stock.is_some()
    }

    fn rows(&self, source: DataSet) -> &[Record] {
        match source {
            DataSet::Incidents => &self.incidents,
            DataSet::Inventory => &self.requests,
            DataSet::Native(_) => &[],
        }
    }

    fn count(&self, source: DataSet, filter: Filter) -> usize {
        self.rows(source)
            .iter()
            .filter(|row| filter.includes(row))
            .count()
    }

    fn metric(&self, metric: Metric) -> String {
        use DataSet::{Incidents, Inventory};
        match metric {
            Metric::StockRemaining => {
                return self
                    .stock
                    .map_or_else(|| "—".into(), |stock| stock.to_string());
            }
            Metric::OpenIncidents => self.count(Incidents, Filter::Open),
            Metric::AssignedIncidents => self.count(Incidents, Filter::Done),
            Metric::PendingRequests => self.count(Inventory, Filter::Open),
            Metric::ApprovedRequests => self.count(Inventory, Filter::Done),
        }
        .to_string()
    }

    pub fn example() -> Self {
        Self {
            stock: Some(4),
            incidents: vec![
                Record {
                    id: 1,
                    revision: 1,
                    title: "Import queue stalled".into(),
                    detail: "A sample incident to exercise queue selection and details.".into(),
                    done: false,
                    urgent: true,
                    meta: "No owner yet".into(),
                    status: None,
                    quantity: None,
                },
                Record {
                    id: 2,
                    revision: 1,
                    title: "Slow sync".into(),
                    detail: "A sample assigned incident.".into(),
                    done: true,
                    urgent: false,
                    meta: "Assigned to a sample operator".into(),
                    status: None,
                    quantity: None,
                },
            ],
            requests: vec![Record {
                id: 1,
                revision: 1,
                title: "Support desk • docking kits".into(),
                detail: "Two desks are ready for setup.".into(),
                done: false,
                urgent: false,
                meta: "2 units requested".into(),
                status: None,
                quantity: Some(2),
            }],
        }
    }
}

pub(super) struct SampleState {
    pub projection: Projection,
    pub counter: u64,
    pub confirmation: Option<RecordCommand>,
}

impl Default for SampleState {
    fn default() -> Self {
        Self {
            projection: Projection::example(),
            counter: 4,
            confirmation: None,
        }
    }
}

impl SampleState {
    pub fn counter_action(&mut self, action: Action) {
        match action {
            Action::Increment => self.counter = self.counter.saturating_add(1),
            Action::Reset => self.counter = 0,
            _ => {}
        }
    }

    pub fn record_action(&mut self, command: RecordCommand) -> Result<(), &'static str> {
        let (records, approval) = match command.action {
            Action::AssignIncident => (&mut self.projection.incidents, false),
            Action::ApproveRequest => (&mut self.projection.requests, true),
            _ => return Err("This action has no sample implementation."),
        };
        let row = records
            .iter_mut()
            .find(|row| {
                row.id == command.record && row.revision == command.record_revision && !row.done
            })
            .ok_or("The sample record changed. Select it again.")?;
        if approval {
            let remaining = self
                .projection
                .stock
                .zip(row.quantity)
                .and_then(|(stock, qty)| stock.checked_sub(qty))
                .ok_or("There is not enough sample stock.")?;
            self.projection.stock = Some(remaining);
        } else {
            row.meta = "Assigned to the preview operator".into();
        }
        row.revision += 1;
        row.done = true;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Surface {
    Live(u64),
    Draft,
    Gallery,
    Shared,
}

impl Surface {
    fn key(self) -> &'static str {
        match self {
            Self::Live(_) => "live",
            Self::Draft => "draft",
            Self::Gallery => "gallery",
            Self::Shared => "shared",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RecordCommand {
    pub surface: Surface,
    pub node: u16,
    pub record: u16,
    pub record_revision: u64,
    pub action: Action,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) enum Intent {
    Navigate(u16),
    Filter {
        screen: u16,
        source: DataSet,
        filter: Filter,
    },
    Select {
        screen: u16,
        source: DataSet,
        record: u16,
    },
    Activate {
        screen: u16,
        node: u16,
        action: Action,
        record: Option<(u16, u64)>,
    },
    Confirm(RecordCommand),
    CancelConfirmation,
    Dismiss,
}

type Dispatch = dyn Fn(Surface, Intent, &mut Window, &mut App);

pub(super) struct Intents(Rc<Dispatch>);

impl Intents {
    pub fn new(dispatch: impl Fn(Surface, Intent, &mut Window, &mut App) + 'static) -> Self {
        Self(Rc::new(dispatch))
    }

    fn on(
        &self,
        surface: Surface,
        intent: Intent,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let dispatch = self.0.clone();
        move |_, window, cx| dispatch(surface, intent, window, cx)
    }
}

/// Local editor selection. It never becomes part of a published definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct EditSelection {
    pub screen: u16,
    pub section: Option<u16>,
    pub node: Option<u16>,
}

impl EditSelection {
    fn section_on(self, screen: u16, section: u16) -> bool {
        self.screen == screen && self.section == Some(section)
    }
}

type Decorate<'a> = dyn Fn(EditSelection, AnyElement) -> AnyElement + 'a;
pub(super) struct Renderer<'a> {
    pub project: Option<(&'a Tools, DataSet)>,
    decoration: Option<&'a Decorate<'a>>,
    inspection: Option<super::verification::Frame>,
    pub surface: Surface,
    pub intents: Intents,
    pub theme: Theme,
    pub skin: Option<Tokens>,
    pub view: &'a ViewState,
    pub projection: &'a Projection,
    pub native: &'a NativeProjection,
    pub condition: Condition,
    pub can_operate: bool,
    pub can_counter: bool,
    pub simulate: bool,
    pub counter: Option<u64>,
    pub confirmation: Option<RecordCommand>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(super) struct LayoutMode {
    pub surface: Surface,
    pub skin: Option<Tokens>,
    pub condition: Condition,
    pub can_operate: bool,
    pub can_counter: bool,
    pub simulate: bool,
    pub counter: Option<u64>,
    pub confirmation: Option<RecordCommand>,
}

pub(super) struct LayoutData<'a> {
    pub interface: &'a Interface,
    pub projection: &'a Projection,
    pub native: &'a NativeProjection,
    pub mode: LayoutMode,
}

impl LayoutData<'_> {
    pub fn renderer<'a>(&'a self, view: &'a ViewState, intents: Intents) -> Renderer<'a> {
        Renderer {
            project: self
                .interface
                .project
                .as_ref()
                .map(|p| (&p.tools, p.source)),
            decoration: None,
            inspection: None,
            surface: self.mode.surface,
            skin: self.mode.skin.or_else(|| {
                let body = self.interface.project.as_ref()?.tools.skin.as_deref()?;
                Some(super::appearance::Skin::decode(body).ok()?.tokens)
            }),
            theme: self.interface.theme,
            condition: self.mode.condition,
            can_operate: self.mode.can_operate,
            can_counter: self.mode.can_counter,
            simulate: self.mode.simulate,
            counter: self.mode.counter,
            confirmation: self.mode.confirmation,
            projection: self.projection,
            native: self.native,
            view,
            intents,
        }
    }
}

impl<'a> Renderer<'a> {
    pub fn rule_result(&self, screen: u16, source: DataSet, rule: Rule) -> (bool, usize, usize) {
        let rows = self.rows(source);
        let open = rows.iter().filter(|row| !row.done).count();
        let selected = self
            .view
            .selected(screen)
            .into_iter()
            .any(|(s, id)| s == source && rows.iter().any(|row| row.id == id));
        (
            self.condition == Condition::Normal && rule.matches(rows.len(), open, selected),
            open,
            rows.len(),
        )
    }
    pub fn design(mut self, decorate: &'a Decorate<'a>) -> Self {
        self.decoration = Some(decorate);
        self
    }
    pub fn inspect(mut self, frame: &super::verification::Frame) -> Self {
        self.inspection = Some(frame.clone());
        self
    }

    pub fn rows(&self, source: DataSet) -> &[Record] {
        match source {
            DataSet::Native(_) if self.simulate => &[],
            DataSet::Native(id) => self.native.records.get(&id).map_or(&[], Vec::as_slice),
            _ => self.projection.rows(source),
        }
    }

    pub fn interface(&self, interface: &Interface) -> Div {
        self.render_interface(interface, None)
    }

    pub fn editor_interface(&self, interface: &Interface, selection: EditSelection) -> Div {
        self.render_interface(interface, Some(selection))
    }

    fn render_interface(&self, interface: &Interface, editing: Option<EditSelection>) -> Div {
        let screen_id = self
            .view
            .screen
            .or(editing.map(|selection| selection.screen))
            .unwrap_or(interface.home);
        let editing = editing.filter(|selection| selection.screen == screen_id);
        let content = self.render_screen(interface, screen_id, editing, self.view.opened, true);
        let Some(issue) = self.view.issue.clone() else {
            return content;
        };
        let kit = self.skin.unwrap_or_else(|| self.theme.into());
        div()
            .w_full()
            .child(kit.notice(issue, Tone::Warning))
            .child(content)
    }

    /// Mounted as a sibling of the scroll area so the dialog remains in the
    /// viewport when its trigger is far down a long document.
    pub fn overlay(&self, interface: &Interface) -> Option<AnyElement> {
        let opened = self
            .view
            .opened
            .filter(|opened| matches!(opened.mode, OpenAs::Drawer | OpenAs::Modal))?;
        let drawer = opened.mode == OpenAs::Drawer;
        Some(
            div()
                .id("layout-overlay")
                .absolute()
                .inset_0()
                .bg(rgba(0x000000b8))
                .occlude()
                .flex()
                .when(drawer, |el| el.items_start().justify_end())
                .when(!drawer, |el| el.items_center().justify_center().p_4())
                .child(
                    self.presented(interface, opened.screen)
                        .id("layout-presented-scroll")
                        .tab_group()
                        .role(gpui::Role::Dialog)
                        .overflow_y_scroll()
                        .w_full()
                        .when(drawer, |el| el.h_full().max_w(px(440.)))
                        .when(!drawer, |el| el.max_h(gpui::relative(0.9)).max_w(px(660.))),
                )
                .into_any_element(),
        )
    }

    fn presented(&self, interface: &Interface, screen: u16) -> Div {
        let kit = self.skin.unwrap_or_else(|| self.theme.into());
        kit.panel()
            .bg(rgb(kit.canvas))
            .child(
                kit.toolbar()
                    .child(kit.caption("LAYOUT DETAIL"))
                    .child(kit.control(
                        "layout-close-presentation",
                        "Close",
                        Tone::Neutral,
                        false,
                        true,
                        self.intents.on(self.surface, Intent::Dismiss),
                    )),
            )
            .child(self.render_screen(interface, screen, None, None, false))
    }

    fn render_screen(
        &self,
        interface: &Interface,
        screen: u16,
        editing: Option<EditSelection>,
        opened: Option<Opened>,
        chrome: bool,
    ) -> Div {
        let tokens = self.skin.unwrap_or_else(|| self.theme.into());
        let mut canvas = tokens.canvas();
        if self.project.is_some_and(|(tools, _)| tools.large) {
            canvas = canvas.text_size(px(19.)).line_height(px(28.));
        }
        let Some(screen) = interface.screen(screen) else {
            return canvas.child(tokens.notice("No screen selected.", Tone::Neutral));
        };
        if let Some(frame) = &self.inspection {
            frame.mount(screen.id);
        }
        if chrome && interface.chrome.screen_tabs {
            canvas = canvas.child(tokens.toolbar().children(interface.screens.iter().map(
                |target| {
                    tokens.tab(
                        ElementId::Name(format!("layout-screen-tab-{}", target.id).into()),
                        target.title.clone(),
                        target.id == screen.id,
                        self.intents.on(self.surface, Intent::Navigate(target.id)),
                    )
                },
            )));
        }
        canvas = canvas.child(tokens.title(screen.title.to_owned()).when(
            editing.is_some_and(|selection| selection.section.is_none()),
            |title| {
                title
                    .rounded_md()
                    .p_2()
                    .border_1()
                    .border_color(gpui::rgb(tokens.selection_ink()))
            },
        ));
        for (index, section) in screen.sections.iter().enumerate() {
            let selected = editing.filter(|selection| selection.section_on(screen.id, section.id));
            let columns = matches!(section.layout, Layout::Split | Layout::Grid);
            let navigation = section.layout == Layout::Row
                && !section.nodes.is_empty()
                && section.nodes.iter().all(|node| {
                    matches!(
                        node.component,
                        Component::Button {
                            action: Action::Navigate { .. },
                            ..
                        }
                    )
                });
            let mut group = div()
                .w_full()
                .min_w(px(0.))
                .flex()
                .gap_2()
                .when(navigation, |el| {
                    el.pb_2()
                        .border_b_1()
                        .border_color(gpui::rgb(tokens.border))
                })
                .when(section.layout == Layout::Stack, |el| {
                    el.flex_col().items_start()
                })
                .when(section.layout != Layout::Stack, |el| {
                    el.flex_wrap().items_center()
                });
            if section.layout == Layout::Split {
                group = group.items_start().gap_3();
            }
            if section.nodes.is_empty() {
                group = group.child(tokens.secondary("Empty section. Add a component in Compose."));
            }
            for node in &section.nodes {
                let mut state = RenderState::default();
                let mut element = self.render_node(screen.id, node, &mut state);
                if let Some(frame) = &self.inspection {
                    element = frame.probe(screen.id, section.id, node.id, state, element);
                }
                if let Some(opened) = opened.filter(|opened| {
                    opened.mode == OpenAs::Expandable && opened.origin == (screen.id, node.id)
                }) {
                    element = div()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(element)
                        .child(self.presented(interface, opened.screen))
                        .into_any_element();
                }
                if let Some(decorate) = self.decoration {
                    element = decorate(
                        EditSelection {
                            screen: screen.id,
                            section: Some(section.id),
                            node: Some(node.id),
                        },
                        element,
                    );
                } else if selected.is_some_and(|selection| selection.node == Some(node.id)) {
                    element = div()
                        .min_w(px(0.))
                        .rounded_md()
                        .border_2()
                        .border_color(gpui::rgb(tokens.selection_ink()))
                        .p_1()
                        .child(element)
                        .into_any_element();
                }
                group = if columns {
                    group.child(
                        div()
                            .flex_1()
                            .min_w(px(if section.layout == Layout::Split {
                                274.
                            } else {
                                154.
                            }))
                            .child(element),
                    )
                } else {
                    group.child(element)
                };
            }
            // Keep the screen title and each section as direct canvas children
            // so the editor can reveal its selected section via ScrollHandle.
            canvas = canvas.child(if selected.is_some() {
                div()
                    .w_full()
                    .min_w(px(0.))
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(gpui::rgb(tokens.selection_ink()))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .child(tokens.badge(format!("Editing section {}", index + 1), Tone::Accent))
                    .child(group)
            } else {
                group
            });
        }
        canvas
    }

    pub fn component(&self, screen: u16, node: &Node) -> AnyElement {
        self.render_node(screen, node, &mut RenderState::default())
    }

    fn render_node(&self, screen: u16, node: &Node, observed: &mut RenderState) -> AnyElement {
        let kit = self.skin.unwrap_or_else(|| self.theme.into());
        let available = match node.component.binding() {
            Some(Binding::Records(DataSet::Native(id))) => self.native.source(id).is_some(),
            Some(Binding::Trigger(Action::Native { source, action })) => {
                self.native.action(source, action)
            }
            _ => true,
        };
        if !available {
            observed.fallback = true;
            return kit
                .notice(
                    format!(
                        "{}: native binding unavailable on this connection.",
                        node.component.label()
                    ),
                    Tone::Warning,
                )
                .into_any_element();
        }
        let id = node.id;
        let surface = self.surface;
        let element =
            |suffix: &str| ElementId::Name(format!("lab-{}-{id}-{suffix}", surface.key()).into());
        match &node.component {
            Component::Text { label } => kit.secondary(label.clone()).into_any_element(),
            Component::Heading { label } => kit.heading(label.clone()).into_any_element(),
            Component::Badge { label, tone } => kit.badge(label.clone(), *tone).into_any_element(),
            Component::Notice { label, tone } => {
                kit.notice(label.clone(), *tone).into_any_element()
            }
            Component::Counter { label } => div()
                .text_lg()
                .child(format!(
                    "{label}: {}",
                    self.counter.map_or_else(|| "—".into(), |n| n.to_string())
                ))
                .into_any_element(),
            Component::Metric { label, metric } => kit
                .metric(
                    label.clone(),
                    match self.condition {
                        Condition::Loading => "…".into(),
                        Condition::Empty => "—".into(),
                        _ => self.projection.metric(*metric),
                    },
                )
                .into_any_element(),
            Component::Progress { label, source } => {
                if matches!(self.condition, Condition::Empty | Condition::Loading) {
                    return kit
                        .notice(
                            if self.condition == Condition::Loading {
                                "Calculating progress…"
                            } else {
                                "No records to measure."
                            },
                            Tone::Neutral,
                        )
                        .into_any_element();
                }
                kit.progress(
                    label.clone(),
                    self.rows(*source).iter().filter(|row| row.done).count(),
                    self.rows(*source).len(),
                )
                .into_any_element()
            }
            Component::Filter { label, source } => {
                let source = *source;
                let active = self
                    .view
                    .records
                    .get(&(screen, source))
                    .map_or(Filter::All, |state| state.filter);
                observed.filter = Some(active.label(source));
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(kit.caption(label.clone()))
                    .children(
                        [Filter::All, Filter::Open, Filter::Done]
                            .into_iter()
                            .map(|filter| {
                                kit.tab(
                                    element(filter.label(source)),
                                    filter.label(source),
                                    filter == active,
                                    self.intents.on(
                                        surface,
                                        Intent::Filter {
                                            screen,
                                            source,
                                            filter,
                                        },
                                    ),
                                )
                            }),
                    )
                    .into_any_element()
            }
            Component::Collection { label, source } => {
                let source = *source;
                let state = self.view.records.get(&(screen, source));
                let filter = state.map_or(Filter::All, |state| state.filter);
                let items: Vec<_> = self
                    .rows(source)
                    .iter()
                    .filter(|row| filter.includes(row))
                    .collect();
                let shown = match self.condition {
                    Condition::Empty | Condition::Loading => 0,
                    _ => items.len(),
                };
                observed.rows_shown = Some(shown);
                observed.filter = Some(filter.label(source));
                let panel = kit.panel().flex().flex_col().gap_2().child(
                    kit.toolbar()
                        .child(kit.heading(label.clone()))
                        .child(kit.caption(format!("{shown} shown"))),
                );
                let reason = match self.condition {
                    Condition::Loading => Some("Waiting for records…"),
                    Condition::Empty => Some("No records to show."),
                    _ if items.is_empty() => Some("No records match this filter."),
                    _ => None,
                };
                if let Some(reason) = reason {
                    return panel
                        .child(kit.notice(reason, Tone::Neutral))
                        .into_any_element();
                }
                panel
                    .children(items.into_iter().map(|row| {
                        let row_id = row.id;
                        let active = state.and_then(|state| state.id) == Some(row_id);
                        let caption = if row.done { Filter::Done } else { Filter::Open };
                        kit.record_row(
                            element(&format!("record-{row_id}")),
                            row.title.clone(),
                            row.status
                                .as_deref()
                                .unwrap_or_else(|| caption.label(source)),
                            if row.done {
                                Tone::Success
                            } else if row.urgent {
                                Tone::Warning
                            } else {
                                Tone::Neutral
                            },
                            active,
                            self.intents.on(
                                surface,
                                Intent::Select {
                                    screen,
                                    source,
                                    record: row_id,
                                },
                            ),
                        )
                    }))
                    .into_any_element()
            }
            Component::Record { label, source } => {
                let panel = kit
                    .panel()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(kit.caption(label.clone()));
                if matches!(self.condition, Condition::Loading | Condition::Empty) {
                    return panel
                        .child(kit.secondary("No record is available."))
                        .into_any_element();
                }
                let Some(row) = self.view.record(screen, *source, self.rows(*source)) else {
                    return panel
                        .child(kit.heading("No record selected"))
                        .child(kit.secondary("Choose a row to see its details."))
                        .into_any_element();
                };
                panel
                    .child(kit.heading(row.title.clone()))
                    .child(kit.secondary(row.detail.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(kit.badge(row.meta.clone(), Tone::Neutral))
                            .child(kit.caption(format!("Rev {}", row.revision))),
                    )
                    .into_any_element()
            }
            Component::Button {
                label,
                action,
                tone,
            } => {
                let action = *action;
                let allowed = self.project.is_none_or(|(tools, source)| {
                    tools.rules.get(&id).is_none_or(|rule| {
                        self.rule_result(screen, action.source().unwrap_or(source), *rule)
                            .0
                    })
                });
                if let Action::Navigate { screen: target } = action
                    && allowed
                    && tone.is_none_or(|tone| tone == Tone::Neutral)
                {
                    observed.enabled = Some(true);
                    return kit
                        .tab(
                            element("navigation"),
                            label.clone(),
                            target == screen,
                            self.intents.on(
                                surface,
                                Intent::Activate {
                                    screen,
                                    node: id,
                                    action,
                                    record: None,
                                },
                            ),
                        )
                        .into_any_element();
                }
                let selected = action
                    .source()
                    .and_then(|source| self.view.record(screen, source, self.rows(source)));
                let command = match selected {
                    Some(record)
                        if !record.done
                            && (matches!(surface, Surface::Live(_)) || self.simulate) =>
                    {
                        Some(RecordCommand {
                            surface,
                            node: id,
                            record: record.id,
                            record_revision: record.revision,
                            action,
                        })
                    }
                    _ => None,
                };
                let enabled = allowed
                    && match action {
                        Action::Navigate { .. } | Action::Present { .. } => true,
                        Action::Increment | Action::Reset => self.can_counter,
                        Action::AssignIncident | Action::ApproveRequest if self.simulate => {
                            selected.is_some_and(|row| !row.done)
                        }
                        _ => self.can_operate && command.is_some(),
                    };
                observed.enabled = Some(enabled);
                if let Some(command) = command.filter(|command| Some(*command) == self.confirmation)
                {
                    // Workflow confirmation is trusted chrome, not a skin surface.
                    let kit = Tokens::from(self.theme);
                    return kit
                        .panel()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(kit.heading(format!("Approve request #{}?", command.record)))
                        .child(kit.secondary(
                            "Approval reserves stock. The server rechecks availability.",
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(kit.control(
                                    element("confirm"),
                                    "Confirm approval",
                                    Tone::Accent,
                                    false,
                                    enabled,
                                    self.intents.on(surface, Intent::Confirm(command)),
                                ))
                                .child(kit.control(
                                    element("cancel"),
                                    "Cancel",
                                    Tone::Neutral,
                                    false,
                                    true,
                                    self.intents.on(surface, Intent::CancelConfirmation),
                                )),
                        )
                        .into_any_element();
                }
                kit.control(
                    element("action"),
                    label.clone(),
                    tone.unwrap_or(Tone::Neutral),
                    false,
                    enabled,
                    self.intents.on(
                        surface,
                        Intent::Activate {
                            screen,
                            node: id,
                            action,
                            record: selected.map(|row| (row.id, row.revision)),
                        },
                    ),
                )
                .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_carries_a_selection_and_toggles_without_changing_the_page() {
        let mut view = ViewState::default();
        view.screen = Some(1);
        view.select(1, DataSet::Incidents, 5);
        let opened = Opened {
            origin: (1, 2),
            screen: 3,
            mode: OpenAs::Drawer,
        };
        view.open(opened);
        assert_eq!(view.screen, Some(1));
        assert_eq!(view.selected(3), vec![(DataSet::Incidents, 5)]);
        view.open(opened);
        assert!(view.opened.is_none());
    }

    #[test]
    fn simulated_actions_update_only_their_sample_state_and_reject_stale_records() {
        let mut preview = SampleState::default();
        let other = SampleState::default();
        preview.counter_action(Action::Increment);
        assert_eq!(preview.counter, other.counter + 1);
        let command = RecordCommand {
            surface: Surface::Draft,
            node: 4,
            record: 1,
            record_revision: 1,
            action: Action::ApproveRequest,
        };
        assert_eq!(preview.record_action(command), Ok(()));
        assert_eq!(preview.projection.stock, Some(2));
        assert!(preview.record_action(command).is_err());
        assert_eq!(other.projection.stock, Some(4));
        assert!(!other.projection.requests[0].done);
    }

    #[test]
    fn published_layout_edits_keep_selection_and_filter_by_screen_and_source() {
        let mut interface = crabtime_domain::lab::workspace_example();
        let mut view = ViewState::default();
        view.adopt(&interface);
        let screen = view.screen.unwrap();
        view.records.insert(
            (screen, DataSet::Incidents),
            Selection {
                id: Some(2),
                filter: Filter::Done,
            },
        );
        interface.screen_mut(screen).unwrap().sections.swap(2, 3);
        view.adopt(&interface);
        assert_eq!(
            view.record(
                screen,
                DataSet::Incidents,
                Projection::example().rows(DataSet::Incidents)
            )
            .unwrap()
            .id,
            2
        );
        assert_eq!(
            view.records[&(screen, DataSet::Incidents)].filter,
            Filter::Done
        );
        assert!(
            view.record(
                screen,
                DataSet::Inventory,
                Projection::example().rows(DataSet::Inventory)
            )
            .is_none()
        );
    }
}
