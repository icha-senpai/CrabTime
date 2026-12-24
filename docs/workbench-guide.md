# CrabTime Workbench

Open **Lab → Workspace → Workbench** on desktop or web. **Classic Lab**
returns to the existing workspace. **Home → Classic Builder** uses the same
working draft, not a copy. The shared human–agent draft is a separate feature.
Opening Workbench does not publish, migrate a database or create a second client.

For the app starters, private records, schema editor and workflow interpreter,
see [Application modules](application-modules.md). These require the updated
SpaceTimeDB module for live use. Run application simulates module records.

## Try a complete local workflow

1. Choose **Sample workspace**. Choose **Layers** and select
   “Assign to me” on the canvas. In Design, clicking selects rather than runs
   the action. Use **Edit binding** to inspect its operation. Finish text
   changes with **Apply text** before changing selection.
2. Drag a component from **Insert** onto a layer, or use the `+` beside a
   layer. `/` opens quick insert. `Ctrl+D` duplicates, `Ctrl+C` copies and
   `Ctrl+V` reviews a fragment. Copies get new IDs. Cross-project native
   bindings and unresolved routes are rejected. `Ctrl+Z` and `Ctrl+Y`
   traverse up to 64 layout edits; this is not an undo log for server writes,
   profile changes or application tool settings.
3. Use **Data** to select a sample row and inspect consumers. **Live rows**
   uses the client's subscription, not a writable testing database. Native
   tables require live data. **Schema designer** opens the existing
   [disposable browser publisher](browser-schema.md) when configured.
4. In **Logic**, select a trigger in the list or graph. Connecting it to
   a screen replaces the action with navigation. Choose **Open count >= 2**
   on the incident assignment button to try a display condition. In **Style**
   compare base themes and optionally customize the application’s Horizon skin.
5. On **Home**, enable Screens, Commands, Record table and Record inspector.
   Choose **Run application**, select a record and compare the command
   state against the condition. With only one open incident the extra
   condition should block assignment. Remove the condition to try the
   simulated action. **Exit application** returns to editing.
6. Save to A, B or C, reload and reopen the slot. Save a different layout
   in a separate slot to try another tool arrangement. **Copy project**
   exports a versioned JSON envelope. **Paste project** validates it and
   asks before replacing the draft. A project must pass layout validation
   to save or run; incomplete drafts remain in memory.
7. **Workspace brief** at the bottom of Home is a separate rich-text note
   for this device, host and database, shared across slots. Save explicitly.
   It is neither a Journal draft nor part of the exported project.

**Storage is not private per login.** The browser uses local storage; Windows
uses `%LOCALAPPDATA%\CrabTime\Preferences`. The local limit is 64 KiB per
serialized entry. Do not put sensitive text in briefs or designs. Project
exports contain authored labels, source references and tool choices, not
record contents or credentials. Switching accounts on a shared device is not
a way to clear this data. Save before closing or reloading the client.

## Navigation and recovery

`Ctrl+K` searches resources and commands. Settings offers `Ctrl+Shift+K`
instead, plus `Ctrl+Shift+1` through `9` for activities. Clear a conflicting
assignment before reusing its number. The OS or browser can reserve shortcuts.
The visible controls work without shortcuts.

Drag a divider or focus it and use arrows. Drag a tool tab onto another
tab or use `•••` for splitting, maximizing, hiding or floating. Use the
panel strip to recover a hidden panel. Small windows show one pane at a time.
**Open in window** creates a linked view; the original stays available.
Layers can select and Insert can add non-native parts while Design is active.
Inspector and Activity windows are read-only. Replacing the draft or leaving
Workbench ends the tool session. **Open window** opens a layout preview,
not a second editing session.

**Settings → Workspace** has independent Personal, Review and Presentation profiles. Save
an arrangement checkpoint before experimenting. Restore loads the checkpoint;
reset returns the active profile to defaults. Invalid working arrangements
fall back to the checkpoint or defaults. These operations never restore the
database. Local application panel changes require saving the project again.

## Verification and publication

Open **Design**, render the relevant screen, then choose **Verify**. Filter
by outcome, inspect the evidence, use **Locate in Design** where available,
fix the issue and run again. Use **Dependencies and frame** for details.
Export JSON before leaving if you need the full report. Recent counts are
in memory only; an unobserved control is not a passing test. **Monitor**
shows local events and up to 32 completed write acknowledgement times,
not peer or network latency.

**Publish application** sends one revision containing the layout, source,
enabled tools, application dock, conditions, skin and application text size.
It does not send the workspace brief, workstation profiles, Studio settings,
record contents or current sort order. Save slot is still local. Conditions
control availability in the UI, never server authorization. The Lab admin
is configured separately from Journal editors; upgrading the database
does not grant anyone that permission. Check the database, base revision,
removed screens, failures and missing evidence. The confirmation rechecks
the draft and permissions. A current failed run blocks this Workbench path;
the classic Builder and server retain their own checks. An absent run is
not a server-enforced gate. If interrupted, inspect the live revision before
retrying. Use [classic recovery](dynamic-lab.md) on a disposable database
to exercise restoration. Restoring a layout does not roll back records.

On another updated client, open **Lab → Workspace → Open application**.
The regular Workspace also renders the layout with its published styling
and conditions. The application window uses the same live subscription and
permissions, not the designer’s sample data. Rearranging the viewer does
not edit the published arrangement. To change defaults, open **Published
layout** in Workbench, edit the copy and publish another revision.

Upgrade the database module and clients before publishing projects. The
optional `project` field in a V2 definition uses version 1 of the application
contract. Existing V1 and plain V2 definitions still load; older clients
reject the new field. The existing 16 KiB revision limit includes the project.
The server validates panel membership, skin contrast, rule targets and
native capabilities before installing the revision. Rollback restores the
entire application as one unit.

## Phase coverage

These are implementation boundaries, not sign-off against the
[ten exit criteria](workbench-roadmap.md).

| Phase | Integrated | Still open |
| --- | --- | --- |
| 1 | Graphite controls, three densities, accent choices, state samples | Full icon and type audit, native scaling, touch and human visual review |
| 2 | Shared GPUI fields, tools, tabs, splitters and property controls | Complete primitive inspection contracts and platform accessibility tests |
| 3 | Split tree, tab groups, floating panel, linked windows, profiles and recovery | Moving editor ownership between windows, monitor removal and placement restoration |
| 4 | Typed Workbench dispatcher, palette, shortcuts and conflict checks | Unified registration across hosts, generalized argument prompts and automation policies |
| 5 | Home, activities, history, pinning, status and classic fallback | Cross-host history and comprehensive revocation scenarios |
| 6 | Canvas selection, layer editing, insertion, drag/drop, clipboard, history and width presets | Rendered component thumbnails, true magnification and full conflict/presentation regression matrix |
| 7 | Sources, typed module fields, parent references, additive migration, conditional workflows, flow views, themes and variants | Cross-module transactions, external events, asset provenance and general migration mapping |
| 8 | Results, Locate, graph and frame, recent counts, timing chart and layout review | In-app pixel diffs, network and frame timelines, durable evidence and separate deployment approval lanes |
| 9 | Studio focus, formatting, outline, details, media summary and second editor host | Shared docking and commands, revision history UI and full collaborative/IME regressions |
| 10 | Local slots, profiles, activity shortcuts and reversible Design/application dock transfer | Editing Workbench features beyond panel geometry, general capability registration and complete recovery testing |
