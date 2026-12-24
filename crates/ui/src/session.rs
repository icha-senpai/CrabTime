//! One transport driver per CrabTime app, independent of which view is mounted.
use crate::{Journal, lab::Lab};
use crabtime_stdb_client::{
    BlogWriteError, Client, Draft, DraftHeader, Event, NoteRow, Peer, PublishedPost, Rows, Update,
};
use gpui::{Context, Task, WeakEntity};
use std::{future::Future, rc::Rc};

#[derive(Clone)]
pub(super) struct Connection {
    pub client: Option<Rc<Client>>,
    pub status: &'static str,
    pub live: bool,
    pub name: &'static str,
    pub identity: String,
    pub issue: Option<String>,
}

impl Connection {
    pub fn new(name: &'static str) -> Self {
        Self {
            client: None,
            status: "Connecting",
            live: false,
            name,
            identity: String::new(),
            issue: None,
        }
    }
}

pub(super) struct Session {
    connection: Connection,
    journal: WeakEntity<Journal>,
    lab: WeakEntity<Lab>,
    save_token: Option<fn(&str) -> bool>,
    trace: Option<fn(&str)>,
    _driver: Task<()>,
}

pub(super) struct JournalRows {
    pub blog_admin: bool,
    pub drafts: Vec<DraftHeader>,
    pub open_draft: Option<Draft>,
    pub published: Vec<PublishedPost>,
}

pub(super) struct SandboxRows {
    pub counter: Option<u64>,
    pub note_count: u64,
    pub recent_notes: Vec<NoteRow>,
}

#[derive(Default)]
pub(super) struct JournalUpdate {
    pub connection: Option<Connection>,
    pub reset_presence: bool,
    pub writes: Vec<Result<(), BlogWriteError>>,
    pub rows: Option<JournalRows>,
    pub cursors: Option<Vec<Peer>>,
}

impl Session {
    pub fn new(
        connection: Connection,
        connecting: impl Future<Output = Result<Client, String>> + 'static,
        save_token: Option<fn(&str) -> bool>,
        trace: Option<fn(&str)>,
        journal: WeakEntity<Journal>,
        lab: WeakEntity<Lab>,
        cx: &mut Context<Self>,
    ) -> Self {
        let driver = cx.spawn(async move |session, cx| {
            let client = match connecting.await {
                Ok(client) => Rc::new(client),
                Err(message) => {
                    let _ = session.update(cx, |session, cx| {
                        session.status("Offline", Some(message), cx);
                        let _ = session.journal.update(cx, |journal, cx| {
                            journal.receive(
                                JournalUpdate {
                                    connection: Some(session.connection.clone()),
                                    reset_presence: true,
                                    ..Default::default()
                                },
                                cx,
                            )
                        });
                    });
                    return;
                }
            };
            if session
                .update(cx, |session, _| {
                    session.connection.client = Some(client.clone())
                })
                .is_err()
            {
                return;
            }
            loop {
                let update = client.next_update().await;
                let ended = update.ended;
                if session
                    .update(cx, |session, cx| session.apply(update, cx))
                    .is_err()
                    || ended
                {
                    break;
                }
            }
        });
        Self {
            connection,
            journal,
            lab,
            save_token,
            trace,
            _driver: driver,
        }
    }

    fn status(&mut self, status: &'static str, issue: Option<String>, cx: &mut Context<Self>) {
        let lost = matches!(status, "Reconnecting" | "Offline");
        self.connection.status = status;
        self.connection.live = status == "Live";
        self.connection.issue = issue;
        if let Some(trace) = self.trace {
            trace(&format!("status={status}"));
        }
        let _ = self.lab.update(cx, |lab, cx| {
            lab.connected(self.connection.clone(), lost, cx)
        });
    }

