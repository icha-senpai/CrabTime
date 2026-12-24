//! Local, read-only verification of a rendered Lab layout. Keep the evidence
//! frozen while reading it: the inspection UI is not part of the target frame.
mod graph;
mod native;
pub(crate) use native::{NativeFrame, NativeReport, Region};
mod probe;
#[cfg(test)]
mod tests;

use super::{
    Action, Interface, Lab, Tab, Tokens, Tone,
    render::{Intent, LayoutMode, Surface},
};
use gpui::{ClipboardItem, Context, div, prelude::*, px};
use graph::{Graph, Impact, Plan};
use probe::Capture;
pub(super) use probe::{Frame, RenderState};
use serde::Serialize;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Status {
    Verified,
    Failed,
    Unverified,
}

impl From<bool> for Status {
    fn from(ok: bool) -> Self {
        if ok { Self::Verified } else { Self::Failed }
    }
}

#[derive(Clone, Serialize)]
struct Check {
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<(u16, Option<u16>)>,
    rule: &'static str,
    status: Status,
    evidence: String,
}

#[derive(Default)]
pub(super) struct Monitor {
    pub frame: Frame,
    sequence: u64,
    target: Option<Target>,
    history: BTreeMap<&'static str, Graph>,
    report: Option<Report>,
    native: Option<NativeReport>,
    page: Page,
}

struct Target {
    app: Rc<Interface>,
    mode: LayoutMode,
    epoch: u64,
    attempts: usize,
    writes: usize,
    counter: Option<Check>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Checks,
    Graph,
    Rendered,
}

#[derive(Serialize)]
struct Report {
    frame: u64,
    surface: Surface,
    shared_revision: Option<u64>,
    detached_viewport: Option<[f32; 2]>,
    simulated: bool,
    condition: super::Condition,
    theme: &'static str,
    home: u16,
    screen_tabs: bool,
    graph: BTreeMap<u16, Plan>,
    impact: Impact,
    inspection: Capture,
    checks: Vec<Check>,
    // Author labels help locate nodes locally, but do not export authored text.
    #[serde(skip)]
    app: Rc<Interface>,
}

impl Lab {
    pub(super) fn can_verify(&self) -> bool {
        match self.dynamic_lab.tab {
            Tab::Compose => self.dynamic_lab.workbench.has_draft(),
            Tab::Gallery => true,
            Tab::Published => self.dynamic_lab.displayed.is_some(),
            Tab::Shared => self.dynamic_lab.shared.definition().is_some(),
            Tab::Horizon => true,
            _ => false,
        }
    }

    pub(super) fn begin_inspection(&mut self) {
        let monitor = &mut self.verification;
        monitor.frame = Frame::default();
        monitor.sequence += 1;
        let previous = monitor.target.take();
        if !self.can_verify() {
            return;
        }
        let Some(data) = self.active_surface().and_then(|s| self.layout_data(s)) else {
            return;
        };
        let epoch = match data.mode.surface {
            Surface::Draft => self.dynamic_lab.workbench.preview_epoch,
            Surface::Shared => self.dynamic_lab.shared.revision().unwrap_or_default(),
            _ => 0,
        };
        let target = match previous {
            Some(mut target)
                if target.mode.surface == data.mode.surface
                    && target.epoch == epoch
                    && target.mode.simulate == data.mode.simulate
                    && target.mode.condition == data.mode.condition
                    && target.app.as_ref() == data.interface =>
            {
                target.mode = data.mode;
                target
            }
            _ => Target {
                app: Rc::new(data.interface.clone()),
                mode: data.mode,
                epoch,
                attempts: 0,
                writes: 0,
                counter: None,
            },
        };
        self.verification.target = Some(target);
    }

