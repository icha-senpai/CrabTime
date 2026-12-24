# CrabTime platform TODO

**Start with P0.** Two applications in the same database can currently use
the same module key and reconnect to the same records. That is useful when
upgrading Inventory and surprising when copying Inventory for another team.
Before adding more ways to share an app, make that distinction explicit and
enforce it on the server.

This is the implementation queue for the [platform direction](project-vision.md).
The [history and comparisons](platform-history.md) explain why these tasks
matter. The [Lab map](lab-implementation.md) tracks the original experiments;
the [Workbench roadmap](workbench-roadmap.md) retains its ten exit criteria.
Priorities below are recommendations, not release dates or approved policies.

## Starting point

| Baseline | What to expect |
| --- | --- |
| Dev 12 / `f82ffb2` | Shared Windows and web Workbench, layout and application publication, tools, conditions, skin, panel arrangements and Studio focus mode. |
| Application-module work after that checkpoint | [Typed forms and workflows](application-modules.md), private operator records, additive migrations, team copies, transition history and Design/application dock transfer. These need updated clients and server; do not assume an installed Dev 12 has them. |
| Not established by either | Independent app installations, tenant boundaries, a portable full Journal, arbitrary integrations or an editor built entirely with itself. |

Keep an item open until its **proof** is reproducible. When closing one, add
the commit, test or capture, host, database type and remaining limitations to
[Validation](validation.md). Do not check off an entire initiative because
one starter exercises a subset.

## P0 — Protect data and make upgrades predictable

### APP — Application identity and packages

- [ ] **APP-1 · Separate an installation from a copy.** Start in
  [`Application` and `Tools`](../crates/domain/src/lab/project.rs),
  [`Package` and `publication_interface`](../crates/ui/src/lab/workbench/desk/project.rs)
  and [`ModuleStore`](../server/src/modules.rs). Define stable application,
  installation and module identities. Make **new copy** the default on import;
  require an authorized explicit choice to reconnect existing data.
  **Proof:** two installs of the same template can both use `inventory` and
  see different rows. Upgrading one keeps its IDs and never touches the other.
- [ ] **APP-2 · Version the entire package.** In
  [`Interface::decode` and `publication_payload`](../crates/domain/src/lab.rs)
  and the package importer, declare minimum host support, module versions,
  required services, asset provenance and dependency versions. Show a
  compatibility report before replacing a draft. **Proof:** V1 and plain V2
  fixtures reopen; unknown required capabilities, incompatible versions,
  cyclic dependencies and oversized imports leave the working draft intact.
- [ ] **APP-3 · Replace the single active layout with an application catalog.**
  After APP-1, change [`install` and history](../server/src/lab.rs),
  [subscriptions](../crates/stdb-client/src/lab.rs) and
  [Home and Publish](../crates/ui/src/lab/workbench/desk/panels.rs).
  Scope active revision, history and rollback to an installation. **Proof:**
  publish two apps concurrently, switch between them and restore one while
  the other's live clients, revision and records remain unchanged.

### ACL — Read and write isolation

- [ ] **ACL-1 · Define the access matrix before opening Horizon 2.** Decide
  who owns an installation, who can read working vs released content, who
  can approve and who can administer membership. Map these separately from
  Journal editors, Lab administrators and database owners. Start with
  [portable Studio host policy](portable-modules.md) and
  [current operator checks](../server/src/workbench.rs). **Proof:** an
  agreed matrix includes anonymous, revoked, cross-organization and
  multi-organization identities, not just happy-path roles.
- [ ] **ACL-2 · Enforce APP-1 and ACL-1 at every boundary.** Update
  [`my_app_modules` and `run_app_workflow`](../server/src/modules.rs),
  [shared drafts](../server/src/shared_draft.rs), [client feeds](../crates/stdb-client/src/lib.rs)
  and [form cleanup](../crates/ui/src/lab/workbench/desk/modules.rs).
  **Proof:** direct SDK requests cannot bypass the UI; revocation while a
  form, popup or confirmation is open clears unauthorized data and blocks
  queued writes. No private fields appear in public definitions or reports.

### LIFE — Migration, deployment and recovery

- [ ] **LIFE-1 · Make schema impact review authoritative.** Compare the
  candidate with the *stored* schema, including a detached module not in the
  current layout. Extend [`State::migrate`](../crates/domain/src/lab/runtime.rs),
  [server installation](../server/src/modules.rs) and
  [`module_review`](../crates/ui/src/lab/workbench/desk/modules.rs).
  Show affected counts, defaults, blocked rollback and the expected revision.
  **Proof:** a new field preserves existing IDs, values and approved copies;
  a stale review, incompatible type or failed backfill changes nothing.
