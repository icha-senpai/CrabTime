# Validation

For the local layout verifier, reusable scenarios and proposed publication
criteria, see the [verification roadmap](verification.md).

## Community FAQ checks

The [technical FAQ](faq.md) summarizes this run against `eb293af` plus
the FAQ test changes. Windows x64 MSVC, Rust 1.100.1, SpaceTimeDB 2.19.0,
GPUI 0.3.0, Node 24.24.0, headless Chromium 159. Tests used disposable
in-memory loopback servers, not the shared Journal. No client was installed.

```powershell
cargo fmt --all --check
cargo test --locked --offline --release --workspace --quiet
.\scripts\test-app-modules.ps1
.\scripts\test-native-lab.ps1 -Port 49517
```

The offline flag assumes a warm Cargo cache. Run the two PowerShell scripts
sequentially; they build different server features to the same output path.
The workspace suite passed 123 tests, skipping eight database tests. The scripts
ran and passed five Lab cases plus the native equipment migration. The browser
access probe runs the seventh (revoked SDK writer); the hive runs the eighth.
The migration test first refuses incompatible publication, then
widens `quantity` with a migration and checks retained values.

### What the contention test measures

[`module_contention_and_snapshot_growth`](../crates/stdb-client/tests/dynamic_lab.rs)
uses the authored Inventory template, not the built-in incident claim.
Admin and operator connections submit the same last-unit request at revision
1 before waiting for either acknowledgement. One succeeds; the other receives
a stale-revision rejection. A new operator connection checks stock and the
trace. An old request cannot apply twice. This exercises a common starting
revision, not simultaneous execution inside the server or a lost response.

At each size the test creates two more SDK connections with the same
operator identity, drains their initial snapshots, changes one stock field,
then compares both decoded states and `ModuleSnapshot.changed_bytes`. Names
contain 64 ASCII `x` characters. The row IDs come from revisions, not row
counts. The trace grows to 32 entries, so the first two sizes are not a
constant-overhead comparison. Reproduce by looking for `inventory rows=`
in the script output.

| Rows | Module revision after issue | Previous replacement body | New changed bodies |
| ---: | ---: | ---: | ---: |
| 2 | 4 | 515 | 340 |
| 32 | 35 | 5,769 | 427 |
| 128 | 133 | 16,538 | 437 |
| 256 | 262 | 30,874 | 437 |

At 32 rows a different, untouched record now accepts the prior base once;
repeating the same request is stale. At 256, another Create
failed and a fresh observer still saw 256 rows. Separate [domain tests](../crates/domain/src/lab/runtime/templates.rs)
exercise the byte cap before the row cap, excessive depth and instruction
count, and arithmetic overflow after an earlier assignment. The failed
operation leaves the original encoded state, including its trace, unchanged.

These are UTF-8 bytes per observer, not socket measurements. The old column
counts only the new snapshot, reproduced by re-encoding the resulting state.
The new one includes **both** deleted and inserted JSON bodies: the changed
record, revision and transition(s). The test requires under 1 KiB for each
of these specific edits, not for arbitrary field sizes. The [view](../server/src/modules.rs)
keeps unchanged rows stable. The [SDK feed](../crates/stdb-client/src/modules.rs)
processes deletes before inserts within a message, shares untouched modules
and rebuilds from the SDK cache on replay. Layout publication changes every
part's layout revision. The private indexed table feeds a filtered query;
workflow validation still visits the full target module. This is not a
constant CPU cost guarantee.

### 100-user hive

[Per-user measurements](hive-traffic.csv) · [Workload](../crates/stdb-client/tests/hive/mod.rs) · [Relay](../scripts/probe-workbench.mjs)

One Windows host, two disposable runs, same seeded inventory and generated
documents. First run: the previous parts feed backed by serialized whole
modules, eager subscriptions and strict module-wide guards. Second: private
indexed parts, query-backed delivery, first-use subscriptions and independent
row guards. The before build was the uncommitted pre-change working tree,
not `eb293af` or Dev 12. A third run seeded 32 records using that server,
upgraded in place without deleting data and passed the same workload.

100 distinct identities connect in order for attribution. All stay connected
for four mixed bursts; writes are enqueued before waiting for replies. A
separate verifier joins at the end. This is the real Rust SDK and reducers,
not 100 interactive windows or an internet throughput benchmark. The relay
counts opaque TCP payload including upgrade and WebSocket framing, excluding
IP/TCP headers, setup HTTP requests, the verifier and web downloads. No
identities, credentials or frame bodies are recorded. CSV slots pair roles,
not identities across runs. Tx/Rx are from the client's point of view.

