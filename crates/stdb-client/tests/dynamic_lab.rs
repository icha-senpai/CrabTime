//! Run against the disposable database described in docs/dynamic-lab.md.
use crabtime_domain::lab::{Action, Interface, TRIAGE, example, shared, workspace_example};
use crabtime_stdb_client::{
    Client, DATABASE, Event, HOST, LabUpdate, LabWrite, LabWriteError, SharedDraftView,
    SharedUpdate, SharedWrite, Update, WorkbenchRows, WorkbenchUpdate, collaborator_identity,
};
use std::{
    future::Future,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread,
    time::{Duration, Instant},
};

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
    assert_eq!(DATABASE, "crabtime-workbench-test");
    assert!(HOST.starts_with("http://127.0.0.1:"));
    let privileged = |key| wait(Client::connect(Some(std::env::var(key).expect(key)))).unwrap();
    let admin = privileged("CRABTIME_ADMIN_TOKEN");
    let operator = privileged("CRABTIME_LAB_OPERATOR_TOKEN");
    let reader = wait(Client::connect(None)).unwrap();
    assert!(snapshot(&admin, 0, None, true).is_none());
    assert!(workflow(&operator, |rows| rows.stock.is_none()).can_operate);

    let mut layout = workspace_example();
    let sample = layout.encode().unwrap();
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
    write(&admin, 1, LabWrite::Publish(layout.encode().unwrap()), None);
    assert_eq!(snapshot(&reader, 2, Some(0), false), Some(layout));
    write(&operator, 1, record(assign, 2), Some("revision changed"));
    write(&admin, 2, LabWrite::Rollback(1), None);
    let restored = snapshot(&reader, 3, Some(0), false).unwrap();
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
