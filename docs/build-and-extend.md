# Build and extend CrabTime

Use [Run on Windows](../README.md#run-on-windows) for setup, [development principles](development-principles.md) for review criteria and the [Lab implementation map](lab-implementation.md) for gaps. This guide maps current source to checks, not to an installed release. Confirm pins and generated bindings before changing a contract.

## Build targets and configuration

Use PowerShell at the repo root. The [toolchain file](../rust-toolchain.toml) selects Rust `1.100.1`; the [workspace manifest](../Cargo.toml) pins GPUI and `gpui_platform` `0.3.0`, SpaceTimeDB Rust module and SDK `2.19.0`, and `wasm-bindgen` `0.2.130`. Use the matching standalone server, SpaceTimeDB CLI, and `wasm-bindgen` CLI. Do not upgrade one just to make an example from a different release compile.

| Deliverable | Cargo package / target | Artifact and runtime |
| --- | --- | --- |
| Windows client / loose Setup executable | `crabtime-desktop`, `x86_64-pc-windows-msvc` | `target/x86_64-pc-windows-msvc/release/crabtime-desktop.exe`. Win32, D3D11, DirectWrite. Use the Windows SDK, its `fxc.exe` for release shaders, and the MSVC linker. `--setup` or the `CrabTimeSetup.exe` filename selects the Setup UI. |
| Browser client | `crabtime-web`, `wasm32-unknown-unknown` | `crabtime_web.wasm` is the input to `wasm-bindgen --target web`. Serve the generated `crabtime.js` and `crabtime_bg.wasm` with `apps/web/index.html` over HTTP(S), including the font license. Stable single-threaded GPUI; WebGPU or WebGL2 required. No Node bundler. |
| Server module | `crabtime-server`, `wasm32-unknown-unknown` | `crabtime_server.wasm` goes to SpaceTimeDB's CLI/host, **not** through `wasm-bindgen`. The default build is the baseline schema. |
| Module bindings | `crabtime-module-bindings` | Checked-in Rust generated from the baseline server WASM. The same bindings are built for Windows and browser, with `spacetimedb-sdk/browser` enabled only for the latter. |
| Installer + release feed | [Staging scripts](../scripts/stage-release.ps1) | Separate release workflow: staged website, revisioned web assets, Setup, and signed MSIX where applicable. See [release instructions](releases.md). Building a desktop EXE neither signs nor installs it. |

Three distinct kinds of configuration matter:

- **Build-time client settings:** `CRABTIME_SPACETIME_URI` and `CRABTIME_DATABASE` are read with `option_env!` in [`crabtime-stdb-client`](../crates/stdb-client/src/lib.rs). Set them **before compiling each client**, not after launch. Defaults are `http://127.0.0.1:3100` and `crabtime-journal`. Packaged builds also use `CRABTIME_RELEASE_*` compile-time settings from the release script.
- **Server-side role configuration:** `CRABTIME_BLOG_ADMIN`, `CRABTIME_BLOG_EDITORS`, `CRABTIME_LAB_ADMIN`, and `CRABTIME_LAB_OPERATORS` are optional typed module environment fields in [`server/src/lib.rs`](../server/src/lib.rs). Their values are identities, not tokens. Use the role belonging to the feature being tested.
- **Credentials at runtime:** The desktop accepts `CRABTIME_ADMIN_TOKEN`; `--reader` bypasses the admin token and stored credential, and `--session-only` prevents saving a supplied one. Browser identity is scoped to the application origin and database endpoint/name. The schema publisher holds a separate disposable database-owner credential; it does not give that credential to the browser.

### Build-only checks

Run each command from the checkout. Stop on the first failure. No app launches or database writes are needed for these checks. Add `--offline` to Cargo commands if the locked graph is already available locally.

```powershell
cargo build --locked --release -p crabtime-desktop --target x86_64-pc-windows-msvc
cargo build --locked --release --target wasm32-unknown-unknown -p crabtime-server -p crabtime-web
wasm-bindgen --version
wasm-bindgen --target web --no-typescript --out-dir target/build-check-web --out-name crabtime `
    target/wasm32-unknown-unknown/release/crabtime_web.wasm
cargo test --locked --workspace
python -B -m unittest discover -s scripts -p test_schema_lab.py -v
```

`cargo test --workspace` on Windows is not the browser build. The browser code is target-gated and must be built explicitly for WASM. The four integration tests in [`dynamic_lab.rs`](../crates/stdb-client/tests/dynamic_lab.rs) are ignored by default because they require live disposable state. The Python suite tests validation, plan/apply behavior with a mocked build/publisher, and generated migration source. It does not run the whole schema publisher.

| Server build | Purpose | Keep separate |
| --- | --- | --- |
| No features | Journal, Lab, and empty native-source registry | Publish for baseline one-database demos; generate shared bindings from this build. |
| `equipment-v1` | Demo private `lab_equipment` with `u32` quantity | Seed and exercise only on a disposable instance. |
| `equipment-v2` | Destination schema with `u64` quantity, without the custom migration | Used to generate review bindings and prove the incompatible update is rejected. |
| `equipment-migration` | V2 plus a custom row-copy migration from the known V1 fingerprint | Use the [native handoff](native-lab.md#run-the-automated-handoff); it saves a distinct WASM for each phase. |
| `browser-schema` | Optional registry compiled with `CRABTIME_SCHEMA_RS` | [`build.rs`](../server/build.rs) emits an empty registry without an input file. The [browser publisher](browser-schema.md) supplies reviewed Rust and enables the separate editor page. A feature-only build does not prove generated modules or migrations work. |

Check each experimental feature **separately**, e.g. `cargo check --locked --release -p crabtime-server --target wasm32-unknown-unknown --no-default-features --features equipment-v1`. Do not replace this matrix with `--all-features`; the equipment flags represent different schema phases. Copy or stage WASM outputs separately before building the next feature; they share a filename.

## Where a feature belongs

| Surface | Current source contract | How to verify an extension |
| --- | --- | --- |
| App lifecycle | [Shell](../crates/ui/src/lib.rs) mounts retained Journal and [Lab](../crates/ui/src/lab.rs) views. [Session](../crates/ui/src/session.rs) owns SDK updates and dispatch, not feature state. Do not add a root `Board` or a connection per route. | Switch routes during a pending save, reconnect and check the retained working copy and restart gate. See [architecture](app-architecture.md). |
| Detached presentations | [Detached views](../crates/ui/src/lab/detached.rs) share the parent session. The [browser bridge](../apps/web/src/popups.rs) connects a separate document; Windows uses a second GPUI window. | Check independent selection, shared sample state, blocked popup, stale view invalidation and no preview writes. |
| Penpot-derived views | [Welcome](../crates/ui/src/lab/horizon_welcome.rs) binds the shared masthead; [Operations](../crates/ui/src/lab/horizon_operations.rs) provides the layer renderer. | Follow the [import and comparison procedure](penpot-to-gpui.md); test navigation and reflow separately from frame matching. |
| Journal, draft collaboration, and public reader | [`domain/blog.rs`](../crates/domain/src/blog.rs) defines persisted rich-text and patch shapes. [`server/blog.rs`](../server/src/blog.rs) checks editor access, applies `write_post`/`patch_draft`, and exposes private-draft projections and public snapshots. [`draft_feed.rs`](../crates/stdb-client/src/draft_feed.rs) assembles the watched draft. [`ui/blog`](../crates/ui/src/blog) coordinates saves and merge; [`studio`](../crates/studio/src) owns editing input and rendering. | Compare one-block patch vs. full save, competing changes, selection/IME, permission denied, reconnect, and draft privacy before publication. Follow [Journal](blog.md) and [Validation](validation.md). |
| V1 dynamic UI and V2 Builder/gallery | [`domain/lab.rs`](../crates/domain/src/lab.rs) defines versions, IDs, validation and actions. [`server/lab.rs`](../server/src/lab.rs) publishes one revision at a time and validates native bindings; rollback republishes old layout as a new revision, not old business state. [`ui/lab`](../crates/ui/src/lab) renders installed, gallery, and preview definitions. | Keep existing V1 and V2 definitions readable. Prove a new component behaves the same in gallery, preview, and Workspace on Windows and web. Preview must not enqueue a write. |
| Incident/inventory actions | [`server/workbench.rs`](../server/src/workbench.rs) uses caller role, current layout revision, node action, record ID and record revision. Approval changes request and stock atomically. [`stdb-client/lab.rs`](../crates/stdb-client/src/lab.rs) owns feed and write mapping. | Reject readers, stale layout/record IDs, and insufficient stock. Race two operators for one assignment and verify only one commits. See [workbench](ui-workbench.md). |
| Shared draft and agent CLI | [`domain/lab/shared.rs`](../crates/domain/src/lab/shared.rs) validates typed edits; [`server/shared_draft.rs`](../server/src/shared_draft.rs) scopes the singleton draft, invitation list, recent events, review, and publication. [`draft_agent.rs`](../crates/stdb-client/examples/draft_agent.rs) is a client with the same scoped caller permissions. | Independent edits survive, competing edits to the same value fail visibly, an uninvited reader sees no draft, and a new edit invalidates review. Verify the human can reject or publish the resulting revision. See [shared draft](agent-workbench.md). |
| Native sources and browser schema editor | [`server/native_lab.rs`](../server/src/native_lab.rs) keeps `lab_native_sources` and `lab_native_records` stable while private tables change. [`schema_lab_codegen.py`](../scripts/schema_lab_codegen.py) accepts a bounded field schema; [`schema_lab.py`](../scripts/schema_lab.py) compiles, stages one plan, reviews, and publishes the artifact to its own loopback instance. [`apps/web/schema.js`](../apps/web/schema.js) is separate from the GPUI canvas. | Add a source without rebuilding the existing client; preserve layout, rows and IDs through widening; test rejection of an unsupported migration on disposable data. See [native Lab](native-lab.md) and [browser schema](browser-schema.md). |
| BYOUI and Horizon OS | [`appearance.rs`](../crates/ui/src/lab/appearance.rs) loads local V1 skin data. [`horizon.rs`](../crates/ui/src/lab/horizon.rs) and [bundled assets](../assets/horizon-os/README.md) implement a separate responsive, local-state dashboard. | Changing the skin cannot change permissions, focus/activation semantics, selected record, or revision. Horizon OS signup is not a backend operation. See [BYOUI](byoui-lab.md) and [Horizon OS](horizon-os.md). |
| Updates and diagnostics | [`apps/desktop/src/updates.rs`](../apps/desktop/src/updates.rs), [`apps/web/src/lib.rs`](../apps/web/src/lib.rs), and [`crates/ui/src/updates.rs`](../crates/ui/src/updates.rs) split platform update behavior from UI. [`diagnostics.rs`](../apps/desktop/src/diagnostics.rs) handles local Windows breadcrumbs. | Keep update activation separate from publishing a module. Test unsaved-work or pending-save gating, isolation of the Dev lane, and redacted diagnostics with the dedicated [release](releases.md) and [diagnostic](diagnostics.md) flows. |

### Add a reducer, view, or data source

1. Decide whether this is a **baseline client contract** or an extension under an **existing native Lab contract**. Baseline table/view/reducer signatures may require new generated bindings. A native-source extension can reuse the approved catalog/row views and existing action dispatch, but only if its data fits the current types.
2. Keep representation and pure validation in `domain`; put authoritative role checks, revision checks, and serializable decisions in the Rust module. Preserve canonical schema names unless intentionally migrating them. Decide which identities can read the projection before subscribing to it.
3. For a baseline contract change, build the no-feature server WASM, then run the [pinned `generate` command](../README.md#publish-the-isolated-module-and-run-studio) against that file. Review the generated diff, then rebuild both clients. Do not generate baseline bindings from a browser-authored or Equipment build, and do not hand-edit generated Rust.
4. Register typed subscriptions once. Per-call `_then` tells the invoking session the outcome; peers learn from subscribed state. Keep one caller of `Client::next_update`, which advances one SDK message at a time before reading cache. Use readiness from the applied/replayed subscription, not the socket, and keep notifications distinct from command results.
5. Add a pure validation check if it catches a real change in behavior, and a disposable integration check for protocol/permissions. Only then exercise the feature in native and web hosts. For migrations, compare pre/post values and relationships, not just row counts; use the installed CLI's migration plan and keep `--delete-data=never`.

### Add a component or behavior

For published Lab UI, start with `Component`/`Action` in [`domain/lab.rs`](../crates/domain/src/lab.rs), then the shared renderer in [`ui/lab/render.rs`](../crates/ui/src/lab/render.rs), Builder properties in [`ui/lab/workbench.rs`](../crates/ui/src/lab/workbench.rs), and optional palette support in the shared draft. Add a stable ID, validated fields and limits, keyboard behavior, readable focus and a disabled/unsupported state. Preserve real selection, navigation and presentation in preview. Simulate supported sample actions locally; never submit preview mutations, even with live rows or an admin session. Test the [authority matrix](interaction-model.md) before enabling the published action. A local-only button does not need a reducer or protocol change.

Keep actions semantic and resolve them server-side against the current published node. Never let a skin, authoring document, or generated input supply executable logic. An app/window owns input and focus; server rows own committed state. Test at least one reordering with an existing selection, and do not treat canvas contrast as proof of accessibility. See [WCAG 2.2](https://www.w3.org/TR/WCAG22/) for web criteria and test actual platform semantics separately.

## What a green result proves

| Check | Evidence | Does not prove |
| --- | --- | --- |
| Locked native + WASM builds, JS glue generation | Binaries link for their intended targets and the bindgen versions agree. | That a web host serves the right assets/MIME or that a GPU/browser starts. |
| Unit tests plus Python schema tests | Pure rules, seeded fixtures, review/validation logic covered by their assertions. | SDK behavior, database migration/publication, or private projections over a real socket. |
| Isolated feature guides and integration tests | Actual client/server behavior for the exercised feature, identity, revision, and DB. | Production readiness, hosting choices, or benchmark results outside the tested workload. |
| Signed Dev/Setup walkthrough | Updates can be staged/approved and installed on the test host. | Module upgrade compatibility. Treat database publication as a separate change. |

## Primary references

- [GPUI v0.3.0 source](https://github.com/zed-industries/gpui/tree/v0.3.0), [Windows](https://gpui.rs/docs/platforms/windows/), [browser](https://gpui.rs/docs/platforms/web/), and [wasm-bindgen browser output](https://rustwasm.github.io/docs/wasm-bindgen/examples/without-a-bundler.html).
- [SpaceTimeDB Rust SDK v2.19.0 connection source](https://github.com/clockworklabs/SpacetimeDB/blob/v2.19.0/sdks/rust/src/db_connection.rs), [subscriptions](https://spacetimedb.com/docs/clients/subscriptions/), [module testing](https://spacetimedb.com/docs/how-to/unit-testing/), and [CLI reference](https://spacetimedb.com/docs/cli-reference).
- [SpaceTimeDB 2.19.0 release](https://spacetimedb.com/changelog/v2.19.0) for Rust-specific migrations and file storage. Generic migration pages can predate those features; the matching release and installed CLI are better evidence for this pin.
