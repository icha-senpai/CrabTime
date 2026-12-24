# CrabTime Workbench design specification

**Approved direction, not a description of shipped UI.** This is the target
experience for creating, maintaining and investigating applications. Use the
[ten-phase roadmap](workbench-roadmap.md) for implementation and acceptance,
and the [current Lab guide](ui-workbench.md) for instructions that work today.
Names, measurements and contract shapes below are design defaults to test,
not a new wire format or permission to migrate existing data.

## One application, two working environments

**CrabTime** is where people read, write, collaborate and use finished
applications. **Workbench** is where authors, developers, reviewers and
authorized agents change those applications. Retain the same GPUI shell,
feature state and SpaceTimeDB session when switching. Moving from a draft
article to a layout and back must not recreate either working copy.

The Journal keeps its expressive After Dark identity. Studio prioritizes
writing. Workbench uses a quieter Graphite interface so that a Horizon
design inside the canvas looks like Horizon, not like its editor. Keep an
experimental Lab area for research and a trusted way to reopen the existing
tools throughout the transition.

Support progressively deeper control: **Use → Customize → Compose →
Configure → Develop → Engineer**. Someone changing spacing need not see
reducer details. Someone diagnosing a failed assignment should be able to
reach them without leaving the selected control. These are levels of detail,
not user roles; expanding a panel never grants access.

## Design rules

1. Content takes priority over chrome. Give the canvas or document the most room.
2. Each screen has one clear primary purpose.
3. Selection changes context without replacing the working environment.
4. Common actions require minimal navigation.
5. Reveal advanced controls when relevant; keep them discoverable.
6. Group with alignment, spacing and typography before adding containers.
7. Use color to communicate meaning, not to decorate every surface.
8. Represent every meaningful state, including empty, stale and uncertain.
9. Explain disabled actions without disclosing restricted information.
10. Give shared controls consistent behavior across features.
11. Pair direct manipulation with keyboard and non-drag alternatives.
12. Protect destructive operations in proportion to their consequences.
13. Preview real application behavior without granting live write authority.
14. Reflow rather than shrinking the entire interface.
15. Let people arrange their working environment.
16. Keep a recoverable path to a usable interface outside editable content.
17. Design accessibility into each component before composing it.
18. Make reusable capabilities available to other applications where appropriate.

## Shell and navigation

```text
 Project / application / screen       Search commands       Preview   Publish
 Home   Design   Data   Logic   Style   Verify   Monitor   Publish
 ──────────────────────────────────────────────────────────────────────────
 Tools │ Explorer       │ Active editor / canvas         │ Inspector
       │ Screens        │ Viewport · zoom · undo / redo  │ Selection
       │ Layers         │                                │ Properties
       │ Components     │                                │ Bindings
       │ Assets         │                                │ Actions
       ├────────────────┴────────────────────────────────┴────────────────
       │ Problems · Console · Verification · Activity
 ──────────────────────────────────────────────────────────────────────────
 Connection · environment · draft / revision · selection · issues · zoom
```

This is the starting arrangement, not a required screen size. The project
selector identifies the target; the activity strip changes the task. The
primary Publish command opens the same review workspace as the Publish tab;
neither immediately deploys. Keep module discovery, agent access, search and
settings available across activities. Use concise labels, contextual help and
short empty-state instructions instead of permanent explanatory paragraphs.

| Activity | Primary surface | Follow the selected object to… |
| --- | --- | --- |
| Home | Projects, recent work, templates, drafts, revision and health summary | Resume the last authorized context or start a project without overwriting another draft |
| Design | Screen and layer explorer, component browser, editable canvas | Layout, slots, content, bindings, presentations and responsive rules |
| Data | Source catalog, relationship diagram, record grid and schema diff | Bound field, projected rows, subscriptions, read scope and migration review |
| Logic | Event list and connected workflow nodes | Trigger, typed inputs, conditions, commands, outcomes and failure branches |
| Style | Theme tokens, typography, assets and component variants | Effective values, inheritance, local overrides and affected consumers |
| Verify | Filterable results with selected evidence | Requirement, component, viewport, dependency, observed behavior and reproduction |
| Monitor | Live events, timelines, connections, errors and resource use | Action, submission, acknowledgement, matching subscription and render evidence |
| Publish | Change set, target, revisions, verification and recovery | Exact artifact, permissions, approval, execution status and post-release checks |

### Context follows the work

