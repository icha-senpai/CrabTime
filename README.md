# 🦀 CrabTime

**Write together in Studio. Build collaborative applications in Workbench.**

CrabTime is a Rust application for **Windows and the browser**. Its Journal
lets a team edit private drafts and publish articles. Its experimental
Workbench lets you design screens, define records and test business rules,
then publish a new application definition to already-open clients.

Both clients use the **same GPUI interface, rich-text editor and SpaceTimeDB
client**. The browser runs WebAssembly, not a separate JavaScript rewrite.

[Run locally](#run-on-windows) · [Try Workbench](#try-workbench) · [Test results](#what-we-tested) · [Technical FAQ](docs/faq.md) · [Documentation](docs/README.md)

![CrabTime Workbench showing the Inventory starter, its layers, form fields and property inspector](docs/crabtime-workbench.png)

## Try Workbench

Open **Lab → Workspace → Workbench**. Choose **Guided** for contextual
instructions, or start with a blank layout or one of [six application
starters](docs/application-modules.md#reference-configurations): Task manager,
Inventory, Knowledge base, Project board, Horizon 2 · Operations and
Workbench · Design review.

**Try the last-item rule without writing to a live database:**

1. Choose **Inventory**. Save any existing draft before replacing it.
2. Open **Logic → Issue unit → Branch graph**. Follow the two paths:
   subtract one if stock is positive, otherwise refuse the operation.
3. Choose **Run application → New record**. Give the item a name, set
   **Stock** to `1` and create it. Open it and issue one unit.
4. Reopen the item. **Issue unit** is now unavailable with an out-of-stock
   explanation. Exit the simulation and inspect the transitions in **Monitor**.

![Inventory workflow showing the stock condition, assignment, rejection and sample trace](docs/crabtime-workflow.png)

| In Workbench | What you can do |
| --- | --- |
| **Design** | Drag components onto the canvas, rename with `F2`, group selections, switch screens and resize a phone or desktop preview. Dock, float or detach tools. |
| **Data & Logic** | Add typed fields and parent links, follow references, rename fields across workflows, build conditional actions and step through a sample trace. |
| **Style & Settings** | Give the application a skin independently of your Graphite, Paper or Contrast workspace. Save panel arrangements and customize shortcuts. |
| **Verify & Monitor** | Locate broken dependencies, inspect rendered controls, check labels and wrapping risks, and review workflow transitions and write outcomes. |
| **Publish** | Review definition and schema changes, then publish as a Lab admin. Compatible clients receive the new revision without rebuilding. Rolling back a definition does **not** roll back records. |

**Preview** checks layout and navigation. **Run application** uses
in-memory module records with simulated administrator access. **Open
application** in the published workspace uses real subscriptions and
server-enforced permissions. [Workbench guide](docs/workbench-guide.md) ·
[Modules and workflows](docs/application-modules.md) · [UX walkthrough](docs/ux-initiative.md#using-the-candidate)

## What you can do in the journal

![CrabTime Journal home with a published article from the disposable test database](docs/crabtime-journal.png)

- **Write and lay out full articles.** Use headings, lists, quotes, code blocks, links, custom text and highlight colors, an outline, and find and replace. Drag and resize embedded images and let text wrap around them.
- **Edit together without taking turns.** Click **New post** to open the editor and create a shared private draft. Other editors can open it from Library as soon as it’s created. See who’s there and where they’re typing. Studio autosaves and syncs changed blocks without resending unchanged images. Review overlaps in the same draft, and reconnect without blindly retrying an unconfirmed save.
- **Keep drafts separate from publication.** Library distinguishes private drafts, published posts, and unpublished revisions. Only **Publish now** changes what readers see; saving a revision leaves the live article in place.
- **Run and update it like an installed app.** CrabTime Dev pairs a signed Windows MSIX with versioned web builds on the same update feed. Windows asks before installing an update. Local crash diagnostics help explain what went wrong without uploading drafts or logs.

## What we tested

These are recorded **local experiments**, not production capacity claims.
The 100-user tests use independent Rust SDK sessions, not 100 rendered
desktops. The browser editing trials below measure a different workload.

| Experiment | Observed result |
| --- | --- |
| [100 concurrent users](docs/validation.md#100-user-hive) | 25 editors published 100 articles, then made 125 paragraph edits across five shared drafts. Every editor verified each merged document before republication. Another 75 clients read articles, used Sandbox or issued inventory. |
| [100 simultaneous disconnects](docs/operational-readiness.md#concurrent-outage-results) | All 100 sessions recovered their original identity and checked their subscribed state in each of three trials. The last client was ready in **1.466–1.502 seconds**. The database stayed running. |
| [Competing inventory writes](docs/validation.md#what-the-contention-test-measures) | Two clients tried to take the last item. One succeeded, one was rejected, and a fresh connection saw zero stock. Independent updates can proceed when recent history proves the target unchanged. |
| [Subscription traffic](docs/validation.md#browser-probes) | In a 32-record fixture, one stock change delivered **645 WebSocket bytes per observer** with either one or eight modules mounted. Opening and reconnecting still transfer the subscribed state. |
| [Faults and permissions](docs/operational-readiness.md#workload-and-failure-rules) | Overlapping patches failed atomically. Revoked editors lost access while other editors continued saving. A separate [lost-reply test](docs/validation.md#browser-probes) observed a committed write without an automatic duplicate. |

### Tested with 12 collaborators

On an isolated 48-block draft with two embedded images, 12 browser editors saved all **504 tagged inputs in order**, with no rejected saves in the trials. At **150 ms of simulated round-trip latency** and **10 Mbps downstream per session**, one burst from each of 12 editors took a median of **0.84 s** for everyone to report the final revision. That’s a local benchmark, not a capacity limit or a guarantee for live networks.

In a separate six-browser test on a draft of the same size, switching from full-draft updates to changed blocks cut the traffic for a one-block text edit from **2.56 MB to about 11 KB total**. The first open still loads the complete draft, and reconnecting restores the current revision.

## How it works

The same typed Rust interpreter runs a workflow in simulation and inside
the SpaceTimeDB module. For a live write, the client sends the workflow
name, target, revisions and inputs. The server looks up the published
definition, checks permissions and conflicts, and commits the changes.
Subscriptions deliver changed records, releases, transitions and revision
metadata. Module definitions cannot execute arbitrary Rust, SQL or host commands.

```mermaid
flowchart TD
    W["Windows · GPUI"] --> C["Shared Rust UI and SDK"]
    B["Browser · GPUI + WebAssembly"] --> C
    C -->|"Publish a definition or request a write"| S["SpaceTimeDB reducers"]
    S --> D["Layouts, records, drafts and published articles"]
    D -->|"Permission-filtered views and public subscriptions"| C
```

**Local development only.** Published articles and Lab definitions are public
to anyone who can reach the database. Journal drafts are shared among configured
editors. Lab operators share mounted module records, and reusing a module key
in the same database reconnects its retained data. There is no tenant
isolation. Keep secrets out of definitions and don't expose this setup to
untrusted traffic. [Access and storage boundaries](docs/application-modules.md#runtime-and-lifecycle-boundaries)

## More in the Lab

- **Live layouts.** Try [multi-screen navigation and popups](docs/ui-workbench.md) or start with the [server-driven counter](docs/dynamic-lab.md).
- **Horizon OS.** Explore two [Penpot-derived GPUI pages](docs/horizon-os.md) with shared navigation and responsive layouts. Home signup is local; Operations business controls are visual examples.
- **Native schema in the browser.** Define a SpaceTimeDB table, review the generated Rust, and apply the module update without leaving the browser. The open Builder discovers the new data source and its **Use one unit** action. We verified that widening a field from `u32` to `u64` preserved the existing row and published layout, and that the same browser session could use a quantity above `u32::MAX` afterward.
- **Shared human–agent drafts.** A person and a coding agent can edit the same private draft through SpaceTimeDB. CrabTime attributes changes, rejects conflicting edits to the same field, and reserves publication for the Lab admin. See the [shared-draft demo](docs/agent-workbench.md).
- **Bring Your Own UI.** Two clients can use different local skins on the same workflow without changing what its controls do or what either client can access. See the [Horizon skin demo](docs/byoui-lab.md).

**Where this is heading:** [build and customize CrabTime from inside
CrabTime](docs/project-vision.md). An authored application can already
send its panel arrangement back to Design with confirmation and a recovery
checkpoint. Workbench itself is still native Rust code. A shared visual
canvas, independently isolated app installations and packaging all of
Studio for reuse in [CrabStack](https://github.com/icha-senpai/CrabStack)
remain future work. [Platform history](docs/platform-history.md) ·
[Engineering backlog](docs/platform-todo.md)

### Try native schema in the browser

On Windows, with the [pinned tools below](#run-on-windows), Python 3.10+, and `wasm-bindgen-cli` 0.2.130 on `PATH`, run this from the repository root:

```powershell
python -B scripts/schema_lab.py
```

Open the printed URL, go to **Lab → Builder → Native schema**, and unlock the editor with the code printed in your terminal. **Build review** compiles the proposed update without deploying it. **Apply reviewed module** deploys it through the local publisher, which keeps the database-owner credential out of the browser. Add rows, then bind them in your open Builder and publish the layout separately. During a widening migration, SpaceTimeDB briefly disconnects clients; they reconnect without a page reload or client rebuild.

The publisher starts its own **disposable, loopback-only** database and never touches your journal. It supports structured table creation and `u32` → `u64` widening, not arbitrary Rust, destructive schema edits, or production deployment. See the [browser schema walkthrough](docs/browser-schema.md) for the full demo.

## Run on Windows

Use **PowerShell 7** at the repository root. Install [Rust via rustup](https://rustup.rs/), the [MSVC Desktop development with C++ workload and Windows SDK](https://gpui.rs/docs/platforms/windows/), and [SpaceTimeDB](https://spacetimedb.com/install). The repository selects Rust **1.100.1** and `wasm32-unknown-unknown`. The release pins are **GPUI 0.3.0**, **SpaceTimeDB 2.19.0** (module, SDK, CLI and standalone server) and **wasm-bindgen 0.2.130** (crate and CLI). `Cargo.lock` pins the transitive dependencies.

**First visit?** [Start an isolated journal](#start-an-isolated-journal).
Already have data? Follow the resume instructions instead.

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

## Guides

- **Use CrabTime:** [Studio and editor permissions](docs/blog.md) · [Workbench](docs/workbench-guide.md) · [Application modules](docs/application-modules.md)
- **Extend it:** [Architecture](docs/app-architecture.md) · [Build targets](docs/build-and-extend.md) · [Lab implementation map](docs/lab-implementation.md)
- **Check a change:** [Verification tools](docs/verification.md) · [Validation results](docs/validation.md) · [Run the 100-client tests](docs/operational-readiness.md#reproduce)
- **Maintain a local install:** [Signed releases and Setup](docs/releases.md) · [Diagnostics](docs/diagnostics.md) · [Compatibility](docs/compatibility.md)

The [documentation index](docs/README.md) lists all guides, design decisions and roadmaps.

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

## License and contributing

CrabTime is open source under the [MIT License](LICENSE.md). Individuals and companies are welcome to use, modify, and redistribute it, including commercially, under the license terms. Third-party materials keep their own licenses, including the bundled [IBM Plex Sans fonts](assets/fonts/license.txt).

If CrabTime helps you and you make an improvement others could use, please consider [opening a pull request upstream](https://github.com/icha-senpai/CrabTime/pulls) so we can review it for inclusion. A short note on what you changed, why, and how you tested it helps. **Contributing back is welcome, not required.**
