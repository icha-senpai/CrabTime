# CrabTime component library and themes: Horizon OS

**Status: design direction and roadmap.** Horizon Home and Operations are the
first design sources. The Horizon OS palette, component contracts and import
workflow described here are proposed, not a list of features already in the
Builder.

The goal is to make it as easy to reuse a card as it is to reuse a whole
[portable module](portable-modules.md). An author should be able to take the
Horizon contract card, put it in a maintenance dashboard, connect a work-order
record and an approved action, and keep the design without importing Horizon's
pages, sample data or database.

## Starting point

| What exists | What it gives us | What is still missing |
| --- | --- | --- |
| [Horizon OS](horizon-os.md) | Native GPUI layers from the Welcome and Operations Penpot exports, responsive layouts, shared navigation and local interactions | A reusable catalog of the individual parts, independent of the imported frame tree |
| [Workbench](ui-workbench.md) | A component gallery, local editing, bindings, preview and publishing through a shared renderer | Horizon presets, editable compositions, nested slots and portable templates |
| [Local skins](byoui-lab.md) | A validated palette and a few geometric treatments that can change without republishing a layout | The broader typography, spacing, imagery and component variants described below |
| [App architecture](app-architecture.md) | Typed intents, a shared session and platform-specific ways to open a destination | A common contract for discovering, embedding and upgrading reusable pieces |

The **Horizon OS pages**, the **Horizon skin** and a **Horizon OS Builder
category** are different things. The pages are working examples. A skin changes
the look of supported controls. A library category lets authors insert and
configure pieces, even in a layout that uses another theme.

## What an author should be able to insert

| Unit | Owns | Example |
| --- | --- | --- |
| Token | A named design decision | Accent color, heading font, panel radius |
| Element | A visual part with no business behavior | Divider, icon, image fill, angled edge |
| Component | A reusable control or display with a defined interface | Toggle, capacity counter, segmented progress bar |
| Composition | Components arranged in named, editable slots | Operation card with a title, countdown, meter and actions |
| Template | A starting layout made of editable instances | Operations dashboard, marketplace, Databank landing page |
| Module | A complete capability with host and data requirements | Studio authoring and publishing |

Prefer a variant or preset when the meaning and behavior are the same. A cyan
Join button and an outlined Details button need different styling and action
bindings, not two unrelated implementations of keyboard activation. A calendar
is a component in its own right: it owns date navigation and grid behavior
that a styled button cannot provide.

## Builder library

Keep ordinary controls easy to find under **Essentials**, **Layout**, **Data**,
**Inputs**, **Navigation** and **Feedback**. Add **Horizon OS** as a curated
category alongside them. Search should find the same registered item by its
generic name or its Horizon preset name.

```text
Builder
├── Components
│   ├── Essentials / Layout / Data / Inputs / Navigation / Feedback
│   └── Horizon OS
│       ├── Foundations and elements
│       ├── Cards
│       ├── Panels and containers
│       ├── Controls
│       ├── Data display
│       └── Navigation and HUD
├── Templates
│   └── Horizon OS
└── Modules
    └── Publishing Studio
```

### Catalog candidates from Welcome and Operations

These are extraction candidates. Seeing a control in an export does not mean
it is already interactive, bound to a table or ready for publication.

| Card preset | Editable content and slots |
| --- | --- |
| Hero operation | Background image and wash, signup state, title, schedule, location, countdown, leader, comms, capacity, primary and secondary actions |
| Operation row | Time, status, title, category, location, leader, progress, signup and overflow actions |
| Joined operation | Date and time, title, location, membership state and destination |
| Priority contract | Priority, reference, expiry, title, description, reward, contributor count, progress and action |
| Squadron spotlight | Banner, emblem, name, commander, recruitment state, membership, description, open positions and destination |
| Pinned announcement | Urgency, title, body, author, timestamp, illustration and Read more action |
| Compact announcement | Icon, category, title, author, timestamp and destination |
| Restricted record | Publicly permitted summary, lock indicator and access explanation; never send private text merely to obscure it visually |

