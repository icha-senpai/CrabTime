# Validation

For the local layout verifier, reusable scenarios and proposed publication
criteria, see the [verification roadmap](verification.md).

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
