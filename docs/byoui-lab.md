# BYOUI Lab: apply a local skin

Two CrabTime clients can open the same published workspace with different looks. The skin changes the drawing, not the layout revision, the selected record, or the rules that authorize actions.

## Try Horizon

1. Use the [disposable Lab setup](dynamic-lab.md#disposable-demo-on-windows). In the Windows admin, open **Lab → Builder**, load the sample workspace, and publish it. Open a second client, or the browser, on the same database and stay on **Workspace**.
2. Select an incident in Windows. Open **Appearance → Preview Horizon sample**. To load a different package locally, copy its JSON text and choose **Preview pasted package**. [Horizon](../assets/horizon.skin.json) is a complete editable example, not a special-cased skin. Preview does not allow record or counter writes.
3. Choose **Apply to this client** and close the Appearance panel. The incident stays selected. With the **Assign to me** button focused, press Enter or Space. Both clients see the assignment; only one uses the skin.
4. Open **Appearance → Restore previous look**. The layout revision and the new assignment are unchanged.

## What a package can change

Version 1 is a single JSON document, limited to 8 KiB, with a package ID, name, version, palette, panel style, and action trim. It can use plain panels or chamfered panels (`cut` from 4 to 24 pixels), and plain or bracketed action buttons. Text/status colors must meet 4.5:1 against the relevant backgrounds; visible borders must meet 3:1 against the three palette backgrounds. Incompatible, oversized, or malformed packages are rejected before activation.

The registry is deliberately small: the existing GPUI renderer draws the palette and geometric treatments, and retains the runtime's text, keyboard activation, focus, disabled state, and rectangular hit targets. Chamfered panels have rectangular layout bounds with padded content; the corners are **paint geometry**, not clipping or shape-aware hit testing. Confirmation and the Appearance controls use trusted runtime styling. Skins are local to the current client session, are not transmitted to SpaceTimeDB, and can restore one previous look. This experiment does not load scripts, URLs, fonts, SVGs, or native extensions.
