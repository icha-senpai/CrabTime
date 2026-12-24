//! Declarative dependencies. Keep observations out of this cache: an identical
//! definition can have different geometry, permissions or data on every frame.
use super::{Check, Status};
use crabtime_domain::lab::{Action, Binding, Component, DataSet, Interface, Metric, Screen};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Dependency {
    Screen(u16),
    Source(DataSet),
    Collection(u16),
    Counter,
}

#[derive(Clone, Serialize)]
pub(super) struct Vertex {
    pub section: u16,
    pub id: u16,
    pub kind: &'static str,
    pub action: Option<Action>,
    pub metric: Option<Metric>,
    pub dependencies: Vec<Dependency>,
}

#[derive(Clone, Serialize)]
pub(super) struct Plan {
    pub nodes: Vec<Vertex>,
    pub checks: Vec<Check>,
}

type Catalog = BTreeMap<u16, u16>;
type Ids = BTreeSet<u16>;

impl Plan {
    fn compile(screen: &Screen, catalog: &Catalog, ready: bool) -> Self {
        let mut nodes = Vec::new();
        let mut checks = Vec::new();
        for section in &screen.sections {
            for node in &section.nodes {
                let mut dependencies = Vec::new();
                let component = &node.component;
                let source = match component.binding() {
                    Some(Binding::Records(source)) => Some(source),
                    Some(Binding::Measure(metric)) => Some(match metric {
                        Metric::OpenIncidents | Metric::AssignedIncidents => DataSet::Incidents,
                        Metric::PendingRequests
                        | Metric::ApprovedRequests
                        | Metric::StockRemaining => DataSet::Inventory,
                    }),
                    Some(Binding::Trigger(action)) => {
                        if let Some((target, _)) = action.destination() {
                            dependencies.push(Dependency::Screen(target));
                        } else if action.source().is_none() {
                            dependencies.push(Dependency::Counter);
                        }
                        action.source()
                    }
                    None => {
                        if matches!(component, Component::Counter { .. }) {
                            dependencies.push(Dependency::Counter);
                        }
                        None
                    }
                };
                if let Some(source) = source {
                    dependencies.push(Dependency::Source(source));
                    if let DataSet::Native(id) = source {
                        let installed = match component.binding() {
                            Some(Binding::Trigger(Action::Native { action, .. })) => {
                                catalog.get(&id) == Some(&action)
                            }
                            _ => catalog.contains_key(&id),
                        };
                        checks.push(Check {
                            rule: "Native binding",
                            status: if ready {
                                Status::from(installed)
                            } else {
                                Status::Unverified
                            },
                            evidence: format!(
                                "Screen {} · #{} needs source {id} · {}",
                                screen.id,
                                node.id,
                                if !ready {
                                    "catalog not ready"
                                } else if installed {
                                    "installed"
                                } else {
                                    "source or action missing"
                                }
                            ),
                        });
                    }
                }
                if let Some(required) = component.required_collection() {
                    let providers: Vec<_> = screen.sections.iter().flat_map(|s| &s.nodes)
                        .filter(|other| matches!(other.component, Component::Collection { source, .. } if source == required))
                        .map(|other| Dependency::Collection(other.id)).collect();
                    checks.push(Check {
                        rule: "Local collection",
                        status: Status::from(!providers.is_empty()),
                        evidence: format!(
                            "Screen {} · #{} needs {required:?} · {} matching collections",
                            screen.id,
                            node.id,
                            providers.len()
                        ),
                    });
                    dependencies.extend(providers);
                }
                let action = if let Component::Button { action, .. } = component {
                    Some(*action)
                } else {
                    None
                };
                let metric = if let Component::Metric { metric, .. } = component {
                    Some(*metric)
                } else {
                    None
                };
                nodes.push(Vertex {
                    section: section.id,
                    id: node.id,
                    kind: component.kind(),
                    action,
                    metric,
                    dependencies,
                });
            }
        }
        Self { nodes, checks }
    }

