use super::Dropped;
use crate::native_lab::equipment::{LabEquipment, lab_equipment};
use spacetimedb::{MigrationContext, Table};

pub(super) fn migrate(ctx: &MigrationContext<Dropped>) -> Result<(), String> {
    let old = ctx.dropped.lab_equipment();
    let new = ctx.db.lab_equipment();
    for row in old.iter() {
        new.try_insert(LabEquipment {
            id: row.id,
            revision: row.revision,
            name: row.name,
            description: row.description,
            quantity: u64::from(row.quantity),
        })
        .map_err(|error| format!("Could not migrate equipment {}: {error}", row.id))?;
    }
    if new.count() != old.count() {
        return Err("Equipment row counts differ; aborting the schema migration".into());
    }
    Ok(())
}