    fn apply(&mut self, update: Update, cx: &mut Context<Self>) {
        let mut journal_update = JournalUpdate {
            cursors: update.cursors,
            ..Default::default()
        };
        for event in update.events {
            match event {
                Event::Authenticated {
                    identity,
                    issued_token,
                } => {
                    if let Some(save) = self.save_token {
                        self.connection.name = match issued_token {
                            None => "Browser session restored",
                            Some(token) if save(&token) => "Browser session saved",
                            Some(_) => "Browser storage unavailable",
                        };
                    }
                    self.connection.identity = identity;
                    if let Some(trace) = self.trace {
                        trace(&format!("identity={}", self.connection.identity));
                    }
                    self.status("Subscribing", None, cx);
                    journal_update.connection = Some(self.connection.clone());
                    journal_update.reset_presence = true;
                }
                Event::Replaying { identity } => {
                    if let Some(trace) = self.trace {
                        trace(&format!("reconnected_identity={identity}"));
                    }
                    self.status("Syncing", None, cx);
                    journal_update.connection = Some(self.connection.clone());
                    journal_update.reset_presence = true;
                }
                Event::Live => {
                    self.status("Live", None, cx);
                    journal_update.connection = Some(self.connection.clone());
                }
                Event::Retrying { attempt } => {
                    self.status("Reconnecting", None, cx);
                    journal_update.connection = Some(self.connection.clone());
                    journal_update.reset_presence = true;
                    if let Some(trace) = self.trace {
                        trace(&format!("retry={attempt}"));
                    }
                }
                Event::Offline(message) => {
                    self.status("Offline", Some(message), cx);
                    journal_update.connection = Some(self.connection.clone());
                    journal_update.reset_presence = true;
                }
                Event::WriteFinished(result) => {
                    if let (Some(trace), Ok(ms)) = (self.trace, &result) {
                        trace(&format!("write_ms={ms:.3}"));
                    }
                    let _ = self
                        .lab
                        .update(cx, |lab, cx| lab.sandbox_finished(result, cx));
                }
                Event::BlogWriteFinished(result) => {
                    if let Some(trace) = self.trace {
                        trace(if result.is_ok() {
                            "blog_write=ok"
                        } else {
                            "blog_write=failed"
                        });
                    }
                    journal_update.writes.push(result);
                }
                Event::LabWriteFinished { attempt, result } => {
                    if let Some(trace) = self.trace {
                        let outcome = match &result {
                            Ok(_) => "confirmed",
                            Err(crabtime_stdb_client::LabWriteError::Unconfirmed) => "unknown",
                            Err(_) => "rejected",
                        };
                        trace(&format!("lab_ack={attempt}:{outcome}"));
                    }
                    let _ = self
                        .lab
                        .update(cx, |lab, cx| lab.workspace_finished(attempt, result, cx));
                }
                Event::SharedWriteFinished { attempt, result } => {
                    let _ = self
                        .lab
                        .update(cx, |lab, cx| lab.shared_finished(attempt, result, cx));
                }
            }
        }
        if let Some(rows) = update.rows {
            if let Some(trace) = self.trace {
                trace(&format!(
                    "rows counter={:?} notes={} newest={:?}",
                    rows.counter,
                    rows.note_count,
                    rows.recent_notes.first().map(|row| row.id)
                ));
                trace(&format!(
                    "blog admin={} drafts={} published={}",
                    rows.blog_admin,
                    rows.drafts.len(),
                    rows.published.len()
                ));
            }
            let Rows {
                counter,
                note_count,
                recent_notes,
                blog_admin,
                drafts,
                open_draft,
                published,
            } = rows;
            journal_update.rows = Some(JournalRows {
                blog_admin,
                drafts,
                open_draft,
                published,
            });
            let _ = self.lab.update(cx, |lab, cx| {
                lab.observe_sandbox(
                    SandboxRows {
                        counter,
                        note_count,
                        recent_notes,
                    },
                    cx,
                )
            });
        }
        if journal_update.connection.is_some()
            || !journal_update.writes.is_empty()
            || journal_update.rows.is_some()
            || journal_update.cursors.is_some()
        {
            let _ = self
                .journal
                .update(cx, |journal, cx| journal.receive(journal_update, cx));
        }
        if update.lab.is_some()
            || update.workbench.is_some()
            || update.native.is_some()
            || update.modules.is_some()
            || update.shared.is_some()
        {
            let _ = self.lab.update(cx, |lab, cx| {
                lab.observe_workspace(
                    update.lab,
                    update.workbench,
                    update.native,
                    update.modules,
                    update.shared,
                    cx,
                );
            });
        }
    }
}
