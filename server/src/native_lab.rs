//! Stable Lab read model and action allowlist. Clients subscribe to these
//! views, not to feature-specific tables or reducer signatures.
use crabtime_domain::lab::Interface;
use spacetimedb::{AnonymousViewContext, ReducerContext, SpacetimeType, view};

#[derive(SpacetimeType)]
pub struct LabNativeSource {
    pub id: u16,
    pub label: String,
    pub action_id: u16,
    pub action_label: String,
}

#[derive(SpacetimeType)]
pub struct LabNativeRecord {
    pub source: u16,
    pub id: u16,
    pub revision: u64,
    pub title: String,
    pub detail: String,
    pub status: String,
    pub summary: String,
    pub done: bool,
}

const SOURCES: &[Source] = &[
    #[cfg(any(feature = "equipment-v1", feature = "equipment-v2"))]
    equipment::SOURCE,
];

#[cfg(feature = "browser-schema")]
mod authored {
    include!(concat!(env!("OUT_DIR"), "/schema.rs"));
}

fn sources() -> impl Iterator<Item = &'static Source> {
    #[cfg(feature = "browser-schema")]
    let generated = authored::SOURCES;
    #[cfg(not(feature = "browser-schema"))]
    let generated = &[];
    SOURCES.iter().chain(generated)
}

struct Source {
    id: u16,
    label: &'static str,
    action_id: u16,
    action_label: &'static str,
    read: fn(&AnonymousViewContext, u16) -> Vec<LabNativeRecord>,
    write: fn(&ReducerContext, u16, u64) -> Result<(), String>,
}

#[view(accessor = lab_native_sources, public)]
pub fn lab_native_sources(_: &AnonymousViewContext) -> Vec<LabNativeSource> {
    sources()
        .map(|source| LabNativeSource {
            id: source.id,
            label: source.label.into(),
            action_id: source.action_id,
            action_label: source.action_label.into(),
        })
        .collect()
}

#[view(accessor = lab_native_records, public)]
pub fn lab_native_records(ctx: &AnonymousViewContext) -> Vec<LabNativeRecord> {
    sources()
        .flat_map(|source| (source.read)(ctx, source.id))
        .collect()
}

pub(crate) fn validate(interface: &Interface) -> Result<(), &'static str> {
    interface.validate_native(
        |id| sources().any(|source| source.id == id),
        |id, action| lookup(id, action).is_some(),
    )
}

fn lookup(id: u16, action: u16) -> Option<&'static Source> {
    sources().find(|source| source.id == id && source.action_id == action)
}

/// Called only after the operator check and resolution of the published node.
pub(crate) fn apply(
    ctx: &ReducerContext,
    source: u16,
    action: u16,
    record: u16,
    expected: u64,
) -> Result<(), String> {
    let capability = lookup(source, action).ok_or("Native action is not installed")?;
    (capability.write)(ctx, record, expected)
}

#[cfg(any(feature = "equipment-v1", feature = "equipment-v2"))]
pub(crate) mod equipment {
    use super::*;
    use spacetimedb::{Table, reducer, table};

    #[cfg(feature = "equipment-v2")]
    pub type Quantity = u64;
    #[cfg(not(feature = "equipment-v2"))]
    pub type Quantity = u32;

    // The only public read path is the reviewed, stable Lab projection.
    #[table(accessor = lab_equipment)]
    pub struct LabEquipment {
        #[primary_key]
        pub id: u16,
        pub revision: u64,
        #[index(btree)]
        pub name: String,
        pub description: String,
        pub quantity: Quantity,
    }

    pub(super) const SOURCE: Source = Source {
        id: 1,
        label: "Equipment",
        action_id: 1,
        action_label: "Use one unit",
        read: project,
        write: use_one,
    };

    fn project(ctx: &AnonymousViewContext, source: u16) -> Vec<LabNativeRecord> {
        ctx.db
            .lab_equipment()
            .name()
            .filter(""..)
            .map(|row| LabNativeRecord {
                source,
                id: row.id,
                revision: row.revision,
                title: row.name,
                detail: row.description,
                status: if row.quantity == 0 {
                    "Out of stock"
                } else {
                    "Available"
                }
                .into(),
                summary: format!("{} units available", row.quantity),
                done: row.quantity == 0,
            })
            .collect()
    }

    fn use_one(ctx: &ReducerContext, id: u16, expected: u64) -> Result<(), String> {
        let key = ctx.db.lab_equipment().id();
        let mut row = key.find(id).ok_or("Equipment no longer exists")?;
        if row.revision != expected {
            return Err("Equipment changed; review the current row".into());
        }
        row.quantity = row
            .quantity
            .checked_sub(1)
            .ok_or("Equipment is out of stock")?;
        row.revision = row
            .revision
            .checked_add(1)
            .ok_or("Equipment revision exhausted")?;
        key.update(row);
        Ok(())
    }

    /// Explicit opt-in for a disposable Lab; module deployment never seeds a journal.
    #[reducer]
    pub fn seed_lab_equipment(ctx: &ReducerContext) -> Result<(), String> {
        crate::lab::require_admin(ctx)?;
        let table = ctx.db.lab_equipment();
        if table.count() != 0 {
            return Err("Equipment is already initialized".into());
        }
        for (id, name, description, quantity) in [
            (1, "Field camera", "Portable camera kit", 2),
            (2, "Audio recorder", "Spare recorder from the studio", 1),
            (
                3,
                "Calibration tags",
                "Upper-bound fixture for the quantity migration",
                Quantity::from(u32::MAX),
            ),
        ] {
            table.insert(LabEquipment {
                id,
                revision: 1,
                name: name.into(),
                description: description.into(),
                quantity,
            });
        }
        Ok(())
    }
}