| 25 users each | Needed by the task | Mean Rx before → after (bytes) | Reduction |
| --- | --- | ---: | ---: |
| Studio | Draft headers, watched blocks, peer names/cursors and publication status, not a second copy of every public article | 182,071 → 130,346 | 28.4% |
| Readers | Published content, not Sandbox events or Lab state | 59,586 → 38,351 | 35.6% |
| Sandbox | 100 notes and 100 increments, not article bodies | 59,759 → 19,516 | 67.3% |
| Inventory | Active layout and operator data, not articles or Sandbox events | 125,662 → 68,599 | 45.4% |
| All 100, total | Same verified final business state | 10,676,960 → 6,420,320 | 39.9% |

Total Tx was 834,514 → 781,691 bytes. Workload wall time including final
verification but excluding initial connections was 3,439 → 2,828 ms. These
are observations from single runs, not statistical speedup claims.
As a control, a repeat using **only the new server** received 10,670,091
bytes with eager subscriptions versus 6,424,074 on demand. Both had zero
stale rejections. Most of the receive savings therefore come from changing
what clients subscribe to, not from the change in retry count.

- Each editor published four 25-paragraph articles. Each reader verified
  one publication per burst. All editors then opened each of the same five
  articles, sent presence and patched distinct paragraphs from r1. All 25
  checked the exact merged body at r26 before republication; every reader
  verified each republication. This tests 125 disjoint changes, not same-word
  automatic merging. Publication remains separate from private draft editing.
- Each operator issued against its own stock row from the shared base.
  Stale rejections fell from 96 to zero for 100 successful issues. The old
  run explicitly retried only known stale rejections, never unknown outcomes.
  Final stock was 995 on each of 25 targets at module r132. The verifier
  also checked 100 publications, 100 notes and counter 100.
- This is **not** a mathematically minimal payload. First-use feeds remain
  mounted for replay and background work. A user who browses every surface
  can still accumulate all feeds. The [operational pass](operational-readiness.md)
  subsequently gated editor feed setup on server-confirmed access. Readers still receive all public bodies;
  the Sandbox receives more than the visible 25 notes. Next compare article
  metadata plus selected bodies, scoped presence and bounded recent notes.
  Measure server CPU separately before removing whole-module validation.

From PowerShell 7 with the browser probe prerequisites below (no browser or
web build needed for `hive`):

```powershell
cargo build --locked --offline --release -p crabtime-server --target wasm32-unknown-unknown
$server = 'target/wasm32-unknown-unknown/release/crabtime_server.wasm'
$out = "target/hive-$([guid]::NewGuid().ToString('N'))"
node scripts/probe-workbench.mjs - $server $out hive
```

Use a new output directory for each run. Set `CRABTIME_PROBE_EAGER=1` only
in a fresh test process to compare eager subscriptions on the current server
(not the historical concurrency rule). Append a compatible pre-partition
server WASM path after `hive` to test importing old state before the swarm.

### GPUI build and visual evidence

Both `crabtime-desktop` (`x86_64-pc-windows-msvc`) and `crabtime-web`
(`wasm32-unknown-unknown`) built with `cargo build --locked --offline --release`
and the corresponding `-p` and `--target`. The web build targeted
`crabtime-faq-test` on `http://127.0.0.1:49523`. The [capture runner](../scripts/capture-verification.mjs)
blocks external connections, so the UI check doesn't need a running database.
After `wasm-bindgen --target web --no-typescript --out-name crabtime`:

| Asset | Raw bytes | Offline gzip bytes |
| --- | ---: | ---: |
| Previous `crabtime_bg.wasm` | 28,114,477 | 8,063,946 |
| With parts and tracing, before optimization | 28,196,315 | 8,073,290 |
| Same build, after Binaryen 131 `-Oz` | 19,241,604 | 7,338,189 |
| With Workbench access, CJK and on-demand feeds, optimized from 28,297,468 | 19,314,466 | 7,361,604 |
| Current `crabtime.js` | 178,520 | 26,202 |

