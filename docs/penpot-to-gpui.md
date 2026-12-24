# Penpot to native GPUI

**Implemented for two specific exports.** This is an offline extraction step
followed by Rust layout and interaction work, not a general Penpot loader.
A flattened SVG or screenshot is a useful comparison image, not a successful
native conversion. The app ships the [layer trees, media and fonts](../assets/horizon-os/README.md).

## Inputs and outputs

| Export / exact frame name | Nominal size | Bundled result |
| --- | --- | --- |
| `Horizon Operations.penpot` · `NOVA.os - Operations Redesign` | 1920 × 1178 | `operations-layers.json`, `operations-media-0.webp` through `-2.webp` |
| `Horizon Welcome.penpot` · `Horizon.os - Home` | 1920 × 924 | `welcome-layers.json`, `welcome-media-3.webp` through `-5.webp`; reuses Operations slots 0 and 1 |

The current JSON contains 772 Operations layers (169 with text) and 711 Home
layers (106 with text), counting the roots. These are review baselines, not
required counts. Home starts at `(10, 23)` in the export; compare relative
coordinates, not raw page origins. Its footer extends below the nominal frame.

## What the importer preserves

The [Python importer](../scripts/import-operations-penpot.py) opens a ZIP,
checks `manifest.json` for `penpot/export-files` version 1, indexes page and
media JSON by ID and expects one matching named root. It follows `shapes` in
order, skipping hidden children. It writes nested layer IDs, names and
resolved bounds. Renaming a root, changing the expected dimensions or
changing the distinct image count (three or five) requires review.

| Input | Conversion and limits |
| --- | --- |
| Frames, groups and rectangles | Keep hierarchy, bounds, clipping, supported uniform corners, strokes and fills. Selected geometry uses `selrect`; transforms are not generally supported. |
| Text fragments | Preserve positioned text, ink, pixel size, weight and font box. Penpot's y is the box bottom, not the baseline. Normal, left-to-right Barlow Condensed 400/500/600/700 and Share Tech Mono 400 are supported; unresolved line breaks fail. GPUI shapes the text. |
| Vector paths | Convert explicit `M`, `L`, `C`, `Z` segments into layer-relative moves, lines, cubics and closes for GPUI path drawing. Do not assume arbitrary SVG syntax. |
| Image fills | Resolve opaque WebP references through media metadata to `objects/<mediaId>.webp`. Retain original bytes. Check cover cropping, aspect ratio and clip edges in the renderer. |
| Paint and effects | Supports solid, axial linear and radial paint, specific borders, outline-like shadow and the known guide mask. Not a general compositor. Blur, flips, unsupported blend modes and unknown layer types are rejected. |

The [layer renderer](../crates/ui/src/lab/horizon_operations.rs) provides drawing
primitives, not business logic. [Welcome](../crates/ui/src/lab/horizon_welcome.rs)
maps individual header children to tabs, notices, settings and Members.
[Operations reflow](../crates/ui/src/lab/horizon_operations_reflow.rs) rearranges
the imported pieces. Rust chooses [breakpoints and interactions](horizon-os.md);
the importer does not infer them from absolute positions.

## Reimport without overwriting local work

1. Keep the original archives and record the design revision. Check local
   asset and Rust changes first. Use Python 3.10+ with no extra packages.
   From the repository root, stage both exports in a fresh directory:

   ```powershell
   $stage = Join-Path 'target' ('penpot-' + [guid]::NewGuid().ToString())
   python -B scripts/import-operations-penpot.py '<path-to-Horizon Operations.penpot>' --output-dir $stage
   if ($LASTEXITCODE) { throw 'Operations import failed' }
   python -B scripts/import-operations-penpot.py '<path-to-Horizon Welcome.penpot>' --home --output-dir $stage
   if ($LASTEXITCODE) { throw 'Welcome import failed' }
   ```

2. Import Operations first: Welcome checks both shared brand images for byte
   equality **after** writing its JSON. A failed directory can be incomplete.
   Never promote partial output. Compare staged JSON and WebP hashes with
   `assets/horizon-os/`. Keep licenses, typefaces and unrelated assets intact.
3. Inspect changes to child ordering as well as names, IDs, bounds, fonts and
   media slots. Rust uses positional child access; a reordered group can bind
   a valid action to the wrong label even when the script succeeds. Reconcile
   those bindings by hand. Replace only reviewed generated files.
4. Build both clients, compare the [native frame](horizon-os.md#native-penpot-operations-import)
   before testing narrow layouts, then run the [interaction checks](validation.md#layout-and-horizon-regression-checks).
   Record archive/frame, viewport, device scale, renderer, mismatched regions,
   approximations and any unsupported layers. A low average error alone does
   not establish correct typography, click targets or scrolling.

## Proposed reusable extraction

Compare repeated groups across frames, starting with the shared header.
Separate fixed structure from content slots, state, spacing, typography and
semantic colors. Match existing controls before introducing new presets.
For example, a capacity bar needs a value and maximum, not a dependency on
an Operations table. Review token aliases and raster-only details separately.
Preserve local overrides in the diff; never infer a reducer or permission
from a label. See the [component roadmap](component-library.md) for Builder
registration, editable templates and future import decisions.
