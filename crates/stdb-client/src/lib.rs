mod draft_feed;
mod lab;
mod modules;

use crabtime_domain::{COUNTER_ID, note_text};
use crabtime_module_bindings::{
    BlogAccessTableAccess, CounterTableAccess, DbConnection, DraftPatchSupportTableAccess,
    EditorCursorsTableAccess, EditorDraftBlocksTableAccess, EditorDraftHeadersTableAccess,
    EditorDraftsTableAccess, EditorNamesTableAccess, NotesTableAccess, PublishedPostTableAccess,
    add_note, blog_accessQueryTableAccess, counterQueryTableAccess,
    draft_patch_supportQueryTableAccess, editor_cursorsQueryTableAccess,
    editor_namesQueryTableAccess, increment, notesQueryTableAccess, patch_draft,
    prepare_draft_catalog, published_postQueryTableAccess, set_draft_cursor, set_editor_name,
    write_post,
};
pub use crabtime_module_bindings::{DraftCursor, DraftHeader, PublishedPost};
pub use draft_feed::Draft;
use draft_feed::DraftFeed;
pub use lab::{
    LabNativeRecord, LabNativeSource, LabUpdate, LabWrite, LabWriteError, NativeRows, NativeUpdate,
    SharedDraftView, SharedUpdate, SharedWrite, WorkbenchRows, WorkbenchUpdate,
    collaborator_identity,
};
pub use modules::ModuleSnapshot;
use spacetimedb_sdk::{DbContext, NextReconnect, Table, TableWithPrimaryKey};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::{
    Arc, Mutex, OnceLock,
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

// Notes are append-only. Keep a bounded index, not another copy of the
// contents. Snapshot order is unspecified; a delete invalidates the index
// so that a replay or future retention policy can refill the visible window.
#[derive(Default)]
struct RecentNotes {
    ids: BTreeSet<u64>,
    invalid: bool,
}
impl RecentNotes {
    fn insert(&mut self, id: u64) {
        self.ids.insert(id);
        if self.ids.len() > VISIBLE_NOTES {
            self.ids.pop_first();
        }
    }
    fn visible(&mut self, conn: &DbConnection) -> Vec<NoteRow> {
        let table = conn.db.notes();
        if self.invalid {
            self.ids.clear();
            for row in table.iter() {
                self.insert(row.id);
            }
            self.invalid = false;
        }
        self.ids
            .iter()
            .rev()
            .filter_map(|id| table.id().find(id))
            .map(|row| NoteRow {
                id: row.id,
                author: row.author.to_hex().to_string(),
                text: row.text,
            })
            .collect()
    }
}

#[cfg(test)]
mod recent_tests {
    use super::*;
    #[test]
    fn note_index_is_bounded_even_for_out_of_order_replay() {
        let mut notes = RecentNotes::default();
        for id in (1..=10_000).rev().chain(1..=10_000) {
            notes.insert(id);
            assert!(notes.ids.len() <= VISIBLE_NOTES);
        }
        assert_eq!(
            notes.ids.into_iter().collect::<Vec<_>>(),
            (9976..=10_000).collect::<Vec<_>>()
        );
    }
}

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
    pub drafts: Vec<DraftHeader>,
    pub open_draft: Option<Draft>,
    pub published: Vec<PublishedPost>,
}

pub enum BlogWriteError {
    Rejected(String),
    Unconfirmed,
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
    BlogWriteFinished(Result<(), BlogWriteError>),
    LabWriteFinished {
        attempt: u64,
        result: Result<f64, LabWriteError>,
    },
    SharedWriteFinished {
        attempt: u64,
        result: Result<(), LabWriteError>,
    },
}

pub struct Update {
    pub events: Vec<Event>,
    pub rows: Option<Rows>,
    pub cursors: Option<Vec<Peer>>,
    pub lab: Option<LabUpdate>,
    pub workbench: Option<WorkbenchUpdate>,
    pub native: Option<NativeUpdate>,
    pub modules: Option<Vec<ModuleSnapshot>>,
    pub shared: Option<SharedUpdate>,
    pub ended: bool,
}

