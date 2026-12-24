# Compatibility notes

Reviewed December 18, 2026. This is the relevant upstream release history from the preceding year, not a list of unrelated changelog entries.

| When | First-party evidence | Consequence for CrabTime |
| --- | --- | --- |
| Feb 20 | [SpaceTimeDB 2.0 release](https://github.com/clockworklabs/SpacetimeDB/releases/tag/v2.0.1), [migration guide](https://spacetimedb.com/docs/upgrade/) | The Rust client uses the v2 WebSocket protocol, `with_database_name`, and per-call reducer `_then` callbacks. Peer writes are observed through subscribed rows, not global reducer events. Confirmed reads are the server default; the POC does not opt out for benchmarks. |
| Feb 26 | [GPUI web backend merged in Zed](https://github.com/zed-industries/zed/pull/50228) | Browser support first appeared in the Zed source tree. Examples for the old desktop-only crates or internal `gpui_web` layout are not the 0.3 public API. |
| Mar 24 | [SpaceTimeDB 2.1 release](https://github.com/clockworklabs/SpacetimeDB/releases/tag/v2.1.0), [December Rust/WASM recap](https://advent.spacetimedb.com/day/13/) | The Rust client SDK now supports browser WASM with the `browser` feature. The same generated Rust bindings work on both targets. |
| Sep–Nov | [SpaceTimeDB 2.10.2](https://spacetimedb.com/changelog/v2.10.2), [2.16.3](https://spacetimedb.com/changelog/v2.16.3) | 2.10.2 notes reconnect groundwork; 2.16.3 fixes missed Rust SDK disconnect callbacks on transport loss during a queued call. Neither is the baseline for this POC's Rust reconnect API. |
| Nov 27 | [Rust 1.100.1](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/) | Stable MSVC and `wasm32-unknown-unknown` builds use this exact toolchain. GPUI does not promise an MSRV. |
| Dec 9 | [GPUI standalone announcement](https://zed.dev/blog/gpui-own-repository), [GPUI v0.3.0 source](https://github.com/zed-industries/gpui/tree/v0.3.0), [versioning](https://gpui.rs/docs/reference/versioning/) | Pin `gpui` and `gpui_platform` to the same pre-1.0 release. Use its published Windows and browser backends rather than depending on the Zed monorepo. |
| Dec 10 | [SpaceTimeDB 2.18.0 release](https://spacetimedb.com/changelog/v2.18.0), [tagged Rust SDK source](https://github.com/clockworklabs/SpacetimeDB/blob/v2.18.0/sdks/rust/src/db_connection.rs) | `with_automatic_reconnect()` is opt-in on the Rust builder. The SDK retries established-session transport losses with backoff and replays subscriptions. The disconnect/error/reconnect callbacks and repeatable subscription `on_applied` matter here; the initial `on_connect` remains `FnOnce` in this pin. |
| Dec 17 | [SpaceTimeDB 2.19.0 release](https://github.com/clockworklabs/SpacetimeDB/releases/tag/v2.19.0) | This is the current CLI, module, and SDK pin. Regenerate bindings together. Snapshot V1 is the server default; the journal does not need the new file storage or custom migrations to upgrade. |

See also the current [GPUI Windows guide](https://gpui.rs/docs/platforms/windows/), [GPUI web guide](https://gpui.rs/docs/platforms/web/), [SpaceTimeDB Rust reference](https://spacetimedb.com/docs/clients/rust/) and [authentication guide](https://spacetimedb.com/docs/core-concepts/authentication/). Where prose or a different SDK's examples omit the 2.18 Rust reconnect or browser APIs, the tagged Rust source and generated bindings are the authority.

## What differs by target

For layout presentations, distinguish one browser canvas **per document**
from one app session. A [detached browser view](app-architecture.md#layouts-presentations-and-authority)
uses a same-origin popup document; Windows opens a native window. Both reuse
the parent session. The [Horizon fonts and artwork](../assets/horizon-os/README.md)
are bundled in addition to the base UI fonts below.

- **Windows:** `gpui_platform::application()` selects Win32, Direct3D 11, and DirectWrite. The release build needs the SDK's `fxc.exe`; set `GPUI_FXC_PATH` if auto-discovery fails. The native SDK's synchronous `build()` is run off the window thread.
- **Browser:** `gpui_platform::single_threaded_web()` and disabled `gpui_platform` default features avoid nightly, workers, `SharedArrayBuffer`, and COOP/COEP headers. GPUI owns one canvas; it tries WebGPU, then WebGL2. The web text system starts without fonts, so the [WASM entry point](../apps/web/src/lib.rs) registers four bundled IBM Plex Sans faces (regular, semibold, and both italics) before opening the window. Keep the accompanying OFL notice when distributing.
- **WASM tooling:** The GPUI web crate needs `wasm-bindgen` at least 0.2.120. An initial 0.2.114 pin could not resolve. `wasm-bindgen` 0.2.130 and `web-sys` 0.3.107 build together; the CLI must match the crate. Serve `.wasm` as `application/wasm` over HTTP, not `file://`.
- **SDK transport:** Only the WASM target enables `spacetimedb-sdk/browser`, where `build()` is async. Both clients use one async SDK message driver. Subscription callbacks signal cache changes; the UI reads a snapshot after the SDK returns from processing the message. The in-process counter on the screen is never incremented optimistically.
- **Browser startup ordering:** One early run drew the canvas and the server accepted the socket, but the UI remained `Connecting`. The browser transport (`tokio-tungstenite-wasm` 0.6.1) registers the message listener after awaiting `open`. Running the browser `build()` on `wasm_bindgen_futures::spawn_local` lets that continuation run as a browser microtask instead of waiting for a GPUI task.
- **CLI/version selection:** The Windows launcher can resolve a different installed version (or an npm shim). The pinned executable avoids that. The standalone binary needs explicit JWT key paths when using a fresh custom data directory with no existing key configuration. The commands build the server through Cargo first and reuse that WASM for both code generation and publish.

## Session behavior and limits

The first browser connection requests a server-issued token. Rust stores it in `localStorage`, scoped to the web origin and to the database endpoint/name. The [2.18 browser SDK](https://github.com/clockworklabs/SpacetimeDB/blob/v2.18.0/sdks/rust/src/websocket.rs) exchanges that bearer via HTTP for a [60-second WebSocket token](https://github.com/clockworklabs/SpacetimeDB/blob/v2.18.0/crates/client-api/src/routes/identity.rs); the long-lived bearer is not passed as a WebSocket query parameter.

**Keep the original bearer.** In the pinned SDK the connect callback on a returning browser session can contain the short-lived token, not the credential supplied by the app. An early smoke run saved that callback token and got HTTP `401` after its expiry. The app now saves only the first server-issued bearer and lets the SDK's reconnect token provider reuse it when the transport credential expires or is rejected. This also follows the [official server-issued token guidance](https://spacetimedb.com/docs/core-concepts/authentication/#server-issued-tokens-and-reconnects).

Loopback HTTP is for development. A remote deployment needs HTTPS/WSS, an origin policy permitting the token exchange, and real authentication and authorization. Do not log WebSocket URLs containing tokens. The desktop saves only a confirmed editor credential in Windows Credential Manager, scoped to the endpoint and database.

Automatic reconnect starts **after** an initial authenticated connection. A failed first connection or a rejected stored identity requires reopening the client after correcting the issue. For an intentionally reset test server with new signing keys, remove only CrabTime's storage entry `crabtime:v1:http://127.0.0.1:3000/crabtime-test` for the test app origin and reload. That creates a different identity. Do not copy or paste the token. During replay, old rows stay visible as stale data and writes are disabled; in-flight writes with an unknown result are not retried by the app.

The subscription caches all notes and published posts. The lab shows the newest 25 notes; archive search runs over the browser's subscribed posts. The public site is a GPUI canvas, not semantic HTML: article URLs work using hash navigation, but do not provide server-rendered pages for search engines. Production hardening, cross-browser/device and assistive technology coverage, external identity-provider login and large-data performance are out of scope.
