use crabtime_domain::{COUNTER_ID, note_text};
use crabtime_module_bindings::{
    BlogAccessTableAccess, CounterTableAccess, DbConnection, EditorDraftsTableAccess,
    NotesTableAccess, PublishedPostTableAccess, add_note, blog_accessQueryTableAccess,
    counterQueryTableAccess, editor_draftsQueryTableAccess, increment, notesQueryTableAccess,
    published_postQueryTableAccess, write_post,
};
pub use crabtime_module_bindings::{BlogDraft, PublishedPost};
use spacetimedb_sdk::{DbContext, NextReconnect, Table, TableWithPrimaryKey};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use web_time::Instant;

// Both clients use the shared local server by default. Proof builds can opt out.
pub const HOST: &str = match option_env!("CRABTIME_SPACETIME_URI") {
    Some(uri) => uri,
    None => "http://127.0.0.1:3100",
};
pub const DATABASE: &str = match option_env!("CRABTIME_DATABASE") {
    Some(database) => database,
    None => "crabtime-journal",
};
pub const VISIBLE_NOTES: usize = 25;

pub struct NoteRow {
    pub id: u64,
    pub author: String,
    pub text: String,
}

pub struct Rows {
    pub counter: Option<u64>,
    pub note_count: u64,
    pub recent_notes: Vec<NoteRow>,
    pub blog_admin: bool,
    pub drafts: Vec<BlogDraft>,
    pub published: Vec<PublishedPost>,
}

pub enum Event {
    Authenticated {
        identity: String,
        issued_token: Option<String>,
    },
    Replaying {
        identity: String,
    },
    Live,
    Retrying {
        attempt: u32,
    },
    Offline(String),
    WriteFinished(Result<f64, String>),
    BlogWriteFinished(Result<(), String>),
}

pub struct Update {
    pub events: Vec<Event>,
    pub rows: Option<Rows>,
    pub ended: bool,
}

/// Exactly one caller drives `next_update`. Reducer invocations only enqueue work.
pub struct Client {
    conn: DbConnection,
    events: mpsc::Receiver<Event>,
    emit: mpsc::Sender<Event>,
    dirty: Arc<AtomicBool>,
}

