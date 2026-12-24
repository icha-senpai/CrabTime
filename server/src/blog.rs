use crate::ModuleEnvAccess;
use crabtime_domain::blog::{Block, Document, DraftPatch, MAX_IMAGE_BYTES, title};
use spacetimedb::{
    ConnectionId, Identity, Query, ReducerContext, Table, Timestamp, ViewContext, reducer, table,
    view,
};

#[table(accessor = blog_draft)]
pub struct BlogDraft {
    #[primary_key]
    pub id: u128,
    pub revision: u64,
    pub published_revision: u64,
    pub title: String,
    pub document: String,
}

/// A snapshot write resets the index mapping. In-place patches retain that
/// mapping and track the last write to each slot without storing old documents.
#[table(accessor = draft_block_versions)]
pub struct DraftBlockVersions {
    #[primary_key]
    pub id: u128,
    pub snapshot_revision: u64,
    pub title_revision: u64,
    pub blocks: Vec<u64>,
}

#[table(accessor = published_post, public)]
pub struct PublishedPost {
    #[primary_key]
    pub id: u128,
    pub title: String,
    pub document: String,
    pub published_at: Timestamp,
}

#[derive(spacetimedb::SpacetimeType)]
pub struct BlogAccess {
    pub admin: bool,
}

fn is_editor(sender: Identity, admin: Option<&str>, editors: Option<&str>) -> bool {
    let sender = sender.to_hex();
    admin
        .into_iter()
        .chain(editors.into_iter().flat_map(|list| list.split(',')))
        .any(|hex| {
            let hex = hex.trim();
            let hex = hex.strip_prefix("0x").unwrap_or(hex);
            hex.eq_ignore_ascii_case(sender.as_str())
        })
}

#[view(accessor = blog_access, public)]
pub fn blog_access(ctx: &ViewContext) -> Option<BlogAccess> {
    Some(BlogAccess {
        admin: is_editor(
            ctx.sender(),
            ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
            ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
        ),
    })
}

#[view(accessor = editor_drafts, public)]
pub fn editor_drafts(ctx: &ViewContext) -> impl Query<BlogDraft> {
    // Stored IDs are positive. A strict lower bound of MAX can never match.
    let lower = if can_read_drafts(ctx) { 0 } else { u128::MAX };
    ctx.from.blog_draft().r#where(move |row| row.id.gt(lower))
}

fn can_read_drafts(ctx: &ViewContext) -> bool {
    is_editor(
        ctx.sender(),
        ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
        ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
    )
}

// A metadata-only index for Library. The full document remains canonical.
#[table(accessor = draft_header)]
pub struct DraftHeader {
    #[primary_key]
    pub id: u128,
    pub revision: u64,
    pub published_revision: u64,
    pub title: String,
}

#[view(accessor = editor_draft_headers, public)]
pub fn editor_draft_headers(ctx: &ViewContext) -> impl Query<DraftHeader> {
    let lower = if can_read_drafts(ctx) { 0 } else { u128::MAX };
    ctx.from.draft_header().r#where(move |row| row.id.gt(lower))
}

fn index_draft(ctx: &ReducerContext, draft: &BlogDraft) {
    let header = DraftHeader {
        id: draft.id,
        revision: draft.revision,
        published_revision: draft.published_revision,
        title: draft.title.clone(),
    };
    let headers = ctx.db.draft_header().id();
    if headers.find(draft.id).is_some() {
        headers.update(header);
    } else {
        ctx.db.draft_header().insert(header);
    }
}

/// A newly upgraded module may already have drafts from before the metadata
/// catalog existed. Populate the index idempotently before opening Library.
#[reducer]
pub fn prepare_draft_catalog(ctx: &ReducerContext) -> Result<(), String> {
    require_editor(ctx)?;
    let drafts = ctx.db.blog_draft();
    let headers = ctx.db.draft_header();
    if drafts.count() != headers.count() {
        for draft in drafts
            .iter()
            .filter(|row| headers.id().find(row.id).is_none())
        {
            index_draft(ctx, &draft);
        }
    }
    Ok(())
}

#[derive(spacetimedb::SpacetimeType)]
pub struct DraftBlockRow {
    pub post_id: u128,
    pub index: u32,
    pub json: String,
    pub revision: u64,
    pub count: u32,
}

