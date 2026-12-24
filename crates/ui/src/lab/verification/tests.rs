use super::*;
use crabtime_domain::lab::{Component, DataSet, Theme, presentation_example, workspace_example};
use probe::Observation;

fn target() -> Target {
    Target {
        app: Rc::new(presentation_example()),
        mode: LayoutMode {
            surface: Surface::Draft,
            skin: None,
            condition: super::super::Condition::Normal,
            can_operate: false,
            can_counter: true,
            simulate: true,
            counter: Some(4),
            confirmation: None,
        },
        epoch: 1,
        attempts: 0,
        writes: 0,
        counter: None,
    }
}

fn run(target: &Target, capture: Capture) -> Report {
    let mut graph = Graph::default();
    let impact = graph.update(&target.app, BTreeMap::new(), true);
    Report::run(1, target, &graph, impact, capture, None)
}

fn has(report: &Report, rule: &str, status: Status) -> bool {
    report
        .checks
        .iter()
        .any(|c| c.rule == rule && c.status == status)
}

#[test]
fn shared_revision_change_closes_report_and_revocation_erases_cached_definition() {
    let mut target = target();
    target.mode.surface = Surface::Shared;
    let mut monitor = Monitor::default();
    monitor
        .history
        .entry("Shared draft")
        .or_default()
        .update(&target.app, BTreeMap::new(), false);
    monitor.report = Some(run(&target, Capture::default()));
    monitor.target = Some(target);
    monitor.sync_shared(Some(1));
    assert!(monitor.is_open());
    monitor.sync_shared(Some(2));
    assert!(!monitor.is_open());
    assert!(monitor.target.is_none());
    monitor.sync_shared(None);
    assert!(!monitor.history.contains_key("Shared draft"));
}

#[test]
fn local_edit_reuses_other_screens_but_propagates_impact_through_cycles() {
    let mut app = workspace_example();
    let mut graph = Graph::default();
    let first = graph.update(&app, BTreeMap::new(), true);
    assert_eq!(first.rebuilt.len(), 3);
    let second = graph.update(&app, BTreeMap::new(), true);
    assert!(second.affected.is_empty());
    assert_eq!(second.reused, first.rebuilt);
    app.screens[0].title.push('!');
    let edited = graph.update(&app, BTreeMap::new(), true);
    assert_eq!(edited.rebuilt, [app.home].into());
    assert_eq!(edited.reused.len(), 2);
    assert_eq!(edited.affected, first.rebuilt);
    app.theme = Theme::Paper;
    let changed = graph.update(&app, BTreeMap::new(), true);
    assert_eq!(changed.reused, first.rebuilt);
    assert_eq!(changed.affected, first.rebuilt);
}

#[test]
fn lost_routes_are_rechecked_even_when_destination_is_unchanged() {
    let mut app = presentation_example();
    app.chrome.screen_tabs = false;
    let mut graph = Graph::default();
    graph.update(&app, BTreeMap::new(), true);
    assert!(graph.checks.iter().all(|c| c.status == Status::Verified));
    for node in &mut app.screens[0].sections[0].nodes {
        node.component = Component::Text {
            label: "No link".into(),
        };
    }
    let change = graph.update(&app, BTreeMap::new(), true);
    assert_eq!(change.reused, [2].into());
    assert_eq!(change.affected, [1, 2].into());
    assert_eq!(graph.checks[1].status, Status::Failed);
    app.chrome.screen_tabs = true;
    graph.update(&app, BTreeMap::new(), true);
    assert_eq!(graph.checks[1].status, Status::Verified);
    app.screens.pop();
    assert_eq!(
        graph.update(&app, BTreeMap::new(), true).removed,
        [2].into()
    );
    assert_eq!(graph.checks.len(), 1);
}

#[test]
fn only_catalog_consumers_are_invalidated_and_unknown_is_not_absent() {
    let mut app = presentation_example();
    let nodes = &mut app.screens[1].sections[0].nodes;
    nodes[0].component = Component::Collection {
        label: "Fixtures".into(),
        source: DataSet::Native(8),
    };
    nodes[1].component = Component::Button {
        label: "Consume".into(),
        tone: None,
        action: Action::Native {
            source: 8,
            action: 4,
        },
    };
    let mut graph = Graph::default();
    graph.update(&app, BTreeMap::new(), false);
    assert_eq!(graph.plans[&2].checks[0].status, Status::Unverified);
    let change = graph.update(&app, [(8, 3)].into(), true);
    assert_eq!(change.rebuilt, [2].into());
    assert_eq!(change.affected, [1, 2].into());
    assert!(
        graph.plans[&2]
            .checks
            .iter()
            .any(|c| c.status == Status::Failed)
    );
    graph.update(&app, [(8, 4)].into(), true);
    assert!(
        graph.plans[&2]
            .checks
            .iter()
            .all(|c| c.status == Status::Verified)
    );
    assert!(
        graph
            .update(&app, [(8, 4), (9, 1)].into(), true)
            .rebuilt
            .is_empty()
    );
}

