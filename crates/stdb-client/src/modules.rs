use crabtime_domain::lab::runtime::{Part, State};
use crabtime_module_bindings::{
    DbConnection, ModuleSnapshot as Row, MyAppPartsTableAccess, my_app_partsQueryTableAccess,
};
use spacetimedb_sdk::{DbContext, Table};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub struct ModuleSnapshot {
    pub key: String,
    pub layout_revision: u64,
    pub state: Arc<State>,
    /// Sum of inserted and deleted JSON bodies, not transport bytes.
    pub changed_bytes: usize,
}

#[derive(Default)]
struct Cache {
    ready: bool,
    reset: bool,
    changes: Vec<(bool, Row)>,
    modules: BTreeMap<(u64, String), ModuleSnapshot>,
}

#[derive(Clone, Default)]
pub(crate) struct Feed(Arc<Mutex<Cache>>);

impl Feed {
    pub fn unavailable(&self) {
        *self.0.lock().unwrap() = Cache {
            reset: true,
            ..Default::default()
        };
    }
    pub fn subscribe_modules(&self, conn: &DbConnection) {
        let feed = self.clone();
        conn.db
            .my_app_parts()
            .on_insert(move |_, r| feed.0.lock().unwrap().changes.push((true, r.clone())));
        let feed = self.clone();
        conn.db
            .my_app_parts()
            .on_delete(move |_, r| feed.0.lock().unwrap().changes.push((false, r.clone())));
        let applied = self.clone();
        let failed = self.clone();
        conn.subscription_builder()
            .on_applied(move |_| {
                let mut cache = applied.0.lock().unwrap();
                cache.ready = true;
                cache.reset = true;
            })
            .on_error(move |_, _| failed.unavailable())
            .add_query(|q| q.from.my_app_parts())
            .subscribe();
    }

    // Called once after the SDK applies a whole message. Never expose a half
    // applied replacement or assume callback order on reconnect.
    pub fn take_modules(&self, conn: &DbConnection) -> Option<Vec<ModuleSnapshot>> {
        let mut cache = self.0.lock().unwrap();
        if !cache.reset && cache.changes.is_empty() {
            return None;
        }
        let mut changes = std::mem::take(&mut cache.changes);
        if std::mem::take(&mut cache.reset) {
            cache.modules.clear();
            if !cache.ready {
                return Some(vec![]);
            }
            changes = conn.db.my_app_parts().iter().map(|r| (true, r)).collect();
        }
        if !cache.ready {
            return None;
        }
        for m in cache.modules.values_mut() {
            m.changed_bytes = 0;
        }
        changes.sort_by_key(|(insert, _)| *insert);
        for (insert, row) in changes {
            let Ok(part) = Part::decode(&row.body) else {
                cache.modules.clear();
                cache.ready = false;
                return Some(vec![]);
            };
            let key = (row.layout_revision, row.key.clone());
            if !insert && matches!(part, Part::Revision(_)) {
                // Only an absent replacement removes the module. A revision
                // of zero is valid for an empty, newly installed module.
                if let Some(m) = cache.modules.get_mut(&key) {
                    m.layout_revision = 0;
                }
            }
            let m = cache.modules.entry(key).or_insert_with(|| ModuleSnapshot {
                layout_revision: 0,
                key: row.key,
                state: Arc::default(),
                changed_bytes: 0,
            });
            if insert && matches!(part, Part::Revision(_)) {
                m.layout_revision = row.layout_revision;
            }
            m.changed_bytes += row.body.len();
            part.apply(Arc::make_mut(&mut m.state), insert);
        }
        cache.modules.retain(|_, m| m.layout_revision != 0);
        Some(cache.modules.values().cloned().collect())
    }
}