/// The marker at index MAX belongs to the same projection as its block rows.
/// Only the marker is revisioned; unchanged block rows remain identical.
#[view(accessor = editor_draft_blocks, public)]
pub fn editor_draft_blocks(ctx: &ViewContext, post_id: u128) -> Vec<DraftBlockRow> {
    if !can_read_drafts(ctx) {
        return Vec::new();
    }
    let Some(row) = ctx.db.blog_draft().id().find(post_id) else {
        return Vec::new();
    };
    let Ok(body) = Document::decode(&row.document) else {
        return Vec::new();
    };
    let Ok(count) = u32::try_from(body.blocks.len()) else {
        return Vec::new();
    };
    let mut rows = Vec::with_capacity(body.blocks.len() + 1);
    for (index, block) in body.blocks.iter().enumerate() {
        let Ok(json) = block.encode() else {
            return Vec::new();
        };
        rows.push(DraftBlockRow {
            post_id,
            index: index as u32,
            json,
            revision: 0,
            count: 0,
        });
    }
    rows.push(DraftBlockRow {
        post_id,
        index: u32::MAX,
        json: String::new(),
        revision: row.revision,
        count,
    });
    rows
}

#[derive(spacetimedb::SpacetimeType)]
pub struct DraftPatchSupport {
    pub version: u8,
}

// Subscribe separately from the journal so new clients can use snapshots on
// older modules and old clients can keep writing guarded snapshots.
#[view(accessor = draft_patch_support, public)]
pub fn draft_patch_support(_: &ViewContext) -> Option<DraftPatchSupport> {
    Some(DraftPatchSupport { version: 1 })
}

fn require_editor(ctx: &ReducerContext) -> Result<(), &'static str> {
    if !is_editor(
        ctx.sender(),
        ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
        ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
    ) {
        return Err("Only the blog admin can write posts");
    }
    Ok(())
}

// Enforce the picker contract on direct SDK calls too. Keep legacy documents
// readable; an unrelated patch need not re-upload an existing attachment.
fn check_attachment(block: &Block) -> Result<(), &'static str> {
    if block
        .image
        .as_ref()
        .is_some_and(|img| img.bytes.len() > MAX_IMAGE_BYTES as usize)
    {
        return Err("Choose an image no larger than 2 MiB.");
    }
    Ok(())
}

#[reducer]
pub fn write_post(
    ctx: &ReducerContext,
    id: u128,
    expected_revision: u64,
    title_text: String,
    document: String,
    publish: bool,
) -> Result<(), String> {
    require_editor(ctx)?;
    if id == 0 {
        return Err("Invalid post ID".into());
    }
    let key = ctx.db.blog_draft().id();
    let previous = key.find(id);
    if previous.as_ref().map_or(0, |row| row.revision) != expected_revision {
        return Err("This draft changed elsewhere. Open the saved draft before retrying.".into());
    }
    let title = title(&title_text)?;
    let body = Document::decode(&document)?;
    body.blocks.iter().try_for_each(check_attachment)?;
    if publish && (title.is_empty() || !body.has_content()) {
        return Err("Give the post a title and some content before publishing".into());
    }
    let revision = expected_revision
        .checked_add(1)
        .ok_or("Revision exhausted")?;
    let mut draft = BlogDraft {
        id,
        title: title.into(),
        document: body.encode()?,
        revision,
        published_revision: previous.as_ref().map_or(0, |row| row.published_revision),
    };
    if publish {
        let post = PublishedPost {
            id,
            title: draft.title.clone(),
            document: draft.document.clone(),
            published_at: ctx.timestamp,
        };
        if ctx.db.published_post().id().find(id).is_some() {
            ctx.db.published_post().id().update(post);
        } else {
            ctx.db.published_post().insert(post);
        }
        draft.published_revision = revision;
    }
    index_draft(ctx, &draft);
    if previous.is_some() {
        key.update(draft);
    } else {
        ctx.db.blog_draft().insert(draft);
    }
    ctx.db.draft_block_versions().id().delete(id);
    Ok(())
}

