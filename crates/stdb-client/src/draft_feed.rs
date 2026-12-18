use crabtime_domain::blog::{Block, Document};
use crabtime_module_bindings::{
    BlogDraft, DbConnection, DraftBlockRow, DraftHeader, EditorDraftBlocksTableAccess,
    EditorDraftHeadersTableAccess, EditorDraftsTableAccess, SubscriptionHandle,
    editor_draft_blocksQueryTableAccess, editor_draft_headersQueryTableAccess,
    editor_draftsQueryTableAccess,
};
use spacetimedb_sdk::{DbContext, SubscriptionHandle as _, Table};
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use web_time::Instant;

pub struct Draft {
    pub id: u128,
    pub revision: u64,
    pub title: String,
    pub document: Document,
}

#[derive(Default)]
pub(super) struct DraftFeed {
    pub catalog: Arc<AtomicBool>,
    active: RefCell<Option<Watch>>,
}

struct Watch {
    id: u128,
    mode: Mode,
    handle: Option<SubscriptionHandle>,
}

enum Mode {
    Legacy,
    Blocks {
        applied: Arc<AtomicBool>,
        failed: Arc<AtomicBool>,
        missing_since: Option<Instant>,
        cache: Vec<(String, Block)>,
    },
    Snapshot,
}

pub(super) fn subscribe_catalog(
    conn: &DbConnection,
    catalog: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
) {
    let applied = catalog.clone();
    let refresh = dirty.clone();
    conn.subscription_builder()
        .on_applied(move |_| {
            applied.store(true, Ordering::Relaxed);
            refresh.store(true, Ordering::Relaxed);
        })
        .on_error(move |ctx, _| {
            // An older module does not expose the compact catalog.
            catalog.store(false, Ordering::Relaxed);
            let refresh = dirty.clone();
            ctx.subscription_builder()
                .on_applied(move |_| refresh.store(true, Ordering::Relaxed))
                .add_query(|q| q.from.editor_drafts())
                .subscribe();
        })
        .add_query(|q| q.from.editor_draft_headers())
        .subscribe();
}

impl DraftFeed {
    pub fn compact(&self) -> bool {
        self.catalog.load(Ordering::Relaxed)
    }

    pub fn headers(&self, conn: &DbConnection) -> Vec<DraftHeader> {
        if self.compact() {
            conn.db.editor_draft_headers().iter().collect()
        } else {
            conn.db
                .editor_drafts()
                .iter()
                .map(|row| DraftHeader {
                    id: row.id,
                    title: row.title,
                    revision: row.revision,
                    published_revision: row.published_revision,
                })
                .collect()
        }
    }

    pub fn watch(&self, id: Option<u128>, conn: &DbConnection, dirty: &Arc<AtomicBool>) {
        let mut active = self.active.borrow_mut();
        if active.as_ref().map(|watch| watch.id) == id
            && !active
                .as_ref()
                .is_some_and(|watch| self.compact() && matches!(watch.mode, Mode::Legacy))
        {
            return;
        }
        if let Some(handle) = active.take().and_then(|watch| watch.handle) {
            let _ = handle.unsubscribe();
        }
        *active = id.map(|id| {
            if !self.compact() {
                return Watch {
                    id,
                    mode: Mode::Legacy,
                    handle: None,
                };
            }
            let failed = Arc::new(AtomicBool::new(false));
            let flag = failed.clone();
            let applied = Arc::new(AtomicBool::new(false));
            let ready = applied.clone();
            let refresh = dirty.clone();
            let refresh_after_apply = dirty.clone();
            let handle = conn
                .subscription_builder()
                .on_applied(move |_| {
                    ready.store(true, Ordering::Relaxed);
                    refresh_after_apply.store(true, Ordering::Relaxed);
                })
                .on_error(move |_, _| {
                    flag.store(true, Ordering::Relaxed);
                    refresh.store(true, Ordering::Relaxed);
                })
                .add_query(|q| q.from.editor_draft_blocks(id))
                .subscribe();
            Watch {
                id,
                mode: Mode::Blocks {
                    applied,
                    failed,
                    missing_since: None,
                    cache: Vec::new(),
                },
                handle: Some(handle),
            }
        });
    }

    pub fn active_draft(&self, conn: &DbConnection, headers: &[DraftHeader]) -> Option<Draft> {
        let mut active = self.active.borrow_mut();
        let watch = active.as_mut()?;
        let header = headers.iter().find(|header| header.id == watch.id)?;
        match &mut watch.mode {
            Mode::Blocks {
                applied,
                cache,
                missing_since,
                ..
            } => {
                // Let the complete initial snapshot arrive before checking
                // for a missing revision on a slow link.
                if !applied.load(Ordering::Relaxed) {
                    return None;
                }
                let draft = assemble(
                    header,
                    conn.db
                        .editor_draft_blocks()
                        .iter()
                        .filter(|row| row.post_id == header.id),
                    cache,
                );
                if draft.is_some() {
                    *missing_since = None;
                } else {
                    missing_since.get_or_insert_with(Instant::now);
                }
                draft
            }
            _ => decode_snapshot(
                conn.db.editor_drafts().id().find(&watch.id)?,
                header.revision,
            ),
        }
    }