    pub(super) fn toggle_verification(&mut self, cx: &mut Context<Self>) {
        let monitor = &mut self.verification;
        if monitor.is_open() {
            monitor.close();
        } else if self.dynamic_lab.tab == Tab::Horizon {
            monitor.native = Some(self.horizon.read(cx).inspection.snapshot());
        } else if let Some(target) = &monitor.target {
            let key = match target.mode.surface {
                Surface::Live(_) => "Workspace",
                Surface::Draft => "Builder",
                Surface::Gallery => "Components",
                Surface::Shared => "Shared draft",
            };
            let graph = monitor.history.entry(key).or_default();
            let catalog = self
                .dynamic_lab
                .native
                .sources
                .iter()
                .map(|s| (s.id, s.action_id))
                .collect();
            let impact = graph.update(&target.app, catalog, self.dynamic_lab.native_ready);
            monitor.report = Some(Report::run(
                monitor.sequence,
                target,
                graph,
                impact,
                monitor.frame.capture(),
                None,
            ));
            if target.mode.surface == Surface::Draft
                && let Some(report) = &mut monitor.report
            {
                let app = self
                    .dynamic_lab
                    .workbench
                    .publication_interface()
                    .and_then(|app| {
                        app.publication_payload()?;
                        Ok(app)
                    });
                report.checks.push(Check {
                    location: None,
                    rule: "Application contract",
                    status: Status::from(app.is_ok()),
                    evidence: match app {
                        Ok(layout) => format!(
                            "{} typed modules · validated application payload",
                            layout.project.map_or(0, |p| p.tools.modules.len())
                        ),
                        Err(reason) => reason.into(),
                    },
                });
            }
            monitor.page = Page::Checks;
        }
        cx.notify();
    }
}

impl Monitor {
    pub(super) fn results(
        &self,
    ) -> impl Iterator<
        Item = (
            &'static str,
            &'static str,
            &str,
            Option<super::render::EditSelection>,
        ),
    > {
        self.report.iter().flat_map(|r| &r.checks).map(|c| {
            (
                match c.status {
                    Status::Failed => "Failed",
                    Status::Verified => "Verified",
                    Status::Unverified => "Unverified",
                },
                c.rule,
                c.evidence.as_str(),
                c.location
                    .map(|(screen, node)| super::render::EditSelection {
                        screen,
                        node,
                        section: node.and_then(|id| {
                            self.report
                                .as_ref()?
                                .graph
                                .get(&screen)?
                                .nodes
                                .iter()
                                .find(|n| n.id == id)
                                .map(|n| n.section)
                        }),
                    }),
            )
        })
    }

    pub(super) fn export(&self) -> Option<String> {
        serde_json::to_string_pretty(self.report.as_ref()?).ok()
    }

    pub fn inspect_detached(
        &mut self,
        data: &super::LayoutData<'_>,
        ready: bool,
        revision: u64,
        window: &gpui::Window,
    ) {
        let target = Target {
            app: Rc::new(data.interface.clone()),
            mode: data.mode,
            epoch: revision,
            attempts: 0,
            writes: 0,
            counter: None,
        };
        let graph = self.history.entry("Detached").or_default();
        let catalog = data
            .native
            .sources
            .iter()
            .map(|s| (s.id, s.action_id))
            .collect();
        let impact = graph.update(data.interface, catalog, ready);
        self.sequence += 1;
        let size = window.viewport_size();
        self.report = Some(Report::run(
            self.sequence,
            &target,
            graph,
            impact,
            self.frame.capture(),
            Some([size.width.into(), size.height.into()]),
        ));
        self.page = Page::Checks;
    }

    pub fn is_open(&self) -> bool {
        self.report.is_some() || self.native.is_some()
    }

    pub fn close(&mut self) {
        self.native = None;
        self.report = None;
    }

    pub fn sync_shared(&mut self, revision: Option<u64>) {
        if revision.is_none() {
            self.history.remove("Shared draft");
        }
        if self
            .target
            .as_ref()
            .is_some_and(|t| t.mode.surface == Surface::Shared && Some(t.epoch) != revision)
        {
            self.target = None;
            self.frame = Frame::default();
            self.close();
        }
    }

    pub fn observe_intent(
        &mut self,
        intent: Intent,
        before: LayoutMode,
        after: LayoutMode,
        submitted: bool,
        epoch: u64,
    ) {
        let Some(target) = &mut self.target else {
            return;
        };
        if before.surface != target.mode.surface
            || matches!(before.surface, Surface::Live(_))
            || before.surface == Surface::Draft && target.epoch != epoch
        {
            return;
        }
        target.attempts += 1;
        target.writes += usize::from(submitted);
        if let Intent::Activate {
            screen,
            node,
            action,
            ..
        } = intent
            && before.simulate
            && let Some(old) = before.counter
            && matches!(action, Action::Increment | Action::Reset)
        {
            let expected = if action == Action::Reset {
                0
            } else {
                old.saturating_add(1)
            };
            let check = Check {
                location: Some((screen, Some(node))),
                rule: "Sample counter transition",
                status: Status::from(after.counter == Some(expected)),
                evidence: format!(
                    "#{node} · {action:?} from {old} · expected {expected}, observed {}",
                    after
                        .counter
                        .map_or_else(|| "unavailable".into(), |n| n.to_string())
                ),
            };
            if !target
                .counter
                .as_ref()
                .is_some_and(|c| c.status == Status::Failed)
            {
                target.counter = Some(check);
            }
        }
    }
}

