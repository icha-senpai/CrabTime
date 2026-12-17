use crabtime_domain::blog::{Document, title};
use spacetimedb::{
    Identity, Query, ReducerContext, Table, Timestamp, ViewContext, reducer, table, view,
};

#[spacetimedb::env]
pub struct BlogEnv {
    pub CRABTIME_BLOG_ADMIN: Option<String>,
}

#[table(accessor = blog_draft)]
pub struct BlogDraft {
    #[primary_key]
    pub id: u128,
    pub revision: u64,
    pub published_revision: u64,
    pub title: String,
    pub document: String,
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

fn is_admin(sender: Identity, configured: Option<&str>) -> bool {
    configured.is_some_and(|hex| {
        let hex = hex.strip_prefix("0x").unwrap_or(hex);
        hex.eq_ignore_ascii_case(sender.to_hex().as_str())
    })
}

#[view(accessor = blog_access, public)]
pub fn blog_access(ctx: &ViewContext) -> Option<BlogAccess> {
    Some(BlogAccess {
        admin: is_admin(ctx.sender(), ctx.env.CRABTIME_BLOG_ADMIN().as_deref()),
    })
}

#[view(accessor = editor_drafts, public)]
pub fn editor_drafts(ctx: &ViewContext) -> impl Query<BlogDraft> {
    // Stored IDs are positive. A strict lower bound of MAX can never match.
    let lower = if is_admin(ctx.sender(), ctx.env.CRABTIME_BLOG_ADMIN().as_deref()) {
        0
    } else {
        u128::MAX
    };
    ctx.from.blog_draft().r#where(move |row| row.id.gt(lower))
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
    if !is_admin(ctx.sender(), ctx.env.CRABTIME_BLOG_ADMIN().as_deref()) {
        return Err("Only the blog admin can write posts".into());
    }
    if id == 0 {
        return Err("Invalid post ID".into());
    }
    let title = title(&title_text)?;
    let body = Document::decode(&document)?;
    if publish && (title.is_empty() || !body.has_text()) {
        return Err("Give the post a title and some text before publishing".into());
    }
    let key = ctx.db.blog_draft().id();
    let previous = key.find(id);
    if previous.as_ref().map_or(0, |row| row.revision) != expected_revision {
        return Err("This draft changed elsewhere. Open the saved draft before retrying.".into());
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
    if previous.is_some() {
        key.update(draft);
    } else {
        ctx.db.blog_draft().insert(draft);
    }
    Ok(())
}
