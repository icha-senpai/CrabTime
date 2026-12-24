//! Run against the disposable database described in docs/dynamic-lab.md.
mod hive;
use crabtime_domain::lab::{
    Action, Component, DataSet, Interface, Layout, Node, Section, TRIAGE, blank_workspace, example,
    shared, workspace_example,
};
use crabtime_stdb_client::{
    Client, DATABASE, Event, HOST, LabUpdate, LabWrite, LabWriteError, NativeRows, NativeUpdate,
    SharedDraftView, SharedUpdate, SharedWrite, Update, WorkbenchRows, WorkbenchUpdate,
    collaborator_identity,
};
use std::{
    future::Future,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires a fresh loopback crabtime-contention-test database; see scripts/test-app-modules.ps1"]
fn module_contention_and_snapshot_growth() {
    use crabtime_domain::lab::{
        project::{Application, Tools},
        runtime::{Call, Template, Value},
    };
    assert_eq!(DATABASE, "crabtime-contention-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let connect = |key| wait(Client::connect(Some(std::env::var(key).unwrap()))).unwrap();
    let admin = connect("CRABTIME_ADMIN_TOKEN");
    let operator = connect("CRABTIME_LAB_OPERATOR_TOKEN");
    let mut layout = Template::Inventory.layout();
    let module = Template::Inventory.module(layout.home);
    layout.project = Some(Application {
        version: 1,
        dock: Default::default(),
        source: DataSet::Inventory,
        tools: Tools {
            navigator: true,
            commands: true,
            inspector: true,
            modules: vec![module.clone()],
            ..Default::default()
        },
    });
    write(
        &admin,
        0,
        LabWrite::Publish(layout.publication_payload().unwrap()),
        None,
    );
    let mut input = module.defaults.clone();
    input.insert("Name".into(), Value::Text("x".repeat(64)));
    input.insert("Stock".into(), Value::Number(1));
    let create = |expected| {
        LabWrite::Workflow(Call {
            module: module.key.clone(),
            flow: "Create".into(),
            record: 0,
            expected,
            input: input.clone(),
        })
    };
    let issue = |record, expected| {
        LabWrite::Workflow(Call {
            module: module.key.clone(),
            flow: "Issue unit".into(),
            record,
            expected,
            input: Default::default(),
        })
    };
    let observe = |peer: &Client, revision| {
        until(peer, |update| {
            let row = update.modules?.into_iter().find(|s| s.key == module.key)?;
            assert_eq!(row.layout_revision, 1);
            (row.state.revision == revision).then_some((row.state, row.changed_bytes))
        })
    };

    // Submit both calls before polling either response. The winner is not specified.
    write(&admin, 1, create(0), None);
    admin.write_lab(2, 1, issue(1, 1)).unwrap();
    operator.write_lab(3, 1, issue(1, 1)).unwrap();
    match (ack(&admin), ack(&operator)) {
        (Ok(_), Err(LabWriteError::Rejected(reason)))
        | (Err(LabWriteError::Rejected(reason)), Ok(_)) => assert!(reason.contains("Stale module")),
        _ => panic!("exactly one issue should commit"),
    }
    let (state, _) = observe(&connect("CRABTIME_LAB_OPERATOR_TOKEN"), 2);
    assert_eq!(state.rows[&1]["Stock"], Value::Number(0));
    assert_eq!(
        state
            .trace
            .iter()
            .filter(|t| t.flow == "Issue unit")
            .count(),
        1
    );
    write(&operator, 1, issue(1, 1), Some("Stale module"));
    write(&operator, 1, issue(1, 2), Some("Out of stock"));

    let mut revision = 2;
    let mut count = 1;
    for target in [2, 32, 128, 256] {
        while count < target {
            write(&admin, 1, create(revision), None);
            revision += 1;
            count += 1;
        }
        // Drain the initial snapshot before measuring the inserted and deleted
        // bodies for a single mutation, not WebSocket traffic or peer paint time.
        let peers = [
            connect("CRABTIME_LAB_OPERATOR_TOKEN"),
            connect("CRABTIME_LAB_OPERATOR_TOKEN"),
        ];
        for peer in &peers {
            assert_eq!(observe(peer, revision).0.rows.len(), count);
        }
        let newest = revision; // Create allocates the new module revision as the row ID.
        write(&operator, 1, issue(newest, revision), None);
        revision += 1;
        let (next, bytes) = observe(&peers[0], revision);
        assert_eq!(next.rows.len(), count);
        assert_eq!(next.rows[&newest]["Stock"], Value::Number(0));
        assert_eq!(observe(&peers[1], revision), (next.clone(), bytes));
        assert!(
            bytes < 1024,
            "a one-row issue must not deliver the entire inventory"
        );
        println!(
            "inventory rows={count} revision={revision} delta_body_bytes_per_peer={bytes} equivalent_snapshot_bytes={}",
            next.encode().unwrap().len()
        );
        if count == 32 {
            // Untouched record: the same base is valid once, never twice.
            write(&admin, 1, issue(newest - 1, revision - 1), None);
            write(
                &admin,
                1,
                issue(newest - 1, revision - 1),
                Some("Stale module"),
            );
            revision += 1;
        }
    }
    write(&admin, 1, create(revision), Some("record limit reached"));
    let (final_state, _) = observe(&connect("CRABTIME_LAB_OPERATOR_TOKEN"), revision);
    assert_eq!(final_state.rows.len(), 256);
    assert_eq!(final_state.trace.len(), 32);
}

#[test]
#[ignore = "run only from scripts/probe-workbench.mjs access after revocation"]
fn revoked_operator_cannot_write() {
    use crabtime_domain::lab::runtime::Call;
    assert_eq!(HOST, "http://127.0.0.1:49524");
    assert_eq!(DATABASE, "crabtime-faq-test");
    let client = wait(Client::connect(Some(
        std::env::var("CRABTIME_LAB_OPERATOR_TOKEN").unwrap(),
    )))
    .unwrap();
    assert!(until(&client, |update| update.modules).is_empty());
    write(
        &client,
        1,
        LabWrite::Workflow(Call {
            module: "item-0".into(),
            flow: "Issue".into(),
            record: 1,
            expected: 32,
            input: Default::default(),
        }),
        Some("require a configured operator"),
    );
}

#[test]
#[ignore = "requires a fresh local crabtime-modules-test database and admin/operator tokens"]
fn modules_enforce_visibility_types_concurrency_and_rollback() {
    use crabtime_domain::lab::{
        project::{Application, Tools},
        runtime::{Call, Template, Value},
    };
    assert_eq!(DATABASE, "crabtime-modules-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let connect = |name| wait(Client::connect(Some(std::env::var(name).unwrap()))).unwrap();
    let admin = connect("CRABTIME_ADMIN_TOKEN");
    let operator = connect("CRABTIME_LAB_OPERATOR_TOKEN");
    let observer = connect("CRABTIME_LAB_OPERATOR_TOKEN");
    let mut layout = Template::Inventory.layout();
    let m = Template::Inventory.module(layout.home);
    layout.project = Some(Application {
        version: 1,
        dock: Default::default(),
        source: DataSet::Inventory,
        tools: Tools {
            navigator: true,
            commands: true,
            inspector: true,
            modules: vec![m.clone()],
            ..Default::default()
        },
    });
    write(
        &admin,
        0,
        LabWrite::Publish(layout.publication_payload().unwrap()),
        None,
    );
    let mut input = m.defaults.clone();
    input.insert("Name".into(), Value::Text("Private item".into()));
    input.insert("Stock".into(), Value::Number(1));
    let create = Call {
        module: m.key.clone(),
        flow: "Create".into(),
        record: 0,
        expected: 0,
        input,
    };
    write(
        &operator,
        1,
        LabWrite::Workflow(create.clone()),
        Some("Administrator required"),
    );
    write(&admin, 1, LabWrite::Workflow(create.clone()), None);
    let reader = wait(Client::connect(None)).unwrap();
    assert!(until(&reader, |update| update.modules).is_empty());
    write(
        &reader,
        1,
        LabWrite::Workflow(create),
        Some("configured operator"),
    );
    let get = |client: &Client, layout_revision, revision| {
        until(client, |update| {
            let snapshot = update
                .modules?
                .into_iter()
                .find(|s| s.key == m.key && s.layout_revision == layout_revision)?;
            let state = snapshot.state;
            (state.revision == revision).then_some(state)
        })
    };
    assert_eq!(get(&observer, 1, 1).rows[&1]["Stock"], Value::Number(1));
    let issue = Call {
        module: m.key.clone(),
        flow: "Issue unit".into(),
        record: 1,
        expected: 1,
        input: Default::default(),
    };
    write(&operator, 1, LabWrite::Workflow(issue.clone()), None);
    assert_eq!(get(&observer, 1, 2).rows[&1]["Stock"], Value::Number(0));
    write(
        &admin,
        1,
        LabWrite::Workflow(issue.clone()),
        Some("Stale module"),
    );
    write(
        &operator,
        1,
        LabWrite::Workflow(Call {
            expected: 2,
            ..issue.clone()
        }),
        Some("Out of stock"),
    );
    let mut incompatible = layout.clone();
    incompatible.project.as_mut().unwrap().tools.modules[0]
        .defaults
        .insert("Name".into(), Value::Flag(false));
    incompatible.project.as_mut().unwrap().tools.modules[0].flows =
        crabtime_domain::lab::runtime::standard_flows(
            &incompatible.project.as_ref().unwrap().tools.modules[0].defaults,
        );
    write(
        &admin,
        1,
        LabWrite::Publish(incompatible.publication_payload().unwrap()),
        Some("Incompatible fields"),
    );
    write(
        &admin,
        1,
        LabWrite::Publish(workspace_example().publication_payload().unwrap()),
        None,
    );
    write(
        &operator,
        1,
        LabWrite::Workflow(issue),
        Some("revision changed"),
    );
    write(&admin, 2, LabWrite::Rollback(1), None);
    assert_eq!(get(&observer, 3, 2).rows[&1]["Stock"], Value::Number(0));
    layout.project.as_mut().unwrap().tools.modules[0]
        .defaults
        .insert("Extra".into(), Value::Flag(false));
    write(
        &admin,
        3,
        LabWrite::Publish(layout.publication_payload().unwrap()),
        None,
    );
    let migrated = get(&observer, 4, 3);
    assert_eq!(migrated.rows[&1]["Extra"], Value::Flag(false));
    assert_eq!(migrated.rows[&1]["Stock"], Value::Number(0));
    write(
        &admin,
        4,
        LabWrite::Rollback(3),
        Some("Incompatible fields"),
    );
    let knowledge = Template::Knowledge.module(layout.home);
    layout
        .project
        .as_mut()
        .unwrap()
        .tools
        .modules
        .push(knowledge.clone());
    write(
        &admin,
        4,
        LabWrite::Publish(layout.publication_payload().unwrap()),
        None,
    );
    let mut document = crabtime_domain::blog::Document::default();
    document.blocks[0].spans.push(crabtime_domain::blog::Span {
        text: "Reviewed article".into(),
        link: None,
        marks: Default::default(),
    });
    let article = Value::Document(document.encode().unwrap());
    let mut call = Call {
        module: knowledge.key,
        flow: "Create".into(),
        record: 0,
        expected: 0,
        input: [
            ("Name".into(), Value::Text("Notes".into())),
            ("Article".into(), article.clone()),
        ]
        .into(),
    };
    write(&operator, 5, LabWrite::Workflow(call.clone()), None);
    call.record = 1;
    call.expected = 1;
    call.flow = "Release to team".into();
    write(
        &operator,
        5,
        LabWrite::Workflow(call.clone()),
        Some("Administrator required"),
    );
    write(&admin, 5, LabWrite::Workflow(call.clone()), None);
    call.expected = 2;
    call.flow = "Save".into();
    document.blocks[0].spans[0].text = "Unapproved edit".into();
    call.input.insert(
        "Article".into(),
        Value::Document(document.encode().unwrap()),
    );
    write(&operator, 5, LabWrite::Workflow(call), None);
    let reconnected = connect("CRABTIME_LAB_OPERATOR_TOKEN");
    let rows = until(&reconnected, |update| update.modules);
    let knowledge = rows.iter().find(|m| m.key == "knowledge").unwrap();
    let state = &knowledge.state;
    assert_eq!(state.releases[&1].1["Article"], article);
    assert_ne!(state.rows[&1]["Article"], article);
    let anonymous = wait(Client::connect(None)).unwrap();
    assert!(until(&anonymous, |update| update.modules).is_empty());
}

#[test]
#[ignore = "run on a fresh loopback database with scripts/test-native-lab.ps1"]
fn native_equipment_arrives_and_migrates_without_rebuilding_clients() {
    assert_eq!(DATABASE, "crabtime-native-handoff-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let admin = wait(Client::connect(Some(
        std::env::var("CRABTIME_ADMIN_TOKEN").unwrap(),
    )))
    .unwrap();
    let operator = wait(Client::connect(Some(
        std::env::var("CRABTIME_LAB_OPERATOR_TOKEN").unwrap(),
    )))
    .unwrap();
    let reader = wait(Client::connect(None)).unwrap();
    let before = native(&reader, |_| true);
    assert!(before.sources.is_empty() && before.records.is_empty());

    let mut layout = blank_workspace();
    let source = DataSet::Native(1);
    let action = Action::Native {
        source: 1,
        action: 1,
    };
    layout.screens[0].sections.push(Section {
        id: 1,
        layout: Layout::Stack,
        nodes: vec![
            Node {
                id: 1,
                component: Component::Collection {
                    source,
                    label: "Equipment".into(),
                },
            },
            Node {
                id: 2,
                component: Component::Button {
                    label: "Use one unit".into(),
                    action,
                    tone: None,
                },
            },
        ],
    });
    let definition = layout.encode().unwrap();
    write(
        &admin,
        0,
        LabWrite::Publish(definition.clone()),
        Some("not installed"),
    );

    native_command("publish", "equipment-v1.wasm", None, true);
    let installed = native(&reader, |rows| !rows.sources.is_empty());
    let source = &installed.sources[0];
    assert_eq!(
        (
            source.id,
            source.label.as_str(),
            source.action_id,
            source.action_label.as_str()
        ),
        (1, "Equipment", 1, "Use one unit")
    );
    assert!(installed.records.is_empty());
    native_command("call", "seed_lab_equipment", None, true);
    native(&reader, |rows| rows.records.len() == 3);

    let node = &mut layout.screens[0].sections[0].nodes[1];
    if let Component::Button { action, .. } = &mut node.component {
        *action = Action::Native {
            source: 1,
            action: 9,
        };
    }
    write(
        &admin,
        0,
        LabWrite::Publish(layout.encode().unwrap()),
        Some("action"),
    );
    write(&admin, 0, LabWrite::Publish(definition.clone()), None);
    assert_eq!(
        snapshot(&reader, 1, Some(0), false).unwrap().action(2),
        Some(action)
    );
    let use_camera = |revision| LabWrite::Record {
        node: 2,
        id: 1,
        revision,
    };
    write(&reader, 1, use_camera(1), Some("operator"));
    write(&operator, 0, use_camera(1), Some("revision changed"));
    write(&operator, 1, use_camera(1), None);
    write(&operator, 1, use_camera(1), Some("Equipment changed"));
    let v1 = native(&reader, |rows| {
        rows.records
            .iter()
            .any(|row| row.id == 1 && row.revision == 2)
    });
    assert_eq!(v1.records[0].summary, "1 units available");
    assert_eq!(v1.records[2].summary, "4294967295 units available");
    let before = native_table("U32");

    // The CLI refuses an in-place incompatible change without its typed migration.
    let refusal = native_command("publish", "equipment-v2.wasm", None, false);
    assert!(
        refusal.to_ascii_lowercase().contains("migration"),
        "{refusal}"
    );
    assert_eq!(native_table("U32"), before);
    native_command(
        "publish",
        "migrating.wasm",
        Some("skip-login,migrate,break-clients"),
        true,
    );
    assert_eq!(native_table("U64"), before);

    // Use the same reducer clients again. A fresh observer is not sufficient:
    // the reader that subscribed before V1 must see the mutation after V2.
    replay(&operator);
    write(&operator, 1, use_camera(2), None);
    write(&operator, 1, use_camera(3), Some("out of stock"));
    let after = native(&reader, |rows| {
        rows.records
            .iter()
            .any(|row| row.id == 1 && row.revision == 3)
    });
    assert_eq!(after.records.len(), 3);
    assert_eq!(after.records[0].summary, "0 units available");
    assert!(after.records[0].done);
    for (prior, next) in v1.records[1..].iter().zip(&after.records[1..]) {
        assert_eq!(
            (
                prior.id,
                prior.revision,
                &prior.title,
                &prior.detail,
                &prior.summary
            ),
            (
                next.id,
                next.revision,
                &next.title,
                &next.detail,
                &next.summary
            )
        );
    }
    replay(&admin);
    write(&admin, 1, LabWrite::Publish(definition), None);
    write(&admin, 2, LabWrite::Rollback(1), None);
    assert_eq!(
        snapshot(&reader, 3, Some(0), false).unwrap().action(2),
        Some(action)
    );
}

fn replay(client: &Client) {
    let mut reconnecting = false;
    until(client, |update| {
        for event in update.events {
            match event {
                Event::Replaying { .. } => reconnecting = true,
                Event::Live if reconnecting => return Some(()),
                _ => {}
            }
        }
        None
    });
}

fn native(client: &Client, predicate: impl Fn(&NativeRows) -> bool) -> NativeRows {
    until(client, |update| match update.native {
        Some(NativeUpdate::Snapshot(rows)) if predicate(&rows) => Some(rows),
        _ => None,
    })
}

fn native_table(quantity_type: &str) -> Vec<serde_json::Value> {
    let json = native_command(
        "sql",
        "SELECT id, revision, name, description, quantity FROM lab_equipment",
        None,
        true,
    );
    let table: serde_json::Value =
        serde_json::from_str(&json).expect("native equipment table JSON");
    assert!(table[0]["schema"]["elements"][4]["algebraic_type"][quantity_type].is_array());
    let mut rows = table[0]["rows"].as_array().unwrap().clone();
    rows.sort_by_key(|row| row[0].as_u64().unwrap());
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2][4].as_u64(), Some(u64::from(u32::MAX)));
    rows
}

