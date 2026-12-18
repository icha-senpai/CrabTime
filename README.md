# 🦀 CrabTime

CrabTime is a neon after-hours journal. Read the latest posts, search the archive, or open an article directly in the browser. Write and publish in the Windows **Studio**. Both clients use the **same Rust GPUI views and SpaceTimeDB Rust client**. The browser's existing HTML shell and `wasm-bindgen` output only boot the WASM app; the screens, artwork, routing, and editor are Rust. The original shared counter and notes remain under **Lab**.

- [Compatibility and upstream changes](docs/compatibility.md)
- [Blog workflow and permissions](docs/blog.md)
- [Stage releases and use CrabTime Setup](docs/releases.md)
- [Read local Windows crash diagnostics](docs/diagnostics.md)
- [Original counter/notes validation and measurements](docs/validation.md)

## Run on Windows

Use PowerShell at the repository root. Install [Rust via rustup](https://rustup.rs/), the [MSVC Desktop development with C++ workload and Windows SDK](https://gpui.rs/docs/platforms/windows/), and [SpaceTimeDB](https://spacetimedb.com/install). The repository selects Rust **1.100.1** and `wasm32-unknown-unknown`. The release pins are **GPUI 0.3.0**, **SpaceTimeDB 2.18.0** (module, SDK, CLI and standalone server) and **wasm-bindgen 0.2.130** (crate and CLI). `Cargo.lock` pins the transitive dependencies.

### 1. Start the database

Both clients default to the existing `crabtime-journal` database on the shared
local SpaceTimeDB server at `http://127.0.0.1:3100`. To resume that journal, skip
the standalone startup and new-database publication below. The clients read
existing posts as-is. For the extended formats, removed length caps, and
draft presence, [upgrade the existing module in place](docs/blog.md#upgrading-an-existing-journal)
before publishing new-format posts. Run Windows Studio using the shared endpoint's
saved editor credential, then build the browser client:

```powershell
$env:CRABTIME_DATABASE = 'crabtime-journal'
$env:CRABTIME_SPACETIME_URI = 'http://127.0.0.1:3100'
cargo run --locked -p crabtime-desktop --release --target x86_64-pc-windows-msvc -- --trace
```

Set the same environment values in the terminal where you build the browser
client. If resuming a journal stored in a separate standalone `target/crabtime-db`
directory instead, restart that instance with its original JWT keys and set
both clients to its endpoint. Do not publish a new database to resume an existing one.

For a new isolated development instance, set these build-time overrides in
each terminal used to build or run either client:

```powershell
$env:CRABTIME_SPACETIME_URI = 'http://127.0.0.1:3000'
$env:CRABTIME_DATABASE = 'crabtime-blog'
```

Install the pinned server via `spacetime version install 2.18.0` if needed. The following uses the official Windows install location and avoids switching the global CLI version or selecting an npm `spacetime` shim on `PATH`. Adjust the directory if your installer used a custom root.

```powershell
$stdb = "$env:LOCALAPPDATA\SpacetimeDB\bin\2.18.0"
& "$stdb\spacetimedb-cli.exe" --version
& "$stdb\spacetimedb-standalone.exe" start --listen-addr 127.0.0.1:3000 `
    --data-dir target/crabtime-db --jwt-pub-key-path target/crabtime-db/jwt.pub `
    --jwt-priv-key-path target/crabtime-db/jwt.key --non-interactive
```

Keep it running. The standalone binary generates missing JWT keys at the specified paths. Keep the same data directory and keys when restarting; they are ignored by Git.

### 2. Publish the module and run the desktop admin

For a new journal you want to keep, use a recoverable CLI owner login to publish it. In a second terminal, provision one local admin identity, publish the database, and launch the desktop client with that identity's token.

```powershell
$cli = "$env:LOCALAPPDATA\SpacetimeDB\bin\2.18.0\spacetimedb-cli.exe"
cargo build --locked -p crabtime-server --release --target wasm32-unknown-unknown
$module = "target/wasm32-unknown-unknown/release/crabtime_server.wasm"
$admin = Invoke-RestMethod -Method Post http://127.0.0.1:3000/v1/identity
$env:CRABTIME_BLOG_ADMIN = $admin.identity
$env:CRABTIME_ADMIN_TOKEN = $admin.token
& $cli login
& $cli publish crabtime-blog --bin-path $module --server http://127.0.0.1:3000 --yes=skip-login
cargo run --locked -p crabtime-desktop --release --target x86_64-pc-windows-msvc -- --trace
```

On the first successful admin connection, the desktop saves the bearer in Windows Credential Manager for that host and database. Relaunch without setting `CRABTIME_ADMIN_TOKEN` to reuse it, or pass `--reader` to ignore both supplied and saved admin credentials. Never put the token in source, an HTML file, or a URL.

The isolated example uses `crabtime-blog`. For a writing preview, give `CRABTIME_DATABASE` a fresh test name and serve its reader on a separate port such as `8081`. Check the name in the window or tab title before comparing posts. Nothing here clears or changes the original `crabtime-poc` database. Reserve `publish --anonymous` for disposable databases: it does not retain a usable owner login for later updates or recovery.

Rust bindings are checked in. After a schema or reducer change, rebuild the module and regenerate them with the same CLI version:

```powershell
& $cli generate --lang rust --bin-path $module --out-dir crates/module-bindings/src/generated --yes
```

### 3. Build and serve the browser client

In another terminal, install the matching `wasm-bindgen-cli` or use its [0.2.130 release binary](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.130). Python is only a local static file server; no Node build is required.

```powershell
cargo install wasm-bindgen-cli --version 0.2.130 --locked
wasm-bindgen --version
cargo build --locked -p crabtime-web --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir apps/web/dist --out-name crabtime `
    target/wasm32-unknown-unknown/release/crabtime_web.wasm
Copy-Item apps/web/index.html,assets/fonts/license.txt apps/web/dist
python -m http.server 8080 --bind 127.0.0.1 --directory apps/web/dist
```

Open [http://127.0.0.1:8080/?trace=1](http://127.0.0.1:8080/?trace=1) in a browser with WebGPU or WebGL2. Wait for **Live**, then open **Archive** to search all published posts. Individual articles have shareable URLs. The Windows app opens **Studio** after SpaceTimeDB confirms the editor identity. For a publishing smoke test, use an isolated database: create and format a draft, click **Save private draft**, then **Preview** and **Publish now**. The browser should only show the post after publication. Trace mode reports connection state, identity, and counts, not credentials or content.

## Code layout

| Path | Responsibility |
| --- | --- |
| [`server`](server) | SpaceTimeDB module: admin-only drafts, published snapshots, counter, notes and transactional reducers |
| [`crates/domain`](crates/domain) | Shared rich-text document model, content validation and lab rules |
| [`crates/module-bindings`](crates/module-bindings) | CLI-generated schema, reducer and query bindings used by both clients |
| [`crates/stdb-client`](crates/stdb-client) | SDK connection, typed subscriptions, writes, reconnect lifecycle and view snapshots |
| [`crates/ui`](crates/ui) | Shared GPUI home, searchable archive, article view, artwork, editor and lab |
| [`apps/desktop`](apps/desktop) | Windows GPUI bootstrap and stdout trace |
| [`apps/web`](apps/web) | WASM bootstrap, font registration, origin-scoped `localStorage` and console trace |
| [`assets`](assets) | Shared red crab mark and embedded IBM Plex Sans with its SIL Open Font License |

This is a loopback demo with public data and reducers, not a production deployment. It uses a server-issued browser identity, not an OIDC account login. Use only sample notes.
