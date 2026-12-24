use crabtime_domain::{COUNTER_ID, note_text};
use spacetimedb::{Identity, ReducerContext, Table, Timestamp, reducer, table};

mod blog;
mod lab;
#[cfg(feature = "equipment-migration")]
mod migration_1ed2fdcc0e69ab2e;
#[cfg(feature = "equipment-migration")]
mod migration_modules;
#[cfg(feature = "equipment-migration")]
mod migration_parts;
mod modules;
mod native_lab;
mod shared_draft;
mod workbench;

#[spacetimedb::env]
pub struct ModuleEnv {
    pub CRABTIME_BLOG_ADMIN: Option<String>,
    pub CRABTIME_BLOG_EDITORS: Option<String>,
    pub CRABTIME_LAB_ADMIN: Option<String>,
    pub CRABTIME_LAB_OPERATORS: Option<String>,
}

#[table(accessor = counter, public)]
pub struct Counter {
    #[primary_key]
    pub id: u8,
    pub value: u64,
}

#[table(accessor = notes, public)]
pub struct Note {
    #[primary_key]
    #[auto_inc]
    pub id: u64,
    pub author: Identity,
    pub text: String,
    pub created_at: Timestamp,
}

#[reducer(init)]
pub fn init(ctx: &ReducerContext) {
    ctx.db.counter().insert(Counter {
        id: COUNTER_ID,
        value: 0,
    });
}

#[reducer]
pub fn increment(ctx: &ReducerContext) -> Result<(), String> {
    let key = ctx.db.counter().id();
    let mut row = key.find(COUNTER_ID).ok_or("Missing shared counter")?;
    row.value = row.value.checked_add(1).ok_or("Counter exhausted")?;
    key.update(row);
    Ok(())
}

#[reducer]
pub fn add_note(ctx: &ReducerContext, text: String) -> Result<(), String> {
    ctx.db.notes().insert(Note {
        id: 0,
        author: ctx.sender(),
        text: note_text(&text)?.into(),
        created_at: ctx.timestamp,
    });
    Ok(())
}
