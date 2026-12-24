//! Module rows are private to the Lab's operator group. Neither clipboard
//! packages nor the public interface history contain application records.
use crate::{
    ModuleEnvAccess,
    lab::{self, *},
    workbench,
};
use crabtime_domain::lab::{
    INSTANCE, Interface,
    runtime::{Call, Part, State},
};
use spacetimedb::{Query, ReducerContext, Table, ViewContext, reducer, table, view};

#[table(accessor=module_store)]
pub struct ModuleStore {
    #[primary_key]
    pub key: String,
    pub schema: String,
    pub body: String,
}

// Layout zero means retained but detached. Keep exactly the old view's wire
// shape, so clients don't need a second set of bindings for incremental rows.
#[table(accessor=module_piece)]
pub struct ModuleSnapshot {
    #[index(btree)]
    pub layout_revision: u64,
    #[index(btree)]
    pub key: String,
    pub body: String,
}

fn load(parts: impl Iterator<Item = ModuleSnapshot>) -> Result<State, String> {
    let mut state = State::default();
    let mut header = false;
    for p in parts {
        let part = Part::decode(&p.body)?;
        header |= matches!(part, Part::Revision(_));
        part.apply(&mut state, true);
    }
    if !header {
        return Err("Missing module revision".into());
    }
    Ok(state)
}

pub(crate) fn install(ctx: &ReducerContext, app: &Interface, revision: u64) -> Result<(), String> {
    let parts = ctx.db.module_piece();
    // Publication is the only operation that rewrites the entire projection.
    let mounted: Vec<_> = parts.layout_revision().filter(1u64..).collect();
    for mut p in mounted {
        parts.delete(ModuleSnapshot {
            layout_revision: p.layout_revision,
            key: p.key.clone(),
            body: p.body.clone(),
        });
        p.layout_revision = 0;
        parts.insert(p);
    }
    let Some(project) = &app.project else {
        return Ok(());
    };
    for module in &project.tools.modules {
        let key = &module.key;
        let store = ctx.db.module_store();
        let state = match store.key().find(key) {
            Some(mut row) => {
                // Nonempty bodies are the pre-partition format. Conversion and
                // schema validation commit together, including on rollback.
                let state = if row.body.is_empty() {
                    load(parts.key().filter(key))?
                } else {
                    State::decode(&row.body)?
                };
                row.body.clear();
                row.schema = module.schema_id();
                store.key().update(row);
                state.migrate(module)?
            }
            None => {
                store.insert(ModuleStore {
                    key: key.clone(),
                    schema: module.schema_id(),
                    body: String::new(),
                });
                State::default()
            }
        };
        parts.key().delete(key);
        for p in state.into_parts() {
            parts.insert(ModuleSnapshot {
                layout_revision: revision,
                key: key.clone(),
                body: p.encode(),
            });
        }
    }
    Ok(())
}

// An upgraded database can already have a published layout and legacy bodies.
#[reducer(client_connected)]
pub fn prepare_modules(ctx: &ReducerContext) -> Result<(), String> {
    if ctx
        .db
        .module_piece()
        .layout_revision()
        .filter(1u64..)
        .next()
        .is_none()
        && let Some(active) = ctx.db.dynamic_lab().id().find(INSTANCE)
    {
        install(
            ctx,
            &Interface::decode(&active.definition)?,
            active.revision,
        )?;
    }
    Ok(())
}

fn visible_modules(ctx: &ViewContext) -> Vec<ModuleSnapshot> {
    if !workbench::can_operate(
        ctx.sender(),
        ctx.env.CRABTIME_LAB_ADMIN().as_deref(),
        ctx.env.CRABTIME_LAB_OPERATORS().as_deref(),
    ) {
        return vec![];
    }
    let Some(active) = ctx.db.dynamic_lab().id().find(INSTANCE) else {
        return vec![];
    };
    let Some(project) = Interface::decode(&active.definition)
        .ok()
        .and_then(|app| app.project)
    else {
        return vec![];
    };
    project
        .tools
        .modules
        .into_iter()
        .map(|m| {
            let body = load(ctx.db.module_piece().key().filter(&m.key))
                .and_then(|s| s.encode().map_err(String::from))
                .expect("validated module");
            ModuleSnapshot {
                layout_revision: active.revision,
                key: m.key,
                body,
            }
        })
        .collect()
}

// Older clients still request this view. New ones subscribe only to parts.
#[view(accessor=my_app_modules,public)]
pub fn my_app_modules(ctx: &ViewContext) -> Vec<ModuleSnapshot> {
    visible_modules(ctx)
}

#[view(accessor=my_app_parts,public)]
pub fn my_app_parts(ctx: &ViewContext) -> impl Query<ModuleSnapshot> {
    let min = if workbench::can_operate(
        ctx.sender(),
        ctx.env.CRABTIME_LAB_ADMIN().as_deref(),
        ctx.env.CRABTIME_LAB_OPERATORS().as_deref(),
    ) {
        0
    } else {
        u64::MAX
    };
    ctx.from
        .module_piece()
        .r#where(move |row| row.layout_revision.gt(min))
}

#[reducer]
pub fn run_app_workflow(
    ctx: &ReducerContext,
    layout_revision: u64,
    request: String,
) -> Result<(), String> {
    let admin = ctx.env.CRABTIME_LAB_ADMIN();
    if !workbench::can_operate(
        ctx.sender(),
        admin.as_deref(),
        ctx.env.CRABTIME_LAB_OPERATORS().as_deref(),
    ) {
        return Err("Lab workflows require a configured operator".into());
    }
    let active = ctx
        .db
        .dynamic_lab()
        .id()
        .find(INSTANCE)
        .ok_or("Application not published")?;
    if active.revision != layout_revision {
        return Err("Application revision changed".into());
    }
    let call = Call::decode(&request)?;
    let project = Interface::decode(&active.definition)?
        .project
        .ok_or("No modules installed")?;
    let module = project
        .tools
        .modules
        .iter()
        .find(|m| m.key == call.module)
        .ok_or("Unknown module")?;
    let parts = ctx.db.module_piece();
    let state = load(parts.key().filter(&module.key))?;
    let next = state.apply(
        module,
        &call,
        lab::lab_admin(ctx.sender(), admin.as_deref()),
    )?;
    let row = |p: Part| ModuleSnapshot {
        key: module.key.clone(),
        layout_revision,
        body: p.encode(),
    };
    let replace = |old: Option<Part>, new: Option<Part>| -> Result<(), String> {
        let old = old.map(&row);
        let new = new.map(&row);
        if old.as_ref().map(|r| &r.body) == new.as_ref().map(|r| &r.body) {
            return Ok(());
        }
        if let Some(old) = old
            && !parts.delete(old)
        {
            return Err("Missing stored part".into());
        }
        if let Some(new) = new {
            parts.insert(new);
        }
        Ok(())
    };
    let last = next.trace.last().ok_or("Missing workflow transition")?;
    let id = last.record;
    let record = |s: &State| s.rows.get(&id).map(|f| Part::Row(id, f.clone()));
    let release = |s: &State| {
        s.releases
            .get(&id)
            .map(|(r, f)| Part::Release(id, *r, f.clone()))
    };
    replace(record(&state), record(&next))?;
    replace(release(&state), release(&next))?;
    replace(
        Some(Part::Revision(state.revision)),
        Some(Part::Revision(next.revision)),
    )?;
    let evicted =
        (state.trace.len() == next.trace.len()).then(|| Part::Transition(state.trace[0].clone()));
    replace(evicted, Some(Part::Transition(last.clone())))?;
    Ok(())
}
