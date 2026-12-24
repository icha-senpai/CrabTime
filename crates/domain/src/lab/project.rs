use super::dock::Pane;
use super::{DataSet, Interface, KIT_VERSION, dock::Dock};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stored atomically with the layout, never with host credentials or user preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Application {
    pub version: u16,
    pub tools: Tools,
    pub dock: Dock,
    pub source: DataSet,
}

impl Application {
    pub fn validate(&self, layout: &Interface) -> Result<(), &'static str> {
        super::runtime::validate(&self.tools.modules, layout)?;
        if layout.version != KIT_VERSION || self.version != 1 || !self.dock.valid() {
            return Err("Unsupported project version or invalid panel arrangement");
        }
        if let Some(body) = &self.tools.skin {
            super::skin::decode(body).map_err(|_| "The project skin is invalid")?;
        }
        if self
            .tools
            .rules
            .keys()
            .any(|id| layout.action(*id).is_none())
        {
            return Err("An application condition has lost its button");
        }
        for pane in Pane::ALL {
            if !self.tools.enabled(pane) && !self.dock.hidden.contains(&pane) {
                return Err("Panel is not enabled in this project");
            }
        }
        Ok(())
    }
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tools {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<super::runtime::Module>,
    pub navigator: bool,
    pub commands: bool,
    pub inspector: bool,
    pub table: bool,
    #[serde(default)]
    pub skin: Option<String>,
    #[serde(default)]
    pub large: bool,
    #[serde(default)]
    pub rules: BTreeMap<u16, Rule>,
    #[serde(skip)]
    pub descending: bool,
}
/// Presentation rules narrow UI availability; reducers still authorize all writes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Rule {
    AnyOpen,
    AllDone,
    HasSelection,
    AtLeastTwo,
}

impl Rule {
    pub const ALL: [Self; 4] = [
        Self::AnyOpen,
        Self::AllDone,
        Self::HasSelection,
        Self::AtLeastTwo,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::AnyOpen => "Open count > 0",
            Self::AllDone => "All rows done",
            Self::HasSelection => "Selection exists",
            Self::AtLeastTwo => "Open count >= 2",
        }
    }
    pub fn matches(self, total: usize, open: usize, selected: bool) -> bool {
        match self {
            Self::AnyOpen => open > 0,
            Self::AllDone => total > 0 && open == 0,
            Self::HasSelection => selected,
            Self::AtLeastTwo => open >= 2,
        }
    }
}

impl Tools {
    pub fn enabled(&self, pane: Pane) -> bool {
        match pane {
            Pane::Layers => self.navigator,
            Pane::Library => self.commands,
            Pane::Inspector => self.inspector,
            Pane::Activity => self.table,
            Pane::Editor => true,
        }
    }
    pub fn toggle(&mut self, pane: Pane) {
        let value = match pane {
            Pane::Layers => &mut self.navigator,
            Pane::Library => &mut self.commands,
            Pane::Inspector => &mut self.inspector,
            Pane::Activity => &mut self.table,
            Pane::Editor => return,
        };
        *value = !*value;
    }
    pub fn name(pane: Pane) -> &'static str {
        match pane {
            Pane::Layers => "Screens",
            Pane::Library => "Commands",
            Pane::Inspector => "Record inspector",
            Pane::Activity => "Record table",
            Pane::Editor => "Application",
        }
    }
}
