# Workbench implementation roadmap

**Approved direction · ten phases, not a release announcement.** Deliver
the [Workbench design](workbench-design.md) in dependency order. The phases
are integration milestones, not cuts to the agreed scope. No phase requires
discarding the working Lab or replacing Rust, GPUI or SpaceTimeDB.

See the [implementation status](workbench-guide.md#phase-coverage) for the
current integration and outstanding acceptance work. Keep the exit criteria
below as the release standard.

## Starting points and ownership

| Start here | Preserve | Extend toward |
| --- | --- | --- |
| [Shell](../crates/ui/src/lib.rs) and [session](../crates/ui/src/session.rs) | Retained views, routing, update protection and one SDK driver | Application/environment context and activity history; feature state remains with each feature |
| [Lab](../crates/ui/src/lab.rs), [kit](../crates/ui/src/lab/kit.rs) and [appearance](../crates/ui/src/lab/appearance.rs) | Trusted controls, keyboard behavior and bounded local skins | Shared controls and Graphite chrome independent of authored content |
| [Builder](../crates/ui/src/lab/workbench.rs), [renderer](../crates/ui/src/lab/render.rs) and [layout contract](../crates/domain/src/lab.rs) | Existing IDs, compatible decoding, typed intents, validated definitions and isolated previews | One editing model for direct manipulation, command invocation and visual authoring |
| [Detached views](../crates/ui/src/lab/detached.rs) and [browser host](../apps/web/src/popups.rs) | Host ownership, revocation, popup errors and child-local geometry | General panel hosting, redocking and display recovery; a layout popup is not yet a docking system |
| [Shared draft](../crates/ui/src/lab/shared.rs), [server review](../server/src/shared_draft.rs) and [publication](../server/src/lab.rs) | Distinct local/shared state, invitation scope, revision checks and rollback | Explicit change sets, impact review and exact-target approval |
| [Local verification](../crates/ui/src/lab/verification.rs) and [offline tools](../crates/verify/src/main.rs) | Declared graph, actual paint, scoped evidence, source analysis and visual comparison | Investigations across activities, retained evidence and explained risk decisions |
| [Studio engine](../crates/studio/src), [Journal](../crates/ui/src/blog/mod.rs) and [toolbar](../crates/ui/src/blog/toolbar.rs) | Document format, collaboration, IME, autosave, privacy and preview equality | Focused writing workspace and reusable host integration |

## Delivery method for every workspace

Define the user's task and failure cases first. Identify shared capabilities,
make an interactive concept and review it with the designer before committing
to detailed behavior. Record the expected outcomes independently of the
implementation. Build in native GPUI, exercise both hosts, compare with the
agreed design, refine through real use and return reusable parts to the
library. A screenshot match is not design approval. A mock control must not
appear in a release as though it works.

At every phase protect **modularity, verification, compatibility and recovery**.
Use pure Rust for testable transformations, GPUI for interaction, host adapters
for platform services and the server for authoritative data and access.
Prefer existing module boundaries until a second consumer justifies extraction.

## 1. Visual foundations

Map current colors, type styles, spacing, selection and status treatments
to the [Graphite roles and density scales](workbench-design.md#graphite-foundations).
Create one host appearance context, distinct from the authored theme and
skin. Define control states for default, hover, pressed, selected, focused,
disabled, invalid, pending and unavailable. Establish approved icon assets,
licenses and typography fallbacks. Build a gallery of these states.

**Exit:** change density without changing application content or document
typography. Compare all three densities on Windows and in the browser with
long labels, narrow space, keyboard focus, text scaling and touch targets.
Record contrast failures and obtain human review of hierarchy and readability.

## 2. Component primitives

Build buttons, fields, menus, trees, tabs, tooltips, tables, splitters and
property controls on phase 1. Give each a stable identity, accessible name,
state, typed events, layout limits and inspection hooks. Use the
[component contract](component-library.md#component-contract). Centralize
help, feedback and disabled explanations. Keep destructive confirmation
outside authored styling. Define keyboard focus and dismissal before reuse.

**Exit:** use the same controls in two real feature contexts. Check pointer
and keyboard parity, focus return, unavailable data, delayed completion,
errors and empty states. Confirm that changing appearance cannot activate a
disabled control or change its command. Verify actual platform accessibility
behavior separately from paint observations.

## 3. Workspace management

Implement the [panel tree](workbench-design.md#reusable-workspace-manager)
and placement operations before attaching feature content. Add horizontal
and vertical splits, resizing, tab groups, collapse, temporary maximize,
floating, detachment and redocking. Add versioned local save, restore,
last-known-good and reset. Keep ownership transfer separate from copying a
view. Reuse the existing browser bridge only for explicitly supported data.

**Exit:** move a dirty editor between panels without a second session or
lost edit. Verify cancelled moves, keyboard placement, resize below minima,
blocked popups, child close, secondary monitor removal, missing panel types,
corrupt preferences and storage failure. Reopen a saved arrangement and
reset it while proving the project definition and working copies are unchanged.

## 4. Unified command system

Register typed commands and searchable resources according to the
[command contract](workbench-design.md#commands-resources-and-the-inspector).
Route shortcuts, toolbar and contextual actions through the same dispatcher.
Index only discoverable resources. Add palette search, parameter prompting,
contextual reasons, focus restoration and shortcut conflict handling. Expose
separate allowlists for layouts, agents, automation and test scenarios.

**Exit:** invoke the same operation by pointer, keyboard and palette and
compare target, validation and result. Revoke access after search but before
execution. Check stale selection, an invalid argument, an unauthorized caller,
IME input, a shortcut conflict and an uncertain write. No path bypasses policy
or issues a second mutation automatically.

## 5. Workbench shell

Mount the activity strip, Home, project switcher, environment indicator,
Explorer, Inspector, bottom utilities and status bar using phases 1–4.
Retain separate panel layouts per activity and one stable selection context.
Map existing Lab entry points to compatible features. Preserve the current
Lab as a fallback; expose only functioning destinations. Keep Publish as a
review entry point rather than a one-click deploy.

**Exit:** switch between Journal, Studio, Workbench and the current Lab with
pending work intact. Navigate by history and palette. Pin an inspector,
move or remove the selected resource, revoke access and reopen the project.
Check that fallback remains reachable with an invalid saved arrangement.

## 6. Design workspace

Replace sequential tool switching with simultaneous explorer, canvas and
contextual Inspector. Implement the [Design workflow](workbench-design.md#design-workspace):
screen/layer trees, searchable thumbnails, quick insertion, between-item
insertion, drag/drop, duplication, clipboard import, undo/redo, responsive
viewports and preview. Separate selection from activation. Keep the editing
transaction shared across all input methods. Preserve the original Builder's
blank, example, published-copy, screen chrome and presentation capabilities.

**Exit:** rebuild the [incident queue](ui-workbench.md#build-and-revise-a-live-queue-from-blank)
without a preset. Prove equivalent insert results, stable IDs on reorder,
new IDs on duplicate and safe rejection of incompatible paste. Test lost
capabilities, stale bases and a two-editor conflict. Exercise all five
presentations with sample and live data, including blocked popup and peer
observation. Publish and restore on a disposable instance without rewinding
record changes.

## 7. Data and Logic workspaces

Deliver source navigation, record grid, relationships, projections, schema
diffs, migration review, typed events, action graphs and the equivalent
keyboard-editable list. Connect **Style** here as a full activity using the
phase 1 tokens, phase 2 controls and phase 6 selection model. Include token
inheritance, variants, asset provenance, affected consumers and state previews.
Keep visual flow editing separate from unrestricted code execution.

**Exit:** follow one selected control from Design to its field, action and
effective appearance and back. Reject a type mismatch, unavailable action,
cycle without defined bounds and unauthorized data access. Exercise a
[disposable widening](browser-schema.md), compare pre/post IDs, values and
permissions, then test an incompatible migration. Confirm that failed schema
review cannot publish a layout or mutate the shared Journal.

## 8. Verification and Monitoring

Integrate compact results, filtering, evidence navigation, Locate, dependency
graphs, image diffs, state transitions, performance and network timelines.
Use existing [verification evidence](verification.md) and extend it with
requirements, coverage and revision-aware reruns. Implement the full
**Publish** review activity here: target, change impact, separate approval
lanes, missing evidence, exact artifact, human decision, recovery and health.
Keep existing gates enforced during the migration.

**Exit:** investigate a known defect from failure to selected component to
fix and rerun. Preserve earlier evidence; mark stale and absent observations
explicitly. Test a missing reference, changed artifact, revoked publisher,
competing revision, rejected server call and interrupted deployment. Show
an authorized observer the successful revision and exercise recovery. Check
that private content, credentials and unrestricted host handles never appear
in reports or telemetry.

## 9. Studio redesign

Apply the shared panel and command systems to [Studio's writing-specific
experience](workbench-design.md#studio-is-a-writing-workspace). Preserve
editor behavior while adding the quieter header, contextual formatting,
outline, properties, media and history panels, reading statistics and
distraction-free mode. Keep editor-only, toolbar and full publication
integration boundaries aligned with [portable Studio](portable-modules.md).

**Exit:** complete the [Journal smoke test](blog.md#smoke-test) plus keyboard,
IME, image layout, concurrent editing, interruption, preview mismatch and
update protection scenarios. Verify that private changes stay private until
publication. Embed the same editor in a second host without importing Journal
navigation or granting public read access by default.

## 10. Personalization and self-authoring

Expose named arrangements, density, themes, panel preferences, editor
typography, shortcut remapping and safe restore. Register approved reusable
panel, inspector, palette, table and graph capabilities for Builder consumers.
Keep trusted recovery, permissions, verification policy and deployment
approval outside the editable definition. Make each new editable boundary
explicit rather than granting access to shell internals.

**Exit:** build a second application using a Workbench table, inspector,
commands and dock host. Change its presentation without copying business
logic. Restore two different profiles independently. Attempt to hide
recovery, override a permission and remove a required check; each attempt
must be refused. Demonstrate recovery from a broken customization without
restoring the database or deleting drafts.

## Transition and release criteria

1. **Inventory before replacement.** Record existing commands, routes, roles,
   stored definitions, supported hosts, sample fixtures and recovery paths.
   Link each to a workspace owner and a regression scenario. Capture current
   performance under representative workloads before setting budgets.
2. **Run old and new paths against the same contracts.** Introduce new views
   behind a reversible host choice. Do not run two writers, duplicate SDK
   drivers or force conversion merely to inspect an old layout. Preserve
   unknown outcomes and pending edits when returning to the old view.
3. **Version durable changes.** Workbench preferences are not published
   application definitions. Keep V1/V2 fixtures. For new persisted features
   document minimum runtime, upgrade order, missing-capability behavior,
   migration, backup and recovery before enabling writes. Rehearse on isolated
   data and follow [build and extension guidance](build-and-extend.md).
4. **Prove the integrated flow.** Start with a local layout, add a bound
   action, change a shared style, inspect dependencies, test a narrow preview,
   invite scoped review, fix a failure, publish to a peer and recover. Keep
   a separate unsaved article throughout. Demonstrate rejection paths as well
   as success on Windows and in a browser.
5. **Retire intentionally.** Remove a legacy entry point only after workflow
   parity, human design review, accessibility checks, migration and recovery
   evidence. Record actual runs and gaps in [Validation](validation.md).
   Passing a build or updating a reference image is not release approval.

## Decisions to resolve during delivery

| Timing | Recommendation | What needs confirmation |
| --- | --- | --- |
| Foundations and primitives | Start with Graphite Standard and shared semantic controls. | Final typography, density, touch minima, shortcut defaults and [interaction conventions](interaction-model.md#open-decisions) after cross-host review |
| Workspace manager | Prefer local versioned profiles and explicit browser reopen. | Storage adapter, retention, multi-device sync and conflict policy before syncing preferences |
| Design and Logic | Keep edits and expressions typed, bounded and inspectable. | New definition version, clipboard envelope, shared undo semantics, supported expression vocabulary and runtime limits |
| Data and Publish | Reuse current server authority and isolate schema experiments. | Persistent project identity, tenancy, deployment ownership, evidence policy and exception handling before production use |
| Verification and Studio | Keep human decisions and observed evidence distinct. | Approved reference sets, performance budgets, assistive technology matrix, metadata and media retention policies |

These decisions do not reopen the agreed stack, workspace scope, portability
goal or requirement to protect existing work.
