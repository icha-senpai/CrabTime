use super::{Action, Component, Interface, KIT_VERSION, Layout, Node, Screen, Section};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    AfterHours,
    Operations,
    Paper,
}

impl Theme {
    pub const ALL: [Self; 3] = [Self::AfterHours, Self::Operations, Self::Paper];

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AfterHours => "After Hours",
            Self::Operations => "Operations",
            Self::Paper => "Paper",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

impl Tone {
    pub const ALL: [Self; 5] = [
        Self::Neutral,
        Self::Accent,
        Self::Success,
        Self::Warning,
        Self::Danger,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Neutral => "Quiet",
            Self::Accent => "Accent",
            Self::Success => "Success",
            Self::Warning => "Warning",
            Self::Danger => "Danger",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataSet {
    Incidents,
    Inventory,
    Native(u16),
}

impl DataSet {
    pub const ALL: [Self; 2] = [Self::Incidents, Self::Inventory];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Incidents => "Incidents",
            Self::Inventory => "Inventory",
            Self::Native(_) => "Native source",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    OpenIncidents,
    AssignedIncidents,
    PendingRequests,
    ApprovedRequests,
    StockRemaining,
}

impl Metric {
    pub fn source(self) -> DataSet {
        match self {
            Self::OpenIncidents | Self::AssignedIncidents => DataSet::Incidents,
            Self::PendingRequests | Self::ApprovedRequests | Self::StockRemaining => {
                DataSet::Inventory
            }
        }
    }
    pub const ALL: [Self; 5] = [
        Self::OpenIncidents,
        Self::AssignedIncidents,
        Self::PendingRequests,
        Self::ApprovedRequests,
        Self::StockRemaining,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenIncidents => "Unassigned incidents",
            Self::AssignedIncidents => "Assigned incidents",
            Self::PendingRequests => "Pending requests",
            Self::ApprovedRequests => "Approved requests",
            Self::StockRemaining => "Units available",
        }
    }
}

impl Action {
    pub const SERVER_ACTIONS: [Self; 4] = [
        Self::AssignIncident,
        Self::ApproveRequest,
        Self::Increment,
        Self::Reset,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AssignIncident => "Assign incident",
            Self::ApproveRequest => "Approve request",
            Self::Increment => "Increment counter",
            Self::Reset => "Reset counter",
            Self::Navigate { .. } | Self::Present { .. } => "Open screen",
            Self::Native { .. } => "Native record action",
        }
    }

    pub fn source(self) -> Option<DataSet> {
        match self {
            Self::AssignIncident => Some(DataSet::Incidents),
            Self::ApproveRequest => Some(DataSet::Inventory),
            Self::Native { source, .. } => Some(DataSet::Native(source)),
            _ => None,
        }
    }
}

/// An authoring view of the existing wire fields, not a new protocol type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Records(DataSet),
    Measure(Metric),
    Trigger(Action),
}

impl Component {
    pub fn binding(&self) -> Option<Binding> {
        match self {
            Self::Progress { source, .. }
            | Self::Filter { source, .. }
            | Self::Collection { source, .. }
            | Self::Record { source, .. } => Some(Binding::Records(*source)),
            Self::Metric { metric, .. } => Some(Binding::Measure(*metric)),
            Self::Button { action, .. } => Some(Binding::Trigger(*action)),
            _ => None,
        }
    }

    pub fn bind(&mut self, binding: Binding) {
        match (self, binding) {
            (
                Self::Progress { source, .. }
                | Self::Filter { source, .. }
                | Self::Collection { source, .. }
                | Self::Record { source, .. },
                Binding::Records(value),
            ) => *source = value,
            (Self::Metric { metric, .. }, Binding::Measure(value)) => *metric = value,
            (Self::Button { action, .. }, Binding::Trigger(value)) => *action = value,
            _ => {}
        }
    }

    pub fn required_collection(&self) -> Option<DataSet> {
        match self {
            Self::Filter { source, .. } | Self::Record { source, .. } => Some(*source),
            Self::Button { action, .. } => action.source(),
            _ => None,
        }
    }

    pub fn tone(&self) -> Option<Tone> {
        match self {
            Self::Badge { tone, .. } | Self::Notice { tone, .. } => Some(*tone),
            Self::Button { tone, .. } => Some(tone.unwrap_or(Tone::Neutral)),
            _ => None,
        }
    }

