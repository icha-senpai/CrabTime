# CrabTime app architecture

CrabTime has one GPUI shell and one SpaceTimeDB session per running app. A route mounts a feature view; it does not create a new session or a fresh copy of the feature's work.

| Owner | Responsibility |
| --- | --- |
| Shell (`crates/ui/src/lib.rs`) | Journal/Lab route, browser history, mounting retained views, and the update prompt. It asks each feature whether restarting would lose work. |
| Session (`crates/ui/src/session.rs`) | Connect, restore identity, drive `next_update`, and route the typed snapshots and acknowledgements. Journal reconciles drafts after receiving the matching rows and acknowledgements in the same update. Lab subscriptions do not run journal autosave. |
| Journal | Reader and archive, search, Studio's working copy, save/replay/conflict handling, and editor presence. `crates/studio` stays the reusable text editor, without journal transport or publishing logic. |
| Lab (`crates/ui/src/lab.rs`) | Feature tabs and the published workspace. Publication and record writes use the active revision and the existing SpaceTimeDB permissions. Builder owns its working copy and sample preview state; Shared Draft has its own review and publication lifecycle. |
| Sandbox and Horizon | Independent GPUI views. Sandbox owns notes and the shared test counter. Horizon owns local navigation, overlays and scrolling. Home has sample signup and details. Operations shares working navigation but its calendar, filters, rail icons and signup are artwork, not business actions. See [Horizon behavior and breakpoints](horizon-os.md). |
| Platform hosts | Windows credentials and windows; browser history, picture picker, and popups. A secondary layout view has its own navigation and record selection, not its own database connection or authoring draft. |

## Three ways into GPUI

| Input | Who supplies behavior? | Example |
| --- | --- | --- |
| Rust-authored view | Feature code and host services | Journal mounts the editor and owns article saves. |
| Validated layout | The installed renderer interprets a bounded vocabulary; the host handles intents. | Gallery, Builder preview and published Workspace |
| Imported Penpot layers | Rust explicitly binds actions and reflows geometry. Layer names grant no capability. | Horizon Home and Operations share [native artwork and header geometry](penpot-to-gpui.md). |

These are not three application runtimes. A Penpot export is not a publishable
layout, and the Studio toolbar is not yet a Builder component. The
[component roadmap](component-library.md) targets shared controls across these
paths. The [module roadmap](portable-modules.md) goes further: move reusable
authoring behavior behind host contracts while leaving Journal policy, routes
and publication scope with the host. Retained views are a starting point, not
proof that the whole feature can already be transplanted.

## Layouts, presentations, and authority

The renderer consumes a layout, projections, and view state. Its typed intents report navigation, filtering, record selection, or a button action. It does not inspect the Journal, open a window, or call a reducer.

In **Lab → Builder**, choose **Presentation test → Use layout** to exercise the same destination five ways. For a button in your own layout, use **Properties → Button action** to select a destination, then **Open as** to choose page, expandable panel, drawer, modal, or a separate window. Separate window means a native GPUI window on Windows and an actual popup in the browser. Browser and desktop overrides inherit the default unless you set them. If a browser blocks the popup, CrabTime reports that instead of opening a different surface.

**Sample data** simulates the counter, incident assignment, and inventory approval locally. A popup uses the same preview sample state as its parent. **Live rows** shows the subscribed data without granting preview buttons write authority. Published controls still pass through the current-revision and role checks in the app and SpaceTimeDB. A replaced draft or published revision invalidates its detached view.

Windows mounts detached views in the existing GPUI application. The browser mounts the same renderer in a separate document: GPUI Web supports only one window per document. The same-origin popup bridge passes render snapshots and intents, not credentials, a database handle, or draft write authority.

## What layouts can edit

**Outline → Workspace chrome** enables screen tabs and sets their order. **Builder tool order** sets which tool starts first and the order of Outline, Properties, and Add. Definitions cannot remove those tools, the top-level Lab tabs, publication checks, or the admin's **Workspace → Layout tools → Restore previous layout**. See the [Builder walkthrough](ui-workbench.md) and [interaction rules](interaction-model.md).

Existing layout definitions still load without changes. Before publishing new presentation or chrome settings to a shared database, upgrade the server module and clients together; older clients do not understand the new fields. Rollback restores a layout as a new revision and does not roll back business records.

## Regression walkthrough

Use a [disposable database](validation.md#repeat-the-smoke-test), not the shared journal.

1. Open Studio and leave an unsaved edit. Go to **Lab → Builder → Presentation test**. Open a separate detail view and increment its sample counter. Verify the parent preview sees the change and the database counter does not.
2. Disconnect the test proxy while the detail view stays open. Sample actions should still run. Restore the proxy, check that the original session goes Live, and return to Studio to verify the unsaved edit is still there.
3. Try the other presentation modes, including a browser-blocked popup. Switch to **Live rows**: the chosen presentation must still open, but record and counter writes must be unavailable in preview.
4. Open **Lab → Horizon OS → Operations** and compare the native GPUI frame to the Penpot reference. Check that calendar and signup do nothing, then use the shared header to return Home. Repeat using the compact menu.
