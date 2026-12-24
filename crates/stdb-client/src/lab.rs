use super::Event;
use crabtime_domain::lab::{INSTANCE, shared::Edit};
use crabtime_module_bindings::{
    DbConnection, DynamicLab, DynamicLabAccessTableAccess, DynamicLabCounterTableAccess,
    DynamicLabTableAccess, LabIncident, LabIncidentTableAccess, LabOperatorAccessTableAccess,
    LabRequest, LabRequestTableAccess, LabStockTableAccess, apply_lab_record,
    dynamic_lab_accessQueryTableAccess, dynamic_lab_counterQueryTableAccess,
    dynamic_labQueryTableAccess, invoke_dynamic_lab, lab_incidentQueryTableAccess,
    lab_operator_accessQueryTableAccess, lab_requestQueryTableAccess, lab_stockQueryTableAccess,
    publish_dynamic_lab, rollback_dynamic_lab,
};
pub use crabtime_module_bindings::{LabNativeRecord, LabNativeSource, SharedDraftView};
use crabtime_module_bindings::{
    LabNativeRecordsTableAccess, LabNativeSourcesTableAccess, lab_native_recordsQueryTableAccess,
    lab_native_sourcesQueryTableAccess,
};
use crabtime_module_bindings::{
    ModuleSnapshot, MyAppModulesTableAccess, my_app_modulesQueryTableAccess, run_app_workflow,
};
use crabtime_module_bindings::{
    MyLabDraftTableAccess, edit_lab_draft, invite_lab_draft, my_lab_draftQueryTableAccess,
    publish_lab_draft, review_lab_draft, start_lab_draft,
};
use spacetimedb_sdk::{DbContext, Identity, Table, TableWithPrimaryKey};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use web_time::Instant;

pub enum LabUpdate {
    Unavailable,
    Snapshot {
        published: Option<DynamicLab>,
        counter: Option<u64>,
        can_write: bool,
    },
}

pub enum LabWrite {
    Workflow(crabtime_domain::lab::runtime::Call),
    Publish(String),
    Rollback(u64),
    Invoke(u16),
    Record { node: u16, id: u16, revision: u64 },
}

#[derive(Default)]
pub struct WorkbenchRows {
    pub incidents: Vec<LabIncident>,
    pub requests: Vec<LabRequest>,
    pub stock: Option<u16>,
    pub can_operate: bool,
}

pub enum WorkbenchUpdate {
    Unavailable,
    Snapshot(WorkbenchRows),
}

#[derive(Default)]
pub struct NativeRows {
    pub sources: Vec<LabNativeSource>,
    pub records: Vec<LabNativeRecord>,
}

pub enum NativeUpdate {
    Unavailable,
    Snapshot(NativeRows),
}

pub enum SharedUpdate {
    Unavailable,
    Snapshot(Option<SharedDraftView>),
}

pub enum SharedWrite {
    Start,
    Invite { identity: Identity, grant: bool },
    Edit(Edit),
    Review(u64),
    Publish(u64),
}

pub fn collaborator_identity(value: &str) -> Result<Identity, &'static str> {
    Identity::from_hex(value.trim()).map_err(|_| "Enter the collaborator’s public identity")
}

pub enum LabWriteError {
    Rejected(String),
    Unconfirmed,
}

#[derive(Clone, Default)]
pub(crate) struct Feed {
    dirty: Arc<AtomicBool>,
    ready: Arc<AtomicBool>,
}

impl Feed {
    fn signal(&self) -> impl Fn() + use<> {
        let dirty = self.dirty.clone();
        move || dirty.store(true, Ordering::Relaxed)
    }

