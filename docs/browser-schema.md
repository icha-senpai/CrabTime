# Create a native table from the browser

CrabTime's **Builder → Native schema** opens a separate browser tab, so the Builder and its draft stay open. The browser specifies fields, reviews the generated Rust and migration, and approves the exact compiled artifact. The local publisher holds the database-owner credential and runs Cargo and the pinned SpaceTimeDB CLI; it does not accept arbitrary Rust, commands, or a target database from the browser.

## Run the disposable Lab

On Windows, install Python 3.10+, SpaceTimeDB 2.19.0, and `wasm-bindgen-cli` 0.2.130, and use the repo's pinned Rust toolchain. From the repo root:

```powershell
python -B scripts/schema_lab.py
```

Pass `--wasm-bindgen <path>` if the matching CLI is not on `PATH`. `--db-port` and `--web-port` override the default loopback ports `49410` and `49411`. The publisher starts its own in-memory database with disposable credentials and serves its own browser build. It does not use `crabtime-journal` or the usual browser release feed.

1. Open the printed CrabTime URL. Choose **Lab → Builder → Native schema** and enter the publisher code from the terminal. Don't share the code. Choose **Enable Builder publishing**, then open the authorized Builder tab and leave it open on a blank layout. This uses a separate, disposable layout-admin credential, not the database owner.
2. In **Native schema**, enter an identifier like `camera_gear` and a display name like **Camera gear**. Pick field names and types (`Text`, `u32`, `u64`, or `Boolean`). The title and detail roles use text. The stock role uses an unsigned number and provides **Use one unit**. Other fields appear in record details.
3. Choose **Build review**. Inspect the actual Rust table, read projection, and reducers. Nothing is live until you click **Apply reviewed module**. This creates a private native `studio_camera_gear` table with `id`, `revision`, and the declared columns (`field_` prefix). The Lab's stable views expose the reviewed fields to readers.
4. Under **Installed tables**, add rows. In the already-open Builder, choose **Camera gear** in **Add**, then add a **Collection**, **Record details**, and **Use one unit**. Publish the layout separately. In **Workspace**, select a row and run the action; stock updates through SpaceTimeDB. Reader sessions cannot run it.
5. Back in **Native schema**, select the `u32` quantity field and choose **Review widening to u64**. The publisher runs `spacetime migrate generate` against the actual installed schema, refuses unexpected dropped tables, and fills in the typed row-copy migration. Review the copy and choose **Apply reviewed module**. SpaceTimeDB disconnects clients briefly; they reconnect without reloading the browser. Check your rows and layout, then add a quantity above `4294967295`.

This is a loopback development tool for synthetic data. The reviewed projection is public to anyone who can reach the disposable database. There are no table or field deletions, narrowing migrations, free-form server code, or arbitrary access rules. Stopping the publisher discards the database and generated artifacts; it is not a persistent or production deploy service.
