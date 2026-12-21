# Component gallery and application workbench

CrabTime Lab uses one Rust/GPUI renderer for the gallery, unpublished previews, and published interfaces. The original journal and V1 counter demo are still available. No new dependencies, browser widget implementation, or separate application server are required.

For a human and a coding agent editing the same draft, see [Shared draft with an agent](agent-workbench.md).

For two clients using different looks on the same workflow, see [BYOUI Lab: apply a local skin](byoui-lab.md).

For a data source and action that appear in the open Builder after a server update, see [Native Lab](native-lab.md).

## What to try

1. Open **Lab → Components** on Windows or in the browser. The library keeps the pattern, theme, simulated state, and viewport controls next to the preview on wide windows. Try **Narrow**, **Loading**, **Empty**, **Offline**, and **Conflict**. These states use sample records, not a network fault injector.
2. Open **Builder**. Start blank or load the sample workspace. Use **Outline** to select a screen, section, or component; the preview highlights that selection. Use **Properties** to edit the selected item, or **Add** to place a component in the selected section. A blank draft opens on **Add**, and inserting its first component creates a section. On wide windows, the editor and preview scroll independently and the preview brings the selected section into view. Use **Preview draft** on smaller windows. Preview uses sample data and has no record write capability.
3. In a session labeled **Layout admin**, choose **Publish draft**. The builder stays open and shows the published revision only after it receives that layout from SpaceTimeDB. Then choose **Open workspace**. A browser observer can edit and preview locally, but cannot publish unless its identity is separately authorized. If the draft is invalid, offline, read-only, or based on a stale revision, the builder explains what is blocking publication.
4. In **Incident triage**, choose a filter, select a record, and use **Assign to me**. With two privileged identities trying the same record revision, only one claims the incident. In **Inventory approvals**, review and approve the request for two units before trying the request for three. The initial stock is four; the second request fails without reserving any units.
5. With the observer still open, copy the published layout in **Builder**, move a section or add a badge, and republish. A filter and record selection on a screen with the same ID stay local to that client. **Layout tools → Restore previous layout** publishes a new revision without rewinding incident ownership or inventory. Open **Inspector** in the Workspace toolbar for the session's write and subscription history.

The palette covers sections (stack, row, split, grid), text, headings, badges, notices, metric cards, progress, status filters, selectable collections, record details, and typed buttons. Layouts and styles are constrained, not arbitrary executable rules. The workbench is a section/component editor, not a drag-and-drop canvas; drafts are session-local. The scoped inspector shows queued writes, acknowledgments/rejections, and observed subscription updates, not server-wide metrics.

## Build and revise a live queue from blank

1. In the Windows admin session, choose **Builder → Blank layout**. Under **Add**, use the **Incidents** source and add **Filter**. The validator identifies the missing collection; choose **Add Incidents collection**, then add **Record details** and **Assign to me**. These are individual controls, not a loaded workspace preset. Use **Outline → Screen title → Properties** to name the screen.
2. Arrange the components. Select a component in **Outline**, then use **Properties** to change its binding, action, label, or position. **Move to section** keeps the component's ID and settings. Filters, details, and record actions must have a collection for their source on the same screen. Try **Sample data** and **Live rows** in the preview; both are read-only. Native components always preview real Lab records. On a fresh test database, the built-in workflow rows appear after the first V2 layout publication.
3. Keep a browser reader open on **Lab → Workspace**. Publish the draft from Windows and wait for the published revision to appear in the browser. In the browser choose **Unassigned**, then select one of the incidents.
4. Back in Builder, change the layout or move a component and publish again without replacing the draft. The browser should pick up the new revision without reloading. **Unassigned** should stay selected, and the detail pane should still show the same incident.
5. Select that incident in the Windows **Workspace** and choose **Assign to me**. Then choose **Layout tools → Restore previous layout**. The browser should see the old layout, while the assignment stays committed. With the **Unassigned** filter, the claimed row drops out of the queue; switch to **Assigned** to confirm that it is still owned.

This workflow uses the two available Lab data sources and the installed typed actions. It does not create new database tables or define business logic from the builder.

## Run on a fresh local database

Use the [disposable server setup](dynamic-lab.md#disposable-demo-on-windows), with `$env:CRABTIME_DATABASE = 'crabtime-workbench-test'` in the client and publication command. Before publishing, optionally issue a second identity:

```powershell
$operator = Invoke-RestMethod -Method Post "$env:CRABTIME_SPACETIME_URI/v1/identity"
$env:CRABTIME_LAB_OPERATORS = $operator.identity
$env:CRABTIME_LAB_OPERATOR_TOKEN = $operator.token
```

`CRABTIME_LAB_ADMIN` and `CRABTIME_LAB_OPERATORS` contain identities, not credentials. Only the administrator can publish or roll back layouts. Configured operators can assign incidents and approve requests, and readers can only observe. For a second Windows session, supply that operator's bearer as `CRABTIME_ADMIN_TOKEN` in its process environment and use `--session-only`. Do not put tokens in browser files or URLs.

The first V2 publication seeds the synthetic workflow rows and stock once. The public Lab feed is for disposable demonstrations; it exposes the published layout and sample workflow state, including the claiming identity. Do not put private records into this demo.

To exercise the reducer and subscription contract rather than the visual walkthrough, run on a fresh test database with both tokens set as above:

```powershell
cargo test --locked --release -p crabtime-stdb-client --test dynamic_lab `
    workbench_coordinates_roles_conflicts_and_rollback -- --ignored --exact
```

This test races two authorized identities for the same incident, rejects a reader and an operator attempting to publish, checks insufficient stock and stale revisions, and verifies that a published rollback preserves business state. It modifies the disposable test data, so run it before manual testing or use a new disposable instance.
