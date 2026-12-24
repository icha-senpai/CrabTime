# CrabTime verification architecture and roadmap

**Approved direction:** our ability to establish whether software is sound
must keep pace with our ability to create it. **Implemented:** local inspection,
source analysis, image comparisons and the specific gates described below.
**Proposed:** portable scenario contracts and general approval policy.
See [Validation](validation.md) for recorded
results and manual regression checks.

The Builder should let us express what an application does. A verification
workspace should let us express what must be true, exercise it and inspect
the evidence. A publisher should be able to tell which claims still lack
support before accepting a specific change.

**The system that creates a change must not be the sole authority declaring
it correct.** This applies to people, agents, generated tests and CrabTime
editing itself. A working implementation of the wrong requirement is a failure.

## Verify a layout

**Lab → Verify** appears when a Builder draft, Components example, visible
Shared draft, Horizon page or published Workspace definition is open. It
freezes a report from the parent window.
Use **Back to layout** to continue working, then **Verify** again for new
evidence. The report does not publish, invoke a reducer or authorize a release.

1. In **Builder**, choose **Presentation test → Use layout**. On a small
   window open **Preview draft**. Choose **Page** in the sample preview.
2. Choose **Verify → Checks**. The counter transition is unverified until
   exercised. Return, press **Increment** once, then verify again. Expect
   a matching before/after value and no Lab write attempts during dispatch.
3. In **Rendered frame**, compare screen / section / node IDs with the
   component bounds in logical pixels. Resize or scroll and repeat. A
   zero-area paint fails. A clipped component, missing paint or unmounted
   screen lacks full evidence; this can be normal for scrolling content.
4. In **Dependencies**, follow a button to its target or a record control
   to its collection and data source. Compare two unchanged runs, then edit a
   component. The report distinguishes rebuilt screen analyses from screens
   affected through navigation. A theme change affects every screen without
   requiring all binding checks to run again.
5. Switch to **Live rows** and revisit the counter screen. The button should
   be disabled. For a negative check, start a separate blank draft, add a
   filter without its collection and inspect the failures before fixing it.

**Copy report JSON** exports IDs, dependencies, observations and checks,
not authored labels, row contents or credentials. The on-screen dependency
view includes labels to locate controls. Treat even structural information
as potentially sensitive. Nothing is uploaded by the verifier.

### How evidence is produced

| Part | Implementation and limits |
| --- | --- |
| [Semantic graph](../crates/ui/src/lab/verification/graph.rs) | Screen plans group components by section ID, with typed edges for destinations, collections, counters and data sources plus actions and metrics. Reachability from home includes screen tabs. A declared path is not proof of a click. |
| Incremental computation | On demand, compare against the last check of the same surface in this session. Rebuild changed screens and consumers of changed native capabilities. Recompute reachability when routing changes; propagate impact backwards through navigation cycles. Never reuse paint evidence from a previous report. |
| [Semantic inspection](../crates/ui/src/lab/verification/probe.rs) | GPUI delegates layout to the actual child and records bounds, ancestor clip and subtree focus at render time. Enabled state, filter, shown count and fallback come from renderer decisions. These are not pixel, hit-test or platform accessibility assertions. |
| [Verification engine](../crates/ui/src/lab/verification.rs) | Checks wire-format round-trip, routing, matching collections, native availability, geometry, filter agreement and applicable control restrictions. Preview dispatch tracks the local Lab write-attempt sequence around handled intents. Sample counter checks compare actual state before and after activation. |

Preview evidence resets when the active definition, surface, draft generation
or simulation condition changes. Failed counter evidence survives a later
success within that context. The report covers one surface at a time.
It does not continuously observe a database peer. In particular,
**zero observed submissions is not proof that the server never changed**.
The independent scenario below remains a separate verification requirement.

## Native features and secondary windows

| Surface | Where to look | What is checked |
| --- | --- | --- |
| Studio | **Studio → Verify**, then **Back to Studio** | Editor-only. Measures the title, toolbar, body, save and preview controls, or the reader and publish action in preview. Checks document encoding/decoding, content requirements, local revision state and preview equality. It does not expose article text or images in JSON. |
| Horizon OS | Open a page, then **Verify** | Measures the active header, content, mobile menu button, Home cards and signup control, reflowed Operations schedule/sidebar or original desktop composition. Checks local membership against capacity. Does not imply that Operations artwork is interactive. |
| Shared draft | **Shared draft → Verify** | Uses the visible draft revision, not the published definition. Replacing the revision closes the report. Losing visibility or disconnecting clears cached private analysis. |
| Separate window | **Verify window** in the child, then **Rendered frame** | Measures the child's own viewport, bounds and clip in local logical pixels. No extra database connection or authority. Inspect submission and sample-transition evidence in the parent. |