- [ ] **LIFE-2 · Separate approval paths.** In
  [Workbench publication](../crates/ui/src/lab/workbench/desk.rs),
  [server publication](../server/src/lab.rs), [schema publisher](../scripts/schema_lab.py)
  and [client staging](../scripts/stage-release.ps1), bind evidence to the
  exact artifact, target, base and authority. Apply required gates to every
  submission path. **Proof:** a modified artifact or revoked publisher cannot
  reuse approval. Layout approval cannot deploy Rust, ship a client or release
  an article. An interrupted call is reconciled without automatic replay.
- [ ] **LIFE-3 · Rehearse upgrades before release.** Keep a populated fixture
  for each supported source schema. Review generated dropped tables and
  [native migrations](native-lab.md); regenerate [bindings](../crates/module-bindings/src/generated/)
  from the built module, never by hand. **Proof:** old and new clients fail
  safely during rollout, data and permissions compare correctly after upgrade,
  and recovery works without deleting data or rewinding transactions.

## P1 — Make a new application practical to build

### BUILD — Visual construction

- [ ] **BUILD-1 · Make modules first-class canvas elements.** Today module
  cards are associated with screens and ordered separately from layout nodes.
  Unify placement and selection in [Design](../crates/ui/src/lab/workbench/desk/panels.rs),
  [module cards](../crates/ui/src/lab/workbench/desk/modules.rs),
  [fragment editing](../crates/ui/src/lab/workbench/desk/editing.rs) and the
  [renderer](../crates/ui/src/lab/render.rs). **Proof:** place a form between
  two controls, move it by keyboard and drag, undo, paste and reopen. Reorder
  preserves identity; duplication never silently shares storage.
- [ ] **BUILD-2 · Add reusable compositions and responsive constraints.**
  Extend the [component kit](../crates/domain/src/lab/kit.rs),
  [GPUI controls](../crates/ui/src/lab/kit.rs) and [Penpot importer](../scripts/import-operations-penpot.py).
  Add editable slots, variants, min/max constraints, real thumbnails and
  magnification distinct from viewport width. **Proof:** reuse one Horizon
  card in two applications, change a shared token, preserve a local override
  and compare narrow, wide, scaled and keyboard-only behavior on both hosts.

### IDE — Integrated engineering workspaces

- [ ] **IDE-1 · Follow one selection through the whole system.** Connect
  [activity history](../crates/ui/src/lab/workbench/desk.rs),
  [palette and focus](../crates/ui/src/lab/workbench/desk/shell.rs),
  [module designer](../crates/ui/src/lab/workbench/desk/modules.rs) and the
  [dependency graph](../crates/ui/src/lab/verification/graph.rs).
  **Proof:** select `Stock`, find the form, workflow, permissions, effective
  style and affected tests, then return to the original selection. A removed
  or inaccessible target shows a reason rather than opening a different row.
- [ ] **IDE-2 · Make authoring collaborative.** Bring reviewed typed edits
  from [shared draft](../crates/ui/src/lab/shared.rs) into
  [Design](../crates/ui/src/lab/workbench/desk/editing.rs) and
  [server conflict checks](../server/src/shared_draft.rs). Define presence,
  concurrent move/delete, scoped agent proposals and per-author undo.
  **Proof:** two editors converge after disconnect and reorder; one editor's
  undo preserves the other's change. An invited agent cannot publish.
- [ ] **IDE-3 · Finish cross-window editing and accessibility.** Work in
  [dock geometry](../crates/domain/src/lab/dock.rs), [detached views](../crates/ui/src/lab/detached.rs)
  and [web popups](../apps/web/src/popups.rs). Distinguish moving a dirty
  editor from opening a linked view. **Proof:** blocked popups, child close,
  monitor removal, invalid geometry and keyboard dismissal restore a usable
  editor with the original draft and session. Check actual assistive technology.

### FLOW — General-purpose workflow authoring

- [ ] **FLOW-1 · Close the gap between the visual editor and interpreter.**
  In [`module_designer` and `edit_module`](../crates/ui/src/lab/workbench/desk/modules.rs)
  and [`Expr`, `Step` and `Flow`](../crates/domain/src/lab/runtime.rs), add
  nested branch selection, explicit event inputs, typed calculated values and
  equivalent graph/list editing. **Proof:** create a nested approval flow
  without hand-editing JSON, round-trip both views and locate a type error at
  the offending step. Keep depth and instruction limits enforced server-side.
- [ ] **FLOW-2 · Coordinate multiple records and modules.** After APP-1 and
  ACL-2, extend [`State::apply`](../crates/domain/src/lab/runtime.rs) and the
  [authoritative reducer](../server/src/modules.rs) with declared references,
  scoped operations and atomic conflict checks. **Proof:** two simultaneous
  approvals compete for the last item; only one succeeds. A failure after
  reservation leaves both inventory and request unchanged.
- [ ] **FLOW-3 · Handle delayed and external effects.** Define operation IDs,
  receipts, cancellation and a reviewed delivery mechanism separately from
  the deterministic interpreter. Start in [server workflows](../server/src/modules.rs),
  [SDK writes](../crates/stdb-client/src/lab.rs) and [session](../crates/ui/src/session.rs).
  **Proof:** a lost acknowledgement, retry or duplicate event cannot spend
  stock twice. Test with a fake notification sink; arbitrary host calls stay forbidden.

