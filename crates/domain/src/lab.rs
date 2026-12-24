//! The Dynamic UI contract. Both the publishing reducer and the client
//! validate the same description before using it.
mod kit;
pub use kit::*;
pub mod dock;
pub mod project;
pub mod runtime;
pub mod shared;
pub mod skin;

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const INSTANCE: u8 = 0;
pub const SCHEMA_VERSION: u16 = 1;
pub const KIT_VERSION: u16 = 2;
pub const MAX_REVISION_BYTES: usize = 16 * 1024;
const MAX_SCREENS: usize = 6;
const MAX_SECTIONS: usize = 6;
const MAX_NODES: usize = 64;
const MAX_LABEL_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interface {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<project::Application>,
    pub version: u16,
    pub home: u16,
    #[serde(default, skip_serializing_if = "Theme::is_default")]
    pub theme: Theme,
    #[serde(default, skip_serializing_if = "WorkspaceChrome::is_default")]
    pub chrome: WorkspaceChrome,
    pub screens: Vec<Screen>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorkspaceChrome {
    pub screen_tabs: bool,
    pub builder_tools: [BuilderTool; 3],
}

impl WorkspaceChrome {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for WorkspaceChrome {
    fn default() -> Self {
        Self {
            screen_tabs: false,
            builder_tools: BuilderTool::ALL,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuilderTool {
    Outline,
    Properties,
    Add,
}

impl BuilderTool {
    pub const ALL: [Self; 3] = [Self::Outline, Self::Properties, Self::Add];

    pub fn label(self) -> &'static str {
        match self {
            Self::Outline => "Outline",
            Self::Properties => "Properties",
            Self::Add => "Add",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Screen {
    pub id: u16,
    pub title: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: u16,
    pub layout: Layout,
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Stack,
    Row,
    Split,
    Grid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: u16,
    pub component: Component,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Component {
    Text {
        label: String,
    },
    Counter {
        label: String,
    },
    Button {
        label: String,
        action: Action,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tone: Option<Tone>,
    },
    Heading {
        label: String,
    },
    Badge {
        label: String,
        tone: Tone,
    },
    Notice {
        label: String,
        tone: Tone,
    },
    Metric {
        label: String,
        metric: Metric,
    },
    Progress {
        label: String,
        source: DataSet,
    },
    Filter {
        label: String,
        source: DataSet,
    },
    Collection {
        label: String,
        source: DataSet,
    },
    Record {
        label: String,
        source: DataSet,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Action {
    Navigate {
        screen: u16,
    },
    Present {
        screen: u16,
        appearance: Presentation,
    },
    Increment,
    Reset,
    AssignIncident,
    ApproveRequest,
    Native {
        source: u16,
        action: u16,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenAs {
    #[default]
    Page,
    Expandable,
    Drawer,
    Modal,
    SeparateWindow,
}

impl OpenAs {
    pub const ALL: [Self; 5] = [
        Self::Page,
        Self::Expandable,
        Self::Drawer,
        Self::Modal,
        Self::SeparateWindow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Page => "Page",
            Self::Expandable => "Expandable panel",
            Self::Drawer => "Drawer",
            Self::Modal => "Modal",
            Self::SeparateWindow => "Popup / window",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Presentation {
    pub default: OpenAs,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<OpenAs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop: Option<OpenAs>,
}

impl Presentation {
    pub fn resolve(self, browser: bool) -> OpenAs {
        (if browser { self.browser } else { self.desktop }).unwrap_or(self.default)
    }
}

impl Action {
    pub fn destination(self) -> Option<(u16, Presentation)> {
        match self {
            Self::Navigate { screen } => Some((screen, Presentation::default())),
            Self::Present { screen, appearance } => Some((screen, appearance)),
            _ => None,
        }
    }

    pub fn open(screen: u16, appearance: Presentation) -> Self {
        if appearance == Presentation::default() {
            Self::Navigate { screen }
        } else {
            Self::Present { screen, appearance }
        }
    }
}

impl Interface {
    pub fn decode(body: &str) -> Result<Self, &'static str> {
        if body.len() > MAX_REVISION_BYTES {
            return Err("Interface exceeds the revision size limit");
        }
        let interface: Self = serde_json::from_str(body).map_err(|_| "Invalid interface format")?;
        interface.validate()?;
        Ok(interface)
    }

    pub fn encode(&self) -> Result<String, &'static str> {
        self.validate()?;
        let body = serde_json::to_string(self).map_err(|_| "Could not encode interface")?;
        if body.len() > MAX_REVISION_BYTES {
            return Err("Interface exceeds the revision size limit");
        }
        Ok(body)
    }

    pub fn screen_mut(&mut self, id: u16) -> Option<&mut Screen> {
        self.screens.iter_mut().find(|screen| screen.id == id)
    }

    pub fn screen(&self, id: u16) -> Option<&Screen> {
        self.screens.iter().find(|screen| screen.id == id)
    }

    /// Publication policy is separate from decoding. Old layouts must still
    /// load for editing and historical rollback, even if they have orphans.
    pub fn reachable_screens(&self) -> BTreeSet<u16> {
        let mut reached = BTreeSet::new();
        let mut pending = vec![self.home];
        while let Some(id) = pending.pop() {
            let Some(screen) = self.screen(id) else {
                continue;
            };
            if !reached.insert(id) {
                continue;
            }
            if self.chrome.screen_tabs {
                return self.screens.iter().map(|s| s.id).collect();
            }
            for node in screen.sections.iter().flat_map(|section| &section.nodes) {
                if let Component::Button { action, .. } = node.component
                    && let Some((target, _)) = action.destination()
                {
                    pending.push(target);
                }
            }
        }
        reached
    }

    pub fn publication_payload(&self) -> Result<String, &'static str> {
        let payload = self.encode()?;
        if let Some(app) = &self.project {
            for module in &app.tools.modules {
                module.verify()?;
            }
        }
        if self.reachable_screens().len() != self.screens.len() {
            return Err("Unreachable screen: add navigation from home or enable screen tabs");
        }
        Ok(payload)
    }

    pub fn action(&self, node_id: u16) -> Option<Action> {
        self.screens
            .iter()
            .flat_map(|screen| &screen.sections)
            .flat_map(|section| &section.nodes)
            .find_map(|node| match node.component {
                Component::Button { action, .. } if node.id == node_id => Some(action),
                _ => None,
            })
    }

    /// Check availability separately from structural validation: a draft may
    /// outlive its server, but publication may not bind to an absent capability.
    pub fn validate_native(
        &self,
        has_source: impl Fn(u16) -> bool,
        has_action: impl Fn(u16, u16) -> bool,
    ) -> Result<(), &'static str> {
        if let Some(app) = &self.project
            && let DataSet::Native(id) = app.source
            && !has_source(id)
        {
            return Err("The application data source is not installed");
        }
        for node in self
            .screens
            .iter()
            .flat_map(|screen| &screen.sections)
            .flat_map(|section| &section.nodes)
        {
            match node.component.binding() {
                Some(Binding::Records(DataSet::Native(source))) if !has_source(source) => {
                    return Err("A native data source in this layout is not installed");
                }
                Some(Binding::Trigger(Action::Native { source, action }))
                    if !has_action(source, action) =>
                {
                    return Err("A native action in this layout is not installed");
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), &'static str> {
        if let Some(app) = &self.project {
            app.validate(self)?;
        }
        if !matches!(self.version, SCHEMA_VERSION | KIT_VERSION) {
            return Err("Unsupported interface version");
        }
        if self.version == SCHEMA_VERSION && !self.theme.is_default() {
            return Err("Themes require interface version 2");
        }
        if self.version == SCHEMA_VERSION && !self.chrome.is_default() {
            return Err("Workspace chrome requires interface version 2");
        }
        if !BuilderTool::ALL
            .iter()
            .all(|tool| self.chrome.builder_tools.contains(tool))
        {
            return Err("Builder tools must include Outline, Properties and Add exactly once");
        }
        if self.screens.is_empty() || self.screens.len() > MAX_SCREENS {
            return Err("Invalid number of screens");
        }
        let mut screens = BTreeSet::new();
        let mut node_ids = BTreeSet::new();
        let mut destinations = BTreeSet::new();
        for screen in &self.screens {
            insert_id(&mut screens, screen.id)?;
            validate_label(&screen.title)?;
            if screen.sections.is_empty() || screen.sections.len() > MAX_SECTIONS {
                return Err("Invalid number of sections");
            }
            let mut sections = BTreeSet::new();
            for section in &screen.sections {
                insert_id(&mut sections, section.id)?;
                if self.version == SCHEMA_VERSION
                    && matches!(section.layout, Layout::Split | Layout::Grid)
                {
                    return Err("This layout requires interface version 2");
                }
                if section.nodes.is_empty() {
                    return Err("A section must contain a component");
                }
                for node in &section.nodes {
                    insert_id(&mut node_ids, node.id)?;
                    if node_ids.len() > MAX_NODES {
                        return Err("Too many components");
                    }
                    if self.version == SCHEMA_VERSION && !node.component.is_legacy() {
                        return Err("This component or action requires interface version 2");
                    }
                    if let Component::Button { action, .. } = node.component
                        && let Some((screen, _)) = action.destination()
                    {
                        destinations.insert(screen);
                    }
                    validate_label(node.component.label())?;
                }
            }
            if screen.missing_collection().is_some() {
                return Err(
                    "Filters, record details and record actions need a matching collection on the same screen",
                );
            }
        }
        if !screens.contains(&self.home) {
            return Err("Home screen does not exist");
        }
        if !destinations.is_subset(&screens) {
            return Err("Navigation target does not exist");
        }
        Ok(())
    }
}

fn insert_id(ids: &mut BTreeSet<u16>, id: u16) -> Result<(), &'static str> {
    if id == 0 || !ids.insert(id) {
        return Err("Component, screen and section IDs must be non-zero and unique in scope");
    }
    Ok(())
}

pub fn validate_label(label: &str) -> Result<(), &'static str> {
    if label.trim().is_empty()
        || label.chars().count() > MAX_LABEL_CHARS
        || label.chars().any(char::is_control)
    {
        return Err("Invalid screen title or component label");
    }
    Ok(())
}

/// Example content used by the publisher controls, never by the renderer.
pub fn example(alternate: bool) -> String {
    fn node(id: u16, component: Component) -> Node {
        Node { id, component }
    }
    fn button(id: u16, label: &str, action: Action) -> Node {
        node(
            id,
            Component::Button {
                label: label.into(),
                action,
                tone: None,
            },
        )
    }
    let mut controls = vec![
        button(3, "Increment", Action::Increment),
        button(4, "Details", Action::Navigate { screen: 2 }),
    ];
    if alternate {
        controls.reverse();
    }
    serde_json::to_string(&Interface {
        project: None,
        version: SCHEMA_VERSION,
        home: 1,
        theme: Theme::default(),
        chrome: WorkspaceChrome::default(),
        screens: vec![
            Screen {
                id: 1,
                title: if alternate {
                    "Live scoreboard"
                } else {
                    "Shared counter"
                }
                .into(),
                sections: vec![
                    Section {
                        id: 1,
                        layout: Layout::Stack,
                        nodes: vec![
                            node(
                                1,
                                Component::Text {
                                    label: "This screen is rendered from a published revision."
                                        .into(),
                                },
                            ),
                            node(
                                2,
                                Component::Counter {
                                    label: "Total".into(),
                                },
                            ),
                        ],
                    },
                    Section {
                        id: 2,
                        layout: if alternate {
                            Layout::Stack
                        } else {
                            Layout::Row
                        },
                        nodes: controls,
                    },
                ],
            },
            Screen {
                id: 2,
                title: "Counter details".into(),
                sections: vec![Section {
                    id: 1,
                    layout: Layout::Stack,
                    nodes: vec![
                        node(
                            5,
                            Component::Counter {
                                label: "Current total".into(),
                            },
                        ),
                        button(6, "Reset counter", Action::Reset),
                        button(7, "Back to counter", Action::Navigate { screen: 1 }),
                    ],
                }],
            },
        ],
    })
    .expect("the Dynamic UI example contains only serializable fields")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orphaned_screen_is_readable_but_not_publishable() {
        let mut app = presentation_example();
        app.chrome.screen_tabs = false;
        app.home = 2;
        let old = app.encode().unwrap();
        assert_eq!(Interface::decode(&old).unwrap(), app);
        assert!(app.publication_payload().is_err());
        app.chrome.screen_tabs = true;
        assert!(app.publication_payload().is_ok());
        app.chrome.screen_tabs = false;
        app.home = 1;
        assert!(app.publication_payload().is_ok());
    }

    #[test]
    fn presentation_targets_and_host_overrides_round_trip() {
        let mut layout = presentation_example();
        let appearance = Presentation {
            default: OpenAs::Drawer,
            browser: Some(OpenAs::SeparateWindow),
            desktop: None,
        };
        let action = Action::open(2, appearance);
        layout.screens[0].sections[0].nodes[0]
            .component
            .bind(Binding::Trigger(action));
        let decoded = Interface::decode(&serde_json::to_string(&layout).unwrap()).unwrap();
        assert_eq!(decoded.action(1), Some(action));
        assert_eq!(appearance.resolve(true), OpenAs::SeparateWindow);
        assert_eq!(appearance.resolve(false), OpenAs::Drawer);
        assert_eq!(action.source(), None);
        assert_eq!(
            Action::open(2, Presentation::default()),
            Action::Navigate { screen: 2 }
        );
        layout.screens.pop();
        assert_eq!(layout.validate(), Err("Navigation target does not exist"));
    }

    #[test]
    fn editable_chrome_never_removes_a_builder_tool() {
        let mut layout = presentation_example();
        layout.chrome.builder_tools.rotate_right(1);
        assert_eq!(
            Interface::decode(&serde_json::to_string(&layout).unwrap()).unwrap(),
            layout
        );
        layout.chrome.builder_tools = [BuilderTool::Add; 3];
        assert!(layout.validate().is_err());
        let legacy = example(false);
        assert!(!legacy.contains("\"chrome\""));
        assert_eq!(
            Interface::decode(&legacy).unwrap().chrome,
            WorkspaceChrome::default()
        );
    }

    #[test]
    fn both_examples_use_stable_ids_and_typed_actions() {
        let a = Interface::decode(&example(false)).unwrap();
        let b = Interface::decode(&example(true)).unwrap();
        assert_eq!(a.home, b.home);
        assert_ne!(a.screen(1).unwrap().title, b.screen(1).unwrap().title);
        assert_ne!(
            a.screen(1).unwrap().sections[1].layout,
            b.screen(1).unwrap().sections[1].layout
        );
        assert_eq!(a.action(3), Some(Action::Increment));
        assert_eq!(b.action(4), Some(Action::Navigate { screen: 2 }));
        assert_eq!(b.action(6), Some(Action::Reset));
        assert_eq!(a.action(2), None);
    }

    #[test]
    fn refuses_oversized_unknown_and_invalid_definitions() {
        let body = example(false);
        for (case, invalid) in [
            ("size limit", " ".repeat(MAX_REVISION_BYTES + 1)),
            ("version", body.replace("\"version\":1", "\"version\":99")),
            ("home route", body.replace("\"home\":1", "\"home\":99")),
            (
                "navigation target",
                body.replace("\"screen\":2", "\"screen\":99"),
            ),
            ("duplicate node", body.replace("\"id\":7", "\"id\":3")),
            ("reserved node", body.replace("\"id\":7", "\"id\":0")),
            (
                "unknown action",
                body.replace("\"kind\":\"increment\"", "\"kind\":\"run_code\""),
            ),
            (
                "unknown action field",
                body.replace(
                    "\"kind\":\"increment\"",
                    "\"kind\":\"increment\",\"amount\":100",
                ),
            ),
            (
                "unknown component field",
                body.replace(
                    "\"label\":\"Total\"",
                    "\"label\":\"Total\",\"binding\":\"arbitrary\"",
                ),
            ),
            (
                "control character label",
                body.replace("\"Total\"", "\"\\n\""),
            ),
        ] {
            assert!(Interface::decode(&invalid).is_err(), "accepted {case}");
        }
    }
}
