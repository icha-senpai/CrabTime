# Native Lab: add a table while the Builder is open

To create and migrate a table without leaving the browser, use the [browser schema editor](browser-schema.md). This walkthrough instead exercises the underlying handoff with fixed, reviewed Rust modules.

The Builder subscribes to two stable SpaceTimeDB views: `lab_native_sources` describes approved sources and their actions; `lab_native_records` supplies their read-only rows. The baseline module exposes those views with an empty catalog. Installing the Equipment module adds a real, private `lab_equipment` table and registers **Equipment → Use one unit**. The checked-in Rust bindings come from the baseline module. No equipment-specific client code or client rebuild is needed at either upgrade.

The views expose the reviewed sample fields to Lab readers, not the underlying table or arbitrary SQL. The server rejects publication when a source or action is missing. Record actions resolve the current published node and require a Lab operator or admin, a matching layout and record revision, and available stock. Draft previews never write. The ordinary server build does not install or seed Equipment.

## Run the automated handoff

From the worktree root in PowerShell 7 on Windows:

```powershell
.\scripts\test-native-lab.ps1
```

The script builds the module versions, starts a new loopback SpaceTimeDB 2.19 instance, and exercises the same subscribed clients before and after both updates. It refuses to reuse an occupied port (override with `-Port`), uses a temporary CLI owner, and discards the database afterward. It verifies catalog discovery, publication and permissions, stale revisions, insufficient stock, and equality of all native table fields across the migration. It also requires the unhandled `u32` → `u64` update to fail without changing the original rows.

## Try it in the Builder

Use a **disposable** loopback instance, never `crabtime-journal`. Start [the isolated server](dynamic-lab.md#disposable-demo-on-windows) and use one disposable identity as both database owner and `CRABTIME_LAB_ADMIN`. For repeated publications, use `spacetime --config-path <temporary-cli.toml> login --token <disposable-admin-token>` and the same `--config-path` on each CLI call. Don’t put the token in a repo file or URL. Use `--delete-data=never` on every publish.

1. Build the baseline module with `cargo build --locked --release -p crabtime-server --target wasm32-unknown-unknown --no-default-features`. Publish the resulting `target/wasm32-unknown-unknown/release/crabtime_server.wasm` to the new database. Build and open the Windows admin client (`--session-only`) and a browser reader with the same `CRABTIME_SPACETIME_URI` and `CRABTIME_DATABASE`. Open **Lab → Builder** on Windows and start a blank layout. Add a heading so you can see that the draft survives. Leave both clients open.
2. Build and publish again with `--no-default-features --features equipment-v1`. Call the admin-only `seed_lab_equipment()` reducer once to insert the three sample records. **Equipment** should appear in the open Builder’s **Add** pane. Select it, add a **Collection**, **Record details**, and **Use one unit**, then publish the layout. The open browser should see the new queue. Select **Field camera** in both clients and click **Use one unit** in the admin workspace. Both should show one remaining unit and the reader’s button should stay disabled.
3. Build and publish with `--features equipment-migration` and `--yes=skip-login,migrate,break-clients`. SpaceTimeDB disconnects sessions for the incompatible native column change even though the public views don’t change. The custom Rust migration copies every row and widens `quantity` from `u32` to `u64`. The open clients reconnect without a reload; the layout revision, selected record, and remaining quantity should stay the same. Use the button again to reduce the camera stock to zero.

## Review the migration

The [original V1 schema](../server/src/migration_1ed2fdcc0e69ab2e.rs) and [V1 with application modules](../server/src/migration_modules.rs) have different schema fingerprints but identical dropped equipment tables. Both use the [same Rust migration](../server/src/migration_1ed2fdcc0e69ab2e/migrate.rs) to copy all fields and check the count in the same transaction. If the source schema changes, regenerate against the actual disposable source database and review the dropped tables before writing the copy logic.

To regenerate for review, build with `--no-default-features --features equipment-v2` and run `spacetime migrate generate <disposable-db> --server <loopback-url> --bin-path <v2.wasm> --out <scratch-path>`. Do not publish an unreviewed generated migration. The generated `migrate.rs` is a scaffold, not a substitute for copying and verifying the data.
