use super::kit::Tokens;
use crate::Board;
use crabtime_domain::lab::{
    Action, Binding, Component, DataSet, Interface, Layout, Metric, Node, Theme, Tone,
};
use crabtime_stdb_client::{LabNativeSource, LabWrite, NativeRows, WorkbenchRows};
use gpui::{AnyElement, Context, Div, ElementId, div, prelude::*, px};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum Filter {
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
}

#[derive(Default)]
struct Selection {
    id: Option<u16>,
    filter: Filter,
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
    }

    fn record<'a>(&self, screen: u16, source: DataSet, rows: &'a [Record]) -> Option<&'a Record> {
        let id = self.records.get(&(screen, source))?.id?;
        rows.iter().find(|row| row.id == id)
    }
}

#[derive(Default)]
pub(super) struct Projection {
    incidents: Vec<Record>,
    requests: Vec<Record>,
    stock: Option<u16>,
}

pub(super) struct Record {
    id: u16,
    revision: u64,
    title: String,
    detail: String,
    done: bool,
    urgent: bool,
    meta: String,
    status: Option<String>,
}

#[derive(Default)]
pub(super) struct NativeProjection {
    pub sources: Vec<LabNativeSource>,
    records: BTreeMap<u16, Vec<Record>>,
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
            });
        }
        Self {
            sources: rows.sources,
            records,
        }
    }
}

impl NativeProjection {
    pub fn source(&self, id: u16) -> Option<&LabNativeSource> {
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
            }],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RecordCommand {
    pub layout: u64,
    pub node: u16,
    pub record: u16,
    pub record_revision: u64,
    pub action: Action,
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

pub(super) struct Renderer<'a> {
    pub surface: Surface,
    pub theme: Theme,
    pub skin: Option<Tokens>,
    pub view: &'a ViewState,
    pub projection: &'a Projection,
    pub native: &'a NativeProjection,
    pub condition: Condition,
    pub can_operate: bool,
    pub can_counter: bool,
    pub counter: Option<u64>,
    pub confirmation: Option<RecordCommand>,
}

impl Renderer<'_> {
    fn rows(&self, source: DataSet) -> &[Record] {
        match source {
            DataSet::Native(id) => self.native.records.get(&id).map_or(&[], Vec::as_slice),
            _ => self.projection.rows(source),
        }
    }

    pub fn interface(&self, interface: &Interface, cx: &mut Context<Board>) -> Div {
        self.render_interface(interface, None, cx)
    }

    pub fn editor_interface(
        &self,
        interface: &Interface,
        selection: EditSelection,
        cx: &mut Context<Board>,
    ) -> Div {
        self.render_interface(interface, Some(selection), cx)
    }

    fn render_interface(
        &self,
        interface: &Interface,
        editing: Option<EditSelection>,
        cx: &mut Context<Board>,
    ) -> Div {
        let tokens = self.skin.unwrap_or_else(|| self.theme.into());
        let mut canvas = tokens.canvas();
        let screen_id = editing
            .map(|selection| selection.screen)
            .or(self.view.screen);
        let Some(screen) = interface.screen(screen_id.unwrap_or(interface.home)) else {
            return canvas.child(tokens.notice("No screen selected.", Tone::Neutral));
        };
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
                let mut element = self.component(screen.id, node, cx);
                if selected.is_some_and(|selection| selection.node == Some(node.id)) {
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

    pub fn component(&self, screen: u16, node: &Node, cx: &mut Context<Board>) -> AnyElement {
        let kit = self.skin.unwrap_or_else(|| self.theme.into());
        let available = match node.component.binding() {
            Some(Binding::Records(DataSet::Native(id))) => self.native.source(id).is_some(),
            Some(Binding::Trigger(Action::Native { source, action })) => {
                self.native.action(source, action)
            }
            _ => true,
        };
        if !available {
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
                                    cx.listener(move |board, _, _, cx| {
                                        if let Some(view) = board.dynamic_lab.view_mut(surface) {
                                            view.records
                                                .entry((screen, source))
                                                .or_default()
                                                .filter = filter;
                                            cx.notify();
                                        }
                                    }),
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
                let panel = kit.panel().flex().flex_col().gap_2().child(
                    kit.toolbar()
                        .child(kit.heading(label.clone()))
                        .child(kit.caption(format!(
                            "{} shown",
                            match self.condition {
                                Condition::Empty | Condition::Loading => 0,
                                _ => items.len(),
                            }
                        ))),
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
                            cx.listener(move |board, _, _, cx| {
                                if let Some(view) = board.dynamic_lab.view_mut(surface) {
                                    view.records.entry((screen, source)).or_default().id =
                                        Some(row_id);
                                    cx.notify();
                                }
                            }),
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
                if let Action::Navigate { screen: target } = action
                    && tone.is_none_or(|tone| tone == Tone::Neutral)
                {
                    return kit
                        .tab(
                            element("navigation"),
                            label.clone(),
                            target == screen,
                            cx.listener(move |board, _, _, cx| {
                                board.navigate_lab_preview(surface, target, cx);
                            }),
                        )
                        .into_any_element();
                }
                let selected = action
                    .source()
                    .and_then(|source| self.view.record(screen, source, self.rows(source)));
                let command = match (surface, selected) {
                    (Surface::Live(layout), Some(record)) if !record.done => Some(RecordCommand {
                        layout,
                        node: id,
                        record: record.id,
                        record_revision: record.revision,
                        action,
                    }),
                    _ => None,
                };
                let enabled = match action {
                    Action::Navigate { .. } => true,
                    Action::Increment | Action::Reset => self.can_counter,
                    _ => self.can_operate && command.is_some(),
                };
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
                                    cx.listener(move |board, _, _, cx| {
                                        if board.dynamic_lab.confirmation == Some(command) {
                                            board.dynamic_lab.confirmation = None;
                                            board.commit_record(command, cx);
                                            cx.notify();
                                        }
                                    }),
                                ))
                                .child(kit.control(
                                    element("cancel"),
                                    "Cancel",
                                    Tone::Neutral,
                                    false,
                                    true,
                                    cx.listener(|board, _, _, cx| {
                                        board.dynamic_lab.confirmation = None;
                                        cx.notify();
                                    }),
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
                    cx.listener(move |board, _, _, cx| match action {
                        Action::Navigate { screen } => {
                            board.navigate_lab_preview(surface, screen, cx);
                        }
                        Action::Increment | Action::Reset => {
                            if let Surface::Live(revision) = surface {
                                board.send_lab(revision, LabWrite::Invoke(id), cx);
                            }
                        }
                        Action::AssignIncident | Action::ApproveRequest | Action::Native { .. } => {
                            if let Some(command) = command {
                                board.request_record(command, cx);
                            }
                        }
                    }),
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
