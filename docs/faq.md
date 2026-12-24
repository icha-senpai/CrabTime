# CrabTime FAQ for SpaceTimeDB and GPUI developers

**CrabTime is a collaborative Journal and an experimental application builder.**
The interesting test is whether someone can add a field and a business rule
in Workbench, publish them and use them from an already-open client without
changing Rust. That works **within the capabilities of the installed runtime**.
It does not turn arbitrary Rust into a hot update.

This FAQ describes the source tree, including application modules added after
Dev 12. See [the test record](validation.md#community-faq-checks) for the
environment, commands and limits of the measurements.

## What should I try first?

Open **Lab → Workspace → Workbench → Task manager** on a current build.
Use **Data** to add a Number called `Points`. In **Logic**, add an Update
flow named `Spend` and choose **If available, consume 1** for Points.
Run the application, create a task with one point and try spending it twice.
The second spend should explain why it cannot proceed.

This is a simulation, not a permissions test. The [walkthrough](application-modules.md)
also explains why leaving a general Save flow editable can defeat the business
rule. For the server-side version, run the disposable tests below.

## SpaceTimeDB

### What runs in the database, and what runs in the client?

The GPUI client renders screens and owns focus, selection, editing and
preview state. The server stores the active definition and records, resolves
the published workflow, checks the caller and commits changes. The clients
observe subscribed views. A successful reducer response is not proof that
another user has seen the change.

| Change | What must be updated? |
| --- | --- |
| Move a panel in a personal profile | Only that device. |
| Publish a supported screen, module, expression or application skin | The application definition. Compatible subscribed clients can use the new revision. |
| Add a field to an authored module | The definition and retained module state. The server backfills defaults when installing the revision. |
| Widen a physical SpaceTimeDB column | A compiled server module and reviewed migration. The [native handoff](native-lab.md) keeps a stable client projection. |
| Introduce a new expression operator or GPUI control | New supporting code. Upgrade affected clients and server before using it. |

Sources: [publication](../server/src/lab.rs), [module reducer and view](../server/src/modules.rs),
[SDK feeds](../crates/stdb-client/src/lab.rs) and [client releases](releases.md).

### Why interpret workflows instead of generating a reducer for each button?

The [same Rust interpreter](../crates/domain/src/lab/runtime.rs) can explain
an operation in simulation and run it inside the authoritative reducer.
The caller sends a workflow name, target, revisions and typed input, not a
program to execute. Only the installed definition supplies the steps.
This avoids recompiling for every supported rule. The trade-off is a small
language and the cost of validating, decoding and rewriting state.

Programs have assignments, conditions, rejection and typed expressions.
There are no loops, external calls or arbitrary host commands. Validation
limits depth to 12 and budgets 256 syntax nodes across a module's flows.
These are structural bounds, not measured CPU or memory guarantees.
For comparison, the [built-in inventory approval](../server/src/workbench.rs)
can update a request and stock together. The authored Inventory starter
operates on one record; it cannot yet express that full transaction.

### What if two clients take the last item?

We submitted two `Issue unit` calls against the same revision before waiting
for either reply. **One committed and one was rejected as stale.** A fresh
connection saw zero stock and exactly one successful issue in the trace.
Repeating the old call was stale; trying again at the current revision was
refused as out of stock.

Independent row updates can now proceed from a recent shared base when
the complete intervening trace proves the target untouched. Parent links,
history gaps and non-Update flows require the current revision. This is
not automatic merging or an exactly-once delivery guarantee.

### Have you tried 100 users together?

Yes, as [100 simultaneous SDK sessions](validation.md#100-user-hive), not
100 rendered desktops. Twenty-five editors published 100 articles, then
each edited a separate paragraph of the same five articles. Every editor
checked all 25 contributions before republication. Readers, Sandbox users
and inventory operators shared the same server. First-use subscriptions
and guarded independent updates reduced total received TCP payload from
10,676,960 to 6,420,320 bytes in the paired run. This isn't a capacity limit.

### How much data moves when only one field changes?

Current clients subscribe to [individual parts](../crates/stdb-client/src/modules.rs).
At 256 records the Inventory test processed **437 bytes** of deleted and
inserted JSON bodies instead of a **30,874-byte** replacement snapshot.
That is a comparison of decoded data, not a network compression ratio.

In a separate 32-row browser test the one-row change cost **645 WebSocket
bytes per observer**, or 7,740 for 12 observers, with either one or eight
modules. Opening and reconnecting still transfer the full subscribed state.
The server writes only changed pieces and exposes a filtered query, but
still loads the target module to validate the transaction.
[Measurements and limitations](validation.md#browser-probes) include
the cost of opening, reconnecting and waiting for peer paint.
The 257th small record was rejected. Larger values can hit the 256 KiB
serialized state cap earlier. This implementation targets small shared tools.

The [Journal's 12-editor result](../README.md#tested-with-12-collaborators)
used a different workload and block-level updates. It is not a capacity
claim for Workbench, module records or collaborative canvas editing.

### Can a reader bypass a disabled button or inspect private records?

The server doesn't rely on the button. In the SDK tests, a reader received
no module snapshots and a direct workflow request was refused. An operator
could issue stock but could not run the admin-only stocking or release flows.
An application condition that hides a button is **not** authorization.

Removing a live operator cleared a dirty form and its open confirmation.
The linked layout lost operator permission as well. Unsaved private edits
are discarded, not cached for later restoration. Revocation cannot erase
information someone previously copied.

There are important limits. Published definitions, including literals and
defaults, are public. Lab operators share access to mounted module records.
Team copies preserve an approved version; they do not hide working edits
from other operators. Storage is keyed by database and module key, not by
organization or local project slot. Reusing a key can reconnect existing
records. Don't use this as a multi-tenant security boundary.

### Does rollback undo user data? What happens offline?

Rollback installs an earlier definition as a new revision. It does not
restore inventory. Tests preserved stock through rollback and an additive
schema change, then rejected a rollback that would drop a populated field.
The [browser schema publisher](browser-schema.md) is a separate loopback
experiment, not a general production migration service.

The SDK can reconnect and restore subscriptions. The app does not blindly
replay a write whose outcome is unknown. We withheld a caller's response
until a second browser saw the commit, then cut the connection. The caller
reported an unknown outcome; both replay and a fresh observer saw revision
73, not 74. Reopen the current record, check its values and Monitor's
recent transitions, and do not retry a confirmed effect. If the trace has
rolled over or the cause is ambiguous, reconcile with the operator first.
There is no general offline write queue. Previous
[outage tests](validation.md#app-ownership-and-presentations) covered Studio
and linked windows, not every point in a module transaction.

## Zed and GPUI

### Is it actually GPUI in the browser? Did you fork Zed?

Yes to GPUI, no to a Zed fork. [Cargo.toml](../Cargo.toml) pins the published
`gpui` and `gpui_platform` crates at 0.3.0. The [web entry point](../apps/web/src/lib.rs)
starts single-threaded GPUI on a canvas, registers fonts and bridges browser
services. The [desktop entry point](../apps/desktop/src/main.rs) starts
native GPUI. The [UI](../crates/ui/src/), [editor](../crates/studio/src/)
and [Rust SDK client](../crates/stdb-client/src/) are shared. The web build
still needs HTML, JavaScript glue and WASM. There isn't a second DOM editor.

The browser backend tries WebGPU then WebGL2. Chromium ran the Workbench
on WebGL2 with WebGPU unavailable. Japanese, Chinese and Korean text rendered
and copied back correctly. The browser exposes Workbench buttons, labelled
field values and a live status region. We do not claim screen-reader parity. See
[target differences](compatibility.md#what-differs-by-target).

### How do dynamic controls, rich text and extra windows work?

- The [renderer](../crates/ui/src/lab/render.rs) maps a known set of typed
  nodes to GPUI elements. Module fields generate forms. Adding a definition
  is different from loading native code or generating a standalone executable.
- Studio separates the [document buffer](../crates/studio/src/buffer.rs),
  [paragraph shaping](../crates/studio/src/flow.rs) and
  [field interaction](../crates/studio/src/field.rs). Authoring and reading
  share layout machinery. Embedding a Document field does not import the
  Journal's entire collaboration, media or publication policy.
- A floating panel stays in its window. A detached view opens a native
  window or a [same-origin browser popup](../apps/web/src/popups.rs).
  The [parent](../crates/ui/src/lab/detached.rs) retains the session and
  checks intents. A linked view is not ownership transfer of a dirty editor.
  The [dock tree](../crates/domain/src/lab/dock.rs) is reusable source, not
  a separately supported GUI library.

### What do the visual checks prove? How big is the browser build?

Seven Chromium captures of Horizon Home and Operations matched the local
Dev 12 reference under the comparator's tolerance. The suite exercises
widths on both sides of two breakpoints. It doesn't compare Windows against
Chrome, measure FPS, or cover every Workbench panel. Separate observation
tests distinguish missing, clipped and wrongly enabled controls.

The optimized test build produced a **19,314,466-byte WASM**
and **178,520-byte JS** file. Optimization is opt-in for release staging
(`-WasmOpt wasm-opt`, Binaryen 131). Offline gzip estimates and instructions
are in the [test record](validation.md#community-faq-checks). File size is
not startup latency, browser memory or a promise of server compression.

## Project scope

### Is Workbench built with itself? Can AI publish changes?

Only panel geometry currently makes the round trip from an authored app
back to Design, with explicit confirmation and a recovery checkpoint. The
editor and trusted controls remain Rust code. A [shared-draft collaborator](agent-workbench.md)
can propose scoped edits, not promote itself to publisher. AI assistance in
developing this repository is separate from permissions in a running app.

### How can I reproduce this or help?

Use the [Windows prerequisites](../README.md#run-on-windows) and a disposable
database. Run `cargo test --locked --release --workspace`, then
`.\scripts\test-app-modules.ps1` and `.\scripts\test-native-lab.ps1` separately
in PowerShell 7. The default Cargo run skips the live database tests.
Never post credentials, WebSocket URLs, private documents or raw database files.

The most useful feedback is a reproducible counterexample: what revision,
host and role did you use, what action did you try, what did the caller
observe, and what did a second client observe? See the
[open test scenarios](validation.md#next-community-tests) and
[platform backlog](platform-todo.md). The code is [MIT licensed](../LICENSE.md).