### MOD — Portable full-stack features

- [ ] **MOD-1 · Turn a definition into an installable capability.** Extend
  [module validation](../crates/domain/src/lab/runtime.rs) and the
  [project package](../crates/ui/src/lab/workbench/desk/project.rs) after
  APP-2. Resolve required and optional services, versions, assets, upgrades
  and removal policy. **Proof:** an independent host installs and upgrades
  the same module without copying business logic. Missing services fail
  before mounting; uninstall does not silently erase retained records.
- [ ] **MOD-2 · Port Studio, not just its text field.** Split host-specific
  policy out of the [Journal UI](../crates/ui/src/blog/mod.rs),
  [collaboration](../crates/ui/src/blog/collaboration.rs) and
  [Journal server](../server/src/blog.rs). Reuse the [editor](../crates/studio/src/field.rs).
  **Proof:** Journal and an organization-private Databank both edit, preview,
  review, publish and reopen an illustrated article. Concurrent edits,
  membership loss and interrupted saves preserve the agreed privacy rules.
  The existing operator team copy alone does not pass this test.

## P2 — Prove operation and controlled self-authoring

### OBS — Verification and observability

- [ ] **OBS-1 · Trace a change end to end.** Connect [GPUI observations](../crates/ui/src/lab/verification/probe.rs),
  [verification reports](../crates/ui/src/lab/verification.rs),
  [runtime traces](../crates/domain/src/lab/runtime.rs) and [Monitor](../crates/ui/src/lab/workbench/desk/panels.rs).
  **Proof:** distinguish dispatch, rejection, commit, subscription and peer
  paint. Select a failed branch, fix it, rerun and retain the old result as
  stale. Report absent measurements explicitly and redact user content.
- [ ] **OBS-2 · Measure before raising limits.** Use the
  [fault proxy](../scripts/test-db-proxy.cjs), [visual runner](../scripts/capture-verification.mjs)
  and [comparison engine](../crates/verify/src/visual.rs). Measure snapshot
  bytes, conflict rate, frame time and peer latency near the current 256-row
  and 256 KiB per-key limits. **Proof:** repeat a versioned workload under
  delay and disconnect, inspect pixel differences in Workbench, and replay a
  redacted failure on disposable data. Never replay against the Journal.

### SELF — Controlled recursive authoring

- [ ] **SELF-1 · Author one real Workbench tool.** After BUILD-1, IDE-1 and
  MOD-1, extend [dock transfer](../crates/ui/src/lab/workbench/desk/modules.rs),
  [command dispatch](../crates/ui/src/lab/workbench/desk.rs) and
  [profile storage](../crates/ui/src/workspace.rs). Start with an editable
  inspection panel, not approval or identity controls. **Proof:** build it
  inside Workbench, preview it, opt in, restart, use it to inspect another
  module and revert it. A broken panel cannot hide native recovery.
- [ ] **SELF-2 · Prove reuse before extraction.** Use the
  [CrabStack graduation criteria](CrabTime_Experimental_Lab_Roadmap_v0.1.md#9-graduation-into-crabstack).
  **Proof:** a second developer mounts the same capability in an unrelated
  app from its documented contract, without Journal routes, credentials or
  a duplicate session. Record dependencies, licensing and performance costs.

## Acceptance runs

Use the [six starters](application-modules.md#reference-configurations) as
fixtures, not as completion claims. Repeat the same behavior from a blank
project where possible. These are the next end-to-end demonstrations:

| Consumer | Required demonstration | Work items |
| --- | --- | --- |
| Task manager | Build without a preset, duplicate safely and reopen on another host | APP-1, BUILD-1, IDE-1 |
| Inventory | Race two approvals, lose an acknowledgement, migrate and recover without changing stock twice | LIFE-1, FLOW-2, FLOW-3 |
| Knowledge base | An unauthorized client receives neither drafts nor team-only copies | ACL-1, ACL-2, MOD-2 |
| Project board | Concurrently edit linked work, resolve a conflict and investigate its trace | IDE-2, FLOW-1, OBS-1 |
| Horizon 2 | Reuse Studio and a responsive component under a distinct organization policy | BUILD-2, MOD-1, MOD-2 |
| Workbench | Build, install, break and recover a real tool using the platform | IDE-3, SELF-1, SELF-2 |

For a change to this baseline, run `cargo fmt --all --check` and
`cargo test --locked --release --workspace`. Run the ignored integration
cases separately with [test-app-modules.ps1](../scripts/test-app-modules.ps1)
and [test-native-lab.ps1](../scripts/test-native-lab.ps1). Use the
[visual suite](verification.md#automated-screenshot-comparisons) for UI changes.
An automated pass does not replace native and browser workflow checks or
authorize staging a release.
