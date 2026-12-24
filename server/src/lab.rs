use crate::ModuleEnvAccess;
use crabtime_domain::lab::{Action, INSTANCE, Interface, KIT_VERSION};
use spacetimedb::{Identity, ReducerContext, Table, ViewContext, reducer, table, view};

const HISTORY_REVISIONS: u64 = 8;

/// Only the active, intentionally public description is subscribed by clients.
#[table(accessor = dynamic_lab, public)]
pub struct DynamicLab {
    #[primary_key]
    pub id: u8,
    pub revision: u64,
    pub definition: String,
}

#[table(accessor = dynamic_lab_counter, public)]
pub struct DynamicLabCounter {
    #[primary_key]
    pub id: u8,
    pub value: u64,
}

#[table(accessor = dynamic_lab_history)]
pub struct DynamicLabRevision {
    #[primary_key]
    pub revision: u64,
    pub definition: String,
}

#[derive(spacetimedb::SpacetimeType)]
pub struct DynamicLabAccess {
    pub can_write: bool,
}

#[view(accessor = dynamic_lab_access, public)]
pub fn dynamic_lab_access(ctx: &ViewContext) -> Option<DynamicLabAccess> {
    Some(DynamicLabAccess {
        can_write: lab_admin(ctx.sender(), ctx.env.CRABTIME_LAB_ADMIN().as_deref()),
    })
}

pub(crate) fn lab_admin(sender: Identity, configured: Option<&str>) -> bool {
    configured.is_some_and(|identity| {
        let identity = identity.trim();
        let identity = identity.strip_prefix("0x").unwrap_or(identity);
        identity.eq_ignore_ascii_case(sender.to_hex().as_str())
    })
}

pub(crate) fn require_admin(ctx: &ReducerContext) -> Result<(), &'static str> {
    if !lab_admin(ctx.sender(), ctx.env.CRABTIME_LAB_ADMIN().as_deref()) {
        return Err("Dynamic Lab writes require the configured Lab administrator");
    }
    Ok(())
}

#[reducer]
pub fn publish_dynamic_lab(
    ctx: &ReducerContext,
    expected_revision: u64,
    definition: String,
) -> Result<(), String> {
    require_admin(ctx)?;
    publish(ctx, expected_revision, definition)
}

#[reducer]
pub fn rollback_dynamic_lab(
    ctx: &ReducerContext,
    expected_revision: u64,
    target_revision: u64,
) -> Result<(), String> {
    require_admin(ctx)?;
    let historical = ctx
        .db
        .dynamic_lab_history()
        .revision()
        .find(target_revision)
        .ok_or("Revision is not in Dynamic Lab history")?;
    install(ctx, expected_revision, historical.definition, true)
}

pub(crate) fn publish(
    ctx: &ReducerContext,
    expected_revision: u64,
    definition: String,
) -> Result<(), String> {
    install(ctx, expected_revision, definition, false)
}

fn install(
    ctx: &ReducerContext,
    expected_revision: u64,
    definition: String,
    historical: bool,
) -> Result<(), String> {
    let table = ctx.db.dynamic_lab();
    let active = table.id().find(INSTANCE);
    let revision = active.as_ref().map_or(0, |row| row.revision);
    if revision != expected_revision {
        return Err("Dynamic Lab revision changed; review the current revision".into());
    }
    let interface = Interface::decode(&definition)?;
    if !historical {
        interface.publication_payload()?;
    }
    crate::native_lab::validate(&interface)?;
    let next = revision.checked_add(1).ok_or("Revision exhausted")?;
    crate::modules::install(ctx, &interface, next)?;
    if interface.version == KIT_VERSION {
        crate::workbench::seed(ctx);
    }
    let snapshot = DynamicLab {
        id: INSTANCE,
        revision: next,
        definition,
    };
    if let Some(active) = active {
        let history = ctx.db.dynamic_lab_history();
        history.insert(DynamicLabRevision {
            revision: active.revision,
            definition: active.definition,
        });
        if next > HISTORY_REVISIONS + 1 {
            history.revision().delete(next - HISTORY_REVISIONS - 1);
        }
        table.id().update(snapshot);
    } else {
        table.insert(snapshot);
        ctx.db.dynamic_lab_counter().insert(DynamicLabCounter {
            id: INSTANCE,
            value: 0,
        });
    }
    Ok(())
}

/// Resolve the node against the active interface. A client cannot invoke an
/// unpublished action or reinterpret a button from an older revision.
#[reducer]
pub fn invoke_dynamic_lab(
    ctx: &ReducerContext,
    expected_revision: u64,
    node_id: u16,
) -> Result<(), String> {
    require_admin(ctx)?;
    let action = published_action(ctx, expected_revision, node_id)?;
    let counter = ctx.db.dynamic_lab_counter().id();
    let mut row = counter
        .find(INSTANCE)
        .ok_or("Missing Dynamic Lab counter")?;
    row.value = match action {
        Action::Increment => row.value.checked_add(1).ok_or("Counter exhausted")?,
        Action::Reset => 0,
        _ => return Err("Node has no server action for this counter".into()),
    };
    counter.update(row);
    Ok(())
}

pub(crate) fn published_action(
    ctx: &ReducerContext,
    expected_revision: u64,
    node_id: u16,
) -> Result<Action, &'static str> {
    let active = ctx
        .db
        .dynamic_lab()
        .id()
        .find(INSTANCE)
        .ok_or("No Dynamic Lab interface has been published")?;
    if active.revision != expected_revision {
        return Err("Dynamic Lab revision changed; review the current revision");
    }
    Interface::decode(&active.definition)?
        .action(node_id)
        .ok_or("Node has no server action")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_explicit_lab_identity_is_required() {
        let admin = Identity::from_byte_array([1; 32]);
        let other = Identity::from_byte_array([2; 32]);
        let configured = format!(" 0x{} ", admin.to_hex().as_str().to_ascii_uppercase());
        assert!(lab_admin(admin, Some(&configured)));
        assert!(!lab_admin(other, Some(&configured)));
        assert!(!lab_admin(admin, None));
        assert!(!lab_admin(admin, Some("")));
    }
}