| Panel or container | Configuration |
| --- | --- |
| Standard panel | Surface, padding, radius, border and child slots |
| Accent panel | Semantic tone, left edge, gradient and content |
| Section header | Technical heading, stretching divider, count and optional action |
| Content tray | Child order, spacing, wrapping and empty state |
| Calendar | Month, week start, time zone, selected day, event markers, legend and day-selection intent |
| Filter panel | Available categories, selected values, single/multiple selection and clear action |
| Recruitment panel | Angled number badge, label, supporting text and action |
| Detail panel | Summary, expanded content, actions and close behavior |

| Family | Individual candidates |
| --- | --- |
| Controls | Primary cyan button, secondary outline button, pill button, circular icon button, toggle, dropdown, filter chip, overflow menu, expand/collapse control |
| Feedback | Status badge, notification dot or count, priority indicator, online presence, connection state, restricted state |
| Data display | Segmented progress bar, percentage, capacity counter, countdown, currency or reward, date/time block, user identity |
| Navigation | Angled tab bar, active underline, brand block, collapsible tool rail, hamburger, mobile overlay, account and notification area |
| HUD and decoration | System telemetry strip, signal strength, decorative dividers, angled badges, background gradients, grid, image overlays, footer telemetry |
| Templates | Welcome dashboard, operations dashboard, contract marketplace, squadron recruitment, announcement board, calendar sidebar, account dashboard, Databank landing page |

Templates must expand into editable parts. An author should be able to remove
the bulletin, move contracts to the left, replace the hero with a recruitment
card, or change one action without detaching the entire page from the library.

## Theme design

### Horizon foundation

Use semantic names in components, not palette literals. These are proposed
starting values drawn from the two designs, not a new skin file format.

| Token or family | Horizon starting value | Use |
| --- | --- | --- |
| `canvas` | `#07141C` | Page background |
| `surface` | `#18232F` | Panels and trays |
| `card` | `#1E2A36` | Grouped records |
| `text.primary` | `#E0F2FE` | Main labels and body |
| `text.secondary` | `#A9C6DA` | Supporting information |
| `accent` | `#67E8F9` | Selection, links and key controls |
| `success` | `#6EE7B7` | Joined, available or confirmed |
| `warning` | `#FCD34D` | Attention or approaching expiry |
| `critical` | `#FDA4AF` | Urgent notices and critical priority |
| `type.heading`, `type.body` | Barlow Condensed, weights 400–700 | Titles, labels and prose |
| `type.technical` | Share Tech Mono, regular | Telemetry, compact metadata and identifiers |
| `radius.panel` | 12 px | Default card and panel corners |
| `space` | 8, 12, 16, 24, 32 px | Control gaps, card padding and section separation |

Also define foreground-on-accent, borders, focus rings, disabled colors,
gradient stops, icon sizes and text line heights. Test them in context:
a color that works on a solid card may be illegible over a bright photograph.
Use an image wash where needed. Never rely on color alone to communicate
priority, access or selection.

### How appearance resolves

1. The component defines the semantic roles it needs and a usable fallback.
2. The host or workspace selects a theme. A Horizon preset requests a named
   treatment, such as an accent panel or technical section header.
3. The author may override supported properties on an instance. Keep token
   references intact unless the author explicitly chooses a fixed value.
4. A local skin may override only the roles allowed by the runtime. Validate
   the resulting combinations and preserve trusted confirmation and recovery
   controls. Missing or incompatible styling must have a visible fallback.

Keep the current [version 1 skin restrictions](byoui-lab.md) until an explicit
versioned change is reviewed. A palette package is not permission to download
fonts, run scripts, load arbitrary URLs or install native extensions. Bundle
approved assets with provenance and license notices. A generic preset must
work without the Horizon logo or other supplied artwork.

**Appearance never changes behavior or authority.** Changing themes must not
reset selection, edit a draft, redirect an action, change a record source or
grant a permission. A component should work under both Horizon and After Dark
without duplicating its business logic.

## Component contract

Each registered item should answer the following questions before it appears
in the palette. The exact Rust API and serialization format are open.