fn native_command(command: &str, value: &str, yes: Option<&str>, success: bool) -> String {
    use std::{env, path::PathBuf, process::Command};
    let mut cli = Command::new(env::var_os("CRABTIME_NATIVE_CLI").unwrap());
    cli.arg("--config-path")
        .arg(env::var_os("CRABTIME_NATIVE_CONFIG").unwrap())
        .args([command, DATABASE, "--server", HOST, "--no-config"]);
    match command {
        "publish" => {
            cli.arg("--bin-path")
                .arg(PathBuf::from(env::var_os("CRABTIME_NATIVE_MODULES").unwrap()).join(value))
                .arg("--delete-data=never")
                .arg(format!("--yes={}", yes.unwrap_or("skip-login,migrate")));
        }
        "sql" => {
            cli.args(["--format", "json", value]);
        }
        "call" => {
            cli.arg(value);
        }
        _ => unreachable!(),
    }
    let result = cli
        .output()
        .expect("could not run the pinned SpaceTimeDB CLI");
    let out = String::from_utf8_lossy(&result.stdout);
    let err = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.success(), success, "{out}{err}");
    if success {
        out.into_owned()
    } else {
        format!("{out}{err}")
    }
}

#[test]
#[ignore = "requires a fresh local crabtime-dynamic-lab-test database and admin token"]
fn dynamic_lab_revision_and_permissions() {
    assert_eq!(DATABASE, "crabtime-dynamic-lab-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let admin = wait(Client::connect(Some(
        std::env::var("CRABTIME_ADMIN_TOKEN").expect("set the disposable identity's token"),
    )))
    .unwrap();
    let reader = wait(Client::connect(None)).unwrap();
    let (reader_identity, reader_token) = until(&reader, |update| {
        update.events.into_iter().find_map(|event| match event {
            Event::Authenticated {
                identity,
                issued_token: Some(token),
            } => Some((identity, token)),
            _ => None,
        })
    });
    assert!(snapshot(&admin, 0, None, true).is_none());
    assert!(snapshot(&reader, 0, None, false).is_none());

    write(
        &reader,
        0,
        LabWrite::Publish(example(false)),
        Some("administrator"),
    );
    let mut orphan = crabtime_domain::lab::presentation_example();
    orphan.home = 2;
    orphan.chrome.screen_tabs = false;
    write(
        &admin,
        0,
        LabWrite::Publish(orphan.encode().unwrap()),
        Some("Unreachable screen"),
    );
    write(&admin, 0, LabWrite::Publish(example(false)), None);
    assert_eq!(
        snapshot(&reader, 1, Some(0), false).unwrap().screens.len(),
        2
    );
    write(&reader, 1, LabWrite::Invoke(3), Some("administrator"));
    write(&admin, 1, LabWrite::Invoke(4), Some("no server action"));
    write(&admin, 1, LabWrite::Invoke(3), None);
    snapshot(&reader, 1, Some(1), false);

    write(
        &admin,
        1,
        LabWrite::Publish("invalid".into()),
        Some("format"),
    );
    write(&admin, 1, LabWrite::Publish(example(true)), None);
    let alternate = snapshot(&reader, 2, Some(1), false).unwrap();
    assert_eq!(alternate.screen(1).unwrap().title, "Live scoreboard");
    write(&admin, 1, LabWrite::Invoke(3), Some("revision changed"));
    write(&reader, 2, LabWrite::Rollback(1), Some("administrator"));

    drop(reader);
    write(&admin, 2, LabWrite::Rollback(1), None);
    let returning_reader = wait(Client::connect(Some(reader_token))).unwrap();
    let resumed_identity = until(&returning_reader, |update| {
        update.events.into_iter().find_map(|event| match event {
            Event::Authenticated { identity, .. } => Some(identity),
            _ => None,
        })
    });
    assert_eq!(resumed_identity, reader_identity);
    let restored = snapshot(&returning_reader, 3, Some(1), false).unwrap();
    assert_eq!(restored.screen(1).unwrap().title, "Shared counter");
    write(&admin, 3, LabWrite::Invoke(6), None);
    snapshot(&returning_reader, 3, Some(0), false);

    let baseline = wait(Client::connect(None)).unwrap();
    let original = until(&baseline, |update| update.rows);
    assert_eq!(original.counter, Some(0));
    assert_eq!(original.note_count, 0);
}

