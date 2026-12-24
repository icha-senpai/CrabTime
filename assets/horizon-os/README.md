# Horizon OS assets

The portal symbol, wordmark, hangar, squad background, and squad crest are the embedded image bytes from the supplied `uxpilot-export-12-21-26.fig`. Each was matched to its named image layer in the Figma export. The Lab bundles them so the UI does not depend on Figma or the earlier HTML reference's CDN. These images are separate from the CrabTime MIT code license; this repository does not assert a license for the supplied artwork.

The Barlow Condensed and Share Tech Mono font files come from the [Google Fonts repository](https://github.com/google/fonts/tree/main/ofl). Their respective SIL Open Font License notices are included in this directory.

`welcome-layers.json` comes from the `Horizon.os - Home` frame in `Horizon Welcome.penpot`. It shares the byte-identical symbol and wordmark with Operations. `welcome-media-3.webp` through `welcome-media-5.webp` are the Welcome hangar, squad banner and emblem respectively. The frame thumbnail is not bundled.

`operations-layers.json` is the imported layer tree for `NOVA.os - Operations Redesign` in `Horizon Operations.penpot`. `operations-media-0.webp` is the portal symbol, `operations-media-1.webp` is the wordmark, and `operations-media-2.webp` is the ship hangar photo. They are the original Penpot image fills, not screenshots of UI regions. GPUI renders the rest from the layer data. See [Horizon OS](../../docs/horizon-os.md) for reproduction.
