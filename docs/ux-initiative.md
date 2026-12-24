# CrabTime experience initiative — target 95/100

The objective is to let a new author build, test, recover and share a working
application without first learning the architecture. **95 is a release target,
not a rating of the current build.** The earlier 68 and 73 were opinions,
not measurements. Keep server authority, the shared Windows/web renderer,
portable definitions and explicit publication boundaries intact.

## UX-01 · Baseline audit

Baseline: `36724a3`, Windows x64, headless Chrome 159, disposable database,
one synthetic article and a 32-record fixture. [Contact sheet](ux-before.jpg).
`probe-workbench.mjs ux` took 25 observations across 23 distinct screens
and sizes. Two repeated visits check return navigation. Full-size images and
AX counts go to the chosen output directory, never to the Journal.

| ID / priority | Observed path | Friction and acceptance check |
| --- | --- | --- |
| A1 high | Home | Database name dominates. Four “Use layout” actions depend on adjacent text. Give each a unique accessible task name and distinguish templates, local slots and publication. |
| A2 high | Inventory → Data → Logic | 73 and 106 exposed buttons respectively, including repeated Up/Down. Field and flow edits share a name box; branch behavior is flattened into a sentence. Show the binding, branches and a dry run without changing records. |
| A3 high | Inventory → Design → Inspector | Rename requires finding Apply text. Add direct keyboard and pointer editing; cancel must leave no history. Multi-selection must be atomic and bounded. |
| A4 medium | Settings | 121 buttons, including ten choices for each shortcut. Search by intent and disclose advanced controls only when requested. |
| A5 medium | Design at 760×670, Style | Repeated tabs, tool rows and inspectors compete for canvas space. Give authors a focus mode and local density/contrast independent of the published theme. |
| A6 high | Verify, Monitor, Publish, live and simulated Inventory | Verification can be stale. Show evidence scope, blocked reasons, navigation to fixes and mutation boundaries. Never count a simulated write as a publication. |
| A7 high | Journal home, archive, article, Studio and library | Synthetic content loads; browser AX reported no buttons on these routes. Check keyboard access and expose semantic controls, not only canvas pixels. |
| A8 medium | Lab Workspace, Components, Builder, Shared draft, Sandbox, Horizon | Separate destinations, shared working copy only for Builder/Workbench. State ownership in the UI. Preserve Horizon's independent art direction. |
| A9 high | Detached views, interrupted writes, revoked forms | Prior [fault probes](validation.md#browser-probes) cover these separately. Retest against the candidate. An unknown outcome must not auto-retry. |

## UX-02 · Contract and scorecard

Use the same command, guard, undo and confirmation path for pointer, palette,
keyboard and assistive activation. Editing text takes precedence over canvas
shortcuts. Escape dismisses the innermost transient state. Focus returns to
the origin or a valid parent. Preserve working data on navigation. Never
confuse local undo, restoring a workspace, rolling back a definition and
compensating a committed transaction.

| Dimension | Weight | Evidence to collect |
| --- | ---: | --- |
| Visual hierarchy and consistency | 10 | Reviewed state matrix, theme contrast, clipping and screenshot diffs |
| Navigation and discoverability | 10 | Find settings and resources unaided; back/forward retain context |
| Direct editing | 15 | Insert text ≤2 actions; F2/double-click rename; selection, clipboard and undo |
| Construction efficiency | 15 | Blank/template ≤3 actions; run, return, restore and undo one each |
| Data and behavior | 10 | Add field ≤4 actions; bind ≤3; trained author builds condition ≤60 s |
| Feedback and recovery | 10 | Trained author fixes an error ≤15 s; no silent failures or lost work |
| Accessibility | 10 | Keyboard completion, spoken labels, IME fidelity, focus and display recovery |
| Responsiveness | 10 | Local feedback, panels, property preview and undo p95 <50 ms; 60 FPS drag on named reference hardware |
| Platform consistency | 5 | Same tasks and state transitions on Windows and web |
| Onboarding | 5 | New author builds and runs a basic app in <10 minutes without coaching |

Count actions from the relevant surface, including confirmations. Count a
continuous text entry as one action. Time submission to visible feedback,
not just handler return. For each dimension record the fraction of its
predeclared checks passed × weight. Missing observations are **unmeasured**,
not passes. No overall score until all checks have evidence; no release
with a critical accessibility, authority, silent failure or data loss defect.
Use fresh profiles for new authors, report failures and assistance, and keep
trained and novice samples separate. Automation cannot certify intuitiveness.

## Delivery map

| Milestone | Scope |
| --- | --- |
| UX-03 | Shared semantic colors, spacing, focus, type, button states and density. Light, dark and contrast profiles. Apply the same contracts to inputs, selectors, menus, tables, overlays, layout tools and authored controls. |
| UX-04 | Selection, rename, clipboard, keyboard and undo consistency. Explain disabled controls and protect irreversible actions. |
| UX-05 | Activity and document tabs, panel arrangements, floating and detached tools, search, shortcut profiles, navigation history, responsive focus and restoration. |
| UX-06 | Canvas drag/drop, contextual property editing, multi-select, structural layout, device widths, zoom, alignment and resize affordances. Do not pretend a flow-layout node has absolute coordinates. |
| UX-07 | Schema tables, references, relationship editing, validation, migration previews, graph/list/expression views and simulation over the existing typed interpreter. |
| UX-08 | Actionable problems, dependencies, usage and permission explanations, safe rename, simulation stepping and recovery. |
| UX-09 | Guided, Standard and Advanced presentations over the same draft. Blank, templates, local projects and learn-by-doing tasks. |
| UX-10 | Repeatable Windows and web scenarios, AX, visual, timing, failure and human usability checks. Keep evidence separate from design targets. |

## Using the candidate

- **Home** has task-labelled layouts, six examples with descriptions, local
  slots and a resumable draft. Guided shows the next action from the active
  activity. Standard hides expression construction until requested; Advanced
  exposes it and additional runtime context. None changes permission. A
  tutorial is not a sandbox boundary: use **Run application** for simulation.
- **Settings → Appearance** changes the workstation (Graphite, Paper or
  Contrast), not the authored theme. Workspace controls saved arrangements;
  Shortcuts controls key assignments. Search any of these names with Ctrl+K.
  Use Alt+Left/Right to traverse activities and F6 to focus the canvas.
- **Design**: select a layer or canvas item, double-click or press F2,
  edit in the canvas label strip, Enter to commit or Escape to cancel.
  Select siblings using Ctrl-click, Shift-click or Ctrl+A. In Properties,
  Stack, Row, Split and Grid arrange the selection in source order. Grouping
  part of a section creates a new section. Copy, cut and duplicate groups
  as sections. Ctrl+Z/Y undo/redo layout changes. Fixed-width previews have
  a draggable width handle; scroll the canvas to pan. Closing a screen tab
  never deletes a screen.
- **Data**: choose Enter a name, type `Points`, choose Number. The generated
  form and standard Create/Save steps gain the binding. Select a field to
  see workflow references or rename it. A rename is a draft refactor, not
  a database migration. Review the schema impact before publishing. Drag
  a named Parent link to its ID target or use Parent for a self-reference.
- **Logic**: choose a workflow and switch between Instruction list and
  Branch graph. Build expression exposes the typed expression tray and
  input-to-field assignment targets. Trace sample executes the same
  interpreter without storing the result. Step through assignments,
  decisions and rejection. It uses the first simulation record or a
  defaults fixture, as administrator; it does not establish live permission.
  Data and Logic use their own bounded module undo/redo, not layout history.
  Changing module definitions resets affected samples.
- **Verify → Experience** checks repeated action labels, wrapping risks,
  missing collections and incomplete modules. Select a finding to locate
  the control or open Logic. Counts compare recent verification snapshots,
  not a score for human usability. Check Monitor after uncertain writes.
  Stale forms compare typed values, summarize document differences and
  require confirmation to reload. Reload discards unsaved local inputs.

## Running the checks

Use the prerequisites and build variables in [validation](validation.md#browser-probes).
Build server and web separately to avoid mixing their WASM feature sets.
Use fresh output directories. The browser runner owns its loopback server
and test profile. Windows uses a temporary preferences directory, an offline
reader and UI Automation scoped to the process it launches.

```powershell
node scripts/probe-workbench.mjs "$run/web" "$release/crabtime_server.wasm" "$run/ux" ux
.\scripts\test-workbench-ux.ps1 -OutputFile "$run/native.json"
cargo test --locked --offline --release --workspace --quiet
```

Browser `results.json` records non-ignored AX roles per screen and elapsed
time from semantic activation to the second animation callback, excluding
the settling delay. This is **not** a timestamp for first visible change,
presented frames, hardware latency or real user completion. Inspect the
PNG files as well as the assertions. Use `ui`, `access` and `latency` for
IME, popup, revocation, acknowledgement loss and peer paint regressions.

### Evidence and open gates

[Before](ux-before.jpg) and [after](ux-after.jpg) contact sheets use the same
synthetic content; the candidate adds states, so compare by caption rather
than position. The candidate browser run recorded **37 observations / 35
distinct captures**. The 67 semantic activations had a 13.5 ms p95 to two
animation callbacks. Opening Horizon took 157 ms, the largest outlier.
The following results are specific to this fixture.

| Area | Verified | Remaining work / limits |
| --- | --- | --- |
| UX-01/02 | Browser surface inventory, rubric, repeatable scoring and failure gates | Unmoderated novice and trained-user tasks, cross-host visual review |
| UX-03 | Three themes, old profile deserialization, text/accent contrast tests, shared field palettes | Not a complete reusable component catalog: date/password pickers, universal icon/motion contracts and full product theming remain open |
| UX-04 | F2, typed replacement, Enter, Ctrl+D/A, layout and module undo/redo, cancellation and field traversal | Exercise composition during rename, cut/paste and modifier range selection manually; local tools and transactions do not share one undo stack |
| UX-05 | Settings 121 → 29 exposed buttons, narrow Design 65 → 37, checkpoint restore, focus mode and application return | Tabs address screens within one draft, not multiple independently open projects; free cross-window panel transfer and customizable rail remain open |
| UX-06 | One-action text insertion, grouped Grid, undo/redo, phone preview | Width changes the preview, not arbitrary node geometry. No free positioning, alignment guides or per-node resize handles. Test physical drag, drop and resize at frame-rate targets |
| UX-07 | Numeric field creation, Stock → Quantity refactor, nested references, undo/redo, branch view, simulated step | Parent links are same-module only. Cross-table foreign keys and a freeform relationship canvas require new domain semantics. Drag ports need pointer parity coverage |
| UX-08 | Verify → Experience, source navigation, draft-only workflow trace, same-record conflict and cancel/reload to observed stock 998 | Experience findings are heuristics. No automatic text or document conflict merge; trace is local, not a live server debugger |
| UX-09 | Guided steps, templates, local slots, Standard/Advanced presentation; Logic 106 → 89 exposed buttons | No timed novice study. Local slots are not a multi-project recents database |
| UX-10 | Chrome exposed 5–7 buttons on previously empty Journal routes and labelled title/body in Studio. Seven Horizon comparisons had zero changed pixels above tolerance. Windows restored-window automation completed 23 actions | Not all Studio actions or article contents have semantic equivalents. Screen-reader speech, cold-start focus, physical display/IME and sustained drag remain gates |

Windows UI Automation reported the window, not Name, on cold attachment,
even when a diagnostic GPUI probe reported the field focused and window
active. The default native test minimizes/restores its own temporary window
before exercising the workflow. The final `-ColdStart` run also passed the
23 actions and reported Name focus and Stock 0. Earlier failures were
intermittent; one passing rerun does not establish reliable cold-start parity.

The release workspace run passed 127 tests; eight server-dependent tests
were skipped by Cargo's default run. The separate Lab and native migration
scripts passed six, and `access` exercised the revoked SDK writer. The
100-client hive is not part of this UX run. No shared deployment changed.

### Record a usability session

```powershell
node scripts/ux-scorecard.mjs > "$run/observations.json"
# Fill in candidate, critical, and each observed value with a supporting evidence reference.
node scripts/ux-scorecard.mjs "$run/observations.json"
```

Use action counts for `insertText`, `undo`, `blank`, `template`, `run`,
`return`, `restore`, `field`, `binding`; seconds for `condition`, `fix`,
`firstApp`; p95 milliseconds for `feedback`, `panels`, `properties`,
`undoLatency`; sustained FPS for `drag`. Other checks are booleans. Set
`critical` to true for any critical issue. Use one report per candidate
and test environment. Null or unevidenced results remain missing. The
[scorer](../scripts/ux-scorecard.mjs) exits nonzero for incomplete or
ineligible results. Never enter the two-callback proxy as actual paint.

For a first-time session, give only this brief: “Build a task tracker with
a numeric points field, spend one point without allowing negative stock,
test it locally, save it and reopen it.” Start at Home with a fresh profile.
Record task time, wrong turns, help requested, missing feedback, and whether
the saved project reproduces the rule. In the trained session ask for a
rename, undo, broken binding repair and panel restoration. Repeat on the
other host. Record failures, not only successful runs. Do not publish real
content or retain personal identifiers in the report.