#[test]
fn malformed_draft_is_reportable_and_labels_are_not_exported() {
    let mut target = target();
    Rc::make_mut(&mut target.app).screens[1].sections[0].nodes[0].component = Component::Record {
        label: "private test label".into(),
        source: DataSet::Inventory,
    };
    let report = run(&target, Capture::default());
    assert!(has(&report, "Local collection", Status::Failed));
    assert!(has(&report, "Layout contract", Status::Failed));
    assert!(has(&report, "Paint coverage", Status::Unverified));
    let json = serde_json::to_string(&report).unwrap();
    assert!(!json.contains("private test label"));
    assert!(!json.contains("Sample details"));
}

#[test]
fn paint_checks_distinguish_clipped_empty_missing_and_wrongly_enabled() {
    let mut target = target();
    target.mode.simulate = false;
    target.mode.can_counter = false;
    let mut capture = Capture {
        mounted: [2].into(),
        painted: vec![Observation {
            screen: 2,
            section: 1,
            node: 7,
            state: RenderState {
                enabled: Some(true),
                ..Default::default()
            },
            contains_focus: false,
            bounds: [5., 5., 60., 30.],
            clipped_bounds: [5., 5., 30., 30.],
        }],
    };
    let report = run(&target, capture.clone());
    assert!(has(&report, "Restricted control", Status::Failed));
    assert!(has(&report, "Paint bounds", Status::Unverified));
    assert!(!has(&report, "Paint bounds", Status::Verified));
    capture.painted[0].bounds[2] = 0.;
    capture.painted[0].state.enabled = Some(false);
    let report = run(&target, capture);
    assert!(has(&report, "Paint bounds", Status::Failed));
    assert!(has(&report, "Restricted control", Status::Verified));
}

#[test]
fn conflicting_filter_and_collection_observations_fail_even_with_valid_layout() {
    let mut target = target();
    let app = workspace_example();
    let screen = app.home;
    let painted = app
        .screen(screen)
        .unwrap()
        .sections
        .iter()
        .flat_map(|section| {
            section.nodes.iter().filter_map(move |node| {
                let filter = match node.component {
                    Component::Filter { .. } => "Assigned",
                    Component::Collection { .. } => "All",
                    _ => return None,
                };
                Some(Observation {
                    screen,
                    section: section.id,
                    node: node.id,
                    state: RenderState {
                        filter: Some(filter),
                        ..Default::default()
                    },
                    contains_focus: false,
                    bounds: [0., 0., 100., 40.],
                    clipped_bounds: [0., 0., 100., 40.],
                })
            })
        })
        .collect();
    target.app = Rc::new(app);
    let report = run(
        &target,
        Capture {
            mounted: [screen].into(),
            painted,
        },
    );
    assert!(has(&report, "Layout contract", Status::Verified));
    assert!(has(&report, "Filter agreement", Status::Failed));
}

#[test]
fn stale_intents_do_not_count_and_success_does_not_erase_failure() {
    let target = target();
    let before = target.mode;
    let after = LayoutMode {
        counter: Some(5),
        ..before
    };
    let mut monitor = Monitor {
        target: Some(target),
        ..Default::default()
    };
    let activate = Intent::Activate {
        screen: 2,
        node: 7,
        action: Action::Increment,
        record: None,
    };
    monitor.observe_intent(activate, before, after, false, 0);
    assert_eq!(monitor.target.as_ref().unwrap().attempts, 0);
    monitor.observe_intent(activate, before, before, true, 1);
    monitor.observe_intent(activate, before, after, false, 1);
    let report = run(monitor.target.as_ref().unwrap(), Capture::default());
    assert!(has(&report, "Preview dispatch", Status::Failed));
    assert!(has(&report, "Sample counter transition", Status::Failed));
}