impl Report {
    fn run(
        frame: u64,
        target: &Target,
        graph: &Graph,
        impact: Impact,
        inspection: Capture,
        detached_viewport: Option<[f32; 2]>,
    ) -> Self {
        let app = &target.app;
        let mode = target.mode;
        let mut checks = graph.checks.clone();
        let definition = app.encode().and_then(|body| Interface::decode(&body));
        checks.push(Check {
            location: None,
            rule: "Layout contract",
            status: Status::from(definition.as_ref() == Ok(app.as_ref())),
            evidence: match definition {
                Ok(decoded) if decoded == **app => {
                    "Validated and round-tripped through the wire format".into()
                }
                Ok(_) => "Decoded layout differs from input".into(),
                Err(reason) => reason.into(),
            },
        });
        for (id, plan) in &graph.plans {
            checks.extend(plan.checks.iter().cloned());
            if !inspection.mounted.contains(id) {
                checks.push(Check {
                    location: Some((*id, None)),
                    rule: "Paint coverage",
                    status: Status::Unverified,
                    evidence: format!(
                        "Screen {id} not mounted · open it in the layout and verify again"
                    ),
                });
                continue;
            }
            for node in &plan.nodes {
                let observations = inspection
                    .painted
                    .iter()
                    .filter(|o| o.screen == *id && o.section == node.section && o.node == node.id);
                let mut count = 0;
                let mut empty = false;
                let mut clipped = false;
                for o in observations {
                    count += 1;
                    empty |= o.bounds[2] <= 0. || o.bounds[3] <= 0.;
                    clipped |= o.clipped_bounds[2] + 0.5 < o.bounds[2]
                        || o.clipped_bounds[3] + 0.5 < o.bounds[3];
                    if let Some(action) = node.action
                        && action.destination().is_none()
                    {
                        let permitted = match action {
                            Action::Increment | Action::Reset => mode.can_counter,
                            Action::Native { .. } => mode.can_operate,
                            _ => mode.simulate || mode.can_operate,
                        } && (matches!(mode.surface, Surface::Live(_))
                            || mode.simulate && !matches!(action, Action::Native { .. }));
                        let must_enable =
                            mode.simulate && matches!(action, Action::Increment | Action::Reset);
                        if !permitted || must_enable {
                            checks.push(Check {
                                location: Some((*id, Some(node.id))),
                                rule: if must_enable {
                                    "Sample control"
                                } else {
                                    "Restricted control"
                                },
                                status: o.state.enabled.map_or(Status::Unverified, |enabled| {
                                    Status::from(enabled == must_enable)
                                }),
                                evidence: format!(
                                    "#{} · {action:?} must be {} · observed {}",
                                    node.id,
                                    activation(Some(must_enable)),
                                    activation(o.state.enabled)
                                ),
                            });
                        }
                    }
                    if let Some(filter) = o.state.filter {
                        for dependency in &node.dependencies {
                            if let graph::Dependency::Collection(provider) = dependency {
                                let other = inspection
                                    .painted
                                    .iter()
                                    .find(|p| p.screen == *id && p.node == *provider)
                                    .and_then(|p| p.state.filter);
                                checks.push(Check {
                                    location: Some((*id, Some(node.id))),
                                    rule: "Filter agreement",
                                    status: other.map_or(Status::Unverified, |value| {
                                        Status::from(value == filter)
                                    }),
                                    evidence: format!(
                                        "#{} shows {filter} · collection #{provider} uses {}",
                                        node.id,
                                        other.unwrap_or("unknown")
                                    ),
                                });
                            }
                        }
                    }
                }
                let (status, result) = if count == 0 {
                    (Status::Unverified, "no paint observed")
                } else if empty {
                    (Status::Failed, "zero-area paint")
                } else if clipped {
                    (
                        Status::Unverified,
                        "clipped or offscreen · scroll and recheck",
                    )
                } else {
                    (Status::Verified, "nonempty paint inside clip")
                };
                checks.push(Check {
                    location: Some((*id, Some(node.id))),
                    rule: "Paint bounds",
                    status,
                    evidence: format!("Screen {id} · #{} {} · {result}", node.id, node.kind),
                });
            }
        }
        // Only the parent owns the dispatch counter and the simulation.
        if detached_viewport.is_none() && !matches!(mode.surface, Surface::Live(_)) {
            checks.push(Check {
                location: None,
                rule: "Preview dispatch",
                status: if target.attempts == 0 {
                    Status::Unverified
                } else {
                    Status::from(target.writes == 0)
                },
                evidence: format!(
                    "{} preview intents · {} Lab write attempts during dispatch",
                    target.attempts, target.writes
                ),
            });
            if mode.simulate
                && graph
                    .plans
                    .values()
                    .flat_map(|p| &p.nodes)
                    .any(|n| matches!(n.action, Some(Action::Increment | Action::Reset)))
            {
                checks.push(target.counter.clone().unwrap_or(Check {
                    location: None,
                    rule: "Sample counter transition",
                    status: Status::Unverified,
                    evidence: "Activate a sample counter button before verification".into(),
                }));
            }
        }
        Self {
            frame,
            surface: mode.surface,
            shared_revision: (mode.surface == Surface::Shared).then_some(target.epoch),
            detached_viewport,
            simulated: mode.simulate,
            condition: mode.condition,
            theme: app.theme.label(),
            home: app.home,
            screen_tabs: app.chrome.screen_tabs,
            graph: graph.plans.clone(),
            impact,
            inspection,
            checks,
            app: app.clone(),
        }
    }
}