pub struct Peer {
    pub cursor: DraftCursor,
    pub name: Option<String>,
}

/// Exactly one caller drives `next_update`. Reducer invocations only enqueue work.
pub struct Client {
    recent: Arc<Mutex<RecentNotes>>,
    conn: DbConnection,
    events: mpsc::Receiver<Event>,
    emit: mpsc::Sender<Event>,
    dirty: Arc<AtomicBool>,
    cursor_dirty: Arc<AtomicBool>,
    cursor_live: Arc<AtomicBool>,
    names_live: Arc<AtomicBool>,
    draft_feed: DraftFeed,
    lab: lab::Feed,
    workbench: lab::Feed,
    native: lab::Feed,
    modules: modules::Feed,
    shared: lab::Feed,
    prepared_catalog: Cell<bool>,
    editor_subscribed: Cell<bool>,
    rows_ready: Cell<bool>,
    reading: Cell<bool>,
    sandbox: Cell<bool>,
    workspace: Cell<bool>,
}

impl Client {
    pub async fn connect(token: Option<String>) -> Result<Self, String> {
        Self::start(token, true).await
    }

    /// UI clients mount additional projections on first use. Keep subscriptions
    /// across navigation for detached windows, dirty drafts and SDK replay.
    pub async fn on_demand(token: Option<String>) -> Result<Self, String> {
        Self::start(token, false).await
    }

