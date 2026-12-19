//! Local agent session. Its newly issued bearer stays inside the SDK process.
use crabtime_domain::lab::{Layout, shared};
use crabtime_module_bindings::{
    DbConnection, MyLabDraftTableAccess, edit_lab_draft, my_lab_draftQueryTableAccess,
    review_lab_draft,
};
use spacetimedb_sdk::{DbContext, Table};
use std::{io, sync::mpsc, time::Duration};

const HELP: &str = "Commands: show | add SECTION filter|collection|details|assign|notice | section | edit JSON | review REVISION | quit";
const TIMEOUT: Duration = Duration::from_secs(10);

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (Some(uri), Some(database), None) = (args.next(), args.next(), args.next()) else {
        return Err(format!(
            "Usage: draft_agent http://127.0.0.1:PORT DATABASE\n{HELP}"
        ));
    };
    if !uri
        .strip_prefix("http://127.0.0.1:")
        .is_some_and(|port| port.parse::<u16>().is_ok())
    {
        return Err("This disposable agent client accepts only http://127.0.0.1:PORT".into());
    }
    let (ready, wait) = mpsc::channel::<Result<String, &'static str>>();
    let failed = ready.clone();
    let conn = DbConnection::builder()
        .with_uri(uri)
        .with_database_name(database)
        .on_connect(move |conn, identity, _token| {
            let public = identity.to_hex().to_string();
            let applied = ready.clone();
            conn.subscription_builder()
                .on_applied(move |_| {
                    let _ = applied.send(Ok(public.clone()));
                })
                .on_error(move |_, _| {
                    let _ = ready.send(Err("Shared draft subscription failed"));
                })
                .add_query(|q| q.from.my_lab_draft())
                .subscribe();
        })
        .on_connect_error(move |_, _, _| {
            let _ = failed.send(Err("Database connection rejected"));
        })
        .build()
        .map_err(|_| "Could not open the disposable database")?;
    let _driver = conn.run_threaded();
    let identity = wait
        .recv_timeout(TIMEOUT)
        .map_err(|_| "Timed out opening the shared draft feed")??;
    println!(
        "Public identity: {identity}\nAsk the layout administrator to invite this identity. Keep this session open.\n{HELP}"
    );
    for line in io::stdin().lines() {
        let line = line.map_err(|_| "Could not read an agent command")?;
        if line.trim() == "quit" {
            break;
        }
        if let Err(reason) = command(&conn, line.trim()) {
            println!("Error: {reason}");
        }
    }
    Ok(())
}

fn command(conn: &DbConnection, command: &str) -> Result<(), String> {
    if command == "show" {
        if let Some(view) = conn.db.my_lab_draft().iter().next() {
            println!(
                "Draft revision {} · base layout {} · review {} · published {:?}",
                view.draft.revision, view.draft.base, view.draft.in_review, view.draft.published
            );
            println!("{}", view.draft.definition);
        } else {
            println!("No visible draft. Ask the administrator for an invitation.");
        }
        return Ok(());
    }
    let (done, wait) = mpsc::channel();
    let ack = move |_: &_, result: Result<Result<(), String>, _>| {
        let _ = done.send(
            result.unwrap_or_else(|_| Err("Write outcome unknown; inspect the draft".into())),
        );
    };
    if let Some(revision) = command.strip_prefix("review ") {
        let revision = revision
            .parse()
            .map_err(|_| "Use the current revision from show")?;
        conn.reducers.review_lab_draft_then(revision, ack)
    } else {
        let edit = if let Some(json) = command.strip_prefix("edit ") {
            shared::Edit::from_json(json)?
        } else if command == "section" {
            shared::Edit::AddSection {
                layout: Layout::Stack,
            }
        } else if let Some(args) = command.strip_prefix("add ") {
            let (section, component) = args.split_once(' ').ok_or(HELP)?;
            shared::Edit::Add {
                section: section
                    .parse()
                    .map_err(|_| "Section must be its numeric ID")?,
                component: shared::palette(component).ok_or("Unknown component preset")?,
            }
        } else {
            return Err(HELP.into());
        };
        conn.reducers.edit_lab_draft_then(edit.to_json()?, ack)
    }
    .map_err(|_| "Could not queue draft command")?;
    wait.recv_timeout(TIMEOUT)
        .map_err(|_| "Timed out waiting for the reducer")??;
    println!("Committed. Use show to see the shared revision.");
    Ok(())
}
