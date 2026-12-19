//! The shared Builder's small edit vocabulary. A draft may be incomplete,
//! but only an ordinary validated `Interface` may be submitted or published.
use super::{
    Component, Interface, Layout, MAX_NODES, MAX_REVISION_BYTES, MAX_SECTIONS, Node, Section, Tone,
    blank_workspace, validate_label,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    AddSection {
        layout: Layout,
    },
    Add {
        section: u16,
        component: Component,
    },
    SetTitle {
        before: String,
        title: String,
    },
    SetLabel {
        node: u16,
        before: String,
        label: String,
    },
    SetLayout {
        section: u16,
        before: Layout,
        layout: Layout,
    },
}

pub fn blank() -> Interface {
    let mut interface = blank_workspace();
    interface.screens[0].sections.push(Section {
        id: 1,
        layout: Layout::Stack,
        nodes: Vec::new(),
    });
    interface
}

pub fn encode(interface: &Interface) -> Result<String, &'static str> {
    let body = serde_json::to_string(interface).map_err(|_| "Could not encode shared draft")?;
    if body.len() > MAX_REVISION_BYTES {
        return Err("Shared draft exceeds the layout size limit");
    }
    Ok(body)
}

pub fn decode(body: &str) -> Result<Interface, &'static str> {
    if body.len() > MAX_REVISION_BYTES {
        return Err("Shared draft exceeds the layout size limit");
    }
    let interface: Interface = serde_json::from_str(body).map_err(|_| "Invalid shared draft")?;
    if interface.version != super::KIT_VERSION
        || interface.screens.len() != 1
        || interface.screen(interface.home).is_none()
    {
        return Err("Shared drafts use one workspace screen");
    }
    Ok(interface)
}

impl Edit {
    pub fn from_json(body: &str) -> Result<Self, &'static str> {
        if body.len() > 2048 {
            return Err("Edit exceeds the size limit");
        }
        serde_json::from_str(body).map_err(|_| "Invalid shared draft edit")
    }

    pub fn to_json(&self) -> Result<String, &'static str> {
        serde_json::to_string(self).map_err(|_| "Could not encode edit")
    }

    /// Only the field being edited is compared. Concurrent edits to other
    /// fields and additions operate on the latest committed draft.
    pub fn apply(self, interface: &mut Interface) -> Result<String, &'static str> {
        let screen = interface
            .screen_mut(interface.home)
            .ok_or("Shared screen is missing")?;
        match self {
            Self::AddSection { layout } => {
                if screen.sections.len() >= MAX_SECTIONS {
                    return Err("Shared draft has reached its section limit");
                }
                let id = screen
                    .sections
                    .iter()
                    .map(|section| section.id)
                    .max()
                    .unwrap_or(0)
                    .checked_add(1)
                    .ok_or("Section IDs exhausted")?;
                screen.sections.push(Section {
                    id,
                    layout,
                    nodes: Vec::new(),
                });
                Ok(format!("Added section #{id}"))
            }
            Self::Add { section, component } => {
                validate_label(component.label())?;
                let mut nodes = screen.sections.iter().flat_map(|section| &section.nodes);
                let Some((count, max)) = nodes.try_fold((0, 0), |(count, max), node| {
                    (count < MAX_NODES).then_some((count + 1, max.max(node.id)))
                }) else {
                    return Err("Shared draft has reached its component limit");
                };
                if count >= MAX_NODES {
                    return Err("Shared draft has reached its component limit");
                }
                let id = max.checked_add(1).ok_or("Component IDs exhausted")?;
                let target = screen
                    .sections
                    .iter_mut()
                    .find(|target| target.id == section)
                    .ok_or("Section does not exist")?;
                let note = format!(
                    "Added {} “{}” to section #{section}",
                    component.kind(),
                    component.label()
                );
                target.nodes.push(Node { id, component });
                Ok(note)
            }
            Self::SetTitle { before, title } => {
                validate_label(&title)?;
                if screen.title != before {
                    return Err("Screen title changed. Review the latest title before retrying.");
                }
                screen.title = title;
                Ok(format!("Renamed screen to “{}”", screen.title))
            }
            Self::SetLabel {
                node,
                before,
                label,
            } => {
                validate_label(&label)?;
                let target = screen
                    .sections
                    .iter_mut()
                    .flat_map(|section| &mut section.nodes)
                    .find(|item| item.id == node)
                    .ok_or("Component does not exist")?;
                if target.component.label() != before {
                    return Err(
                        "Component label changed. Review the latest label before retrying.",
                    );
                }
                target.component.set_label(label);
                Ok(format!(
                    "Renamed component #{node} to “{}”",
                    target.component.label()
                ))
            }
            Self::SetLayout {
                section,
                before,
                layout,
            } => {
                let target = screen
                    .sections
                    .iter_mut()
                    .find(|item| item.id == section)
                    .ok_or("Section does not exist")?;
                if target.layout != before {
                    return Err(
                        "Section layout changed. Review the latest layout before retrying.",
                    );
                }
                target.layout = layout;
                Ok(format!("Changed section #{section} layout to {layout:?}"))
            }
        }
    }
}

/// The starter palette is exposed to both the Builder and the agent CLI.
pub const PALETTE: [&str; 5] = ["filter", "collection", "details", "assign", "notice"];

pub fn palette(name: &str) -> Option<Component> {
    use super::{Action, DataSet::Incidents};
    Some(match name {
        "filter" => Component::Filter {
            label: "Incident status".into(),
            source: Incidents,
        },
        "collection" => Component::Collection {
            label: "Incident queue".into(),
            source: Incidents,
        },
        "details" => Component::Record {
            label: "Selected incident".into(),
            source: Incidents,
        },
        "assign" => Component::Button {
            label: "Assign to me".into(),
            action: Action::AssignIncident,
            tone: Some(Tone::Accent),
        },
        "notice" => Component::Notice {
            label: "Select an incident to review its details.".into(),
            tone: Tone::Neutral,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_changes_compose_but_same_field_edits_conflict() {
        let mut draft = blank();
        let original = draft.screens[0].title.clone();
        Edit::Add {
            section: 1,
            component: palette("collection").unwrap(),
        }
        .apply(&mut draft)
        .unwrap();
        Edit::SetTitle {
            before: original.clone(),
            title: "Live triage".into(),
        }
        .apply(&mut draft)
        .unwrap();
        assert!(
            Edit::SetTitle {
                before: original,
                title: "Stale title".into()
            }
            .apply(&mut draft)
            .is_err()
        );
        Edit::Add {
            section: 1,
            component: palette("details").unwrap(),
        }
        .apply(&mut draft)
        .unwrap();
        assert_eq!(
            draft.screens[0].sections[0]
                .nodes
                .iter()
                .map(|node| node.id)
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(Interface::decode(&draft.encode().unwrap()).unwrap(), draft);
    }
}
