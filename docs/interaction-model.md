# Interaction model

**Implemented for Builder layouts.** A button describes what to do. A
navigation action also identifies a destination and how to present it.
Neither the presentation nor the skin grants permission to change data.
This guide concerns layout previews, not Journal's article preview or a
schema publisher's artifact review.

## From click to result

1. The [layout contract](../crates/domain/src/lab.rs) validates IDs, action
   types, bindings and destination references. A screen ID is not a URL or
   a window handle. Reordering a screen need not change its identity.
2. The [renderer](../crates/ui/src/lab/render.rs) emits a typed intent.
   Filtering and selection change view state. Opening a screen resolves the
   current platform's override, otherwise the default. **Use default** removes
   the override; it does not copy the current default into it.
3. **Page** navigates in place. **Expandable panel** reveals inline content;
   **Drawer** and **Modal** present content over the current view.
   **Popup / window** asks the host for a separate surface. A blocked browser
   popup is reported rather than silently changing the chosen presentation.
4. A mutation is handled according to the surface below. On the published
   path, an accepted click is not a committed result. Check the reducer
   outcome and observed state separately in **Workspace → Inspector**.

## Write authority

| Surface | Selection and navigation | Mutation behavior |
| --- | --- | --- |
| Builder · Sample data | Real presentation, including detached views | Increment/reset, incident assignment and inventory approval operate on local samples. No native record simulation. |
| Builder · Live rows | Same behavior over subscribed data | No counter or record writes, even for an admin. |
| Published Workspace | Same behavior for available destinations | No simulation. Only authorized, current actions may commit. |

Previewing never publishes a layout. **Publish draft** is a distinct admin
operation with an expected base revision. The [server](../server/src/lab.rs)
checks publication and counter authority. For [workflow actions](../server/src/workbench.rs)
the server also checks the role, layout revision, node action and record
revision. A stale assignment is not success; an approval cannot partially
reserve stock. A reader can inspect records without acquiring write access.
Do not retry a write with an unknown outcome on reconnect.

## Detached view lifetime

The [host](../crates/ui/src/lab/detached.rs) retains the session and draft.
The child owns its navigation and selection. Sample changes are visible to
the parent, not to a second client. The [browser bridge](../apps/web/src/popups.rs)
exchanges snapshots and intents with a same-origin document, not a new login.
Windows uses another GPUI window in the same application.

Switching preview data or replacing the draft changes the preview generation
(`preview_epoch`). A detached view from the old generation must not act on
the new one. A published child belongs to its published revision, not to the
latest layout that happens to reuse the same IDs. Reopen the destination after
replacement. See [regression checks](validation.md#layout-and-horizon-regression-checks).

## Open decisions

**Deferred for shared controls.** Existing actions such as inventory
confirmation and skin-preserved keyboard activation are precedents, not a
universal specification.

| Topic | Decision to make before standardizing |
| --- | --- |
| Buttons and shortcuts | Activation keys, key repeat, double clicks, disabled explanations and shortcut conflicts |
| Focus and keyboard traversal | Initial focus, trapping, Escape/Back priority, restoration when the opener disappears and cross-window behavior |
| Help | Tooltip timing, keyboard and touch alternatives, and persistent help for complex actions |
| Confirmation | Which changes need explicit confirmation, trusted wording and undo versus irreversible actions |
| Pending and failure states | Busy indicators, cancellation, duplicate suppression, retry and unknown results |
| Drag and drop | Handles, targets, auto-scroll, cancellation and equivalent keyboard reorder |
| Mobile gestures | Tap targets, dismissal, swipe versus scroll and non-gesture alternatives |
| Accessibility | Roles, labels, reading order, announcements, contrast, reduced motion and supported assistive technology tests on both hosts |

Record each decision with a concrete flow, failure case and platform check.
Do not infer accessibility support from a screenshot or color contrast alone.
