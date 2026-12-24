# 🦀 CrabTime

CrabTime is both a **collaborative writing studio and publishing journal** you can use today and an **experimental Lab** for building apps that can change while people are using them.

**The vision: build and customize CrabTime from inside CrabTime.** You and invited agents should be able to create lasting features in the app you use every day—from screens, navigation, and appearance to native SpaceTimeDB tables and workflows. Eventually, you should be able to customize the Builder itself, with a recovery path that stays available if an edit breaks it.

The journal is the working reference app. Write in the same private draft with other editors, preview it as a reader will see it, and publish when it’s ready. The Windows and WebAssembly clients share the **same Rust editor, GPUI interface, and SpaceTimeDB client**; the browser shell isn’t a separate editor.

**Today, self-editing is experimental.** You can publish a layout into an open client or [create a real SpaceTimeDB table from the browser](#try-native-schema-in-the-browser), but the schema demo runs on a disposable database and doesn’t change your journal.

The [long-term goal](docs/project-vision.md) is to reuse both individual components and whole features. A Horizon card should fit another workflow, and the same Studio should eventually power an organization-private Horizon 2 Databank. Neither is an installable Builder package today. [CrabStack](https://github.com/icha-senpai/CrabStack) is the intended home for the parts that prove reusable.

**Coming from SpaceTimeDB or Zed?** The [technical FAQ](docs/faq.md) covers
what runs where, the last-item race, subscription sizes, GPUI on the web
and what we haven't proved yet.

For the project's evolution and comparisons with earlier authoring tools, see
[Platform history](docs/platform-history.md). For outstanding work, code
locations and acceptance checks, see the [Platform TODO](docs/platform-todo.md).

## What you can do in the journal

- **Write and lay out full articles.** Use headings, lists, quotes, code blocks, links, custom text and highlight colors, an outline, and find and replace. Drag and resize embedded images and let text wrap around them.
- **Edit together without taking turns.** Click **New post** to open the editor and create a shared private draft. Other editors can open it from Library as soon as it’s created. See who’s there and where they’re typing. Studio autosaves and syncs changed blocks without resending unchanged images. Review overlaps in the same draft, and reconnect without blindly retrying an unconfirmed save.
- **Keep drafts separate from publication.** Library distinguishes private drafts, published posts, and unpublished revisions. Only **Publish now** changes what readers see; saving a revision leaves the live article in place.
- **Run and update it like an installed app.** CrabTime Dev pairs a signed Windows MSIX with versioned web builds on the same update feed. Windows asks before installing an update. Local crash diagnostics help explain what went wrong without uploading drafts or logs.

## Tested with 12 collaborators

On an isolated 48-block draft with two embedded images, 12 browser editors saved all **504 tagged inputs in order**, with no rejected saves in the trials. At **150 ms of simulated round-trip latency** and **10 Mbps downstream per session**, one burst from each of 12 editors took a median of **0.84 s** for everyone to report the final revision. That’s a local benchmark, not a capacity limit or a guarantee for live networks.

In a separate six-browser test on a draft of the same size, switching from full-draft updates to changed blocks cut the traffic for a one-block text edit from **2.56 MB to about 11 KB total**. The first open still loads the complete draft, and reconnecting restores the current revision.

## Lab roadmap

**Working today:**

- **CrabTime Workbench.** Open **Lab → Workspace → Workbench** to design with docked tools, inspect bindings, verify a draft or publish an application with its own panels, conditions and skin. [Walkthrough and implementation status](docs/workbench-guide.md).
- **Live layouts.** Compose multiple screens, try navigation and real popups or windows without committing preview writes, then publish to open clients. Restoring an earlier layout doesn’t roll back business records. Start with the [V2 workbench](docs/ui-workbench.md) or the [V1 counter example](docs/dynamic-lab.md).
- **Horizon OS.** Explore two [Penpot-derived GPUI pages](docs/horizon-os.md) with shared navigation and responsive layouts. Home signup is local; Operations business controls are visual examples.
- **Native schema in the browser.** Define a SpaceTimeDB table, review the generated Rust, and apply the module update without leaving the browser. The open Builder discovers the new data source and its **Use one unit** action. We verified that widening a field from `u32` to `u64` preserved the existing row and published layout, and that the same browser session could use a quantity above `u32::MAX` afterward.
- **Shared human–agent drafts.** A person and a coding agent can edit the same private draft through SpaceTimeDB. CrabTime attributes changes, rejects conflicting edits to the same field, and reserves publication for the Lab admin. See the [shared-draft demo](docs/agent-workbench.md).
- **Bring Your Own UI.** Two clients can use different local skins on the same workflow without changing what its controls do or what either client can access. See the [Horizon skin demo](docs/byoui-lab.md).

**Still on the roadmap:** a collaborative canvas, local prediction for eligible actions, and systematic failure testing. See the [Lab roadmap](docs/CrabTime_Experimental_Lab_Roadmap_v0.1.md) and [BYOUI design spec](docs/CrabStack_BYOUI_Design_Specification_v0.1.md) for the broader plans.

### Try native schema in the browser

On Windows, with the [pinned tools below](#run-on-windows), Python 3.10+, and `wasm-bindgen-cli` 0.2.130 on `PATH`, run this from the repository root:

```powershell
python -B scripts/schema_lab.py
```

Open the printed URL, go to **Lab → Builder → Native schema**, and unlock the editor with the code printed in your terminal. **Build review** compiles the proposed update without deploying it. **Apply reviewed module** deploys it through the local publisher, which keeps the database-owner credential out of the browser. Add rows, then bind them in your open Builder and publish the layout separately. During a widening migration, SpaceTimeDB briefly disconnects clients; they reconnect without a page reload or client rebuild.

The publisher starts its own **disposable, loopback-only** database and never touches your journal. It supports structured table creation and `u32` → `u64` widening, not arbitrary Rust, destructive schema edits, or production deployment. See the [browser schema walkthrough](docs/browser-schema.md) for the full demo.

## Guides

**[Documentation index](docs/README.md)** · [Development principles](docs/development-principles.md) · [Interaction model](docs/interaction-model.md) · [Penpot import](docs/penpot-to-gpui.md) · [Data modeling](docs/data-modeling.md)

- [Build targets and feature implementation](docs/build-and-extend.md)
- [App ownership and interactive layout presentations](docs/app-architecture.md)
- [CrabTime Workbench design](docs/workbench-design.md) · [Ten-phase implementation roadmap](docs/workbench-roadmap.md) · [Current Lab guide](docs/ui-workbench.md)
- [Portable modules roadmap: Studio to Horizon 2 Databank](docs/portable-modules.md)
- [Component library and themes roadmap: Horizon OS](docs/component-library.md)
- [Inspect layouts, Studio and Horizon](docs/verification.md#verify-a-layout) · [Source analysis](docs/verification.md#source-dependency-analysis) · [Screenshot comparisons](docs/verification.md#automated-screenshot-comparisons) · [Publication gates](docs/verification.md#enforced-publication-gates)
- [Lab implementation map and remaining roadmap](docs/lab-implementation.md)
- [Studio, publishing, and editor permissions](docs/blog.md)
- [Signed Dev releases, CrabTime Setup, and updates](docs/releases.md)
- [Local Windows crash diagnostics](docs/diagnostics.md)
- [Compatibility and upstream changes](docs/compatibility.md)
- [Validation and measurements](docs/validation.md), including the original counter and notes demo under **Lab → Sandbox**
- [Horizon OS](docs/horizon-os.md), a native recreation of the portal dashboard under **Lab → Horizon OS**

## License and contributing

CrabTime is open source under the [MIT License](LICENSE.md). Individuals and companies are welcome to use, modify, and redistribute it, including commercially, under the license terms. Third-party materials keep their own licenses, including the bundled [IBM Plex Sans fonts](assets/fonts/license.txt).

If CrabTime helps you and you make an improvement others could use, please consider [opening a pull request upstream](https://github.com/icha-senpai/CrabTime/pulls) so we can review it for inclusion. A short note on what you changed, why, and how you tested it helps. **Contributing back is welcome, not required.**

## Run on Windows

Use PowerShell at the repository root. Install [Rust via rustup](https://rustup.rs/), the [MSVC Desktop development with C++ workload and Windows SDK](https://gpui.rs/docs/platforms/windows/), and [SpaceTimeDB](https://spacetimedb.com/install). The repository selects Rust **1.100.1** and `wasm32-unknown-unknown`. The release pins are **GPUI 0.3.0**, **SpaceTimeDB 2.19.0** (module, SDK, CLI and standalone server) and **wasm-bindgen 0.2.130** (crate and CLI). `Cargo.lock` pins the transitive dependencies.

### Resume an existing journal

Both clients default to `crabtime-journal` on `http://127.0.0.1:3100`. If the server is already running, use it as-is. If it’s stopped, restart it with the **existing data directory** (`target/crabtime-db` if that’s where you stored it) and its original JWT keys. Don’t publish a new database to resume an existing journal.

Use the [installed Dev app](docs/releases.md#develop-with-the-installed-app), or run Windows Studio from source with your saved editor credential:

```powershell
$env:CRABTIME_DATABASE = 'crabtime-journal'
$env:CRABTIME_SPACETIME_URI = 'http://127.0.0.1:3100'
cargo run --locked -p crabtime-desktop --release --target x86_64-pc-windows-msvc -- --trace
```

Use the same database name and endpoint in **both** client builds. The regular local web feed is served on port `8080`. If you’re updating an older journal, follow the [in-place module upgrade](docs/blog.md#upgrading-an-existing-journal) with data deletion disabled, then update both clients to get the latest collaboration and formatting features.

### Start an isolated journal

Use a separate database, data directory, and web port to test writing and publishing without touching your existing journal. Set these build-time overrides in each terminal used to build or run either client:

```powershell
$env:CRABTIME_SPACETIME_URI = 'http://127.0.0.1:3000'
$env:CRABTIME_DATABASE = 'crabtime-test'
```

Install the pinned server via `spacetime version install 2.19.0` if needed. The following uses the official Windows install location and avoids switching the global CLI version or selecting an npm `spacetime` shim on `PATH`. Adjust the directory if your installer used a custom root.

```powershell
.\scripts\run-test-db.ps1
```

Wait for **Test server ready**, then leave that terminal open while you test. When you’re done (even if the test failed), press Enter there. The launcher stops the in-memory server and deletes the temporary directory it created for keys, logs, and cached programs. It refuses to reuse an occupied port and does not touch `crabtime-journal` or any existing data directory. If port `3000` is taken, pass `-Port` with a free port and use that same endpoint in the steps below.

Keep the database in memory for ordinary tests, including [connection-loss tests](docs/validation.md#reconnect-without-restarting-the-database). Use `.\scripts\run-test-db.ps1 -RestartCheck` only to [test persistence across a server restart](docs/validation.md#verify-persistence-across-a-server-restart).

### Publish the isolated module and run Studio

In a second terminal with the overrides above, provision one local admin identity, publish the disposable database, and launch the desktop client with that identity’s token.

```powershell
$cli = "$env:LOCALAPPDATA\SpacetimeDB\bin\2.19.0\spacetimedb-cli.exe"
cargo build --locked -p crabtime-server --release --target wasm32-unknown-unknown
$module = "target/wasm32-unknown-unknown/release/crabtime_server.wasm"
$admin = Invoke-RestMethod -Method Post "$env:CRABTIME_SPACETIME_URI/v1/identity"
$env:CRABTIME_BLOG_ADMIN = $admin.identity
$env:CRABTIME_ADMIN_TOKEN = $admin.token
& $cli publish $env:CRABTIME_DATABASE --bin-path $module --server $env:CRABTIME_SPACETIME_URI `
    --anonymous --no-config --delete-data=never --yes=skip-login
cargo run --locked -p crabtime-desktop --release --target x86_64-pc-windows-msvc -- --trace --session-only
```

Check that the window or tab title says `crabtime-test` before making test edits. `--session-only` keeps the test token out of Windows Credential Manager. Never put the token in source, an HTML file, or a URL. Reserve `publish --anonymous` for disposable databases; use a recoverable owner login for journals you plan to keep.

Rust bindings are checked in. After a schema or reducer change, rebuild the module and regenerate them with the same CLI version:

```powershell
& $cli generate --lang rust --bin-path $module --out-dir crates/module-bindings/src/generated --yes
```

### Build and serve the isolated browser client

In another terminal, install the matching `wasm-bindgen-cli` or use its [0.2.130 release binary](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.130). Python is only a local static file server; no Node build is required.

```powershell
cargo install wasm-bindgen-cli --version 0.2.130 --locked
wasm-bindgen --version
cargo build --locked -p crabtime-web --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir target/crabtime-test-web --out-name crabtime `
    target/wasm32-unknown-unknown/release/crabtime_web.wasm
Copy-Item apps/web/index.html,assets/fonts/license.txt target/crabtime-test-web
python -m http.server 8081 --bind 127.0.0.1 --directory target/crabtime-test-web
```

Open [http://127.0.0.1:8081/?trace=1](http://127.0.0.1:8081/?trace=1) in a browser with WebGPU or WebGL2 and wait for **Live**. To smoke-test publishing, click **New post** in Windows Studio and write an article. Verify that the shared draft appears in **Library** but not the browser reader’s **Archive**. Then choose **Preview → Publish now** and confirm it appears without a reload. Browser Studio is available to configured editor identities; there is no browser admin login screen. Trace mode reports connection state, identity, and counts, not credentials or content.

## Code layout

| Path | Responsibility |
| --- | --- |
| [`server`](server) | SpaceTimeDB module: editor-only drafts, block saves and subscriptions, published snapshots, and Lab reducers |
| [`crates/domain`](crates/domain) | Shared rich-text document model, content validation and lab rules |
| [`crates/module-bindings`](crates/module-bindings) | CLI-generated schema, reducer and query bindings used by both clients |
| [`crates/stdb-client`](crates/stdb-client) | Shared SDK connection, typed subscriptions, draft assembly, writes, and reconnect handling |
| [`crates/studio`](crates/studio) | Reusable GPUI editing and reading surface, buffer, formatting commands, and host palette |
| [`crates/verify`](crates/verify) | Host-only Rust source analysis and PNG comparison tools |
| [`crates/ui`](crates/ui) | Shared app shell and session, retained Journal and Lab views, Studio toolbar, collaboration, layout renderer and Horizon |
| [`apps/desktop`](apps/desktop) | Windows app and Setup, update verification, and local diagnostics |
| [`apps/web`](apps/web) | WASM bootstrap, browser routing, popups, file picker, schema UI and release updates |
| [`scripts`](scripts), [`packaging/windows`](packaging/windows) | Penpot extraction, disposable schema publisher, Dev signing, MSIX packaging, release staging and diagnostics |
| [`assets`](assets) | Crab mark, IBM Plex Sans, Horizon skin, imported layers, artwork, fonts and license notices |

**Deployment scope:** The documented setup is for local development. Drafts are restricted to configured editors on the server, but published posts and Lab activity are public to anyone who can reach the journal. Don’t expose the local setup as-is; configure production authentication and hosting first.
