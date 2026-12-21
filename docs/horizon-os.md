# Horizon OS

Open **Lab → Horizon OS** in the Windows or browser build. The native GPUI tab recreates the supplied `Horzion_OS.html` mockup, including the operation board, bulletin, squad spotlight, priority contracts, and portal navigation. It uses three columns on wide displays and stacks the sections on narrow ones.

The `uxpilot-export-12-21-26.fig` layer tree provides the palette, type families, and proportions for the dashboard. The wide layout follows the supplied screenshot; narrower windows reflow the same components rather than rendering a fixed-size Figma frame.

Select **Join** or **Leave** to change the operation's sample signup count. **Details**, **Read more**, **View squadron**, and the contract controls open local details. The dossier reflects the current signup. No account, live game data, voice connection, or SpaceTimeDB instance is required; the signup resets when the app closes.

The [bundled assets](../assets/horizon-os/README.md) preserve the mockup's artwork and type without fetching HTML, fonts, or images at runtime. This is a standalone Lab tab, not the [Horizon skin package](byoui-lab.md).
