# Development principles

**Approved direction.** These are design and review criteria. They do not
imply that every existing feature already satisfies them. Use the
[source and build guide](build-and-extend.md) for current implementation paths.

## Choose the smallest reusable boundary

| If the change is… | Prefer… | Avoid… |
| --- | --- | --- |
| A different appearance for an existing control | A token, variant or supported skin treatment | A second click, focus or permission implementation |
| A repeated group of controls | A composition with named content and action inputs | Duplicating an entire page or binding it to one database table |
| A new arrangement of supported controls | A validated layout definition | A new host route for every screen or executable code in layout data |
| Stateful functionality such as publishing | A feature that owns its state and declares host services | A shell that knows draft fields, or a feature that starts a second session |
| A platform operation | A host adapter with an explicit result | A browser-only reimplementation of the application UI |
| A new persistent fact | A reviewed server contract and migration assessment | Turning every label or calculated value into a column |

Use existing Rust modules until there is a real independent consumer or a
dependency boundary worth enforcing. Portability means another host can use
the feature without importing the original shell, not that every folder is a
crate. [Studio](portable-modules.md) is the proposed reference extraction.

## Ownership and behavior

- The shell mounts retained features, owns top-level routing and coordinates
  safe updates. Features own drafts, selections, scroll and pending work.
  Communicate with typed events instead of reading another view's internals.
- Use the host session. One driver processes SDK messages. Subscription
  readiness, reducer completion and seeing the committed revision are
  different events. Do not infer one from another or retry an uncertain
  write blindly.
- Keep shared GPUI behavior independent of style. Use the same semantic
  control across pages, with a consistent accessible name, focus and disabled
  behavior. Keep unresolved product choices in the
  [interaction model](interaction-model.md), not in a one-off theme.
- Keep text, images, paths and layout separate. Test the design at its native
  size, then reflow by available space. A full-page image is a comparison
  fixture, not a component implementation.
- Separate destination, presentation and write authority. Exercise real
  navigation in preview. Simulate supported actions locally or disable them
  with an explanation; never silently promote preview to a live writer.

## Data, releases and recovery

Server policy controls both reads and writes. Validate the caller, scope,
resource, revision and business invariants where the transaction commits.
Keep secrets out of layouts, manifests, traces and examples. Display names
and control visibility are not identity or authorization.

Review the actual schema change, planned backfill and failure path. Test
against representative existing data on a disposable target. Compare field
values, IDs, relationships and access, not just counts. Distinguish layout
publication, article publication, server migration and client release; each
has a different owner and recovery procedure. Keep deployment approval,
update protection and a known-good recovery route outside editable layouts.

## Review checklist

1. Identify the owning feature and which existing consumers share the change.
   Record any new host requirement or stored-format compatibility decision.
2. Exercise the actual flow on affected hosts. For UI changes include a narrow
   container, long content, keyboard navigation and unavailable data. For
   writes include rejection, reconnect and an independent observer.
3. Verify that navigation, an unavailable provider or a restart request
   cannot silently discard work. Test that unauthorized callers fail even
   without the UI.
4. Update the [documentation index](README.md) and relevant guide when
   behavior changes. Distinguish implemented, tested, deployed and proposed
   work. Keep reproducible evidence and limitations in [Validation](validation.md).