fn activation(enabled: Option<bool>) -> &'static str {
    match enabled {
        Some(true) => "enabled",
        Some(false) => "disabled",
        None => "no action control",
    }
}

impl Monitor {
    pub fn panel<T: 'static>(
        &self,
        kit: Tokens,
        cx: &mut Context<T>,
        monitor: fn(&mut T) -> &mut Monitor,
    ) -> Option<gpui::AnyElement> {
        if let Some(report) = &self.native {
            return Some(report.panel().into_any_element());
        }
        let report = self.report.as_ref()?;
        let count = |status| {
            report
                .checks
                .iter()
                .filter(|check| check.status == status)
                .count()
        };
        let impact = &report.impact;
        let header = kit
            .toolbar()
            .child(kit.title("Layout verification"))
            .child(kit.control(
                "verify-copy",
                "Copy report JSON",
                Tone::Neutral,
                false,
                true,
                cx.listener(move |host, _, _, cx| {
                    if let Some(report) = &monitor(host).report
                        && let Ok(json) = serde_json::to_string_pretty(report)
                    {
                        cx.write_to_clipboard(ClipboardItem::new_string(json));
                    }
                }),
            ));
        let stats = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(kit.badge(
                format!("{} failed", count(Status::Failed)),
                if count(Status::Failed) > 0 {
                    Tone::Danger
                } else {
                    Tone::Neutral
                },
            ))
            .child(kit.badge(
                format!("{} unverified", count(Status::Unverified)),
                Tone::Warning,
            ))
            .child(kit.badge(
                format!("{} verified", count(Status::Verified)),
                Tone::Success,
            ));
        let tabs = div().flex().flex_wrap().gap_1().children(
            [
                (Page::Checks, "Checks"),
                (Page::Graph, "Dependencies"),
                (Page::Rendered, "Rendered frame"),
            ]
            .into_iter()
            .map(|(page, label)| {
                kit.tab(
                    label,
                    label,
                    self.page == page,
                    cx.listener(move |host, _, _, cx| {
                        monitor(host).page = page;
                        cx.notify();
                    }),
                )
            }),
        );
        let mut body = div().flex().flex_col().gap_2().min_w(px(0.));
        match self.page {
            Page::Checks => {
                body = body.child(kit.secondary("Local evidence only. No pixel, server or peer verification. Return to the layout and choose Verify to resample."));
                for status in [Status::Failed, Status::Unverified, Status::Verified] {
                    for check in report.checks.iter().filter(|c| c.status == status) {
                        let tone = match status {
                            Status::Verified => Tone::Success,
                            Status::Failed => Tone::Danger,
                            Status::Unverified => Tone::Warning,
                        };
                        body = body.child(
                            kit.panel()
                                .p_3()
                                .flex()
                                .flex_col()
                                .items_start()
                                .gap_1()
                                .child(kit.badge(format!("{status:?}  /  {}", check.rule), tone))
                                .child(kit.secondary(check.evidence.clone())),
                        );
                    }
                }
            }
            Page::Graph => {
                body = body.child(kit.secondary(format!("Home #{} · screen tabs {} · {} theme · compared with last check of this surface", report.home, report.screen_tabs, report.theme)))
                    .child(kit.secondary(format!("Screen plans rebuilt {} · reused {} · removed {}", ids(&impact.rebuilt), ids(&impact.reused), ids(&impact.removed))));
                for screen in &report.app.screens {
                    let mut group = kit
                        .panel()
                        .p_3()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(kit.heading(format!("{}  /  {}", screen.id, screen.title)));
                    for node in &report.graph[&screen.id].nodes {
                        let mut links = node
                            .dependencies
                            .iter()
                            .map(|d| match d {
                                graph::Dependency::Screen(id) => format!("screen #{id}"),
                                graph::Dependency::Source(source) => format!("{source:?}"),
                                graph::Dependency::Collection(id) => format!("collection #{id}"),
                                graph::Dependency::Counter => "counter".into(),
                            })
                            .collect::<Vec<_>>();
                        if let Some(action) = node.action {
                            let label = action.destination().map_or_else(
                                || action.label().to_owned(),
                                |(_, appearance)| {
                                    appearance
                                        .resolve(cfg!(target_arch = "wasm32"))
                                        .label()
                                        .to_owned()
                                },
                            );
                            links.insert(0, label);
                        }
                        if let Some(metric) = node.metric {
                            links.insert(0, metric.label().into());
                        }
                        let label = screen
                            .sections
                            .iter()
                            .flat_map(|s| &s.nodes)
                            .find(|n| n.id == node.id)
                            .map_or("", |n| n.component.label());
                        group = group.child(kit.secondary(format!(
                            "Section {} · #{} {} · {label}{}",
                            node.section,
                            node.id,
                            node.kind,
                            if links.is_empty() {
                                String::new()
                            } else {
                                format!("  →  {}", links.join(" · "))
                            }
                        )));
                    }
                    body = body.child(group);
                }
            }
            Page::Rendered => {
                body = body.child(kit.secondary("Logical pixels: x, y, width, height. Clip is the ancestor mask, not an occlusion or hit test."));
                if report.inspection.painted.is_empty() {
                    body = body.child(kit.notice(
                        "No components painted. Open Preview draft on smaller windows.",
                        Tone::Warning,
                    ));
                }
                for observation in &report.inspection.painted {
                    let kind = report
                        .graph
                        .get(&observation.screen)
                        .and_then(|p| p.nodes.iter().find(|n| n.id == observation.node))
                        .map_or("Unknown", |n| n.kind);
                    body = body.child(
                        kit.panel()
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(kit.heading(format!(
                                "{} / {} / #{}  {kind}",
                                observation.screen, observation.section, observation.node
                            )))
                            .child(kit.secondary(format!(
                                "Bounds {:.1?} · clipped {:.1?}",
                                observation.bounds, observation.clipped_bounds
                            )))
                            .child(kit.secondary(format!(
                                "{}{}",
                                if observation.state.fallback {
                                    "Native binding unavailable".to_owned()
                                } else if let Some(filter) = observation.state.filter {
                                    observation.state.rows_shown.map_or_else(
                                        || format!("Filter: {filter}"),
                                        |count| format!("Filter: {filter} · {count} shown"),
                                    )
                                } else {
                                    activation(observation.state.enabled).to_owned()
                                },
                                if observation.contains_focus {
                                    " · contains focus"
                                } else {
                                    ""
                                }
                            ))),
                    );
                }
            }
        }
        Some(
            div()
                .id("verification-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(
                    div()
                        .max_w(px(1040.))
                        .mx_auto()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(header)
                        .child(kit.caption(format!(
                            "SNAPSHOT {}  /  {:?}  /  {}  /  {:?}",
                            report.frame,
                            report.surface,
                            if report.simulated {
                                "Simulation"
                            } else {
                                "No simulation"
                            },
                            report.condition
                        )))
                        .when_some(report.shared_revision, |el, rev| {
                            el.child(kit.caption(format!("Shared draft revision {rev}")))
                        })
                        .when_some(report.detached_viewport, |el, [w, h]| {
                            el.child(kit.caption(format!(
                                "Detached window · {w:.0} × {h:.0} · local coordinates"
                            )))
                        })
                        .child(stats)
                        .child(kit.secondary(format!(
                            "Affected screens: {} · {} of {} screen plans reused",
                            ids(&impact.affected),
                            impact.reused.len(),
                            report.graph.len()
                        )))
                        .child(tabs)
                        .child(body),
                )
                .into_any_element(),
        )
    }
}

fn ids(values: &std::collections::BTreeSet<u16>) -> String {
    if values.is_empty() {
        return "none".into();
    }
    values
        .iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(", ")
}