#[test]
#[ignore = "requires a fresh local crabtime-workbench-test database and admin/operator tokens"]
fn workbench_coordinates_roles_conflicts_and_rollback() {
    use crabtime_domain::lab::{
        DataSet,
        dock::{Dock, Pane, Place},
        project::{Application, Rule, Tools},
    };
    assert_eq!(DATABASE, "crabtime-workbench-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let privileged = |key| wait(Client::connect(Some(std::env::var(key).expect(key)))).unwrap();
    let admin = privileged("CRABTIME_ADMIN_TOKEN");
    let operator = privileged("CRABTIME_LAB_OPERATOR_TOKEN");
    let reader = wait(Client::connect(None)).unwrap();
    assert!(snapshot(&admin, 0, None, true).is_none());
    assert!(workflow(&operator, |rows| rows.stock.is_none()).can_operate);

    let mut layout = workspace_example();
    let action_node = |action| {
        layout
            .screens
            .iter()
            .flat_map(|screen| &screen.sections)
            .flat_map(|section| &section.nodes)
            .find(|node| layout.action(node.id) == Some(action))
            .unwrap()
            .id
    };
    let assign = action_node(Action::AssignIncident);
    let approve = action_node(Action::ApproveRequest);
    let mut dock = Dock::default();
    assert!(dock.place(Pane::Activity, Place::Split(Pane::Editor, true)));
    let project = Application {
        version: 1,
        dock,
        source: DataSet::Incidents,
        tools: Tools {
            navigator: true,
            commands: true,
            inspector: true,
            table: true,
            large: true,
            skin: Some(include_str!("../../../assets/horizon.skin.json").into()),
            rules: [(assign, Rule::HasSelection)].into(),
            ..Default::default()
        },
    };
    layout.project = Some(project.clone());
    let sample = layout.publication_payload().unwrap();
    let mut broken = layout.clone();
    broken
        .project
        .as_mut()
        .unwrap()
        .dock
        .hidden
        .push(Pane::Editor);
    write(
        &admin,
        0,
        LabWrite::Publish(serde_json::to_string(&broken).unwrap()),
        Some("invalid panel arrangement"),
    );
    write(
        &operator,
        0,
        LabWrite::Publish(sample.clone()),
        Some("administrator"),
    );
    write(&admin, 0, LabWrite::Publish(sample), None);
    assert_eq!(snapshot(&reader, 1, Some(0), false), Some(layout.clone()));
    let reader = wait(Client::connect(None)).unwrap();
    assert!(!workflow(&reader, |rows| rows.stock == Some(4)).can_operate);

    let record = |node, id| LabWrite::Record {
        node,
        id,
        revision: 1,
    };
    write(&reader, 1, record(assign, 1), Some("configured operator"));
    admin.write_lab(1, 1, record(assign, 1)).unwrap();
    operator.write_lab(1, 1, record(assign, 1)).unwrap();
    match (ack(&admin), ack(&operator)) {
        (Ok(_), Err(LabWriteError::Rejected(reason)))
        | (Err(LabWriteError::Rejected(reason)), Ok(_)) => {
            assert!(reason.contains("already assigned"));
        }
        _ => panic!("exactly one operator must win the claim"),
    }
    let assigned = workflow(&reader, |rows| {
        rows.incidents.first().is_some_and(|row| row.revision == 2)
    });
    let assignee = assigned.incidents[0].assignee.expect("claim persists");

    write(&operator, 1, record(approve, 1), None);
    write(&admin, 1, record(approve, 2), Some("Not enough stock"));
    let stock = workflow(&reader, |rows| rows.stock == Some(2));
    assert!(stock.requests[0].approved);
    assert!(!stock.requests[1].approved);

    let original_title = layout.screen(TRIAGE).unwrap().title.clone();
    let triage = layout.screen_mut(TRIAGE).unwrap();
    triage.title = "Queue, revised".into();
    triage.sections.swap(2, 3);
    layout.project = None;
    write(&admin, 1, LabWrite::Publish(layout.encode().unwrap()), None);
    assert_eq!(snapshot(&reader, 2, Some(0), false), Some(layout));
    write(&operator, 1, record(assign, 2), Some("revision changed"));
    write(&admin, 2, LabWrite::Rollback(1), None);
    let restored = snapshot(&reader, 3, Some(0), false).unwrap();
    assert_eq!(restored.project, Some(project));
    assert_eq!(restored.screen(TRIAGE).unwrap().title, original_title);
    let refreshed = wait(Client::connect(None)).unwrap();
    let rows = workflow(&refreshed, |rows| rows.stock == Some(2));
    assert_eq!(rows.incidents[0].assignee, Some(assignee));
    assert!(rows.requests[0].approved);
    assert!(!rows.requests[1].approved);
}

#[test]
#[ignore = "requires a fresh local crabtime-shared-draft-test database and admin token"]
fn shared_draft_permissions_merge_review_and_publish() {
    assert_eq!(DATABASE, "crabtime-shared-draft-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let admin = wait(Client::connect(Some(
        std::env::var("CRABTIME_ADMIN_TOKEN").unwrap(),
    )))
    .unwrap();
    let collaborator = wait(Client::connect(None)).unwrap();
    let reader = wait(Client::connect(None)).unwrap();
    let identity = until(&collaborator, |update| {
        update.events.into_iter().find_map(|event| {
            if let Event::Authenticated { identity, .. } = event {
                Some(identity)
            } else {
                None
            }
        })
    });
    let identity = collaborator_identity(&identity).unwrap();
    assert!(
        until(&reader, |update| match update.shared {
            Some(SharedUpdate::Snapshot(view)) => Some(view),
            _ => None,
        })
        .is_none()
    );
    send_shared(&admin, SharedWrite::Start, None);
    let add = |part| {
        SharedWrite::Edit(shared::Edit::Add {
            section: 1,
            component: shared::palette(part).unwrap(),
        })
    };
    send_shared(&collaborator, add("filter"), Some("not invited"));
    send_shared(
        &admin,
        SharedWrite::Invite {
            identity,
            grant: true,
        },
        None,
    );
    let initial = shared_view(&collaborator, |view| view.draft.revision == 2);
    assert!(!initial.can_publish);
    let original_title = shared::decode(&initial.draft.definition).unwrap().screens[0]
        .title
        .clone();

    // Both writes are sent from clients that saw revision 2.
    admin
        .write_shared(
            2,
            SharedWrite::Edit(shared::Edit::SetTitle {
                before: original_title.clone(),
                title: "Shared incident queue".into(),
            }),
        )
        .unwrap();
    collaborator.write_shared(2, add("filter")).unwrap();
    assert_shared_result(&admin, None);
    assert_shared_result(&collaborator, None);
    send_shared(
        &collaborator,
        SharedWrite::Edit(shared::Edit::SetTitle {
            before: original_title,
            title: "Stale agent name".into(),
        }),
        Some("title changed"),
    );
    send_shared(
        &collaborator,
        SharedWrite::Review(4),
        Some("matching collection"),
    );
    send_shared(&collaborator, add("collection"), None);
    send_shared(&collaborator, add("details"), None);
    send_shared(&collaborator, add("assign"), None);
    send_shared(&collaborator, SharedWrite::Review(7), None);
    send_shared(
        &collaborator,
        SharedWrite::Publish(8),
        Some("administrator"),
    );
    send_shared(&admin, SharedWrite::Publish(7), Some("Draft changed"));
    send_shared(&admin, SharedWrite::Publish(8), None);

    let live = snapshot(&reader, 1, Some(0), false).unwrap();
    assert_eq!(live.screens[0].title, "Shared incident queue");
    assert_eq!(live.screens[0].sections[0].nodes.len(), 4);
    let view = shared_view(&collaborator, |view| view.draft.published == Some(1));
    assert!(
        view.draft
            .history
            .iter()
            .any(|edit| edit.author == identity && edit.summary.contains("Filter"))
    );
    assert!(
        view.draft
            .history
            .iter()
            .any(|edit| edit.author == view.draft.owner && edit.summary.contains("Renamed"))
    );
    send_shared(&collaborator, add("notice"), Some("already published"));
    let fresh_reader = wait(Client::connect(None)).unwrap();
    assert!(
        until(&fresh_reader, |update| match update.shared {
            Some(SharedUpdate::Snapshot(view)) => Some(view),
            _ => None,
        })
        .is_none()
    );
}