    pub fn set_tone(&mut self, value: Tone) {
        match self {
            Self::Badge { tone, .. } | Self::Notice { tone, .. } => *tone = value,
            Self::Button { tone, .. } => *tone = Some(value),
            _ => {}
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Self::Text { label }
            | Self::Counter { label }
            | Self::Button { label, .. }
            | Self::Heading { label }
            | Self::Badge { label, .. }
            | Self::Notice { label, .. }
            | Self::Metric { label, .. }
            | Self::Progress { label, .. }
            | Self::Filter { label, .. }
            | Self::Collection { label, .. }
            | Self::Record { label, .. } => label,
        }
    }

    pub fn set_label(&mut self, text: String) {
        match self {
            Self::Text { label }
            | Self::Counter { label }
            | Self::Button { label, .. }
            | Self::Heading { label }
            | Self::Badge { label, .. }
            | Self::Notice { label, .. }
            | Self::Metric { label, .. }
            | Self::Progress { label, .. }
            | Self::Filter { label, .. }
            | Self::Collection { label, .. }
            | Self::Record { label, .. } => *label = text,
        }
    }

    pub fn is_legacy(&self) -> bool {
        matches!(
            self,
            Self::Text { .. }
                | Self::Counter { .. }
                | Self::Button {
                    tone: None,
                    action: Action::Navigate { .. } | Action::Increment | Action::Reset,
                    ..
                }
        )
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Text { .. } => "Text",
            Self::Counter { .. } => "Counter",
            Self::Button { .. } => "Button",
            Self::Heading { .. } => "Heading",
            Self::Badge { .. } => "Badge",
            Self::Notice { .. } => "Notice",
            Self::Metric { .. } => "Metric card",
            Self::Progress { .. } => "Progress",
            Self::Filter { .. } => "Filter",
            Self::Collection { .. } => "Collection",
            Self::Record { .. } => "Record details",
        }
    }
}

impl Screen {
    /// First bound control whose matching collection is absent on this screen.
    pub fn missing_collection(&self) -> Option<(&Node, DataSet)> {
        let nodes = || self.sections.iter().flat_map(|section| &section.nodes);
        nodes().find_map(|node| {
            let source = node.component.required_collection()?;
            let present = nodes().any(|other| matches!(other.component, Component::Collection { source: found, .. } if found == source));
            (!present).then_some((node, source))
        })
    }
}

pub const TRIAGE: u16 = 101;
pub const APPROVALS: u16 = 102;
pub const DASHBOARD: u16 = 103;

pub fn blank_workspace() -> Interface {
    Interface {
        project: None,
        version: KIT_VERSION,
        chrome: Default::default(),
        home: TRIAGE,
        theme: Theme::Operations,
        screens: vec![Screen {
            id: TRIAGE,
            title: "Untitled workspace".into(),
            sections: vec![],
        }],
    }
}