    async fn start(token: Option<String>, eager: bool) -> Result<Self, String> {
        let recent = Arc::new(Mutex::new(RecentNotes::default()));
        let (emit, events) = mpsc::channel();
        let dirty = Arc::new(AtomicBool::new(false));
        let cursor_dirty = Arc::new(AtomicBool::new(false));
        let cursor_live = Arc::new(AtomicBool::new(false));
        let names_live = Arc::new(AtomicBool::new(false));
        let draft_feed = DraftFeed::default();
        let lab = lab::Feed::default();
        let workbench = lab::Feed::default();
        let native = lab::Feed::default();
        let modules = modules::Feed::default();
        let shared = lab::Feed::default();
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
                let recent = recent.clone();
                let (emit, dirty) = (emit.clone(), dirty.clone());
                let lab = lab.clone();
                let workbench = workbench.clone();
                let native = native.clone();
                let shared = shared.clone();
                let modules = modules.clone();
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
                        let recent = recent.clone();
                        move |_, row| {
                            recent.lock().unwrap().insert(row.id);
                            dirty.store(true, Ordering::Relaxed);
                        }
                    });
                    conn.db.notes().on_delete({
                        let dirty = dirty.clone();
                        move |_, _| {
                            recent.lock().unwrap().invalid = true;
                            dirty.store(true, Ordering::Relaxed);
                        }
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
                    conn.db
                        .editor_draft_headers()
                        .on_insert(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db
                        .editor_draft_headers()
                        .on_update(move |_, _, _| signal());
                    let signal = changed(&dirty);
                    conn.db
                        .editor_draft_headers()
                        .on_delete(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db
                        .editor_draft_blocks()
                        .on_insert(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db
                        .editor_draft_blocks()
                        .on_delete(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.published_post().on_insert(move |_, _| signal());
                    let signal = changed(&dirty);
                    conn.db.published_post().on_update(move |_, _, _| signal());
                    // `on_applied` fires once for the initial snapshot and again after SDK
                    // replay. Neither the initial handshake nor socket reconnection means live.
                    let initial = conn
                        .subscription_builder()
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
                        .add_query(|q| q.from.blog_access());
                    if !eager {
                        initial.subscribe();
                        return;
                    }
                    initial
                        .add_query(|q| q.from.counter())
                        .add_query(|q| q.from.notes())
                        .add_query(|q| q.from.published_post())
                        .subscribe();
                    lab.subscribe(conn);
                    workbench.subscribe_workbench(conn);
                    native.subscribe_native(conn);
                    modules.subscribe_modules(conn);
                    shared.subscribe_shared(conn);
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
                let lab = lab.clone();
                let workbench = workbench.clone();
                let native = native.clone();
                let shared = shared.clone();
                let modules = modules.clone();
                move |_, _, next| {
                    modules.unavailable();
                    lab.unavailable();
                    workbench.unavailable();
                    native.unavailable();
                    shared.unavailable();
                    report_loss(&emit, next, "Connection rejected");
                }
            })
            .on_disconnect({
                let emit = emit.clone();
                let lab = lab.clone();
                let workbench = workbench.clone();
                let native = native.clone();
                let shared = shared.clone();
                let modules = modules.clone();
                move |_, _, next| {
                    modules.unavailable();
                    lab.unavailable();
                    workbench.unavailable();
                    native.unavailable();
                    shared.unavailable();
                    report_loss(&emit, next, "Connection ended");
                }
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
            recent,
            conn,
            emit,
            events,
            dirty,
            cursor_dirty,
            cursor_live,
            names_live,
            draft_feed,
            lab,
            workbench,
            native,
            modules,
            shared,
            prepared_catalog: Cell::new(false),
            editor_subscribed: Cell::new(false),
            rows_ready: Cell::new(false),
            reading: Cell::new(eager),
            sandbox: Cell::new(eager),
            workspace: Cell::new(eager),
        })
    }

    pub fn read_site(&self) {
        if self.reading.replace(true) {
            return;
        }
        let dirty = self.dirty.clone();
        let emit = self.emit.clone();
        self.conn
            .subscription_builder()
            .on_applied(move |_| dirty.store(true, Ordering::Relaxed))
            .on_error(move |_, _| {
                let _ = emit.send(Event::Offline("Published articles unavailable".into()));
            })
            .add_query(|q| q.from.published_post())
            .subscribe();
    }
    pub fn open_sandbox(&self) {
        if self.sandbox.replace(true) {
            return;
        }
        let dirty = self.dirty.clone();
        let emit = self.emit.clone();
        self.conn
            .subscription_builder()
            .on_applied(move |_| dirty.store(true, Ordering::Relaxed))
            .on_error(move |_, _| {
                let _ = emit.send(Event::Offline("Sandbox unavailable".into()));
            })
            .add_query(|q| q.from.counter())
            .add_query(|q| q.from.notes())
            .subscribe();
    }
    pub fn open_workspace(&self) {
        if self.workspace.replace(true) {
            return;
        }
        self.lab.subscribe(&self.conn);
        self.workbench.subscribe_workbench(&self.conn);
        self.native.subscribe_native(&self.conn);
        self.modules.subscribe_modules(&self.conn);
        self.shared.subscribe_shared(&self.conn);
    }

    // A saved session authenticates readers too. Only mount the editor feeds
    // after the server grants access. SDK replay owns existing subscriptions.
    fn subscribe_editor(&self) {
        let conn = &self.conn;
        draft_feed::subscribe_catalog(conn, self.draft_feed.catalog.clone(), self.dirty.clone());
        let dirty = self.cursor_dirty.clone();
        let changed = move || dirty.store(true, Ordering::Relaxed);
        let signal = changed.clone();
        conn.db.editor_cursors().on_insert(move |_, _| signal());
        let signal = changed.clone();
        conn.db.editor_cursors().on_update(move |_, _, _| signal());
        let signal = changed.clone();
        conn.db.editor_cursors().on_delete(move |_, _| signal());
        let signal = changed.clone();
        conn.db.editor_names().on_insert(move |_, _| signal());
        let signal = changed.clone();
        conn.db.editor_names().on_update(move |_, _, _| signal());
        let signal = changed.clone();
        conn.db.editor_names().on_delete(move |_, _| signal());
        // Keep optional capabilities independent for older servers.
        let ready = self.cursor_live.clone();
        let signal = changed.clone();
        conn.subscription_builder()
            .on_applied(move |_| {
                ready.store(true, Ordering::Relaxed);
                signal();
            })
            .on_error(|_, _| {})
            .add_query(|q| q.from.editor_cursors())
            .subscribe();
        let ready = self.names_live.clone();
        conn.subscription_builder()
            .on_applied(move |_| {
                ready.store(true, Ordering::Relaxed);
                changed();
            })
            .on_error(|_, _| {})
            .add_query(|q| q.from.editor_names())
            .subscribe();
        let dirty = self.dirty.clone();
        conn.subscription_builder()
            .on_applied(move |_| dirty.store(true, Ordering::Relaxed))
            .on_error(|_, _| {})
            .add_query(|q| q.from.draft_patch_support())
            .subscribe();
    }

    fn editor_access(&self) -> bool {
        self.rows_ready.get() && self.conn.db.blog_access().iter().any(|row| row.admin)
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
            for event in &events {
                match event {
                    Event::Live => self.rows_ready.set(true),
                    Event::Replaying { .. } => {
                        self.recent.lock().unwrap().invalid = true;
                        self.prepared_catalog.set(false);
                        self.rows_ready.set(false);
                        self.draft_feed.replaying();
                    }
                    Event::Authenticated { .. } | Event::Retrying { .. } | Event::Offline(_) => {
                        self.rows_ready.set(false);
                    }
                    _ => {}
                }
            }
            let editor = self.editor_access();
            if editor && !self.editor_subscribed.replace(true) {
                self.subscribe_editor();
            }
            // Only a confirmed negative grant clears the active draft. A
            // transport loss must retain its watch for automatic replay.
            if self.rows_ready.get() && !editor && self.editor_subscribed.get() {
                self.watch_draft(None);
                self.prepared_catalog.set(false);
            }
            if editor && self.draft_feed.compact() && !self.prepared_catalog.replace(true) {
                let _ = self.conn.reducers.prepare_draft_catalog();
            }
            // Optional catalog and block subscriptions can replay before
            // blog_access. Never present that partial cache as lost editor
            // access, which would close Studio and discard its working copy.
            let rows = (self.rows_ready.get() && self.dirty.swap(false, Ordering::Relaxed))
                .then(|| self.rows());
            // Presence changes frequently; don't clone every draft and published
            // document when the only thing that moved was a caret.
            let cursors = self.cursor_dirty.swap(false, Ordering::Relaxed).then(|| {
                if !editor {
                    return Vec::new();
                }
                let names = self.conn.db.editor_names();
                self.conn
                    .db
                    .editor_cursors()
                    .iter()
                    .filter(|row| Some(row.connection) != self.conn.try_connection_id())
                    .map(|cursor| Peer {
                        name: names
                            .connection()
                            .find(&cursor.connection)
                            .map(|row| row.name),
                        cursor,
                    })
                    .collect()
            });
            let lab = self.lab.take(&self.conn);
            let workbench = self.workbench.take_workbench(&self.conn);
            let native = self.native.take_native(&self.conn);
            let modules = self.modules.take_modules(&self.conn);
            let shared = self.shared.take_shared(&self.conn);
            if ended
                || rows.is_some()
                || cursors.is_some()
                || lab.is_some()
                || workbench.is_some()
                || native.is_some()
                || modules.is_some()
                || shared.is_some()
                || !events.is_empty()
            {
                return Update {
                    events,
                    rows,
                    cursors,
                    lab,
                    workbench,
                    native,
                    modules,
                    shared,
                    ended,
                };
            }
        }
    }

    fn rows(&self) -> Rows {
        let notes = self.conn.db.notes();
        let recent_notes = self.recent.lock().unwrap().visible(&self.conn);
        let mut published: Vec<_> = self.conn.db.published_post().iter().collect();
        published.sort_unstable_by_key(|post| std::cmp::Reverse((post.published_at, post.id)));
        let blog_admin = self.editor_access();
        let mut drafts = if blog_admin {
            self.draft_feed.headers(&self.conn)
        } else {
            Vec::new()
        };
        drafts.sort_unstable_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
        let open_draft = self.draft_feed.active_draft(&self.conn, &drafts);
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
            blog_admin,
            drafts,
            open_draft,
            published,
        }
    }

    pub fn watch_draft(&self, id: Option<u128>) {
        if id.is_some() && !self.editor_access() {
            return;
        }
        self.draft_feed.watch(id, &self.conn, &self.dirty);
    }

    pub fn cached_draft(&self, header: &DraftHeader) -> Option<Draft> {
        if !self.editor_access() {
            return None;
        }
        self.draft_feed.cached_draft(&self.conn, header)
    }

    pub fn repair_draft_watch(&self) {
        self.draft_feed.repair(&self.conn, &self.dirty);
    }

    pub fn write_lab(&self, attempt: u64, revision: u64, write: LabWrite) -> Result<(), String> {
        lab::write(&self.conn, self.emit.clone(), attempt, revision, write)
    }

    pub fn write_shared(&self, attempt: u64, write: SharedWrite) -> Result<(), String> {
        lab::write_shared(&self.conn, self.emit.clone(), attempt, write)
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
            .write_post_then(
                id,
                expected_revision,
                title,
                document,
                publish,
                move |_, result| {
                    let result = result
                        .map_err(|_| BlogWriteError::Unconfirmed)
                        .and_then(|result| result.map_err(BlogWriteError::Rejected));
                    let _ = emit.send(Event::BlogWriteFinished(result));
                },
            )
            .map_err(|_| "Could not send blog write".into())
    }

    pub fn draft_patches_available(&self) -> bool {
        self.editor_access()
            && self
                .conn
                .db
                .draft_patch_support()
                .iter()
                .any(|row| row.version == 1)
    }

    pub fn patch_draft(&self, id: u128, base_revision: u64, changes: String) -> Result<(), String> {
        let emit = self.emit.clone();
        let dirty = self.dirty.clone();
        let compact = self.draft_feed.compact();
        self.conn
            .reducers
            .patch_draft_then(id, base_revision, changes, move |ctx, result| {
                // The SDK applies the reducer's transaction before this callback.
                // Deliver its authoritative row with the acknowledgment, since
                // it may contain changes from multiple other clients.
                let result = result
                    .map_err(|_| BlogWriteError::Unconfirmed)
                    .and_then(|result| result.map_err(BlogWriteError::Rejected))
                    .and_then(|()| {
                        let revision = if compact {
                            ctx.db
                                .editor_draft_headers()
                                .id()
                                .find(&id)
                                .map(|row| row.revision)
                        } else {
                            ctx.db
                                .editor_drafts()
                                .id()
                                .find(&id)
                                .map(|row| row.revision)
                        };
                        if revision.is_some_and(|revision| revision > base_revision) {
                            dirty.store(true, Ordering::Relaxed);
                            Ok(())
                        } else {
                            Err(BlogWriteError::Unconfirmed)
                        }
                    });
                let _ = emit.send(Event::BlogWriteFinished(result));
            })
            .map_err(|_| "Could not send draft changes".into())
    }

    pub fn share_cursor(&self, position: Option<(u128, u64, usize)>) -> bool {
        if !self.collaboration_available() {
            return false;
        }
        let (post, revision, caret) = position.unwrap_or_default();
        self.conn
            .reducers
            .set_draft_cursor(post, revision, caret as u64)
            .is_ok()
    }

    pub fn collaboration_available(&self) -> bool {
        self.editor_access() && self.cursor_live.load(Ordering::Relaxed)
    }

    pub fn editor_names_available(&self) -> bool {
        self.editor_access() && self.names_live.load(Ordering::Relaxed)
    }

    pub fn set_editor_name(&self, name: String) -> bool {
        self.editor_names_available() && self.conn.reducers.set_editor_name(name).is_ok()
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