fn shared_view(client: &Client, predicate: impl Fn(&SharedDraftView) -> bool) -> SharedDraftView {
    until(client, |update| match update.shared {
        Some(SharedUpdate::Snapshot(Some(view))) if predicate(&view) => Some(view),
        _ => None,
    })
}

fn send_shared(client: &Client, write: SharedWrite, rejection: Option<&str>) {
    client.write_shared(1, write).unwrap();
    assert_shared_result(client, rejection);
}

fn assert_shared_result(client: &Client, rejection: Option<&str>) {
    let result = until(client, |update| {
        update.events.into_iter().find_map(|event| match event {
            Event::SharedWriteFinished { result, .. } => Some(result),
            _ => None,
        })
    });
    match (result, rejection) {
        (Ok(()), None) => {}
        (Err(LabWriteError::Rejected(reason)), Some(wanted)) => {
            assert!(reason.contains(wanted), "{reason}")
        }
        (Err(LabWriteError::Rejected(reason)), None) => panic!("unexpected rejection: {reason}"),
        (Ok(()), Some(wanted)) => panic!("expected rejection: {wanted}"),
        (Err(LabWriteError::Unconfirmed), _) => panic!("shared write unconfirmed"),
    }
}

fn workflow(client: &Client, predicate: impl Fn(&WorkbenchRows) -> bool) -> WorkbenchRows {
    until(client, |update| match update.workbench {
        Some(WorkbenchUpdate::Snapshot(rows)) if predicate(&rows) => Some(rows),
        _ => None,
    })
}