    fn applied(&self) {
        self.ready.store(true, Ordering::Relaxed);
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn subscribe(&self, conn: &DbConnection) {
        let signal = || self.signal();
        let changed = signal();
        conn.db.dynamic_lab().on_insert(move |_, _| changed());
        let changed = signal();
        conn.db.dynamic_lab().on_update(move |_, _, _| changed());
        let changed = signal();
        conn.db.dynamic_lab().on_delete(move |_, _| changed());
        let changed = signal();
        conn.db
            .dynamic_lab_counter()
            .on_insert(move |_, _| changed());
        let changed = signal();
        conn.db
            .dynamic_lab_counter()
            .on_update(move |_, _, _| changed());
        let changed = signal();
        conn.db
            .dynamic_lab_counter()
            .on_delete(move |_, _| changed());
        let changed = signal();
        conn.db
            .dynamic_lab_access()
            .on_insert(move |_, _| changed());
        let changed = signal();
        conn.db
            .dynamic_lab_access()
            .on_delete(move |_, _| changed());
        let applied = self.clone();
        let failed = self.clone();
        // An older module may not have these tables. Never hold the journal's
        // own live/replay state behind this optional subscription.
        conn.subscription_builder()
            .on_applied(move |_| applied.applied())
            .on_error(move |_, _| failed.unavailable())
            .add_query(|q| q.from.dynamic_lab())
            .add_query(|q| q.from.dynamic_lab_counter())
            .add_query(|q| q.from.dynamic_lab_access())
            .subscribe();
    }

    pub fn subscribe_workbench(&self, conn: &DbConnection) {
        // Keep this subscription separate from V1 so the original experiment
        // still works against a module without V2 workflow tables.
        macro_rules! watch {
            ($table:expr) => {{
                let changed = self.signal();
                $table.on_insert(move |_, _| changed());
                let changed = self.signal();
                $table.on_delete(move |_, _| changed());
            }};
        }
        let db = &conn.db;
        watch!(db.lab_incident());
        watch!(db.lab_request());
        watch!(db.lab_stock());
        watch!(db.lab_operator_access());
        let changed = self.signal();
        db.lab_incident().on_update(move |_, _, _| changed());
        let changed = self.signal();
        db.lab_request().on_update(move |_, _, _| changed());
        let changed = self.signal();
        db.lab_stock().on_update(move |_, _, _| changed());
        let applied = self.clone();
        let failed = self.clone();
        conn.subscription_builder()
            .on_applied(move |_| applied.applied())
            .on_error(move |_, _| failed.unavailable())
            .add_query(|q| q.from.lab_incident())
            .add_query(|q| q.from.lab_request())
            .add_query(|q| q.from.lab_stock())
            .add_query(|q| q.from.lab_operator_access())
            .subscribe();
    }

    pub fn take_workbench(&self, conn: &DbConnection) -> Option<WorkbenchUpdate> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return None;
        }
        if !self.ready.load(Ordering::Relaxed) {
            return Some(WorkbenchUpdate::Unavailable);
        }
        let mut incidents: Vec<_> = conn.db.lab_incident().iter().collect();
        incidents.sort_by_key(|row| row.id);
        let mut requests: Vec<_> = conn.db.lab_request().iter().collect();
        requests.sort_by_key(|row| row.id);
        Some(WorkbenchUpdate::Snapshot(WorkbenchRows {
            incidents,
            requests,
            stock: conn
                .db
                .lab_stock()
                .id()
                .find(&INSTANCE)
                .map(|row| row.remaining),
            can_operate: conn
                .db
                .lab_operator_access()
                .iter()
                .any(|row| row.can_operate),
        }))
    }

    pub fn subscribe_native(&self, conn: &DbConnection) {
        let changed = self.signal();
        conn.db
            .lab_native_sources()
            .on_insert(move |_, _| changed());
        let changed = self.signal();
        conn.db
            .lab_native_sources()
            .on_delete(move |_, _| changed());
        let changed = self.signal();
        conn.db
            .lab_native_records()
            .on_insert(move |_, _| changed());
        let changed = self.signal();
        conn.db
            .lab_native_records()
            .on_delete(move |_, _| changed());
        let applied = self.clone();
        let failed = self.clone();
        // Older servers need not expose this catalog. Do not take the built-in
        // workflow or journal subscriptions down when it is absent.
        conn.subscription_builder()
            .on_applied(move |_| applied.applied())
            .on_error(move |_, _| failed.unavailable())
            .add_query(|q| q.from.lab_native_sources())
            .add_query(|q| q.from.lab_native_records())
            .subscribe();
    }

    pub fn take_native(&self, conn: &DbConnection) -> Option<NativeUpdate> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return None;
        }
        if !self.ready.load(Ordering::Relaxed) {
            return Some(NativeUpdate::Unavailable);
        }
        let mut sources: Vec<_> = conn.db.lab_native_sources().iter().collect();
        sources.sort_by_key(|source| source.id);
        let mut records: Vec<_> = conn.db.lab_native_records().iter().collect();
        records.sort_by_key(|row| (row.source, row.id));
        Some(NativeUpdate::Snapshot(NativeRows { sources, records }))
    }

    pub fn subscribe_modules(&self, conn: &DbConnection) {
        let changed = self.signal();
        conn.db.my_app_modules().on_insert(move |_, _| changed());
        let changed = self.signal();
        conn.db.my_app_modules().on_delete(move |_, _| changed());
        let applied = self.clone();
        let failed = self.clone();
        conn.subscription_builder()
            .on_applied(move |_| applied.applied())
            .on_error(move |_, _| failed.unavailable())
            .add_query(|q| q.from.my_app_modules())
            .subscribe();
    }

    pub fn take_modules(&self, conn: &DbConnection) -> Option<Vec<ModuleSnapshot>> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return None;
        }
        Some(if self.ready.load(Ordering::Relaxed) {
            conn.db.my_app_modules().iter().collect()
        } else {
            vec![]
        })
    }

    pub fn subscribe_shared(&self, conn: &DbConnection) {
        let changed = self.signal();
        conn.db.my_lab_draft().on_insert(move |_, _| changed());
        let changed = self.signal();
        conn.db.my_lab_draft().on_delete(move |_, _| changed());
        let applied = self.clone();
        let failed = self.clone();
        conn.subscription_builder()
            .on_applied(move |_| applied.applied())
            .on_error(move |_, _| failed.unavailable())
            .add_query(|q| q.from.my_lab_draft())
            .subscribe();
    }

    pub fn take_shared(&self, conn: &DbConnection) -> Option<SharedUpdate> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return None;
        }
        Some(if self.ready.load(Ordering::Relaxed) {
            SharedUpdate::Snapshot(conn.db.my_lab_draft().iter().next())
        } else {
            SharedUpdate::Unavailable
        })
    }

    pub fn unavailable(&self) {
        self.ready.store(false, Ordering::Relaxed);
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn take(&self, conn: &DbConnection) -> Option<LabUpdate> {
        if !self.dirty.swap(false, Ordering::Relaxed) {
            return None;
        }
        if !self.ready.load(Ordering::Relaxed) {
            return Some(LabUpdate::Unavailable);
        }
        Some(LabUpdate::Snapshot {
            published: conn.db.dynamic_lab().id().find(&INSTANCE),
            counter: conn
                .db
                .dynamic_lab_counter()
                .id()
                .find(&INSTANCE)
                .map(|row| row.value),
            can_write: conn.db.dynamic_lab_access().iter().any(|row| row.can_write),
        })
    }
}

