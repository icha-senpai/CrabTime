# From interface to database

**Proposed modeling method.** A design describes what someone sees, not who
may read it or how to store it. Horizon Operations is a worked example, **not
an installed schema**. Its calendar, filters and signup are visual only.
The Home signup is local sample state, not evidence of a membership table.

## Trace the screen before proposing tables

For each visible value, write down the source of truth, scope, identifier,
lifetime, permitted readers and writers, update trigger, empty state and
behavior when stale. Look for an existing projection first. If the only
consumer is the current view, explain why persistence would be necessary.

| Operations element | Candidate source | What not to infer |
| --- | --- | --- |
| Title, scheduled start, location, capacity | Durable operation scoped to an organization, with stable ID and revision | A formatted date is not a timestamp. Decide time zone, duration and recurrence rules. |
| Leader and participants | References to members; many members per operation and many operations per member through signups | Display names are not identity keys. Decide whether former members remain attributable. |
| Joined state and My operations | Caller-scoped projection of active signups | Do not publish a private roster just to compute a Boolean. |
| `10 / 50`, `20%`, full indicator | Count accepted seats once; divide by positive capacity for percentage | Pending seats, guests, rounding, unlimited or zero capacity need explicit rules. |
| Countdown and calendar dots | Compute from authorized scheduled events and a clock; group by the chosen calendar zone | Do not persist a changing seconds string or expose hidden events via counts. |
| Filter chips, expanded row, current month | Client-local state keyed by view and stable IDs | Shared filters would change another user's screen. |
| Remembered defaults | Optional user/workspace preference, if cross-session persistence is required | Do not persist transient selection or assume cross-device sync. |
| Online indicator | Expiring presence, distinct from durable membership | Disconnection is not a resignation or a cancelled booking. |

## Work through one command: join

**Candidate contract, not a reducer signature.** A client supplies an
operation identifier and the revision it saw. Derive the actor from the
authenticated session. Resolve the operation and its organization on the
server. Check membership, read and join permissions, state, cutoff, existing
signup and seat availability in one transaction. Enforce one active signup
per member and operation if that is the chosen rule. Update any maintained
counts and the relevant revision atomically with the signup.

For a single remaining seat and two eligible callers, at most one can claim
it. The other must receive a defined outcome and an updated view. Decide
whether a duplicate join is a no-op or a rejection, whether a waitlist exists,
and which changes invalidate an expected revision. Define leave, removal,
capacity reduction, cancellation and promotion separately. Never use button
visibility or an optimistic count to enforce these decisions.

Subscribe only to the authorized schedule summary and caller-specific signup
state. Load a roster only for permitted readers. Reconcile the caller's
result with subscribed rows; an unrelated row change is not acknowledgement.
After a disconnect with an unknown result, read back before offering retry.
Test member, nonmember, revoked role, cross-organization ID, stale revision,
duplicate request, last seat, cancelled event and a reconnecting observer.

## Choose the implementation path

1. **Existing data and action:** bind a [V2 layout](ui-workbench.md) to a
   supported source. A layout does not define business logic.
2. **New simple Lab source:** the [browser publisher](browser-schema.md)
   demonstrates bounded fields, public projections and stock actions on
   disposable data. It cannot implement organization-private signups by
   renaming a stock field.
3. **New policy or relationship:** review the native table, indexes for
   scope/time and membership lookup, private projections, reducers, role
   configuration and [client contract](build-and-extend.md#add-a-reducer-view-or-data-source).
   For a portable feature, identify what belongs to the module versus the
   host's [identity and authorization policy](portable-modules.md).

## Migration review

Record the actual source schema, target types, defaults, uniqueness and
orphan handling, backfill, readers affected and compatibility window. Review
generated changes for unintended drops. Rehearse on isolated representative
rows; compare IDs, field values, relationships, permissions and derived totals
before and after. Exercise old-client behavior, reconnect and rejected
upgrades. Define and test recovery before applying a persistent change.
An earlier layout cannot restore lost rows.

Use the [Equipment migration](native-lab.md#review-the-migration) for a
concrete fingerprint-specific copy and the [Journal upgrade](blog.md#upgrading-an-existing-journal)
for the existing application. Neither grants approval to deploy a new model.