Native reports use named regions rather than inventing declarative layout
definitions for hand-written UI. They cover the instrumented regions, not
every glyph, nested toolbar control or operating-system accessibility object.

## Source dependency analysis

Run the host-only [verification CLI](../crates/verify/src/main.rs) from
the repository root. It is not linked into the clients or database module.

```powershell
cargo run --release --locked -q -p crabtime-verify -- sources `
    crates/ui/src/lab/verification/probe.rs assets/horizon-os/operations-layers.json `
    > target/impact.json
if ($LASTEXITCODE) { throw 'Inspect source analysis errors or unindexed inputs' }
```

Omit changed paths for the full graph. `dependencies` maps each consumer to
providers and the reason for each edge. `affected` follows reverse edges,
including cycles. `unindexed` names unknown inputs and causes a nonzero exit.
`unresolved` retains syntactic paths the tool could not associate with a
workspace module, including external libraries. Cargo metadata supplies
workspace targets and manifests; `syn` parses Rust modules, imports, qualified
paths and literal includes. Both sides of conditional compilation are scanned.
This is conservative at module boundaries, not compiler symbol resolution:
aliases, re-exports, macros, generated files and dynamic dispatch can hide
edges. Do not drop required tests based on an absent edge.

## Automated screenshot comparisons

Use Node 22.13+ with built-in WebSocket support, a local Chromium executable
and a browser build containing `index.html`, `crabtime.js` and
`crabtime_bg.wasm` as in the [browser build guide](../README.md#build-and-serve-the-isolated-browser-client).
No npm packages are required. The [capture runner](../scripts/capture-verification.mjs)
serves just these files on loopback, restricts connections to that origin and
uses a fresh disposable browser profile. It checks the active Horizon page
via Verify before capturing stable frames. It never logs into Studio.

```powershell
$chrome = 'target/tools/chrome-win64/chrome.exe' # or your installed browser
node scripts/capture-verification.mjs $chrome target/crabtime-test-web target/visual-candidate
if ($LASTEXITCODE) { throw 'Capture failed' }
cargo run --release --locked -q -p crabtime-verify -- compare `
    scripts/visual-suite.json target/visual-approved target/visual-candidate target/visual-diff
if ($LASTEXITCODE) { throw 'Missing or changed visual evidence' }
```

For the first baseline, capture a **known good build** to a new directory,
review each PNG and keep the accepted set separately as `target/visual-approved`
or another controlled location. Never refresh references as part of a test.
Use fresh candidate and diff directories; keep browser, scale, fonts and GPU
configuration comparable. `inputs.json` records browser and source asset hashes.
The [suite](../scripts/visual-suite.json) covers Home and Operations including
799/800, 1139/1140 and the full desktop width. The comparator also works on
other captured opaque PNGs using your own JSON array of cases:

```json
[{"name":"toolbar","width":1384,"height":899,"region":[120,400,1080,125],"tolerance":3,"allowed_pixels":0}]
```

Each `name` selects the same filename plus `.png` on both sides. Dimensions
must match. Optional `region` is x, y, width, height. A pixel counts when its
largest RGB channel delta exceeds `tolerance`; both thresholds default to zero.
The tool emits regional heatmaps and `report.json` with counts, peak delta
and mean absolute RGB error. Missing images, invalid regions, size mismatches
and exceeded budgets fail the command. A match shows repeatability against
that reference, not correctness of the reference.

## Enforced publication gates

- **Layouts:** Builder and Shared draft use the domain publication contract.
  The server independently validates the submitted definition, declared
  reachability from home, native capabilities, caller and current revision.
  The shared path also requires review of that draft revision. Orphaned
  screens block new publications. Older layouts remain readable; admin
  rollback can restore an existing historical definition without the new
  reachability rule, but still checks structural and native compatibility.
- **Articles:** Studio compares the exact title and document with the preview
  again at submission. Changed content requires a new preview. The server
  checks editor authority, revision and valid publishable content, not whether
  a human saw a preview. Private draft saves need no publication approval.
- **Schema Lab:** a one-shot plan pins the reviewed WASM bytes in memory.
  Apply writes those bytes to a fresh file and verifies them before invoking
  the disposable publisher. A failed attempt requires another review.
- **Client releases:** [staging](releases.md#stage-a-release) runs the locked
  Rust workspace tests before signing. With `-VisualBaseline` supplied, it
  captures the staged web assets, compares the suite and rechecks the input
  hashes before moving the revision or changing the feed. Without a baseline
  there is no screenshot gate. The local report is not a deployment credential.

## What we can build on

| Existing foundation | What it establishes | What is still missing |
| --- | --- | --- |
| [Build and test commands](build-and-extend.md), Rust tests and Python schema tests | Target compatibility and the cases asserted by each suite | One account of required, executed, ignored and missing checks |
| [Disposable Lab](dynamic-lab.md), [workflow scenarios](ui-workbench.md) and [database integration tests](../crates/stdb-client/tests/dynamic_lab.rs) | Real roles, revision conflicts, subscriptions and rollback in exercised cases | Reusable multi-client scenario definitions and independent observers |
| [Studio results](blog.md#validation-results), [network proxy](../scripts/test-db-proxy.cjs) and [reconnect procedures](validation.md#reconnect-without-restarting-the-database) | Specific collaboration workloads and recovery paths | Repeatable fault schedules, comparable budgets and retained failure cases |
| [Horizon frame comparison](horizon-os.md) and [importer](penpot-to-gpui.md) | A native rendering reference and known responsive boundaries | Automated geometry, interaction and viewport comparisons |
| [Equipment migration](native-lab.md) and [browser schema review](browser-schema.md) | Examples of preserving existing values and reviewing a compiled module | General change-impact analysis and evidence tied to publication |

Reuse these paths before inventing another test framework. Evaluate existing
Rust property, snapshot, mutation and model-checking tools against the pinned
targets. Keep test-only dependencies out of shipped clients where possible.

## Verification travels with the feature

A [component](component-library.md) should bring its supported states, input
rules, visual references and minimal fixtures. A [portable module](portable-modules.md)
should also bring its behavioral scenarios, data invariants, compatibility
fixtures, failure cases, performance budgets and known regressions. A host
supplies its own integration checks. Passing a module suite alone cannot
certify a new host's permissions, theme or storage.

For example, Studio should verify formatting and image placement after reopen,
independent paragraph edits, conflict reporting, interrupted saves and the
separation of drafts from published snapshots. Journal must check what a
public reader receives. A future Horizon 2 Databank must additionally check
organization boundaries, restricted categories and publishing roles against
its actual server policy. A test that assumes public access cannot simply
be inherited by an organization-private host.

### Proposed evidence contract

| Record | Minimum useful contents |
| --- | --- |
| Requirement | Stable ID, intended outcome, source or reviewer, affected capability, risk and applicable hosts |
| Invariant | Rule that must hold, scope, observation point and boundary cases |
| Scenario | Requirements covered, fixtures, actors, ordered or concurrent steps, expected outcomes, time limits and cleanup |
| Run | Exact artifact identity, source revision, dependencies, schema/layout versions, target, configuration, data seed, runner version and fault schedule |
| Observation | Actor, action, expected versus actual state, relevant revisions, timing and redacted evidence references |
| Decision | Required checks and selection rationale, results and gaps, reviewer, approved artifact and recovery plan |

Keep requirements distinct from checks. One requirement may need several
checks on different hosts; many passing checks can still leave one critical
requirement untested. Record the expected outcome **before** deriving tests
from the implementation. A new baseline or weaker assertion deserves its
own review, not automatic acceptance alongside a failing change.

## What to verify

| Dimension | Evidence to seek |
| --- | --- |
| Requirements | A reviewed user outcome traced through a real workflow, including non-goals |
| Structure and compatibility | Valid references, supported capabilities, old layouts and schema fixtures, safe rejection of unsupported versions |
| Function and behavior | Correct results for individual commands and sequences, including cancellation, invalid input and repeated actions |
| Visual and responsive layout | Regional image differences, text and element geometry, clipping and reflow across widths and display scales |
| Accessibility | Keyboard traversal, visible focus, labels, platform announcements and actual assistive technology checks |
| Integrity and authorization | Stored values, relationships, caller-specific reads and rejected writes observed outside the requesting UI |
| Concurrency and recovery | Competing operations, authoritative outcomes, peer convergence and preservation of work after faults |
| Performance and resources | Input latency, frame time, synchronization delay, memory growth, CPU, GPU, network and storage under a stated workload |
| Maintainability | Independent component tests, declared dependencies and a second host exercising the same implementation |

## Worked scenario: preview cannot change the live counter

This is a proposed executable form of a [current Builder behavior](interaction-model.md).
It checks more than whether the preview label changes.

1. **Given** an isolated database, a published counter, an authorized Builder
   session and a separate subscriber, wait for subscription readiness. Record
   the live value. Exclude other writers during the scenario.
2. **When** the author opens **Presentation test** with **Sample data**, opens
   the detached destination and increments once, observe the child and parent
   independently. Both should show the same sample increment.
3. **Then** verify that no counter write was submitted by the preview and
   the independent live value remains unchanged. Inspect submission evidence
   as well as the value: a rejected write would otherwise look like success.
4. Switch to **Live rows**. Navigation must still work, mutations must be
   unavailable and the old child must not act on the new preview.
5. **Positive control:** increment through the authorized published counter
   and require the subscriber to observe the expected new value within a
   declared deadline. If the observer was disconnected, its silence is not
   evidence of isolation. Preserve any independently observed failure.

Run on Windows and in a real browser popup. Exercise a blocked popup separately.
Record caller results and observed state separately; do not use a fixed sleep
as proof of convergence.

### From visual authoring to executable scenarios

The proposed scenario editor should pair each operation with an observation:
open screen → active destination; select row → selected ID; submit → committed
fields; invoke action → accepted or rejected result; publish → peer revision.
Use the same scenario format in the workspace and headless runner. Mark a
real-window requirement unverified if a headless substitute cannot observe it.

For a **future** [Horizon signup](data-modeling.md), first agree on seat and
waitlist rules. Under a one-seat, no-waitlist rule, start two eligible members
at the same revision and release both join attempts together. Require exactly
one acceptance, one defined rejection, no duplicate active membership, no
overbooking and agreement among authorized observers. Test a normal join
separately: membership appears, available seats decrease by one, Join becomes
Leave and My Operations updates. Operations does not implement these writes today.

## Inspect the rendered GPUI application

Investigate GPUI's existing layout, focus, input and accessibility facilities
first. Browser DOM inspection alone cannot describe controls inside a canvas.
Expose a test-scoped semantic tree from the **rendered frame**, not a second
copy of the intended layout. Include surface and frame identity, stable element
ID, hierarchy, role, label, state, bounds, effective clip, visibility, focus,
enabled state, semantic action and a safe binding identifier where available.
Report unavailable observations explicitly.

Use the tree to locate a control, then exercise real pointer or keyboard input.
Compare hit testing, focus and resulting behavior with the visible target.
Calling an action directly cannot verify that an overlay is not intercepting
clicks. Compare platform accessibility output separately. Do not expose
credentials, private document text or unrestricted remote control through
inspection or exported reports.

### Visual and responsive regression

- **Pixels:** retain reference, actual image, difference heatmap and regional
  errors. Record font versions, renderer, scale and approved tolerances.
  A missing small icon can disappear in a good whole-frame average.
- **Geometry:** compare positions, padding, alignment, radii, baselines,
  overlap, clipping, overflow and reachable scroll extents. Distinguish an
  intentional crop from a hidden action.
- **Semantics:** check labels, enabled states, focus order, target bounds and
  action outcomes. A visual-only Operations button must not acquire a write.
- **Widths:** start with 320×568, 375×812, 430×932, 768×1024, 1024×768,
  1366×768, 1920×1080, 2560×1440 and 3840×2160. Sweep intermediate widths
  and test each boundary at minus one, exactly and plus one. Repeat at
  supported display scales, with long labels and empty, loading and error states.

For [Horizon](horizon-os.md#header-and-responsive-layout), measure page widths
around 800, 1140 and 1920 px, but **available content width** around Home's
735 and 1120 px and the header's 1220 and 1728 px. Keep the 1920×1178
Operations frame comparison separate from ordinary viewport checks.

## Challenge both the application and the tests

Generate valid and invalid inputs around boundaries. Save the random seed
and reduce failing cases to small reproducible fixtures. Useful properties:

- Journal formatting survives serialization, edits preserve valid ranges,
  and saving a draft never changes the public snapshot.
- Layout destinations resolve, reorder preserves identity, skins cannot
  grant authority and recovery controls remain available.
- Migration preserves IDs, relationships, unchanged fields, numeric values
  and access scope. A rejected update leaves the previous state usable.

In isolated test builds, vary a comparison, omit a copied field or suppress
a simulated update. Confirm that the relevant check detects the defect.
Investigate surviving mutations: some represent missing coverage, others
are behaviorally equivalent. Never publish a mutated build. Keep confirmed
defects as regression cases and have someone other than the generator review
critical expectations and changed references.

## Failure laboratory

Run against synthetic data and isolated services. Record baseline state,
fault trigger, affected clients, duration, recovery signal, deadline and
final invariants. Establish a fault-free comparison first.

| Fault | Observe |
| --- | --- |
| Disconnect during save, latency, bandwidth limits or slow subscriber | Working copy, unknown outcomes, duplicate prevention, convergence and resource growth |
| Client or server restart | Documented persistence guarantees, identity recovery and subscription readiness |
| Expired session or revoked role | Denied operations and no further unauthorized projection updates |
| Missing asset, malformed layout or incompatible module | Explicit error or supported fallback, retained valid state and usable recovery route |
| Interrupted publication, migration or update | Exact active version, data integrity, recovery and unsaved-work protection |

Example **planned run**, not a measurement: 12 synthetic editors, 150 ms
round-trip latency and 10 Mbps downstream per session. Disconnect editor 7
for 15 seconds during a save. Compare its working copy, identity and final
revision with authorized peers after replay. Record where network shaping
was applied and which save outcome was known. Compare performance only
across equivalent workloads, with sample counts, percentiles and failures.

## Workspace, reports and publication

The proposed **Lab → Verification** workspace should select a target,
artifact and hosts; explain affected consumers and required checks; run
scenarios; and group results by requirement. Drill down to the inspector,
visual differences, permissions, stored state, fault timeline, performance
history and redacted evidence. Let authors reproduce a failure and save it
as a regression case. A missing module is a visible gap, not a hidden screen.

Use **verified**, **failed**, **unverified** and **not applicable** per
requirement and target. Preserve skipped, ignored, interrupted, stale and
unavailable reasons. A runner crash is not a passing test. A flaky rerun
does not erase an earlier failure. Require a reason for exclusions. Never
turn the fraction of green tests into a percentage of application correctness.

```text
Illustrative report only — not a CrabTime run
Target: Studio candidate A / Windows and Chromium / isolated database
Requirements: 47 identified; 41 verified, 2 failed, 3 unverified, 1 not applicable
Failures: selection after remote deletion; focus after closing preview
Unknowns: screen reader behavior; interrupted update; 24-hour memory stability
Decision: hold publication; inspect both failures and resolve required gaps
```

### Select evidence by risk

| Change | Proposed required coverage |
| --- | --- |
| Documentation | Links, references and factual consistency |
| Theme or component | Contrast, supported states, input and visual regressions across consumers |
| Navigation or runtime | Reachability, history, focus, old layouts, preview isolation and recovery |
| Reducer or identity policy | Validation, role matrix, concurrent callers, peer observations and independent review for sensitive access changes |
| Migration | Existing-data comparison, compatibility, permissions, rejected upgrade and recovery rehearsal |
| Updater | Artifact verification, interrupted installation and unsaved-work protection |

Trace a changed dependency to affected screens and hosts. Explain why checks
were selected or omitted. If impact is unknown, widen coverage or report the
gap. Block on required failures or missing required evidence. Keep approval
outside editable layouts. Bind human approval to the exact reviewed artifact
and relevant configuration; reassess if either changes. Verification is not
itself deployment authorization.

After publication, compare runtime health with the baseline, retain the
decision record and contain regressions using the relevant recovery path.
Restoring a layout does not undo business records or a schema migration.

## Delivery sequence

| Phase | Acceptance check |
| --- | --- |
| 1. Verification contracts | Trace one requirement to a scenario, independent observation and decision, including a missing result. |
| 2. Unified runner | Run existing Rust, Python, database and browser workflows with structured outcomes and reproducible commands. |
| 3. GPUI inspection | Locate and exercise a rendered control on both hosts; detect a mismatch between declared and actual bounds. |
| 4. Visual regression | Detect a known clipping defect, identify the failing width and show the affected region. |
| 5. Behavioral automation | Execute the preview isolation scenario with a working independent observer and a failing control case. |
| 6. Data and concurrency | Reproduce a generated failure from its seed, minimize it and verify a real competing-write scenario. |
| 7. Failure laboratory | Replay a recorded interruption and distinguish recovery, failure and inconclusive evidence. |
| 8. Verification workspace | Author, run, inspect and reproduce a scenario without reading terminal output. |
| 9. Builder integration | Change one shared component and enumerate affected consumers, inherited checks and missing host coverage. |
| 10. Publication gates | Reject stale evidence, require review of the exact artifact and rehearse post-publication containment. |

**Open decisions:** scenario storage and versioning, supported GPUI inspection
hooks, baseline ownership, risk thresholds, resource budgets, evidence retention
and redaction, independent review roles and exception policy. Resolve these
against real workflows rather than treating the examples above as settled APIs.