#[reducer]
pub fn patch_draft(
    ctx: &ReducerContext,
    id: u128,
    base_revision: u64,
    changes: String,
) -> Result<(), String> {
    require_editor(ctx)?;
    let drafts = ctx.db.blog_draft().id();
    let versions = ctx.db.draft_block_versions().id();
    let draft = drafts
        .find(id)
        .ok_or("Save the draft before editing it together")?;
    let saved_versions = versions.find(id);
    // Reject impossible bases before parsing either document. Individual
    // touched-block checks below still permit disjoint, older edits.
    let snapshot = saved_versions
        .as_ref()
        .map_or(draft.revision, |v| v.snapshot_revision);
    if !(snapshot..=draft.revision).contains(&base_revision) {
        return Err(STALE.into());
    }
    let patch = DraftPatch::decode(&changes)?;
    let has_versions = saved_versions.is_some();
    let (draft, block_versions) = apply_patch(draft, saved_versions, base_revision, patch)?;
    index_draft(ctx, &draft);
    drafts.update(draft);
    if has_versions {
        versions.update(block_versions);
    } else {
        ctx.db.draft_block_versions().insert(block_versions);
    }
    Ok(())
}

const STALE: &str =
    "This draft changed elsewhere. Studio will check the saved version before retrying.";

fn apply_patch(
    mut draft: BlogDraft,
    versions: Option<DraftBlockVersions>,
    base_revision: u64,
    patch: DraftPatch,
) -> Result<(BlogDraft, DraftBlockVersions), &'static str> {
    let mut body = Document::decode(&draft.document)?;
    let mut versions = versions.unwrap_or_else(|| DraftBlockVersions {
        id: draft.id,
        snapshot_revision: draft.revision,
        title_revision: draft.revision,
        blocks: vec![draft.revision; body.blocks.len()],
    });
    if base_revision < versions.snapshot_revision || base_revision > draft.revision {
        return Err(STALE);
    }
    let revision = draft.revision.checked_add(1).ok_or("Revision exhausted")?;
    if let Some(new_title) = patch.title {
        if versions.title_revision > base_revision {
            return Err(STALE);
        }
        draft.title = title(&new_title)?.into();
        versions.title_revision = revision;
    }
    for replacement in patch.blocks {
        let index = replacement.index as usize;
        let block = body
            .blocks
            .get_mut(index)
            .ok_or("Invalid draft block index")?;
        let last_changed = versions.blocks.get_mut(index).ok_or(STALE)?;
        if *last_changed > base_revision {
            return Err(STALE);
        }
        check_attachment(&replacement.block)?;
        *block = replacement.block;
        *last_changed = revision;
    }
    draft.document = body.encode()?;
    draft.revision = revision;
    Ok((draft, versions))
}

#[table(accessor = draft_cursor)]
pub struct DraftCursor {
    #[primary_key]
    pub connection: ConnectionId,
    pub author: Identity,
    pub post_id: u128,
    pub revision: u64,
    pub caret: u64,
}

#[view(accessor = editor_cursors, public)]
pub fn editor_cursors(ctx: &ViewContext) -> impl Query<DraftCursor> {
    let lower = if is_editor(
        ctx.sender(),
        ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
        ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
    ) {
        0
    } else {
        u128::MAX
    };
    ctx.from
        .draft_cursor()
        .r#where(move |row| row.post_id.gt(lower))
}

#[reducer]
pub fn set_draft_cursor(
    ctx: &ReducerContext,
    post_id: u128,
    revision: u64,
    caret: u64,
) -> Result<(), String> {
    if !is_editor(
        ctx.sender(),
        ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
        ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
    ) {
        return Err("Only editors can share a draft cursor".into());
    }
    let connection = ctx
        .connection_id()
        .ok_or("Editor presence requires a live connection")?;
    let key = ctx.db.draft_cursor().connection();
    // Keep stale editors present; clients only draw matching-revision carets.
    // A zero ID clears presence.
    if post_id == 0
        || !ctx
            .db
            .blog_draft()
            .id()
            .find(post_id)
            .is_some_and(|draft| revision <= draft.revision)
    {
        key.delete(connection);
        return Ok(());
    }
    let cursor = DraftCursor {
        connection,
        author: ctx.sender(),
        post_id,
        revision,
        caret,
    };
    if key.find(connection).is_some() {
        key.update(cursor);
    } else {
        ctx.db.draft_cursor().insert(cursor);
    }
    Ok(())
}

#[table(accessor = editor_name)]
pub struct EditorName {
    #[primary_key]
    pub connection: ConnectionId,
    pub name: String,
}

