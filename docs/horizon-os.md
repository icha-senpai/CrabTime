# Horizon OS

Open **Lab → Horizon OS** in the Windows or browser build. Home uses the `Horizon.os - Home` frame from `Horizon Welcome.penpot`. GPUI renders the imported text, vector icons, card paints and original image fills. The desktop layout keeps the export's three columns; narrower windows move the squad and contracts below the operation and bulletin, then stack the cards.

All seven Horizon pages use the Welcome navigation geometry. The selected tab changes its highlight and underline without changing the label widths or moving neighboring links. Home and Operations share the GPUI layer renderer and brand assets. Home uses its own hangar image, squad banner, and emblem. The export's nominal frame is 1920 × 924, but its footer extends past that edge; the scrollable dashboard keeps the footer visible.

Select **Join** or **Leave** to change the operation's sample signup count. **Details**, **Read more**, **View squadron**, and the contract controls open local details. The dossier reflects the current signup. No account, live game data, voice connection, or SpaceTimeDB instance is required; the signup resets when the app closes.

The [bundled assets](../assets/horizon-os/README.md) preserve the mockup's artwork and type without fetching HTML, fonts, or images at runtime. This is a standalone Lab tab, not the [Horizon skin package](byoui-lab.md).

## Native Penpot Operations import

From Horizon Home, open **Operations** for the native GPUI rendition of `Horizon Operations.penpot`. The navigation bar works the same way on both pages: choose **Home** to return, or select any other destination directly. The Operations calendar, filters, and signup button remain visual only.

At **1920 px and wider**, Operations preserves the original **1920 × 1178** composition for fidelity comparison. Below that, GPUI reflows the imported content. The angled navigation moves below the logo and account when it no longer fits beside them. The calendar, filters, and joined operations keep their original sidebar panels until **1140 px**, then move below the schedule.

Below **800 px**, all Horizon pages share a compact header. Tap the cyan line or logo to expand the vertical tool rail over the page. The hamburger opens Horizon navigation, including **Home**. Tap the same control again or tap the page outside the overlay to close it. On Operations, the imported rail icons and operation controls are visual only. Other Horizon pages keep their existing local tool actions.

See [Penpot to GPUI](penpot-to-gpui.md) for the supported layer types, extraction commands, shared media checks and safe reimport order. The runtime draws individual elements, not a frame SVG or HTML view.

For a visual check, capture the Operations viewport at 1920 CSS pixels wide and device scale factor 1. Crop out CrabTime's tabs, then compare the 1920 × 1178 region with the frame thumbnail in the archive, excluding the thumbnail's extra bottom row. Compare at 1:1 before testing reflow. GPUI's native glyph rasterization, gradients, and image sampling can differ from Penpot's renderer.

In the Chromium GPUI capture at 1:1, the average absolute difference from the Penpot thumbnail was **4.29 out of 255 per RGB channel**. The import matches the frame's layout but is not pixel-identical.

## Header and responsive layout

The [shared masthead](../crates/ui/src/lab/horizon_welcome.rs) pairs the seven
tab layers with `Page::NAV`. In the full header, the notice and settings icons
open local details and the account target goes to Members. These controls do
not read Journal credentials or change account settings.

| Width measured | Behavior at and above the threshold | Below |
| --- | --- | --- |
| Horizon page · 800 px | Persistent side rail and desktop header | Compact header, menu and overlay rail |
| Header **available after gutters** · 1728 / 1220 px | Original header at 1728; inline, scaled as needed from 1220 | Navigation below the account row until compact mode |
| Home **available after gutters** · 1120 / 735 px | Three columns at 1120; main content above a side-by-side squad and contracts row from 735 | One stack |
| Operations **page** · 1920 / 1140 px | Original frame at 1920; reflowed schedule beside sidebar from 1140 | Sidebar panels below schedule |

The shared navigation is already reused in Rust. The operation card, section
heading, progress bar and accent panel are [component candidates](component-library.md),
not palette entries. Use [data modeling](data-modeling.md) before interpreting
any sample label as a requirement for Horizon 2.
