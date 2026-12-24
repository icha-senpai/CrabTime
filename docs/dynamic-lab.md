# Dynamic UI Lab

**Implemented · V1 counter example.** For current visual authoring, multiple
screens, record bindings and interactive previews, use the [V2 Builder](ui-workbench.md).
Both versions publish into the same Workspace, not separate applications.
Use an isolated database so publishing a starter does not replace someone else's layout.

The [Experimental Lab roadmap](CrabTime_Experimental_Lab_Roadmap_v0.1.md) starts here with a shared GPUI renderer on Windows and in the browser. Under **Lab → Workspace**, the two example screens are published data, not client routes or a separate web implementation. The original counter and notes demo is under **Sandbox**.

The V1 contract supports ordered sections, stacked or wrapping-row layouts, text, a counter binding, and buttons. Buttons can navigate locally or invoke one of two server actions: increment and reset the experimental counter. Publishing replaces the entire visible definition atomically and retains the last eight revisions privately. Restoring a previous layout creates a *new* revision; it does not reset the counter. A client keeps its selected screen if it still exists, and keeps the last valid layout if it encounters an unreadable definition. Server actions are disabled when the displayed layout is stale.

Definitions and the experimental counter are public after publication. Keep private content out of the interface. Only the identity explicitly configured as `CRABTIME_LAB_ADMIN` can publish, roll back, or mutate the Dynamic UI counter. Journal editor status alone confers no Lab access, and Lab actions cannot modify journal or original-demo rows. Adding the schema alone publishes no layout and does not enable writes.

## Disposable demo on Windows

1. Run the existing isolated launcher in its own terminal: `.\scripts\run-test-db.ps1 -Port 49271`. Leave it running. Do not run this workflow against `crabtime-journal`.
2. From a second terminal at the repo root, provision a disposable Lab admin and publish only to the isolated server:

   ```powershell
   $env:CRABTIME_SPACETIME_URI = 'http://127.0.0.1:49271'
   $env:CRABTIME_DATABASE = 'crabtime-dynamic-lab-test'
   $cli = "$env:LOCALAPPDATA\SpacetimeDB\bin\2.19.0\spacetimedb-cli.exe"
   cargo build --locked -p crabtime-server --release --target wasm32-unknown-unknown
   if ($LASTEXITCODE -ne 0) { throw 'Module build failed' }
   $admin = Invoke-RestMethod -Method Post "$env:CRABTIME_SPACETIME_URI/v1/identity"
   $env:CRABTIME_LAB_ADMIN = $admin.identity
   $env:CRABTIME_ADMIN_TOKEN = $admin.token
   & $cli publish $env:CRABTIME_DATABASE `
       --bin-path target/wasm32-unknown-unknown/release/crabtime_server.wasm `
       --server $env:CRABTIME_SPACETIME_URI --anonymous --no-config `
       --delete-data=never --yes=skip-login
   if ($LASTEXITCODE -ne 0) { throw 'Disposable publication failed' }
   ```

3. For an automated two-client check on the fresh database, run:

   ```powershell
   cargo test --locked --release -p crabtime-stdb-client --test dynamic_lab `
       dynamic_lab_revision_and_permissions -- --ignored --exact
   ```

   This publishes and changes state. Start with a fresh disposable database each time you run it. It covers live subscriptions, rejected unauthorized/malformed/stale calls, a fresh returning session, rollback, and the separate counter actions.
4. Launch the Windows GPUI client as the Lab admin from the same terminal:

   ```powershell
   cargo run --locked -p crabtime-desktop --release --target x86_64-pc-windows-msvc -- --session-only
   ```

   Open a second client with `--reader`, or use the [existing browser build workflow](../README.md#build-and-serve-the-isolated-browser-client) with the **same database and endpoint**. Do not put the admin bearer in browser files, storage or URLs.
5. Open **Lab → Workspace** on both clients. On Windows select **Layout tools → Publish starter**, press **Increment**, and verify both clients see the same total. Leave one client on **Details** and publish **alternate** from Layout tools. The client on the main screen should see **Live scoreboard** and the reordered, stacked buttons; the Details client should stay on Details. Use **Restore previous layout** and verify that a new revision restores the starter layout without changing the total. Readers can navigate but cannot invoke server actions.

The diagnostics panel reports displayed revision, valid revision changes seen, local write outcomes, and the last observed acknowledgment duration. These are session-local counts, not server or rendering metrics. To check automatic replay separately from reopening a client, launch with `-Port 49271 -RestartCheck`, then follow the [disposable server restart procedure](validation.md#verify-persistence-across-a-server-restart). The open clients should return to **Live**, keep the published revision and counter, and receive the next publication without being reopened.

The publisher controls offer two examples; they are not a visual builder. A development client can send a custom V1 definition to the typed `publish_dynamic_lab(expected_revision, definition)` reducer; see the [Rust schema](../crates/domain/src/lab.rs). The expected revision is `0` before the first publication. AI tools, arbitrary remote code, external assets, and a new runtime are outside this slice.

For the V2 component library, live workflows, and a constrained GPUI layout editor, see [the application workbench](ui-workbench.md).
