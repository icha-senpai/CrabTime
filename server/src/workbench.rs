//! Disposable workflow data. Publishing and rolling back layouts do not
//! rewind these tables; reducers are the only way to change their records.
use crate::{ModuleEnvAccess, lab};
use crabtime_domain::lab::{Action, INSTANCE};
use spacetimedb::{Identity, ReducerContext, Table, ViewContext, reducer, table, view};

#[table(accessor = lab_incident, public)]
pub struct LabIncident {
    #[primary_key]
    pub id: u16,
    pub revision: u64,
    pub title: String,
    pub detail: String,
    pub urgent: bool,
    pub assignee: Option<Identity>,
}

#[table(accessor = lab_request, public)]
pub struct LabRequest {
    #[primary_key]
    pub id: u16,
    pub revision: u64,
    pub title: String,
    pub detail: String,
    pub quantity: u16,
    pub approved: bool,
}

#[table(accessor = lab_stock, public)]
pub struct LabStock {
    #[primary_key]
    pub id: u8,
    pub remaining: u16,
}

#[derive(spacetimedb::SpacetimeType)]
pub struct LabOperatorAccess {
    pub can_operate: bool,
}

#[view(accessor = lab_operator_access, public)]
pub fn lab_operator_access(ctx: &ViewContext) -> Option<LabOperatorAccess> {
    Some(LabOperatorAccess {
        can_operate: can_operate(
            ctx.sender(),
            ctx.env.CRABTIME_LAB_ADMIN().as_deref(),
            ctx.env.CRABTIME_LAB_OPERATORS().as_deref(),
        ),
    })
}

pub(crate) fn can_operate(sender: Identity, admin: Option<&str>, operators: Option<&str>) -> bool {
    lab::lab_admin(sender, admin)
        || operators.is_some_and(|operators| {
            operators
                .split(',')
                .any(|identity| lab::lab_admin(sender, Some(identity)))
        })
}

pub(crate) fn seed(ctx: &ReducerContext) {
    if ctx.db.lab_stock().id().find(INSTANCE).is_some() {
        return;
    }
    ctx.db.lab_stock().insert(LabStock {
        id: INSTANCE,
        remaining: 4,
    });
    for (id, title, detail, urgent) in [
        (
            1,
            "Import queue stalled",
            "A scheduled import stopped picking up work. Verify the source feed before retrying.",
            true,
        ),
        (
            2,
            "Elevated sync latency",
            "Recent syncs take longer than usual. Check the worker backlog.",
            false,
        ),
        (
            3,
            "Delivery report missing",
            "Today's delivery summary has not appeared in the archive.",
            false,
        ),
    ] {
        ctx.db.lab_incident().insert(LabIncident {
            id,
            revision: 1,
            title: title.into(),
            detail: detail.into(),
            urgent,
            assignee: None,
        });
    }
    for (id, title, detail, quantity) in [
        (
            1,
            "Support desk • docking kits",
            "Two new desks need a kit for their scheduled setup.",
            2,
        ),
        (
            2,
            "Field team • docking kits",
            "Three replacement kits requested from the same stock pool.",
            3,
        ),
    ] {
        ctx.db.lab_request().insert(LabRequest {
            id,
            revision: 1,
            title: title.into(),
            detail: detail.into(),
            quantity,
            approved: false,
        });
    }
}

/// The published node identifies the operation. Targets and expected versions
/// come from the selected row, never from executable or arbitrary bindings.
#[reducer]
pub fn apply_lab_record(
    ctx: &ReducerContext,
    layout_revision: u64,
    node_id: u16,
    record_id: u16,
    record_revision: u64,
) -> Result<(), String> {
    if !can_operate(
        ctx.sender(),
        ctx.env.CRABTIME_LAB_ADMIN().as_deref(),
        ctx.env.CRABTIME_LAB_OPERATORS().as_deref(),
    ) {
        return Err("Lab actions require a configured operator".into());
    }
    match lab::published_action(ctx, layout_revision, node_id)? {
        Action::AssignIncident => {
            let key = ctx.db.lab_incident().id();
            let mut row = key.find(record_id).ok_or("Incident no longer exists")?;
            if row.revision != record_revision || row.assignee.is_some() {
                return Err("This incident was already assigned. Review the current owner.".into());
            }
            row.revision = row
                .revision
                .checked_add(1)
                .ok_or("Incident revision exhausted")?;
            row.assignee = Some(ctx.sender());
            key.update(row);
        }
        Action::ApproveRequest => {
            let key = ctx.db.lab_request().id();
            let mut row = key.find(record_id).ok_or("Request no longer exists")?;
            if row.revision != record_revision || row.approved {
                return Err("This request was already approved. Review its current state.".into());
            }
            let stock_key = ctx.db.lab_stock().id();
            let mut stock = stock_key.find(INSTANCE).ok_or("Stock is not initialized")?;
            stock.remaining = stock
                .remaining
                .checked_sub(row.quantity)
                .ok_or("Not enough stock remains. No units were reserved.")?;
            row.revision = row
                .revision
                .checked_add(1)
                .ok_or("Request revision exhausted")?;
            row.approved = true;
            stock_key.update(stock);
            key.update(row);
        }
        Action::Native { source, action } => {
            crate::native_lab::apply(ctx, source, action, record_id, record_revision)?;
        }
        _ => return Err("Node has no record action".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_operators_and_admins_can_work_but_unknown_identities_cannot() {
        let admin = Identity::from_byte_array([1; 32]);
        let operator = Identity::from_byte_array([2; 32]);
        let reader = Identity::from_byte_array([3; 32]);
        let admin_hex = admin.to_hex();
        let operators = format!(" , 0x{} ", operator.to_hex());
        assert!(can_operate(
            admin,
            Some(admin_hex.as_str()),
            Some(&operators)
        ));
        assert!(can_operate(
            operator,
            Some(admin_hex.as_str()),
            Some(&operators)
        ));
        assert!(!can_operate(
            reader,
            Some(admin_hex.as_str()),
            Some(&operators)
        ));
        assert!(!can_operate(operator, None, None));
    }
}