Keep project, application, environment, active definition and revision,
screen ID, component path, optional repeated-item key and selection origin
separate from panel placement. Resolve selections by stable IDs, not label
or list position. A panel can follow selection or pin a specific authorized
resource. Preserve local search, scroll, zoom, expansion and focus per view.
Back returns to the origin, including the prior activity and selection.

Example: select **Assign to me** in Design. Data opens the incident source;
Logic opens its assignment action; Verify filters to that button and its
dependencies. A failed binding check can return to Design with the offending
node revealed. If a revision moves the node, follow its ID. If it disappears,
show the missing reference and offer its surviving parent; never silently
select an unrelated item at the old index. If access is revoked, clear
private results, pins and cached labels rather than retaining a stale view.

## Graphite foundations

The following starting values apply to Workbench chrome only. Map them to
semantic roles, not hard-coded feature colors. Preserve [theme resolution](component-library.md#how-appearance-resolves)
and keep [client skins](byoui-lab.md) distinct from authoring preferences.

| Role | Starting color | Use |
| --- | --- | --- |
| Canvas | `#101216` | Recessed work area and input wells |
| Surface | `#171A20` | Panels and toolbars |
| Elevated | `#20242C` | Menus, popovers and active utilities |
| Divider | `#292D36` | Subtle grouping, not the sole indicator of a control boundary |
| Text | `#DCE1EB` | Primary information |
| Secondary | `#8E97A8` | Metadata and supporting labels |
| Crab pink | `#FB839D` | Focus, selection and primary actions |
| Success | `#6CD7AA` | Confirmed success |
| Warning | `#F0C47A` | Review or missing evidence |
| Error | `#FA8797` | Failure or invalid input |

| Logical pixels | Compact | Standard | Comfortable |
| --- | ---: | ---: | ---: |
| Button and input height | 26 | 32 | 38 |
| Tree row | 24 | 28 | 34 |
| Toolbar | 34 | 40 | 48 |
| Panel padding | 8 | 12 | 16 |
| Control gap | 4 | 8 | 12 |
| Corner radius | 4 | 5 | 6 |

Start with Standard and the bundled IBM Plex Sans. Use regular text for
content, semibold for group titles and actions, and monospace for technical
values where available. Reserve uppercase for short labels. Use a consistent
icon grid, stroke weight and accessible names. Avoid nested cards, ubiquitous
gradients, glow and decorative shadows. Use one primary action per decision
group; distinguish secondary, quiet and destructive actions.

Density is independent of theme and document typography. Treat heights as
minimums; allow text scaling, wrapping and larger touch targets. Pair color
with text or shape. Verify contrast after composition, visible keyboard
focus, screen-reader names and traversal on each host. The palette is not
an accessibility certification.

## Reusable workspace manager

The shell owns placement, not feature data. Panels register a stable type,
instance key, title, content factory, minimum size, allowed hosts, supported
placements, close policy and focus restoration target. One editor model may
serve several views; splitting a view must not duplicate an unsaved draft,
autosave loop, subscription driver or pending operation.

| Proposed local record | Fields and invariants |
| --- | --- |
| Arrangement | Format version, profile, project/application scope, activity, host class, name, root, floating and detached placements |
| Split | Horizontal or vertical axis, two child nodes, finite ratio strictly between 0 and 1 |
| Tab group | Ordered unique panel instance IDs, active member, collapsed state and last expanded extent |
| Floating placement | Group, logical bounds and stacking order within the host |
| Detached placement | Group, host window identity, preferred display and last usable bounds; never a session credential |
| View preferences | Density, theme, shortcuts, editor width and per-view presentation choices; never article contents or live rows |

The tree must be acyclic and each placed instance must have exactly one
owner. Moving a tab is atomic: validate the destination, transfer it, remove
empty groups and normalize unary splits. A cancelled drag changes nothing.
Provide equivalent Move, Split, Resize, Float, Detach, Redock and Close
commands. Maximize temporarily and restore the exact prior arrangement.

For available length `L` after the divider, ratio `r` and child minima `a`
and `b`, allocate `clamp(r × L, a, L − b)` to the first child **only when**
`L ≥ a + b`. Otherwise collapse secondary utilities first, then move side
panels to accessible drawers or tabs. Preserve the preferred ratio. Keep
the editor usable and never hide recovery or unsaved-work warnings.
On narrow displays show one primary task with temporary supporting panels.
Do not persist a transient narrow arrangement over the desktop preference.

Windows can use separate GPUI windows and multiple displays. The browser
requires a separate same-origin document for most detached views. Request
the popup from a user action, keep the panel docked until success and
explain a block. Redock on ordinary child close. If a monitor disappears,
clamp to a usable display or return the panel to the main window. On
restart restore a placeholder with an explicit reopen action where the host
cannot create a window automatically. Closing the last view of dirty work
must use the feature's save/discard/cancel policy.

Start with local per-profile storage. Validate and migrate a copy before
activation; retain the last known-good arrangement. Missing panel types get
a named placeholder, not a crash or silent data deletion. Reset restores
trusted defaults without touching the project, published layout or drafts.
On storage failure keep the in-memory arrangement and report that it was
not saved. Cross-device preference sync is a separate policy decision.

## Commands, resources and the Inspector

Register typed commands once. Toolbars, menus, shortcuts, palette, permitted
Builder actions, authorized automation, agents and scenarios invoke the same
handler. Registration does **not** expose every host command to every caller.

| Contract | Required behavior |
| --- | --- |
| Command | Stable ID, category, title, aliases, scope, argument types, default shortcut, permitted invocation channels, required capability, confirmation policy, handler and verification references |
| Resource | Stable scoped ID, kind, safe display name, search terms, owning activity, reveal action and access predicate |
| Invocation | Command ID, typed arguments, explicit target, originating view/channel, current caller context and expected revision where applicable |
| Availability | Hidden when undiscoverable; otherwise enabled or disabled with a safe reason and a corrective action when possible |
| Result | Local completion, pending operation, confirmed outcome, rejection, cancellation or unknown outcome; retain correlation without recording secrets |

Resolve availability at display **and** execution. Reject stale targets,
invalid arguments, unauthorized channels and unsupported handlers. The
server rechecks identity, scope, revision and business invariants on writes.
Never automatically retry an uncertain mutation. Distinguish submission,
acknowledgement and observed committed state.

Use `Ctrl+K` as the proposed command palette shortcut. Search both actions
and authorized resources: screens, components, tables, workflows, tests and
modules. Group by kind, prefer the active context, support keyboard selection
and restore focus on cancel. Reveal a resource without executing its mutation.
Do not intercept ordinary typing, IME composition or editor commands. Expose
conflicts when remapping shortcuts; preserve a non-shortcut route to recovery.

The Inspector follows selection. Show relevant groups only: **Properties,
Layout, Appearance, Data, Actions, State, Dependencies, Verification, Source,
History**. Keep advanced overrides collapsed until needed. For a button,
show label, variant and action first. Opening a screen reveals destination,
presentation and optional per-host overrides. Running a command reveals
typed arguments, required selection and confirmation. Changing the action
must not leave invisible incompatible parameters active.

Explain disabled actions with the evaluated conditions the caller may see.
For example, “Select an unassigned incident” should link to its collection.
An unavailable policy must not be represented as a known denial or leak
another user's private membership. Where source links are available, identify
the implementation and distinguish declared, observed and inferred edges.

## Design workspace

1. Open blank, sample, template or an editable copy of a published definition.
   Show its base revision, whether it is local or shared, and unsaved state.
2. Select by canvas or explorer. Keep selection, breadcrumb, layer expansion
   and Inspector synchronized. In Design, clicking a button selects it;
   Preview is where it activates. Avoid changing layout to draw selection.
3. Insert through the searchable thumbnail browser, quick insert (`/` outside
   text editing), between-item `+`, drag/drop, duplicate (`Ctrl+D`) or paste.
   Show category, search aliases, recent items and supported drop targets.
4. Use one edit pipeline: resolve parent/slot and insertion anchor, validate
   capability and shape, allocate IDs, remap internal references, apply one
   undoable edit, select the result and recompute impacted diagnostics.
   Moving retains IDs. Copying creates new IDs. An invalid drop or cancelled
   paste leaves the document and undo stack unchanged.
5. Copy components, compositions and screens between applications as versioned
   data. Review external sources, actions, assets, policies and unsupported
   types before insertion. Explicitly reconnect dependencies or retain clearly
   unresolved draft references where supported. Never copy credentials, rows
   or authority. Block publication of unresolved requirements.
6. Edit in context. Provide keyboard reorder, undo/redo, fit, zoom, viewport
   presets and arbitrary container widths. Undo reverses authoring changes,
   not committed business transactions. Shared edits require revision-aware
   inverse operations, not a private rewind of someone else's work.
7. Preview the same definition and renderer with the [existing write isolation](interaction-model.md#write-authority).
   Restore the previous selection and arrangement on exit. Verify, locate
   problems, review the diff and explicitly publish to the intended target.

## Data, Logic and Style

**Data:** separate source discovery, row inspection and schema authoring.
Show relationships, projected fields, read scope, subscriptions, type and
revision. Distinguish loading, genuinely empty, filtered empty, unavailable,
stale and forbidden. Use [data modeling](data-modeling.md) before adding a
column. Review source and target schema, copy/backfill, affected consumers
and recovery. The [browser schema Lab](browser-schema.md) remains disposable;
a layout author cannot choose an arbitrary deployment target.

**Logic:** pair a graphical flow with an equivalent ordered list. Represent
events, typed ports, conditions, calculations, command requests and explicit
success, rejection and unknown-result paths. Reject incompatible connections,
unbounded cycles and unavailable actions. Explain conditions with authorized
inputs. Keep pure expressions separate from effects; no arbitrary Rust or
script execution in a layout. A simulated branch never becomes a live write.

**Style:** edit semantic tokens, typography, component variants and approved
assets. Trace the effective value through theme, preset, instance and local
skin. Preview density, contrast, states and responsive widths side by side.
List affected consumers before applying changes. Keep Workbench appearance,
application theme and local skin independent. Do not change action bindings
or reset selections when switching appearance.

## Verify, Monitor and Publish

Replace long stacks of result cards with compact, sortable tables, search,
status filters, groups and a selected evidence pane. Show the target,
revision, host, viewport, expected and observed values, reproduction steps
and missing evidence. Selecting **Locate** reveals the matching stable ID;
for an older revision, open the recorded context or explain why it is gone.
Keep old evidence immutable when rerunning. Show stale results as stale,
not as proof for a replacement artifact.

Offer dependency graphs, side-by-side captures and heatmaps, coverage,
state machines, event sequences, relationship diagrams, performance
timelines and network activity. Monitor distinguishes input, dispatch,
submission, caller result, subscription, application and presentation.
Mark unmeasured intervals unknown. Bound history, redact at collection and
require explicit export. Never derive a correctness percentage from pass counts.

Publish separates layouts, articles, database modules and signed client
releases. Show the environment, base and candidate, changes, risk, required
evidence, outstanding checks, authorized reviewer and recovery method.
Revalidate after edits, role changes or competing publication. A failed or
missing required check blocks the relevant operation. Approval is for that
artifact and configuration only. On uncertain outcome reconcile before retry.
See [currently enforced gates](verification.md#enforced-publication-gates);
the broader approval workspace is a target, not a current guarantee.

## Studio is a writing workspace

Center the document. Keep Library, title, save state, Preview and Publish
in a compact header. Use a compact formatting toolbar and a contextual
selection toolbar that does not obscure the selection or steal focus.
Allow a collapsible outline, article properties, author, tags, media and
history alongside the document. Put word count, reading time and collaborators
in a quiet status area. Support keyboard-first operation, adjustable line
width and typography, and distraction-free mode with an obvious exit.

Distinguish local edits, saving, private saved, pending reconciliation,
conflict, published and unpublished changes to an existing post. Keep one
explicit preview-to-publish path. Preserve working copies across workspace
changes, offline periods and update prompts. Article metadata that needs new
storage requires its own reviewed contract. Expose the same editor as field,
field plus toolbar or [full Studio](portable-modules.md#studio-is-the-reference-implementation).
The future Databank supplies organization policy; it cannot inherit a public
Journal feed and hide private articles with a client filter.

## Self-authoring boundary

Treat Workbench as a consumer of the capabilities it offers. Register
reusable dock hosts, inspectors, command palettes, tables and graph primitives
through the [component contract](component-library.md#component-contract).
The same table should handle verification results and inventory, and the same
graph primitives should support workflows, organization charts, technology
trees, manufacturing, logistics, mission planning, technical documentation
and database relationships. Keep each domain's validation and authority in
its own host, not in the drawing primitive.

Editable content must never own its verification policy, grant permissions,
replace trusted confirmation, disable update protection, approve deployment
or remove recovery. Prove reuse in a second application before calling a
capability portable. See the [implementation roadmap](workbench-roadmap.md)
for sequencing and evidence.