    fn targets(&self) -> impl Iterator<Item = u16> + '_ {
        self.nodes
            .iter()
            .flat_map(|n| &n.dependencies)
            .filter_map(|d| match d {
                Dependency::Screen(id) => Some(*id),
                _ => None,
            })
    }
}

#[derive(Default, Serialize)]
pub(super) struct Impact {
    pub rebuilt: Ids,
    pub reused: Ids,
    pub removed: Ids,
    pub affected: Ids,
    pub global_change: bool,
}

#[derive(Default)]
pub(super) struct Graph {
    previous: Option<Interface>,
    catalog: Catalog,
    ready: bool,
    reachable: Ids,
    pub plans: BTreeMap<u16, Plan>,
    pub checks: Vec<Check>,
}

impl Graph {
    pub fn update(&mut self, app: &Interface, catalog: Catalog, ready: bool) -> Impact {
        let old = self.previous.as_ref();
        let changed = old != Some(app);
        let mut routing = old.is_none_or(|prior| {
            prior.home != app.home || prior.chrome.screen_tabs != app.chrome.screen_tabs
        });
        let global_change = old.is_none_or(|prior| {
            prior.theme != app.theme
                || prior.version != app.version
                || prior.chrome != app.chrome
                || prior.home != app.home
                || (app.chrome.screen_tabs
                    && prior
                        .screens
                        .iter()
                        .map(|s| &s.title)
                        .ne(app.screens.iter().map(|s| &s.title)))
                || prior
                    .screens
                    .iter()
                    .map(|s| s.id)
                    .ne(app.screens.iter().map(|s| s.id))
        });
        let mut impact = Impact {
            global_change,
            ..Impact::default()
        };
        self.plans.retain(|id, _| {
            if app.screen(*id).is_some() {
                return true;
            }
            impact.removed.insert(*id);
            false
        });
        routing |= !impact.removed.is_empty();
        for screen in &app.screens {
            let prior = self.plans.get(&screen.id);
            let binding_changed = prior.is_some_and(|plan| {
                plan.nodes
                    .iter()
                    .flat_map(|n| &n.dependencies)
                    .any(|dep| match dep {
                        Dependency::Source(DataSet::Native(id)) => {
                            self.ready != ready || self.catalog.get(id) != catalog.get(id)
                        }
                        _ => false,
                    })
            });
            if !binding_changed && old.and_then(|app| app.screen(screen.id)) == Some(screen) {
                impact.reused.insert(screen.id);
                continue;
            }
            let plan = Plan::compile(screen, &catalog, ready);
            routing |= prior.is_none_or(|p| p.targets().ne(plan.targets()));
            self.plans.insert(screen.id, plan);
            impact.rebuilt.insert(screen.id);
        }
        self.catalog = catalog;
        self.ready = ready;

        // Home reachability depends on routing, not on text or data edits.
        if routing {
            let seen = app.reachable_screens();
            impact.affected.extend(
                self.reachable
                    .symmetric_difference(&seen)
                    .filter(|id| self.plans.contains_key(id)),
            );
            self.reachable = seen;
            self.checks = self
                .plans
                .keys()
                .map(|id| Check {
                    rule: "Declared route",
                    status: Status::from(self.reachable.contains(id)),
                    evidence: format!(
                        "Screen {id} {} from home #{}",
                        if self.reachable.contains(id) {
                            "reachable"
                        } else {
                            "unreachable"
                        },
                        app.home
                    ),
                })
                .collect();
        }
        // Propagate through reverse navigation edges, including cycles. A
        // dependent can be affected without needing to recompile its own plan.
        impact.affected.extend(&impact.rebuilt);
        if impact.global_change {
            impact.affected.extend(self.plans.keys());
        }
        loop {
            let count = impact.affected.len();
            for (id, plan) in &self.plans {
                if plan
                    .targets()
                    .any(|target| impact.affected.contains(&target))
                {
                    impact.affected.insert(*id);
                }
            }
            if impact.affected.len() == count {
                break;
            }
        }
        if changed {
            self.previous = Some(app.clone());
        }
        impact
    }
}