impl Client {
    pub async fn connect(token: Option<String>) -> Result<Self, String> {
        let (emit, events) = mpsc::channel();
        let dirty = Arc::new(AtomicBool::new(false));
        let bearer = Arc::new(token.clone().map(OnceLock::from).unwrap_or_default());
        let builder = DbConnection::builder()
            .with_uri(HOST)
            .with_database_name(DATABASE)
            .with_token(token)
            .with_automatic_reconnect()
            .with_token_provider({
                let bearer = bearer.clone();
                move || {
                    let token = bearer.get().cloned();
                    async move { token.ok_or(spacetimedb_sdk::Error::Disconnected) }
                }
            })
            .on_connect({
                let (emit, dirty) = (emit.clone(), dirty.clone());
                move |conn, identity, token| {
                    // With a supplied bearer, the browser callback may return only the
                    // 60-second WebSocket credential. Keep the original for future reloads
                    // and for the SDK's reconnect token provider.
                    let issued_token = bearer.set(token.into()).is_ok().then(|| token.into());
                    let _ = emit.send(Event::Authenticated {
                        identity: identity.to_hex().to_string(),
                        issued_token,
                    });

                    conn.db.counter().on_update({
                        let dirty = dirty.clone();
                        move |_, _, _| dirty.store(true, Ordering::Relaxed)
                    });
                    conn.db.notes().on_insert({
                        let dirty = dirty.clone();
                        move |_, _| dirty.store(true, Ordering::Relaxed)
                    });
                    let changed = |dirty: &Arc<AtomicBool>| {
                        let dirty = dirty.clone();
                        move || dirty.store(true, Ordering::Relaxed)
                    };
                    let signal = changed(&dirty);
                    conn.db.blog_access().on_insert(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.blog_access().on_delete(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.editor_drafts().on_insert(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.editor_drafts().on_delete(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.editor_drafts().on_update(move |_, _, _| signal());
                    let signal = changed(&dirty);
                    conn.db.published_post().on_insert(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.published_post().on_update(move |_, _, _| signal());

                    // `on_applied` fires once for the initial snapshot and again after SDK
                    // replay. Neither the initial handshake nor socket reconnection means live.
                    conn.subscription_builder()
                        .on_applied({
                            let emit = emit.clone();
                            move |_| {
                                dirty.store(true, Ordering::Relaxed);
                                let _ = emit.send(Event::Live);
                            }
                        })
                        .on_error(move |_, _| {
                            let _ = emit.send(Event::Offline("Subscription failed".into()));
                        })
                        .add_query(|q| q.from.counter())
                        .add_query(|q| q.from.notes())
                        .add_query(|q| q.from.blog_access())
                        .add_query(|q| q.from.editor_drafts())
                        .add_query(|q| q.from.published_post())
                        .subscribe();
                }
            })
            .on_automatic_reconnect({
                let emit = emit.clone();
                move |_, identity, _| {
                    let _ = emit.send(Event::Replaying {
                        identity: identity.to_hex().to_string(),
                    });
                }
            })
            .on_connect_error({
                let emit = emit.clone();
                move |_, _, next| report_loss(&emit, next, "Connection rejected")
            })
            .on_disconnect({
                let emit = emit.clone();
                move |_, _, next| report_loss(&emit, next, "Connection ended")
            });

        #[cfg(not(target_arch = "wasm32"))]
        let connection = builder.build();
        #[cfg(target_arch = "wasm32")]
        let connection = {
            // The browser socket installs its message listener after awaiting `open`. Resume
            // that future as a microtask, before the browser can deliver the first DB frame,
            // rather than as a GPUI-scheduled task on the browser event loop.
            let (send, receive) = futures_channel::oneshot::channel();
            wasm_bindgen_futures::spawn_local(async move {
                let _ = send.send(builder.build().await);
            });
            receive
                .await
                .map_err(|_| "Browser connection task ended".to_owned())?
        };
        // Transport errors can contain a WebSocket URI with a short-lived token.
        let conn = connection.map_err(|_| {
            "Could not connect. Check server, browser session and configuration.".to_owned()
        })?;

        Ok(Self {
            conn,
            emit,
            events,
            dirty,
        })
    }

    pub async fn next_update(&self) -> Update {
        loop {
            let ended = self.conn.advance_one_message_async().await.is_err();
            let mut events: Vec<_> = self.events.try_iter().collect();
            if ended
                && !events
                    .iter()
                    .any(|event| matches!(event, Event::Offline(_)))
            {
                events.push(Event::Offline("Connection ended".into()));
            }
            let rows = self
                .dirty
                .swap(false, Ordering::Relaxed)
                .then(|| self.rows());
            if ended || rows.is_some() || !events.is_empty() {
                return Update {
                    events,
                    rows,
                    ended,
                };
            }
        }
    }

    fn rows(&self) -> Rows {
        let notes = self.conn.db.notes();
        let mut rows: Vec<_> = notes.iter().collect();
        rows.sort_unstable_by_key(|row| std::cmp::Reverse(row.id));
        let recent_notes = rows
            .into_iter()
            .take(VISIBLE_NOTES)
            .map(|row| NoteRow {
                id: row.id,
                author: row.author.to_hex().to_string(),
                text: row.text,
            })
            .collect();
        let mut published: Vec<_> = self.conn.db.published_post().iter().collect();
        published.sort_unstable_by_key(|post| std::cmp::Reverse((post.published_at, post.id)));
        let mut drafts: Vec<_> = self.conn.db.editor_drafts().iter().collect();
        drafts.sort_unstable_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
        Rows {
            counter: self
                .conn
                .db
                .counter()
                .id()
                .find(&COUNTER_ID)
                .map(|row| row.value),
            note_count: notes.count(),
            recent_notes,
            blog_admin: self.conn.db.blog_access().iter().any(|row| row.admin),
            drafts,
            published,
        }
    }

    pub fn increment(&self) -> Result<(), String> {
        let emit = self.emit.clone();
        let start = Instant::now();
        self.conn
            .reducers
            .increment_then(move |_, result| {
                write_result(&emit, start, result.map_err(|_| ()));
            })
            .map_err(|_| "Could not send increment".into())
    }

    pub fn add_note(&self, text: &str) -> Result<(), String> {
        let text = note_text(text)?.to_owned();
        let emit = self.emit.clone();
        let start = Instant::now();
        self.conn
            .reducers
            .add_note_then(text, move |_, result| {
                write_result(&emit, start, result.map_err(|_| ()));
            })
            .map_err(|_| "Could not send note".into())
    }

    pub fn write_post(
        &self,
        id: u128,
        expected_revision: u64,
        title: String,
        document: String,
        publish: bool,
    ) -> Result<(), String> {
        let emit = self.emit.clone();
        self.conn
            .reducers
            .write_post_then(id, expected_revision, title, document, publish, move |_, result| {
                let result = result.unwrap_or_else(|_| {
                    Err("Write failed or its result is unknown. Check the saved draft before retrying.".into())
                });
                let _ = emit.send(Event::BlogWriteFinished(result));
            })
            .map_err(|_| "Could not send blog write".into())
    }
}

fn report_loss(emit: &mpsc::Sender<Event>, next: Option<NextReconnect>, message: &str) {
    let event = match next {
        Some(next) => Event::Retrying {
            attempt: next.attempt,
        },
        None => Event::Offline(message.into()),
    };
    let _ = emit.send(event);
}

fn write_result(
    emit: &mpsc::Sender<Event>,
    start: Instant,
    result: Result<Result<(), String>, ()>,
) {
    let result = match result {
        Ok(Ok(())) => Ok(start.elapsed().as_secs_f64() * 1000.0),
        Ok(Err(rejected)) => Err(rejected),
        Err(()) => {
            Err("Write failed or its result is unknown; check the rows before retrying".into())
        }
    };
    let _ = emit.send(Event::WriteFinished(result));
}