fn snapshot(
    client: &Client,
    revision: u64,
    expected_counter: Option<u64>,
    authorized: bool,
) -> Option<Interface> {
    until(client, |update| {
        let Some(LabUpdate::Snapshot {
            published,
            counter,
            can_write,
        }) = update.lab
        else {
            return None;
        };
        if published.as_ref().map_or(0, |row| row.revision) != revision
            || counter != expected_counter
        {
            return None;
        }
        assert_eq!(can_write, authorized);
        Some(published.map(|row| Interface::decode(&row.definition).unwrap()))
    })
}

fn write(client: &Client, revision: u64, write: LabWrite, rejection: Option<&str>) {
    client.write_lab(1, revision, write).unwrap();
    match (ack(client), rejection) {
        (Ok(_), None) => {}
        (Err(LabWriteError::Rejected(reason)), Some(expected)) => {
            assert!(
                reason.contains(expected),
                "expected {expected:?}, got {reason:?}"
            );
        }
        (Ok(_), Some(expected)) => panic!("expected rejection containing {expected:?}"),
        (Err(LabWriteError::Rejected(reason)), None) => panic!("unexpected rejection: {reason}"),
        (Err(LabWriteError::Unconfirmed), _) => panic!("write unconfirmed"),
    }
}

fn ack(client: &Client) -> Result<f64, LabWriteError> {
    until(client, |update| {
        update.events.into_iter().find_map(|event| match event {
            Event::LabWriteFinished { result, .. } => Some(result),
            _ => None,
        })
    })
}

fn until<T>(client: &Client, mut read: impl FnMut(Update) -> Option<T>) -> T {
    wait(async {
        loop {
            let update = client.next_update().await;
            assert!(!update.ended, "database disconnected");
            if let Some(result) = read(update) {
                return result;
            }
        }
    })
}

fn wait<T>(future: impl Future<Output = T>) -> T {
    struct Unpark(thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(Unpark(thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the database"
        );
        thread::park_timeout(deadline.saturating_duration_since(Instant::now()));
    }
}