Gzip used Python `gzip.compress(data, compresslevel=9, mtime=0)` separately
on each file. This is not a measurement of what the development HTTP server
delivers. The [seven Horizon captures](../scripts/visual-suite.json) reported
zero changed pixels above tolerance against the local Dev 12 reference
(`visual-release-205c51cc42a8435f898783398548fafc/captures`). This is a
local artifact, not a shipped baseline. Follow the [comparison procedure](verification.md#automated-screenshot-comparisons)
with a reviewed reference. The optimized binary passed Node validation and
was used in the browser runs. This did not stage or sign a release.

### Browser probes

Run from the root in a fresh PowerShell 7 process. Use the pinned CLI and
bindgen, Node 24, Binaryen 131 and the same Chrome for Testing executable as
the visual suite. Use a new output directory each time. The [runner](../scripts/probe-workbench.mjs)
owns loopback ports 49523–49524, temporary profiles and a fresh in-memory
server for each mode. No installer, shared identity or live service is needed.

```powershell
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$env:CRABTIME_DATABASE = 'crabtime-faq-test'
$env:CRABTIME_SPACETIME_URI = 'http://127.0.0.1:49523'
$run = "target/probe-$([guid]::NewGuid().ToString('N'))"
$release = 'target/wasm32-unknown-unknown/release'
cargo build --locked --offline --release -p crabtime-web --target wasm32-unknown-unknown
cargo build --locked --offline --release -p crabtime-server --target wasm32-unknown-unknown
target/after-dark-tools/bin/wasm-bindgen.exe --target web --no-typescript --out-name crabtime --out-dir "$run/web" "$release/crabtime_web.wasm"
Copy-Item apps/web/index.html "$run/web"
.\scripts\optimize-web.ps1 -Web "$run/web"
foreach ($mode in 'fanout','latency','access','ui') {
    node scripts/probe-workbench.mjs "$run/web" "$release/crabtime_server.wasm" "$run/$mode" $mode
    if ($LASTEXITCODE) { throw "$mode failed" }
}
```

**Fan-out.** The fan-out and latency tables below record the earlier parts
feed before first-use subscriptions and storage partitioning; rerunning on
current builds can change setup costs. Each module has 32 records, 64-byte repeated names, three-digit
stock, and 32 transitions. Each observer has a different operator identity.
The relay counts both directions after HTTP upgrade, including WebSocket
framing and other app subscriptions, excluding web assets, HTTP authentication,
the separate HTTP writer and TCP/IP overhead. The SDK requested Brotli;
small frames need not be compressed. No frame contents or headers are saved.
`results.json` includes each connection's `[sent, received]` bytes. Totals:

| Modules | Peers | Cold Tx / Rx | One issue Tx / Rx | Socket replay Tx / Rx | Server CPU ms |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 841 / 2,754 | 0 / 645 | 744 / 2,486 | 46.875 |
| 1 | 4 | 3,364 / 11,121 | 0 / 2,580 | 2,976 / 10,015 | 46.875 |
| 1 | 12 | 10,092 / 33,481 | 0 / 7,740 | 8,928 / 29,963 | 218.750 |
| 8 | 1 | 841 / 9,644 | 0 / 645 | 744 / 9,532 | 46.875 |
| 8 | 4 | 3,364 / 38,613 | 0 / 2,580 | 2,976 / 38,262 | 31.250 |
| 8 | 12 | 10,092 / 116,018 | 0 / 7,740 | 8,928 / 115,032 | 140.625 |

One run, not a capacity estimate. Peak server working set was 166,862,848
bytes throughout (process lifetime high-water mark, including startup). CPU
is process time across all three phases per case, including idle background
work and quantized by Windows; don't infer scaling from single samples.

Per connection, Tx was 841 / 0 / 744 and update Rx was 645 in every case.
Cold and replay Rx varied; these are the individual counts in peer order:

| Modules × peers | Cold Rx | Replay Rx |
| --- | --- | --- |
| 1 × 1 | 2754 | 2486 |
| 1 × 4 | 2820, 2767, 2767, 2767 | 2503, 2504, 2504, 2504 |
| 1 × 12 | 2828, 2839, 2839, 2839, 2767, 2767, 2767, 2767, 2767, 2767, 2767, 2767 | 2506, 2515, 2515, 2515, 2489, 2489, 2489, 2489, 2489, 2489, 2489, 2489 |
| 8 × 1 | 9644 | 9532 |
| 8 × 4 | 9658, 9645, 9700, 9610 | 9593, 9565, 9596, 9508 |
| 8 × 12 | 9660, 9664, 9706, 9647, 9711, 9664, 9648, 9617, 9666, 9710, 9637, 9688 | 9574, 9569, 9606, 9520, 9616, 9605, 9590, 9544, 9526, 9600, 9634, 9648 |

**Latency.** Two browser processes on one machine, 20 sequential Issue
confirmations per condition. Each caller attempt ID joins dispatch and ack;
the sole writer's expected revision + 1 joins the peer subscription and
first visible-card GPUI paint callback. This correlation is specific to the
single-writer test, not a distributed transaction ID. All intervals start
at dispatch and use `performance.timeOrigin + performance.now()` in ms.
They exclude opening the form, user confirmation time and physical display
scanout. The relay delays each direction, not the HTTP setup.

| Added one-way delay | Ack median / p95 | Peer update median / p95 | Peer paint median / p95 |
| ---: | ---: | ---: | ---: |
| 0 ms | 7.0 / 7.3 | 7.2 / 7.5 | 12.8 / 13.0 |
| 75 ms | 158.2 / 160.4 | 158.3 / 160.6 | 165.5 / 166.0 |

Nearest-rank p95. No rejected timed calls or missing revision paints.
Peer animation-frame gaps over 33.34 ms: 0/916 and 0/1,153 (max 7.1 and
7.2 ms). This detects long callback gaps, not hardware dropped frames.
Two earlier browser launches timed out before connecting. The runner now
waits for the initial Chrome target and checks probe injection; latency and
UI reruns completed. Startup failures are not latency samples.

**Lost response.** After 40 confirmed issues, the relay suppressed replies
to attempt 41. The peer painted r73 before the caller socket was cut. The
caller reported unknown, reconnected and observed r73. A fresh operator
observed r73 too. Replaying the original r72 request was stale, and no r74
appeared during the observation window. Check the current record and Monitor
before deciding whether to submit a new intent. The revision guard is not a
durable idempotency key.

**Revocation.** With an unsaved name and Save confirmation visible, a second
session of the same identity held an actual linked popup. Removing that
operator with `publish --env-only` cleared both private views, the form and
confirmation. The popup bridge changed `can_operate` from true to false;
neither scene contained the synthetic module row. A direct HTTP reducer call
and [Rust SDK write](../crates/stdb-client/tests/dynamic_lab.rs) were rejected.
Automatic replay and a new connection returned no parts. A remaining operator
advanced r32 to r33 without delivering that change to the revoked sessions.
Unsaved private forms are discarded on loss of access or connection. This
does not test cross-organization isolation, which does not exist yet.

**Host checks.** Chrome 159 headless on Windows x64, synthetic data, CDP
input and virtual displays. Screen captures are for human review, not proof
of assistive technology support.

| Check | Observation |
| --- | --- |
| Keyboard | Previously Tab skipped Stock. Now activating Open focuses Name, Tab edits Stock, Shift+Tab returns to Name, Escape from Save confirmation restores the field. Ctrl+K, `settings`, Enter opened preferences. |
| IME | Previously Japanese characters painted as boxes. With GPUI `EmojiAndCjk` fallback, `日本 中文 한글 café 🦀` rendered and copied exactly after CDP composition. Requires browser fonts; not a hardware IME test. |
| Accessibility | Previously no AX buttons. Chrome exposed 49 buttons and three textboxes on the fixture including named Name and Stock values. The probe activated Open and Save through the semantic bridge, checked the confirmation live region and verified removal on revocation. These controls delegate to the GPUI editor; they are not a second editable document. This does not cover every Journal control or verify Narrator/NVDA speech. |
| Scale | Emulated 2× at 1280×820 previously yielded a 1280×820 canvas; now 2560×1640. Resizing to 1× retained navigation. Not physical per-monitor DPI validation. |
| Popup / display | Blocking `window.open` showed a warning. Retry opened a real popup. Removing the virtual second display now moved it from x=1980 to x=24 rather than stranding it. Browser recovery requires a single remaining display and permission to move a script-opened window. Windows checks completely offscreen detached windows separately; physical hot-unplug was not exercised. |
| Renderer | With `navigator.gpu` hidden before startup, the active context was WebGL2 and the form, palette and popup scenarios ran. This tests adapter absence, not mid-session GPU loss. |

Windows x64 release check: launched `--reader --session-only` with a temporary
`LOCALAPPDATA` and used Windows UI Automation's Invoke pattern on Lab →
Workbench → Inventory → Confirm → Run application → New record. The Name
and Stock edit controls exposed Value patterns, Name held focus and Stock
reported `0`. In a separate run, Open window created a native layout detail;
moving that process's detail window to (20000, 20000) caused recovery to
(32, 32) within 1.8 s without resizing. This simulates an orphaned window,
not unplugging a real monitor. No global display configuration was changed.

The optimized follow-up web build also passed all six fan-out cases
(645 bytes per observer per issue), access revocation, lost response and
the two latency conditions. Median / p95 dispatch-to-peer-paint was
12.7 / 13.1 ms locally and 165.3 / 165.6 ms with 75 ms added each way.

## Next community tests

These are **open scenarios**, not results. Use synthetic content and fresh
identities. Record the commit, endpoint type, client versions, workload,
sample count and missing observations alongside each result.

| Question | Experiment | Evidence required before making the claim |
| --- | --- | --- |
| Is the demo reproducible across hosts? | Build `Spend` from a blank project on Windows, publish to an open browser, reject an overdraw, update and roll back while a separate Studio draft is dirty. | Capture both clients, server state and the draft before/after. A simulation or two SDK clients alone do not pass this test. |
| Does the UI work with assistive technology and physical displays? | Repeat the host checks on Windows with Narrator/NVDA, a real IME and removable mixed-DPI displays. | Record actual announcements, focus order, glyph fidelity and window recovery. |

## Extended verifier and publication gates

Windows MSVC working tree based on `95bb062`, Chrome 159, Node 24.24.0 and
SpaceTimeDB 2.19.0. Browser, desktop and server release builds succeeded.
The locked release workspace suite passed 106 tests, with four ignored by
default. Two of those ran separately on fresh disposable databases:
`dynamic_lab_revision_and_permissions` (including direct publication of an
orphaned screen, rejected before revision 1) and
`shared_draft_permissions_merge_review_and_publish`. Three Python schema
tests passed with a mocked compiler/publisher, including replacement of the
original compiled file after review.

- In Chromium, an empty shared draft failed the contract at revision 1.
  Adding a notice produced one painted component and no failures at
  revision 2. A separate browser popup reported a 720 × 470 viewport and
  local bounds for the counter and action.
- Studio reported seven editor regions and rejected the empty post's
  publishable-content check. In preview the filled test post reported six
  regions and no failures. Its title and body were absent from intercepted
  report JSON. A clipped body remained unverified.
- Horizon Home reported seven painted regions and reflowed Operations four.
  The [visual suite](verification.md#automated-screenshot-comparisons) matched
  all seven repeat captures exactly. Substituting Home for Operations at
  1384 × 899 changed 791,270 pixels above threshold. The WebOnly staging
  script accepted a matching test baseline on a new isolated channel. With
  an incorrect and incomplete reference set it refused revision 2, left no
  revision 2 directory and preserved the previous feed hash.
- Source analysis of `verification/probe.rs` and `operations-layers.json`
  identified both client entry points. An unindexed path produced a nonzero exit.

These are repeatability checks, not approval of the visual design. This run
did not exercise Windows UI interaction, signed installation, production
activation or the other two ignored database tests.

## Layout verifier recheck

Working tree based on `95bb062`, Windows MSVC, pinned toolchain. Desktop,
browser and server release builds succeeded. `cargo test --locked --offline
--release --workspace --quiet` passed 99 tests with four live tests ignored.
Seven verifier cases include missing collections, changed native capabilities,
cyclic dependencies, mismatched filters, stale events and invalid paint.

In headless Chrome 159 at 1384 × 899 with a disposable SpaceTimeDB server,
a reader inspected a published V1 counter with a disabled Increment control.
The Components example reported matching filters and nine painted nodes. A
blank Builder draft failed layout validation. For the Presentation test,
browser automation intercepted the clipboard JSON and used the reported
centers of nodes 1 and 7 to click Page and Increment. The sample moved from
4 to 5, both screen plans were reused and the unmounted screen remained
unverified. Separate SQL reads of `dynamic_lab_counter` before and after
showed 0 both times. This run did not test OS clipboard delivery, native
window interaction or an authorized writer's server-side isolation.

The counter/notes measurements below are historical, from before the blog editor was added. For the current workflows see [CrabTime Journal](blog.md) and [Build and extend CrabTime](build-and-extend.md).

## Layout and Horizon regression checks

**Checklist, not a new test report.** Use the [isolated workbench](ui-workbench.md#run-on-a-fresh-local-database).
Record source revision and local changes, host/build, viewport and scale,
role, observed revision, expected versus actual result and any skipped cases.
Do not attach tokens, private articles or unredacted traces.

| Exercise | Pass condition |
| --- | --- |
| [Presentation test](ui-workbench.md#try-one-destination-five-ways), Windows and browser | All five modes reach the same destination. Overrides win only on their target. Removing one restores inheritance. Blocking the popup reports failure, not fallback. |
| Sample versus live | Child and parent see a sample increment, an independent subscriber does not. Live rows allow inspection but no mutations. Confirm a published reader cannot write either. |
| Window lifetime | Navigate and select separately in the child. Switch preview data, replace a draft or publish a replacement revision; old child intents cannot affect the replacement. Closing a child does not drop the parent session. |
| Ownership and outage | Follow the [Studio and Lab walkthrough](app-architecture.md#regression-walkthrough). Verify retained edits, sample behavior during an outage, same-identity recovery and no automatic replay of uncertain writes. |
| Navigation and rollback | Reorder screens, change home, toggle tabs and move a tool first. Check an observer, publish a second revision and restore the previous layout. All tools remain available; committed record changes survive. |
| Header consistency | Visit all seven destinations. At fixed width only the active marker changes, not label positions. Test notices, settings and Members on the full header. At 799/800 px check rail/menu transitions, outside dismissal and return Home. |
| Native frame and reflow | Compare Operations at 1920 and 1919 px and sidebar behavior at 1140/1139. Test Home at 1120/1119 and 735/734 **available** pixels and the [masthead thresholds](horizon-os.md#header-and-responsive-layout). Check cropping, clipping, wrapping, scrolling and footer reachability. |
| Action boundaries | Home Join/Leave changes local count and dossier only. Operations calendar, filters and signup cause no state change or database request. |

**Recorded native comparison:** the [Operations capture](horizon-os.md#native-penpot-operations-import)
reported a mean absolute difference of 4.29/255 per RGB channel in Chromium
at 1:1. This is neither a pass threshold nor a Home, Windows or interaction
result. The earlier SVG comparison below used a different reference.

## App ownership and presentations

- Windows and browser release builds passed. `cargo test --locked --offline --release --workspace --quiet` passed 86 tests, with four database integration tests ignored. `cargo fmt --all --check` and `git diff --check` passed.
- On a disposable SpaceTimeDB instance, the Windows app retained unsaved Studio edits while switching to Lab and using a second native window during a proxy outage. After reconnecting under the same identity, Studio saved the edits. Chrome opened an actual popup and displayed the shared preview counter; its increment did not affect the database counter. The browser also exercised the page, expandable panel, drawer, modal, and a simulated blocked popup.
- The ownership refactor preserved the earlier SVG-based Operations capture pixel-for-pixel. That was a regression comparison of the previous implementation; see [Horizon OS](horizon-os.md) for the native GPUI import and its comparison against Penpot.

## Build and Lab recheck

December 21, 2026, checkout `8ed93d7`, Windows MSVC and the pinned toolchain:

- Locked offline release builds completed for Windows desktop, browser WASM, and baseline module WASM. `wasm-bindgen` 0.2.130 emitted the browser JS and WASM files. Separate WASM checks passed for `equipment-v1`, `equipment-v2`, `equipment-migration`, and `browser-schema` (empty registry without generated input).
- `cargo test --locked --offline --workspace` passed 82 Rust tests. The four tests that require a database stayed ignored in that run. The Python schema suite passed three tests; it checks validation, the review/apply boundary with mocked build/publish, and the generated widening migration.
- All four ignored Lab tests passed separately on disposable, loopback-only SpaceTimeDB 2.19.0 databases: Dynamic Lab revisions and permissions, workbench conflicts and rollback, scoped shared-draft review/publication, and the native Equipment handoff. The Equipment run checked rejection of the incompatible update without a migration, preserved all fields across the custom widening, and verified native SDK reconnect without rebuilding the clients. See the [feature map](build-and-extend.md#where-a-feature-belongs) for the launchers and walkthroughs.
- This recheck did not open the GUI or browser, run the browser schema publishing UI, sign an installer, or publish to the existing journal. Runtime and benchmark results farther down describe earlier, separate runs.

## GPUI journal recheck

- The Windows and WASM release builds used the existing `crabtime-journal` database. The browser assets were generated with `wasm-bindgen` 0.2.130. No module publication or schema migration was needed.
- The Windows app reached **Live** with the existing editor credential and opened Studio. Visible Chrome for Testing 159.0.8154.107 rendered the public journal with WebGPU. Archive search narrowed the live list; article navigation, Back/Forward, article URL reload, and a 390-pixel-wide article layout were checked.
- `cargo test --locked --release --workspace` and `cargo fmt --all --check` passed. For a complete save-and-publish cycle, use the [isolated journal smoke test](blog.md#smoke-test) rather than writing test posts to the shared journal.

## Long-form Studio recheck

- In an isolated SpaceTimeDB instance, saved a 140-block, 175,902-byte document with 1,155 characters per block and a 359-character title. The private save did not reach the public feed; explicitly publishing preserved the formatting.
- An isolated Windows Studio rendered text alongside an attached PNG. The left/right and width controls moved it to the right and changed it from 40% to 45%. A second authorized Studio session on the same saved draft showed a peer cursor; an anonymous reader received no cursor rows and could not query the private cursor table.
- The browser WASM reader rendered a published PNG beside its paragraph, an inline link, and nested numbering from the isolated instance. The shared `crabtime-journal` database was not republished or used for these writes.

## Original counter and notes POC

Test date: December 16, 2026. Windows 11 Home build 26300, x64 MSVC, Intel i7-14700KF, NVIDIA GeForce RTX 5080. Browser validation used a visible Chrome for Testing 159.0.8154.107 window, an isolated profile with sync and extensions disabled, and a 936 × 724 CSS-pixel viewport at DPR 1. SpaceTimeDB standalone 2.18.0 and the static site were both on loopback.

## Repeat the smoke test

1. Follow [the disposable journal setup](../README.md#start-an-isolated-journal), including `--trace` and `?trace=1`, then open **Lab → Sandbox**. A fresh database should show counter `0`, zero notes, and distinct identities in the two independent clients.
2. Click **+1 Increment** and send a unique note from Windows. Verify that both clients render the new count and note. Repeat from the browser. You can confirm the author and text in the database using `spacetime sql` without exposing any credentials.
3. [Simulate a connection loss](#reconnect-without-restarting-the-database) without restarting the in-memory database. Expect `Reconnecting` → `Syncing` → `Live` with no page refresh or app restart. Confirm that the rows and client identities match their values before the outage and that a fresh write is delivered to the peer.
4. In a fresh browser profile, check that CrabTime obtains an identity and reports `Browser session saved`. Reload, then close and reopen the same profile at the same origin. Confirm the full trace identity is unchanged. Leave the authenticated tab open for more than 60 seconds, repeat the outage, then reload again. This distinguishes a persistent bearer from the one-minute transport token. A successful `POST /v1/identity/websocket-token` on a returning session can be inspected in the DevTools Network panel; do not copy its request headers or the WebSocket query string.
5. For memory and latency, keep both clients live with a small, fixed notes set. Read the Windows process working set/private bytes and `crabtimeWasmBytes()` in the browser console. Trigger one increment at a time and capture `write_ms` on the calling client. For browser heap use Chromium's `Runtime.getHeapUsage` after garbage collection or a DevTools memory recording.

```powershell
# Use the disposable server and the pinned $cli from the README.
& $cli sql crabtime-test "SELECT * FROM counter" --server http://127.0.0.1:3000 --anonymous
& $cli sql crabtime-test "SELECT id, author, text FROM notes" --server http://127.0.0.1:3000 --anonymous
& $cli call crabtime-test add_note '"   "' --server http://127.0.0.1:3000 --anonymous --yes
Get-Process crabtime-desktop | Select-Object Id, WorkingSet64, PrivateMemorySize64
Get-ChildItem target/crabtime-test-web | Select-Object Name, Length
cargo test --locked --release --workspace
cargo fmt --all --check
```

### Reconnect without restarting the database

Keep the in-memory test server running. Before building the clients, start the loopback proxy in another terminal with Node.js:

```powershell
node scripts/test-db-proxy.cjs 3001 3000
```

Use `CRABTIME_SPACETIME_URI=http://127.0.0.1:3001` in **both** client builds. Publish to `crabtime-test` on the actual test server at port `3000`; SQL and reducer calls from the CLI can still use that port during the outage. Once both clients are live, stop **only the proxy** with Ctrl+C. Wait about three seconds, then run the same proxy command again. Both clients should reconnect to the still-running database. When finished, stop the proxy and press Enter in the test-server terminal to discard the test database.

### Verify persistence across a server restart

Only this check needs disk-backed storage. Start `.\scripts\run-test-db.ps1 -RestartCheck` instead of the default launcher, publish the test database once, and write a note or draft. In the test-server terminal, type `R` and press Enter. The launcher stops that process, waits three seconds, then restarts it with the same temporary data directory and keys. Verify that the clients reconnect and the saved data is still there **without republishing**. Press Enter when done to stop the server and delete the directory, even if the test failed.

## Results

| Check | Observed |
| --- | --- |
| Module and bindings | Release WASM compiled and published. SQL showed the initialized singleton `(id=0, value=0)`. Regenerating the seven Rust binding files produced byte-identical copies. Directly calling `add_note` with whitespace was rejected (`A note cannot be empty`). |
| Windows GPUI | Release build ran in a native `CrabTime` window. The UI received the initial snapshot and subsequent rows. |
| Browser GPUI | Release build and `wasm-bindgen` output loaded from the static server with MIME type `application/wasm`. Chrome selected WebGPU and rendered GPUI's canvas without cross-origin isolation. |
| Both write directions | The run began with counter `431` and 10 existing notes. Each client incremented 20 times and observed the peer's writes. Each also submitted a note, yielding rows `#11` (Chrome) and `#12` (Windows), visible to both and confirmed by SQL. Windows inputs were sent to the app window; Chrome inputs used DevTools Protocol (CDP). |
| Disconnection and replay | An approximately three-second standalone server outage produced retries on both clients. Both reached `Syncing` and `Live` again without reopening, with unchanged identities and restored rows. A subsequent Chrome increment reached the Windows view. |
| Browser auth and persistence | A fresh profile bootstrapped a server-issued identity. After the first authenticated reload, the stored bearer still had no expiry and the SDK's WebSocket-token exchange returned HTTP `200`. The same identity survived waiting 65 seconds, automatic reconnect, a hard reload and a full Chrome restart. No external OIDC provider was tested. |
| Rust checks | `cargo test --locked --release --workspace` passed, including the shared note validation unit test. The WASM release build and live smoke test, not the host test binary for `crabtime-web`, exercised the browser target. |

The reported run did not cover WebGL2 fallback, other browser engines, ARM64 Windows, mobile/IME input, long network partitions or production TLS/OIDC.

## Measurements

The figures below are local observations, not a throughput or end-to-end paint benchmark. Release builds used the normal Cargo release profile and `wasm-bindgen --target web --no-typescript`, with no `wasm-opt` step. The Python server sent uncompressed files. The gzip and Brotli columns show **estimated transfer sizes** computed per file using Node's `zlib.gzipSync` at level 9 and `zlib.brotliCompressSync` with defaults, not sizes sent by that server.

| Browser startup assets | Raw bytes | Gzip bytes | Brotli bytes |
| --- | ---: | ---: | ---: |
| `crabtime_bg.wasm` (includes fonts) | 15,638,533 | 4,686,764 | 2,957,541 |
| `crabtime.js` | 171,629 | 24,240 | 20,624 |
| `index.html` | 1,145 | 655 | 455 |
| **Total** | **15,811,307** | **4,711,659** | **2,978,620** |

The accompanying font license is distributed but not fetched on page startup. The Windows executable was 14,713,856 bytes (excluding debug symbols), and the SpaceTimeDB module WASM was 180,652 bytes. Neither is part of the browser payload.

| Client | Memory after 20 increments | Write p50 | Write p95 | Max |
| --- | --- | ---: | ---: | ---: |
| Windows x64 | 63.04 MiB working set; 69.37 MiB private bytes | 1.12 ms | 1.43 ms | 1.55 ms |
| Visible Chrome, WebGPU | 6.50 MiB Wasm linear memory; 1.62 MiB V8 heap used after GC | 6.25 ms | 9.20 ms | 9.20 ms |

Each latency series consisted of 20 increment actions at roughly 150–170 ms spacing, with both clients subscribed to the same 10 notes. The median is the middle pair's mean; p95 uses nearest rank.

`write_ms` measures elapsed time from the GPUI handler initiating the reducer to the SDK processing its successful response. The SDK has applied the transaction to its cache at that point. It is **not** an input-to-paint or peer-propagation measurement. Browser memory separates Wasm linear-memory capacity from V8 heap usage; neither captures the total renderer, browser, or GPU footprint, so the browser figures are not directly comparable to the Windows process working set.