    /// Used when opening a draft already in the legacy cache (or discarding
    /// edits to the current draft). The block path normally opens on arrival.
    pub fn cached_draft(&self, conn: &DbConnection, header: &DraftHeader) -> Option<Draft> {
        if !self.compact() {
            return decode_snapshot(
                conn.db.editor_drafts().id().find(&header.id)?,
                header.revision,
            );
        }
        self.active_draft(conn, std::slice::from_ref(header))
    }

    pub fn repair(&self, conn: &DbConnection, dirty: &Arc<AtomicBool>) {
        let mut active = self.active.borrow_mut();
        let Some(watch) = active.as_mut() else { return };
        if !self.compact() && !matches!(watch.mode, Mode::Legacy) {
            if let Some(handle) = watch.handle.take() {
                let _ = handle.unsubscribe();
            }
            watch.mode = Mode::Legacy;
            return;
        }
        if self.compact() && matches!(watch.mode, Mode::Legacy) {
            let id = watch.id;
            drop(active);
            self.watch(Some(id), conn, dirty);
            return;
        }
        let Mode::Blocks {
            failed,
            missing_since,
            ..
        } = &watch.mode
        else {
            return;
        };
        // A brief gap while joining two subscriptions isn't a corrupt draft.
        // Replays start with all current block rows; use a scoped legacy
        // snapshot if the block view failed or a revision stays incomplete.
        if !failed.load(Ordering::Relaxed)
            && !missing_since.is_some_and(|start| start.elapsed() >= Duration::from_secs(2))
        {
            return;
        }
        if let Some(handle) = watch.handle.take() {
            let _ = handle.unsubscribe();
        }
        let id = watch.id;
        let refresh = dirty.clone();
        watch.handle = Some(
            conn.subscription_builder()
                .on_applied(move |_| refresh.store(true, Ordering::Relaxed))
                .add_query(|q| q.from.editor_drafts().r#where(|row| row.id.eq(id)))
                .subscribe(),
        );
        watch.mode = Mode::Snapshot;
    }

    pub fn replaying(&self) {
        if let Some(Watch {
            mode:
                Mode::Blocks {
                    applied,
                    missing_since,
                    ..
                },
            ..
        }) = self.active.borrow_mut().as_mut()
        {
            applied.store(false, Ordering::Relaxed);
            *missing_since = None;
        }
    }
}

fn decode_snapshot(row: BlogDraft, revision: u64) -> Option<Draft> {
    if row.revision != revision {
        return None;
    }
    Some(Draft {
        id: row.id,
        revision,
        title: row.title,
        document: Document::decode(&row.document).ok()?,
    })
}

fn assemble(
    header: &DraftHeader,
    rows: impl Iterator<Item = DraftBlockRow>,
    cache: &mut Vec<(String, Block)>,
) -> Option<Draft> {
    let mut rows: Vec<_> = rows.collect();
    rows.sort_unstable_by_key(|row| row.index);
    let marker = rows.pop()?;
    if marker.index != u32::MAX
        || marker.revision != header.revision
        || marker.count as usize != rows.len()
        || rows.is_empty()
        || !rows
            .iter()
            .enumerate()
            .all(|(index, row)| row.index as usize == index)
    {
        return None;
    }
    cache.truncate(rows.len());
    for (index, row) in rows.into_iter().enumerate() {
        if index == cache.len() {
            let block = Block::decode(&row.json).ok()?;
            cache.push((row.json, block));
        } else if cache[index].0 != row.json {
            let block = Block::decode(&row.json).ok()?;
            cache[index] = (row.json, block);
        }
    }
    Some(Draft {
        id: header.id,
        revision: header.revision,
        title: header.title.clone(),
        document: Document {
            blocks: cache.iter().map(|(_, block)| block.clone()).collect(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_exposes_partial_or_mismatched_revisions() {
        let header = DraftHeader {
            id: 1,
            revision: 4,
            published_revision: 0,
            title: "Draft".into(),
        };
        let row = |index, revision, count| DraftBlockRow {
            post_id: 1,
            index,
            revision,
            count,
            json: r#"{"kind":"paragraph","spans":[]}"#.into(),
        };
        let mut cache = Vec::new();
        let head = row(u32::MAX, 4, 2);
        assert!(
            assemble(
                &header,
                [row(0, 0, 0), head.clone()].into_iter(),
                &mut cache
            )
            .is_none()
        );
        assert!(
            assemble(
                &header,
                [row(0, 0, 0), row(0, 0, 0), head.clone()].into_iter(),
                &mut cache
            )
            .is_none()
        );
        assert!(
            assemble(
                &header,
                [row(0, 0, 0), row(1, 0, 0), row(u32::MAX, 3, 2)].into_iter(),
                &mut cache
            )
            .is_none()
        );
        let full = assemble(
            &header,
            [row(1, 0, 0), head, row(0, 0, 0)].into_iter(),
            &mut cache,
        )
        .unwrap();
        assert_eq!(full.document.blocks.len(), 2);
    }
}