pub(crate) fn write(
    conn: &DbConnection,
    emit: mpsc::Sender<Event>,
    attempt: u64,
    revision: u64,
    write: LabWrite,
) -> Result<(), String> {
    let start = Instant::now();
    let finish = move |_: &_, result: Result<Result<(), String>, _>| {
        let result = match result {
            Ok(Ok(())) => Ok(start.elapsed().as_secs_f64() * 1000.0),
            Ok(Err(reason)) => Err(LabWriteError::Rejected(reason)),
            Err(_) => Err(LabWriteError::Unconfirmed),
        };
        let _ = emit.send(Event::LabWriteFinished { attempt, result });
    };
    match write {
        LabWrite::Workflow(call) => {
            conn.reducers
                .run_app_workflow_then(revision, call.encode()?, finish)
        }
        LabWrite::Publish(definition) => conn
            .reducers
            .publish_dynamic_lab_then(revision, definition, finish),
        LabWrite::Rollback(target) => conn
            .reducers
            .rollback_dynamic_lab_then(revision, target, finish),
        LabWrite::Invoke(node) => conn
            .reducers
            .invoke_dynamic_lab_then(revision, node, finish),
        LabWrite::Record {
            node,
            id,
            revision: record_revision,
        } => conn
            .reducers
            .apply_lab_record_then(revision, node, id, record_revision, finish),
    }
    .map_err(|_| "Could not queue the Dynamic Lab write".into())
}

pub(crate) fn write_shared(
    conn: &DbConnection,
    emit: mpsc::Sender<Event>,
    attempt: u64,
    write: SharedWrite,
) -> Result<(), String> {
    let finish = move |_: &_, result: Result<Result<(), String>, _>| {
        let result = match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(reason)) => Err(LabWriteError::Rejected(reason)),
            Err(_) => Err(LabWriteError::Unconfirmed),
        };
        let _ = emit.send(Event::SharedWriteFinished { attempt, result });
    };
    match write {
        SharedWrite::Start => conn.reducers.start_lab_draft_then(finish),
        SharedWrite::Invite { identity, grant } => {
            conn.reducers.invite_lab_draft_then(identity, grant, finish)
        }
        SharedWrite::Edit(edit) => conn.reducers.edit_lab_draft_then(edit.to_json()?, finish),
        SharedWrite::Review(revision) => conn.reducers.review_lab_draft_then(revision, finish),
        SharedWrite::Publish(revision) => conn.reducers.publish_lab_draft_then(revision, finish),
    }
    .map_err(|_| "Could not send the shared draft change".into())
}
