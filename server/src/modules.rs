//! Module rows are private to the Lab's operator group. Neither clipboard
//! packages nor the public interface history contain application records.
use crate::{
    ModuleEnvAccess,
    lab::{self, *},
    workbench,
};
use crabtime_domain::lab::{
    INSTANCE, Interface,
    runtime::{Call, State},
};
use spacetimedb::{ReducerContext, SpacetimeType, Table, ViewContext, reducer, table, view};

#[table(accessor=module_store)]
pub struct ModuleStore {
    #[primary_key]
    pub key: String,
    pub schema: String,
    pub body: String,
}

#[derive(SpacetimeType)]
pub struct ModuleSnapshot {
    pub layout_revision: u64,
    pub key: String,
    pub body: String,
}

pub(crate) fn install(ctx: &ReducerContext, app: &Interface) -> Result<(), String> {
    if let Some(project) = &app.project {
        for module in &project.tools.modules {
            if let Some(mut row) = ctx.db.module_store().key().find(&module.key)
                && row.schema != module.schema_id()
            {
                let state = State::decode(&row.body)?;
                row.body = state.migrate(module)?.encode()?;
                row.schema = module.schema_id();
                ctx.db.module_store().key().update(row);
            }
        }
    }
    Ok(())
}

#[view(accessor=my_app_modules,public)]
pub fn my_app_modules(ctx: &ViewContext) -> Vec<ModuleSnapshot> {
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
            let body = ctx
                .db
                .module_store()
                .key()
                .find(&m.key)
                .map_or_else(|| State::default().encode().unwrap(), |row| row.body);
            ModuleSnapshot {
                layout_revision: active.revision,
                key: m.key,
                body,
            }
        })
        .collect()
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
    let store = ctx.db.module_store();
    let previous = store.key().find(&module.key);
    let state = previous
        .as_ref()
        .map(|r| State::decode(&r.body))
        .transpose()?
        .unwrap_or_default();
    let next = state.apply(
        module,
        &call,
        lab::lab_admin(ctx.sender(), admin.as_deref()),
    )?;
    let row = ModuleStore {
        key: module.key.clone(),
        schema: module.schema_id(),
        body: next.encode()?,
    };
    if previous.is_some() {
        store.key().update(row);
    } else {
        store.insert(row);
    }
    Ok(())
}