| Contract | What to declare |
| --- | --- |
| Identity | Stable type ID, version, display name, category, search aliases and compatible runtime versions |
| Properties | Typed fields, required values, defaults, validation, allowed overrides and sample content |
| Slots | Named children, allowed types, order, cardinality and what happens when a slot is empty |
| Data | Literal, bound, computed or local values; supported field types; record key and repeat source |
| Intents | Named events and typed payloads, such as selection, navigation or a request to perform an approved action |
| Presentation | Destination, default way to open it, supported host overrides and failure behavior |
| State | What belongs to the instance, view, preview session or server; stable keys for repeated items |
| Appearance | Semantic tokens, supported variants, icon and asset requirements, fallbacks |
| Layout | Minimum usable width, wrapping, growth, stacking, clipping and scroll ownership |
| Accessibility | Role, accessible name, keyboard behavior, focus order, status text and touch target |
| Lifecycle | Preview fixtures, missing-data behavior, compatibility, upgrade rules and tests |

Keep the reusable component independent of `Portal`, `Journal`, the Builder
inspector and Penpot node positions. An import adapter can identify a group
by its source ID. A saved application instance needs its own stable identity
so two copies do not share selection, expanded state or pending actions.

### Worked example: one card, two applications

| Input | Horizon contract | Maintenance work order |
| --- | --- | --- |
| Title | Quantanium Haul | Replace warehouse lighting |
| Category | Hauling | Maintenance |
| Priority | Critical | Urgent |
| Reward | 480,000 aUEC | $1,200 |
| Progress | 3 of 6 contributors | 2 of 4 technicians |
| Expiration | In 2 days, 6 hours | Friday, 5 PM |
| Primary action | Accept contract | Assign technician |
| Appearance | Horizon priority card | Same preset, different bindings |

The card receives display values and emits an intent with the selected record
key. The host resolves the action and checks whether it is available; the
server authorizes the actual write. The card does not open a database
connection or assume that a reward represents a payment.

For a capacity meter, bind the count and capacity once. Compute the percentage
and segment fill from those values. Treat missing or zero capacity explicitly;
do not divide by zero or silently label it “full.” Keep the actual count
visible if it exceeds capacity. Similarly, calculate a countdown from a start
time and clock, not a database write every second. Recruitment openings are a
separate input: **96 / 200 members** does not explain **8 open slots**.

## Interaction and responsive layout

Share behavior where the contract is the same, not simply because two
controls look alike. The following are requirements for the library; the
exact shared control API still needs a separate design discussion.

- Preserve keyboard activation, visible focus, accessible labels, disabled
  state and meaningful feedback. Decorative elements should not add tab stops.
- Separate **what opens** from **how it opens**. Choose the destination once,
  then page, expandable panel, drawer, modal or separate window. Allow a browser
  popup and a native window to be different host presentations of one intent.
  Report a blocked popup rather than silently substituting another layout.
- Preview must exercise the actual presentation. Use isolated sample state
  for simulated writes; live-row preview does not imply write authority.
  An explicitly configured test database is a separate future option.
- Model loading, empty, offline, stale, pending, rejected, unconfirmed and
  permission-denied states where applicable. Never imply success before
  confirmation or blindly retry an uncertain write.
- Use available **container width**, not only window width. A card in a drawer
  may be narrow even on a large monitor. Wrap text, move metadata and stack
  sections before reducing type sizes. Keep small icons and controls legible.
- Treat the full Penpot frame as a visual reference, not a single scalable
  image. Test the original composition and narrower layouts separately.

Horizon provides concrete regression cases: the navigation geometry must
stay stable as the active underline changes; the header must blend into the
page background; the seven-column calendar must preserve date order; and on
mobile the cyan line/logo opens the tool rail as an overlay while the
hamburger opens navigation. Neither overlay should move the content below it.
See [Horizon OS](horizon-os.md) for the current page breakpoints. They are
not universal breakpoints for every component.

## Builder workflow

1. **Browse.** Filter by family or theme, search for “contract” or “progress,”
   and inspect a real GPUI example in wide and narrow containers.
2. **Insert.** Add the preset to a section or named slot. Give the instance a
   fresh ID. Show sample values as samples, not as live records.