#[view(accessor = editor_names, public)]
pub fn editor_names(ctx: &ViewContext) -> impl Query<EditorName> {
    let editor = is_editor(
        ctx.sender(),
        ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
        ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
    );
    ctx.from.editor_name().r#where(move |row| {
        if editor {
            row.name.ne(String::new())
        } else {
            row.name.eq(String::new())
        }
    })
}

#[reducer]
pub fn set_editor_name(ctx: &ReducerContext, name: String) -> Result<(), String> {
    if !is_editor(
        ctx.sender(),
        ctx.env.CRABTIME_BLOG_ADMIN().as_deref(),
        ctx.env.CRABTIME_BLOG_EDITORS().as_deref(),
    ) {
        return Err("Only editors can set an editor name".into());
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err("Use a single-line editor name of 1–32 characters".into());
    }
    let connection = ctx
        .connection_id()
        .ok_or("Editor names require a live connection")?;
    let key = ctx.db.editor_name().connection();
    let row = EditorName {
        connection,
        name: name.into(),
    };
    if key.find(connection).is_some() {
        key.update(row);
    } else {
        ctx.db.editor_name().insert(row);
    }
    Ok(())
}

#[reducer(client_disconnected)]
pub fn leave_draft(ctx: &ReducerContext) {
    if let Some(connection) = ctx.connection_id() {
        ctx.db.draft_cursor().connection().delete(connection);
        ctx.db.editor_name().connection().delete(connection);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crabtime_domain::blog::{BlockKind, BlockReplacement, ImageAttachment, ImageSide};

    #[test]
    fn direct_writes_share_the_picker_limit_and_oversize_patches_fail() {
        let mut replacement = quote(0);
        let mut bytes = vec![0; MAX_IMAGE_BYTES as usize];
        bytes[..3].copy_from_slice(&[255, 216, 255]);
        replacement.block.image = Some(ImageAttachment {
            bytes: bytes.into(),
            alt: "fixture".into(),
            side: ImageSide::Left,
            width_percent: 30,
        });
        assert!(check_attachment(&replacement.block).is_ok());
        std::sync::Arc::make_mut(&mut replacement.block.image.as_mut().unwrap().bytes).push(0);
        assert!(check_attachment(&replacement.block).is_err());
        let result = apply_patch(
            draft(),
            None,
            7,
            DraftPatch {
                title: Some("changed".into()),
                blocks: vec![replacement],
            },
        );
        assert_eq!(result.err(), Some("Choose an image no larger than 2 MiB."));
    }

    fn draft() -> BlogDraft {
        BlogDraft {
            id: 1,
            revision: 7,
            published_revision: 4,
            title: "Shared draft".into(),
            document: Document {
                blocks: vec![Block::default(); 6],
            }
            .encode()
            .unwrap(),
        }
    }

    fn quote(index: u32) -> BlockReplacement {
        BlockReplacement {
            index,
            block: Block {
                kind: BlockKind::Quote,
                ..Block::default()
            },
        }
    }

    #[test]
    fn six_stale_but_disjoint_writes_commit_without_retrying() {
        let mut draft = draft();
        let mut versions = None;
        for index in 0..6 {
            let patch = DraftPatch {
                title: None,
                blocks: vec![quote(index)],
            };
            let (updated, changes) = apply_patch(draft, versions, 7, patch).unwrap();
            draft = updated;
            versions = Some(changes);
        }
        assert_eq!(draft.revision, 13);
        assert_eq!(draft.published_revision, 4);
        let body = Document::decode(&draft.document).unwrap();
        assert!(
            body.blocks
                .iter()
                .all(|block| block.kind == BlockKind::Quote)
        );
    }

    #[test]
    fn overlaps_and_snapshot_barriers_reject_stale_writes() {
        let (draft, versions) = apply_patch(
            draft(),
            None,
            7,
            DraftPatch {
                title: Some("Changed title".into()),
                blocks: vec![quote(0)],
            },
        )
        .unwrap();
        let patch = DraftPatch {
            title: None,
            blocks: vec![quote(0), quote(1)],
        };
        assert!(apply_patch(draft, Some(versions), 7, patch).is_err());

        // A legacy snapshot save cleared the block versions; block 1 may
        // now refer to a different paragraph even if the count is the same.
        let mut snapshot = self::draft();
        snapshot.revision = 8;
        let patch = DraftPatch {
            title: None,
            blocks: vec![quote(1)],
        };
        assert!(apply_patch(snapshot, None, 7, patch).is_err());
    }
}