/// The three workspace templates are data, using exactly the same schema as a
/// draft assembled in the workbench.
pub fn workspace_example() -> Interface {
    use self::Metric as M;
    use Component::*;
    use DataSet::*;

    fn nav() -> Vec<Component> {
        [
            (TRIAGE, "Incident triage"),
            (APPROVALS, "Inventory approvals"),
            (DASHBOARD, "Dashboard"),
        ]
        .map(|(screen, label)| Component::Button {
            label: label.into(),
            action: Action::Navigate { screen },
            tone: Some(Tone::Neutral),
        })
        .into()
    }
    let mut next = 0;
    let mut section = |id, layout, components: Vec<Component>| Section {
        id,
        layout,
        nodes: components
            .into_iter()
            .map(|component| {
                next += 1;
                Node {
                    id: next,
                    component,
                }
            })
            .collect(),
    };
    Interface {
        project: None,
        version: KIT_VERSION,
        chrome: Default::default(),
        home: TRIAGE,
        theme: Theme::Operations,
        screens: vec![
            Screen {
                id: TRIAGE,
                title: "Incident triage".into(),
                sections: vec![
                    section(1, Layout::Row, nav()),
                    section(2, Layout::Grid, vec![
                        Metric { label: "Unassigned".into(), metric: M::OpenIncidents },
                        Metric { label: "Assigned".into(), metric: M::AssignedIncidents },
                    ]),
                    section(3, Layout::Stack, vec![Filter { label: "Queue status".into(), source: Incidents }]),
                    section(4, Layout::Split, vec![
                        Collection { label: "Incident queue".into(), source: Incidents },
                        Record { label: "Incident details".into(), source: Incidents },
                    ]),
                    section(5, Layout::Row, vec![
                        Button { label: "Assign to me".into(), action: Action::AssignIncident, tone: Some(Tone::Accent) },
                    ]),
                ],
            },
            Screen {
                id: APPROVALS,
                title: "Inventory approvals".into(),
                sections: vec![
                    section(1, Layout::Row, nav()),
                    section(2, Layout::Grid, vec![
                        Metric { label: "Units available".into(), metric: M::StockRemaining },
                        Metric { label: "Awaiting approval".into(), metric: M::PendingRequests },
                    ]),
                    section(3, Layout::Stack, vec![Filter { label: "Request status".into(), source: Inventory }]),
                    section(4, Layout::Split, vec![
                        Collection { label: "Requests".into(), source: Inventory },
                        Record { label: "Approval review".into(), source: Inventory },
                    ]),
                    section(5, Layout::Stack, vec![
                        Notice { label: "Approval reserves stock. The server rechecks availability before committing.".into(), tone: Tone::Warning },
                        Button { label: "Review and approve".into(), action: Action::ApproveRequest, tone: Some(Tone::Accent) },
                    ]),
                ],
            },
            Screen {
                id: DASHBOARD,
                title: "Operations dashboard".into(),
                sections: vec![
                    section(1, Layout::Row, nav()),
                    section(2, Layout::Grid, vec![
                        Metric { label: "Unassigned incidents".into(), metric: M::OpenIncidents },
                        Metric { label: "Approved requests".into(), metric: M::ApprovedRequests },
                        Metric { label: "Units available".into(), metric: M::StockRemaining },
                    ]),
                    section(3, Layout::Split, vec![
                        Progress { label: "Incident assignment".into(), source: Incidents },
                        Progress { label: "Request fulfillment".into(), source: Inventory },
                    ]),
                ],
            },
        ],
    }
}

/// An offline-ready pattern for trying the same destination in each host.
pub fn presentation_example() -> Interface {
    use super::{OpenAs, Presentation, WorkspaceChrome};
    let buttons = OpenAs::ALL
        .into_iter()
        .enumerate()
        .map(|(index, mode)| Node {
            id: index as u16 + 1,
            component: Component::Button {
                label: mode.label().into(),
                action: Action::open(
                    2,
                    Presentation {
                        default: mode,
                        ..Presentation::default()
                    },
                ),
                tone: Some(Tone::Accent),
            },
        })
        .collect();
    Interface {
        project: None,
        version: KIT_VERSION,
        home: 1,
        theme: Theme::Operations,
        chrome: WorkspaceChrome {
            screen_tabs: true,
            ..WorkspaceChrome::default()
        },
        screens: vec![
            Screen {
                id: 1,
                title: "Presentation test".into(),
                sections: vec![Section {
                    id: 1,
                    layout: Layout::Row,
                    nodes: buttons,
                }],
            },
            Screen {
                id: 2,
                title: "Sample details".into(),
                sections: vec![Section {
                    id: 1,
                    layout: Layout::Row,
                    nodes: vec![
                        Node {
                            id: 6,
                            component: Component::Counter {
                                label: "Detail counter".into(),
                            },
                        },
                        Node {
                            id: 7,
                            component: Component::Button {
                                label: "Increment".into(),
                                action: Action::Increment,
                                tone: Some(Tone::Accent),
                            },
                        },
                    ],
                }],
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspaces_round_trip_with_three_distinct_screens() {
        let kit = workspace_example();
        assert_eq!(Interface::decode(&kit.encode().unwrap()), Ok(kit.clone()));
        assert!(kit.screen(TRIAGE).is_some());
        assert!(kit.screen(APPROVALS).is_some());
        assert!(kit.screen(DASHBOARD).is_some());
    }

    #[test]
    fn action_and_filter_cannot_bind_to_a_missing_or_different_collection() {
        let mut kit = workspace_example();
        let screen = kit.screen_mut(TRIAGE).unwrap();
        let node = &mut screen.sections[3].nodes[0];
        node.component = Component::Collection {
            label: "Wrong source".into(),
            source: DataSet::Inventory,
        };
        assert!(kit.encode().is_err());
        assert!(blank_workspace().encode().is_err());
    }
}