3. **Configure.** Edit labels, variants, assets, slots and responsive rules.
   Bind a single record or repeat over a collection with a stable key.
4. **Connect.** Pick approved actions and destinations. Choose presentation
   independently. Surface missing bindings and unsupported capabilities.
5. **Exercise.** Use the same renderer as the published workspace. Try long
   labels, empty collections, unavailable images, read-only access, connection
   loss, keyboard navigation and host-specific presentations.
6. **Publish and upgrade.** Validate the definition on client and server.
   Store component and preset versions, bindings and overrides. Keep a
   last-known-good layout and a trusted recovery path. A layout rollback
   must not undo business records.

Copying a composition should remap internal instance references, preserve
shared token references and prompt for unresolved external destinations or
providers. Never copy credentials, private records, pending requests or a
user's transient selection into a template.

## From Penpot to the library

Use the original export, not a traced screenshot. Read the hierarchy, named
groups, text, paints, vector paths, image fills and layout constraints. Match
repeated structures to existing components before proposing a new type.
For example, four contract articles with different titles suggest one repeated
card, not four separately maintained controls.

Name meaningful groups such as `Next Operation`, `Operation Row`, `Calendar`
and `Joined Operations`. There is no need to name every divider or progress
segment. Optional annotations could make intent more precise:

| Proposed layer annotation | Interpretation to review |
| --- | --- |
| `Operation Title [bind:operations.title]` | Bind text to a field |
| `Contract Card [repeat:contracts]` | Repeat a composition over records |
| `Join [action:join_operation]` | Request an approved server action |
| `Details [open:operation_details]` | Target a named destination |
| `Operation Details [present:drawer]` | Suggest how the destination opens |
| `Countdown [computed:time_remaining]` | Derive a display value locally |

These are examples of a possible convention, **not syntax supported by the
current importer**. Explicit annotations should outrank guesses but still
require validation. A design cannot establish authorization or business rules.

On reimport, propose a reviewable diff: matched components, new candidates,
token changes, changed text or assets, unresolved bindings, and potential
schema or migration requirements. Preserve local edits and flag conflicts.
Review changes to a shared token across all affected screens. Never turn an
import into an automatic deployment, permission change or destructive update.

## Delivery sequence and acceptance checks

| Phase | Deliverable | Proof |
| --- | --- | --- |
| 1. Foundations | Inventory the two exports, map tokens, agree on shared behavior and define the component contract. | A theme swap changes styling without changing selection, intent payloads or authority. |
| 2. Reusable elements | Extract section headers, panels, buttons, badges and segmented meters. | The gallery and an existing Horizon page render the same implementations at multiple widths. |
| 3. Compositions | Build the priority card, operation hero, announcements, squadron card and calendar from reusable parts. | The same priority card works with contract and work-order fixtures, without Horizon-specific data access. |
| 4. Builder category | Register Horizon presets, properties, slots, bindings, previews and compatibility checks. | An author can insert two cards, configure them independently, publish, reopen and restore a prior layout. |
| 5. Editable templates | Compose Welcome, Operations and a Databank layout. Integrate portable modules where needed. | Moving or removing one part does not break unrelated bindings. The Databank can host Studio without copying Journal internals. |
| 6. Import assistance | Match new Penpot groups, propose changes and reconcile updates. | Reimporting an unchanged export produces no changes. An edited export preserves local overrides or reports conflicts before applying anything. |

### Decisions to settle before implementation

- Which behaviors are universal, and which should be configured per control?
  Include focus restoration, keyboard shortcuts, confirmation, dismissals,
  selection and pending-action handling.
- Which style properties are author-editable, which inherit from the host,
  and which remain protected for accessibility and trusted UI?
- Should inserted presets follow future library changes automatically or
  require an explicit version upgrade? How are local overrides reconciled?
- How should the layout format represent nested slots, repeated records and
  computed values while staying bounded and compatible with older clients?
- What evidence is enough to suggest a component match on reimport, and
  which decisions always require human review?

The measure of success is reuse: a change to a shared component should improve
each host that adopts it, without forcing that host to adopt Horizon's data,
branding, permissions or application shell.
