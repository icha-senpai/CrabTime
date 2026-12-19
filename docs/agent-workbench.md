# Shared draft with an agent

Lab's **Shared draft** tab is the first in-app collaboration surface. It is separate from the session-local Builder: one shared draft per disposable Lab database, one screen per draft, up to four invited identities, and the latest 20 attributed events. The shared draft is private; the server exposes a caller-scoped view to the layout administrator and invited identities only. Publishing is a separate admin operation.

## Walkthrough

1. Use the [disposable setup](dynamic-lab.md#disposable-demo-on-windows) with the same database and endpoint in all clients. Launch Windows with the Lab admin token and `--session-only`. Open **Lab → Shared draft → Start blank draft**.
2. In another client or an agent's terminal, run the Rust agent session against the same loopback server (replace the port and name if you picked different values):

   ```powershell
   cargo run --locked --release -p crabtime-stdb-client --example draft_agent -- `
       http://127.0.0.1:49271 crabtime-dynamic-lab-test
   ```

   The session prints a **public identity**, not its bearer. Ask the caller to share only that identity and keep their terminal open. In the admin window choose **Invite collaborator** and grant access to the identity. To edit in the browser too, use **Copy my public identity** in the browser's Shared draft tab and invite that identity separately. An uninvited client can still observe the published Workspace, not the private draft.
3. The agent can use `show`, `add 1 filter`, `add 1 collection`, `add 1 details`, `add 1 assign`, `section`, and `edit JSON`. These commands send typed edits to the same reducers as the GPUI tab; `show` displays the current revision and definition. While the agent adds components, rename the screen from another client. Independent changes survive. A rename includes the value the author saw, so a competing rename is rejected rather than silently overwriting it.
4. The agent runs `show` followed by `review REVISION` once the draft validates. The administrator reviews the live preview and recent edits, then chooses **Publish reviewed layout**. Editing after review invalidates it; publishing also rejects a stale draft revision or a changed published base. Leave a reader on **Lab → Workspace** to watch the committed version arrive. The shared draft closes to further edits after publication.

This proof uses the existing Incident data source and typed actions. It doesn't automate task dispatch from inside the app, execute arbitrary agent code, or generate and deploy a database schema. Delta can run the agent client as a subthread on the same machine; CrabTime is the authority for its access and edits. The agent process uses a fresh identity for each invocation, needs no database-owner credentials, and cannot publish or change schema.

## Integration check

For a separate fresh `crabtime-shared-draft-test` database, with `CRABTIME_ADMIN_TOKEN` set by the disposable setup, run:

```powershell
cargo test --locked --release -p crabtime-stdb-client --test dynamic_lab `
    shared_draft_permissions_merge_review_and_publish -- --ignored --exact
```

This checks invitation, private visibility, concurrent independent edits, conflicting edits to one field, review validation and staleness, publication permissions, and the published subscription. It writes only to that explicitly named loopback database.
