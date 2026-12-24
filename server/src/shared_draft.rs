//! A disposable Lab's one shared draft. It is never published implicitly.
use crate::{ModuleEnvAccess, lab, lab::dynamic_lab};
use crabtime_domain::lab::{INSTANCE, shared};
use spacetimedb::{
    Identity, ReducerContext, SpacetimeType, Table, ViewContext, reducer, table, view,
};

const RECENT_EDITS: usize = 20;
const MAX_COLLABORATORS: usize = 4;

#[derive(SpacetimeType, Clone)]
pub struct SharedDraftEdit {
    pub revision: u64,
    pub author: Identity,
    pub summary: String,
}

#[table(accessor = lab_shared_draft)]
pub struct LabSharedDraft {
    #[primary_key]
    pub id: u8,
    pub revision: u64,
    pub base: u64,
    pub owner: Identity,
    pub collaborators: Vec<Identity>,
    pub definition: String,
    pub history: Vec<SharedDraftEdit>,
    pub in_review: bool,
    pub published: Option<u64>,
}

#[derive(SpacetimeType)]
pub struct SharedDraftView {
    pub draft: LabSharedDraft,
    pub can_publish: bool,
}

#[view(accessor = my_lab_draft, public)]
pub fn my_lab_draft(ctx: &ViewContext) -> Option<SharedDraftView> {
    let draft = ctx.db.lab_shared_draft().id().find(INSTANCE)?;
    let admin = lab::lab_admin(ctx.sender(), ctx.env.CRABTIME_LAB_ADMIN().as_deref());
    (admin || draft.collaborators.contains(&ctx.sender())).then_some(SharedDraftView {
        draft,
        can_publish: admin,
    })
}

#[reducer]
pub fn start_lab_draft(ctx: &ReducerContext) -> Result<(), String> {
    lab::require_admin(ctx)?;
    let table = ctx.db.lab_shared_draft();
    if table.id().find(INSTANCE).is_some() {
        return Err("A shared draft already exists in this Lab".into());
    }
    let base = ctx
        .db
        .dynamic_lab()
        .id()
        .find(INSTANCE)
        .map_or(0, |row| row.revision);
    let mut draft = LabSharedDraft {
        id: INSTANCE,
        revision: 0,
        base,
        owner: ctx.sender(),
        collaborators: Vec::new(),
        definition: shared::encode(&shared::blank())?.into(),
        history: Vec::new(),
        in_review: false,
        published: None,
    };
    append(ctx, &mut draft, "Started a blank draft".into())?;
    table.insert(draft);
    Ok(())
}

#[reducer]
pub fn invite_lab_draft(
    ctx: &ReducerContext,
    collaborator: Identity,
    grant: bool,
) -> Result<(), String> {
    lab::require_admin(ctx)?;
    let mut draft = draft_for_edit(ctx)?;
    if collaborator == ctx.sender() {
        return Err("The layout administrator already has draft access".into());
    }
    if grant {
        if draft.collaborators.contains(&collaborator) {
            return Ok(());
        }
        if draft.collaborators.len() == MAX_COLLABORATORS {
            return Err("This draft has reached its collaborator limit".into());
        }
        draft.collaborators.push(collaborator);
    } else {
        draft
            .collaborators
            .retain(|identity| *identity != collaborator);
    }
    draft.in_review = false;
    let actor = collaborator.to_hex();
    append(
        ctx,
        &mut draft,
        format!(
            "{} draft access for {}",
            if grant { "Granted" } else { "Revoked" },
            &actor.as_str()[..12]
        ),
    )?;
    ctx.db.lab_shared_draft().id().update(draft);
    Ok(())
}

#[reducer]
pub fn edit_lab_draft(ctx: &ReducerContext, edit_json: String) -> Result<(), String> {
    let mut draft = draft_for_edit(ctx)?;
    let mut interface = shared::decode(&draft.definition)?;
    let summary = shared::Edit::from_json(&edit_json)?.apply(&mut interface)?;
    draft.definition = shared::encode(&interface)?;
    draft.in_review = false;
    append(ctx, &mut draft, summary)?;
    ctx.db.lab_shared_draft().id().update(draft);
    Ok(())
}

#[reducer]
pub fn review_lab_draft(ctx: &ReducerContext, expected: u64) -> Result<(), String> {
    let mut draft = draft_for_edit(ctx)?;
    check_revision(&draft, expected)?;
    let interface = shared::decode(&draft.definition)?;
    interface.publication_payload()?;
    crate::native_lab::validate(&interface)?;
    draft.in_review = true;
    append(ctx, &mut draft, "Requested layout review".into())?;
    ctx.db.lab_shared_draft().id().update(draft);
    Ok(())
}

#[reducer]
pub fn publish_lab_draft(ctx: &ReducerContext, expected: u64) -> Result<(), String> {
    lab::require_admin(ctx)?;
    let mut draft = draft_for_edit(ctx)?;
    check_revision(&draft, expected)?;
    if !draft.in_review {
        return Err("Request review for this draft before publishing".into());
    }
    lab::publish(ctx, draft.base, draft.definition.clone())?;
    draft.published = Some(draft.base + 1);
    draft.in_review = false;
    let summary = format!("Published layout revision {}", draft.base + 1);
    append(ctx, &mut draft, summary)?;
    ctx.db.lab_shared_draft().id().update(draft);
    Ok(())
}

fn draft_for_edit(ctx: &ReducerContext) -> Result<LabSharedDraft, &'static str> {
    let draft = ctx
        .db
        .lab_shared_draft()
        .id()
        .find(INSTANCE)
        .ok_or("No shared draft exists")?;
    let admin = lab::lab_admin(ctx.sender(), ctx.env.CRABTIME_LAB_ADMIN().as_deref());
    if !admin && !draft.collaborators.contains(&ctx.sender()) {
        return Err("You are not invited to this shared draft");
    }
    if draft.published.is_some() {
        return Err("This shared draft is already published");
    }
    Ok(draft)
}

fn check_revision(draft: &LabSharedDraft, expected: u64) -> Result<(), &'static str> {
    if draft.revision != expected {
        return Err("Draft changed; review the latest edits and try again");
    }
    Ok(())
}

fn append(
    ctx: &ReducerContext,
    draft: &mut LabSharedDraft,
    summary: String,
) -> Result<(), &'static str> {
    draft.revision = draft
        .revision
        .checked_add(1)
        .ok_or("Shared draft revision exhausted")?;
    if draft.history.len() == RECENT_EDITS {
        draft.history.remove(0);
    }
    draft.history.push(SharedDraftEdit {
        revision: draft.revision,
        author: ctx.sender(),
        summary,
    });
    Ok(())
}
