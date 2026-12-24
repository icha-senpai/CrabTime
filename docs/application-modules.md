# Application modules

An application can mount multiple record editors on named screens. Each
module declares typed fields, defaults, workflows and a durable storage key.
Workbench edits the declarations. The GPUI host generates a form and a list;
SpaceTimeDB resolves and executes the published workflow. No Rust, SQL,
network requests or host commands are accepted from a module.

## Try it without a deployment

1. **Lab → Workbench → Home → Task manager** starts a replacement draft.
   Confirm the replacement only if the current draft is disposable or saved.
2. Use **Run application → New record**. Leave Name empty and check that
   Create explains the rejection. Enter a name, confirm Create, open the new
   row, and choose **Toggle completion**. Expect the same ID, a changed flag
   and revision 2. Exit and check **Monitor** for both transitions.
3. **Design → Insert** mounts another module on the selected screen.
   Use Layers to select and reorder modules. The module cards link to Fields
   and Workflows. Layout Preview is not the interactive record editor.
4. Under **Data**, choose **Enter a name**, type `tickets` and select
   **Blank module**. Use lowercase letters, digits or hyphens for storage
   keys. Give it a public display title. Enter `Points` and add a Number.
   Create and Save now assign that field from form input.
5. Under **Logic**, select `tickets`. Enter `Spend` and add an Update flow.
   Use **If available, consume 1** on Points. Change Admin only to Operators
   if appropriate. Create a row with one point, spend it, and check that a
   second spend is refused. Review which *other* flows can edit Points:
   unrestricted Save would allow operators to replenish it. Restrict Save
   and Create to administrators for a controlled inventory.
6. For a custom expression, choose current `Points`, enter `5` in the name
   field, choose **Use 5**, then **Less**. The tray now shows `Points < 5`.
   Choose **Require true** to reject the other path, or **If / else** and
   append actions separately to Then and Else. Main resumes the sequence.
   Operators consume the last two operands, left then right. Not uses one.
   Assignments require the destination type. Branch tests require a flag.
   JSON import supports nested trees beyond the visual branch editor.
7. **Copy module JSON** exports one definition. **Insert → Paste module**
   validates it, remaps the destination to the selected screen and asks
   before mounting. A duplicate key is rejected. **Copy project** includes
   the layout and modules, not the stored records. Defaults, flow names and
   literals are part of the public definition: never put secrets there.

Simulation uses the same interpreter as the server with administrator
authority and memory-only data. Changing a definition invalidates its sample
records. Undo module edit restores declarations, not records. Save a slot to
retain a local project. An incomplete workflow can be edited without publishing.

## Reference configurations

| Starter | What is exercised |
| --- | --- |
| Task manager | Creation, editing, completion and admin deletion |
| Inventory | Admin stocking, operator issue, conditional refusal and checked arithmetic |
| Knowledge base | Rich Document field using the shared Studio editor, revision-checked edits, administrator release and a separate team reader |
| Project board | Parent IDs, completion, owner labels, cycle and dangling-reference checks |
| Horizon 2 · Operations | Mission records, equipment and knowledge forms composed under a Horizon skin; not a deployment of the Horizon portal |
| Workbench · Design review | Review records and reusable panels. Arrange the panels in Run application, exit, then apply their geometry from Settings. |

**Settings → Design ↔ Application** transfers geometry only. Applying to
Design first checkpoints the profile, replacing its prior saved checkpoint.
Use Restore saved or Reset profile to recover. Imported projects cannot apply
themselves, change permissions, install commands or remove recovery controls.
This is not a self-hosted replacement for the native Workbench.

## Runtime and lifecycle boundaries

- Update the server **and** both clients before publishing modules. The
  optional `project.tools.modules` array is omitted for older layouts.
  The existing 16 KiB application limit still applies. The full project
  payload is checked in Verify; Publish reviews workflows, scopes and schema
  changes. Open application on another client to use live forms.
- The storage namespace is **database + module key**, not screen or local
  slot. Reusing a key reconnects its retained rows, including across starter
  apps. Use a different key for independent records. Detaching does not purge
  data. The same configured Lab operators can read all mounted module records
  in that database. This is not organization or per-user isolation. Reader
  clients receive no module snapshots. Restricting a workflow to admins
  restricts execution, not read access.
- **Release to team** snapshots a saved row for other operators, not public
  Journal readers. Save and reopen the working copy before releasing it.
  Further edits do not replace the team copy. Deleting a row removes both
  copies. The team reader is not a privacy boundary between operators.
- Only the server selects the published program. A call supplies the layout
  revision, key, flow name, target ID, expected module revision and typed
  input. A row-local Update can cross up to 32 intervening transitions if
  the complete trace proves the target unchanged and there are no parent
  fields. Create, Delete and Release still require the exact revision.
  Refresh or reopen after reviewing conflicts. There is no automatic retry,
  field merge or offline queue. Access loss clears private forms.
- Create targets ID zero and allocates a non-reused ID from the next
  revision. Update and Delete require a current ID. Current reads the row
  after preceding instructions; Input reads the submitted values. Only Set
  changes a field. Parent zero means no link. Missing parents, cycles and
  deleting a referenced parent fail the entire transaction.
- Publishing an added field fills existing rows with the declared default
  and advances the module revision. Removing a populated field or changing
  its type rejects the installation, including rollback. Use another key
  for an incompatible definition. Rolling back code does not rewind data.
  No automatic data copying, renaming or deletion is attempted.
- Limits: eight modules, 12 fields and 12 flows per module, 256 syntax nodes
  per module, depth 12, 256 records and 256 KiB serialized state per key.
  The server stores indexed private pieces. Current clients receive record,
  release, trace and revision changes via `my_app_parts`. Upgrade the server
  first: older clients can still use `my_app_modules`, but newer clients
  require the parts view to operate modules.
  Existing snapshot bodies are converted transactionally when first mounted
  or on connection to an upgraded server. Detached rows stay private at
  layout revision zero. **Back up before upgrading**: application layout
  rollback is supported, but the old server binary cannot read the new
  partitioned representation. Restore the matching backup for binary downgrade.
  Monitor shows the latest 32 successful transitions with branch choices
  and IDs. Verify reports recent simulated flow coverage, not proof of all paths.

## Reproduce the checks

Run `cargo test --locked --release --workspace` followed by
`.\scripts\test-app-modules.ps1` in PowerShell 7 with SpaceTimeDB 2.19.0.
The script refuses an occupied port, creates an isolated in-memory server
and runs the module, classic Workbench, shared-draft and legacy Lab tests.
It does not use Journal credentials or update an installed release.
The separate native equipment migration suite is `.\scripts\test-native-lab.ps1`.

See [runtime](../crates/domain/src/lab/runtime.rs),
[server](../server/src/modules.rs) and [Workbench integration](../crates/ui/src/lab/workbench/desk/modules.rs).
