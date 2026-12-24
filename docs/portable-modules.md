# Portable CrabTime modules: Studio to Horizon 2

The [application module runtime](application-modules.md) implements a bounded
record, form and workflow contract. Its Document field uses the Studio editor.
That is not the full publishing, media and collaboration package described below.

**Status: design direction and roadmap, not an implemented module API.** See
[App architecture](app-architecture.md) for what runs today and
[Studio and publishing](blog.md) for the existing Journal behavior.

## The goal

When we build Horizon 2's organization Databank, we should be able to bring over
CrabTime Studio, connect it to the organization's identity, content store,
permissions and navigation, and start writing articles. We should not have to
copy the Journal shell, rewrite the formatting toolbar, or maintain a second
autosave and collaboration engine.

That is the test for modularity across CrabTime: **can another application take
a working feature, connect a few well-defined pieces, and leave the feature's
internals alone?** A shared, versioned dependency is preferable to a fork. If a
team copies the source instead, its dependencies, assets, tests and upgrade
instructions should travel with it.

## What should be reusable?

| Level | What travels | Example |
| --- | --- | --- |
| Foundation | Design tokens and shared interaction conventions | Horizon colors, fonts, spacing, focus and disabled states |
| Component | A single configurable control | Button, progress bar, rich-text field |
| Composition | Several components working together | Contract card, calendar panel, editor with toolbar |
| Feature | Stateful behavior and its UI | Draft management, media selection, notifications |
| Module | A capability with an explicit host contract, tests and any required server support | Publishing Studio, organization management |
| Application | Selected modules, policies, branding and destinations | CrabTime Journal, Horizon 2 |

These are levels of reuse, not a requirement to build six layers for every
button. A **template** is an editable starting layout made of these pieces.
Inserting a Databank template should let the author move the library, remove
a panel or change a binding without forking Studio.

## Ten rules for new and extracted modules

1. **Own feature state.** The shell mounts views and asks whether it is safe to
   leave or restart. It does not inspect editor buffers or pending writes.
2. **Declare dependencies.** List required services, optional capabilities,
   compatible versions, assets and data requirements. No hidden app globals.
3. **Communicate through contracts.** Use typed inputs, events and commands,
   not access to another feature's private state or `Context<Journal>`.
4. **Separate appearance from authority.** A skin can change how Publish looks,
   never who can publish or where a write goes.
5. **Support embedding.** A user-facing module must fit inside a host view.
   It cannot assume ownership of the window, navigation history or main loop.
6. **Ship data requirements with the module.** Include validation, tables,
   reducers, scoped views, subscriptions, policy hooks and migration guidance.
7. **Borrow the host session.** One app drives the connection and reconnects.
   Mounting a feature or opening a second window does not start another driver.
8. **Expose capabilities to the Builder.** Describe what can be inserted,
   configured, bound and previewed without exposing arbitrary executable code.
9. **Test independently.** Provide a small host that exercises the public
   integration contract without starting the entire CrabTime application.
10. **Preserve existing data.** Version stored documents and module contracts.
    Test upgrades with existing records, not just empty databases.

Use Rust module boundaries first. Split out a crate when it makes a capability
independently usable or prevents a dependency on the host. A portable feature
does not require a separate process, database or runtime plugin loader.

## Studio is the reference implementation

The same implementation should be available at three sizes:

| Embed | Included | Example use |
| --- | --- | --- |
| Editor only | Document editing, selection, keyboard and IME input, undo/redo | Member biography, contract description |
| Editor and toolbar | Editor plus formatting and configured media controls | Operation briefing, bulletin, after-action report |
| Publishing Studio | Authoring, private drafts, autosave, conflict resolution, preview, publishing, library and reader; optional collaboration | Journal or organization Databank |

The first two modes should accept a document and report edits without needing
an article table, publishing permission or a database connection. A reader
should also be embeddable without loading the authoring UI.

### What belongs inside the package

This is a proposed ownership map, not a required directory move:

```text
modules/studio/
  module.toml       identity, versions, entry points and capabilities
  README.md         host wiring, defaults, upgrade and recovery instructions
  domain/           document format, article, draft, revision and validation
  editor/           rich-text field, selection, formatting and history
  ui/               toolbar, library, preview, reader and authoring views
  client/           save lifecycle, subscriptions, collaboration and conflicts
  server/           tables, views, reducers and host policy integration
    migrations/     versioned changes, backfills and verification
  assets/           default styling, icons, fonts and license notices
  tests/            unit, contract, authorization and upgrade coverage
  examples/         standalone host and embedded integration
```

The package should own the meaning of a draft, the difference between saving
and publishing, and how to reconcile concurrent edits. The host should own what
an organization is, which roles it recognizes, how people sign in, and where a
published article appears.

### Host connections

Requirements below apply to **full publishing**, not to a text field. The
host may satisfy several connections with one adapter.

| Connection | Host supplies | Missing or unavailable |
| --- | --- | --- |
| Identity and session | Authenticated author, session changes, connectivity | No authenticated writes. Public reading only where policy explicitly permits it. |
| Content provider | Scoped article and draft queries, revision-aware saves, publication and acknowledgements | Do not enable publishing without a provider. On disconnection retain the working copy and report unsaved state. |
| Authorization | Read, edit, publish and any supported delete or moderation capabilities | Deny by default. Server checks the caller and resource on every protected operation. |
| Navigation | Resolve open article, open library, close editor and publication events | Require destinations for enabled flows; never assume Journal URLs. |
| Workspace or organization | Scope for records, subscriptions, presence and media | A single-workspace host may declare a default. A missing organization must never fall back to a public workspace. |
| Theme | Host tokens, control styles and typography | Use Studio defaults. Document meaning stays the same. |
| Media | Pick, validate, store and retrieve permitted attachments | Disable unsupported insertion; preserve existing references when editing. |
| Collaboration | Peer presence, cursors and shared edit synchronization | Single-user editing; retain revision checks so stale saves cannot silently overwrite work. |
| Notifications | Delivery for events such as publication | Show results inside Studio even without external notification delivery. |
| Restart protection | Host lifecycle callback that checks for unsaved or unconfirmed work | Expose the safety check regardless; a host with automatic updates must honor it. |

An optional provider being absent at setup is different from losing it during
an edit. A failed connection must not switch a private draft to another store,
report an unconfirmed save as successful, or blindly replay a publication.

### The same feature in two hosts

| Decision | CrabTime Journal | Horizon 2 Databank (proposed) |
| --- | --- | --- |
| Workspace | Journal | Current organization |
| Readers | Public published feed | Authorized organization members |
| Authors and publishers | Journal editor policy | Separate organization capabilities for writing and publishing |
| Organization of content | Archive and article links | Databank categories, guides and policies |
| Appearance | After Dark | Horizon OS |
| After publication | Journal article | Organization-scoped Databank article |

Both hosts use the same editor, toolbar, document format, draft lifecycle,
preview, collaboration logic and reader. Studio asks whether a caller can
publish in a workspace. It never hardcodes a role such as “Commander.”

**Example: publish a Databank guide.**

1. The host opens Studio with an organization scope, current session and
   destinations. Studio subscribes only to content available in that scope.
2. An author edits a private draft. Saving changes the draft, not the article
   members currently read. Preview renders the working copy through the reader.
3. Publish submits the draft identity, scope and expected revision. The server
   verifies the authenticated caller, membership, publication permission,
   ownership and revision before committing.
4. Studio reports the confirmed article ID and revision. Horizon resolves the
   article destination. A rejected or uncertain result keeps the working copy
   available for reconciliation rather than navigating as if it succeeded.
5. Changing organizations or losing membership invalidates old subscriptions,
   detached views and cached private content. Never carry an edit into another
   organization's workspace. Define a safe recovery policy for unsaved work
   before enabling organization switching.

## SpaceTimeDB: portable server code, shared deployment

Compose the selected Rust server modules into a single SpaceTimeDB module by
default. This preserves shared identity, transactions and relationships. A
second application can include the Studio server package without also taking
CrabTime's Lab tables, Journal-specific access policy or release infrastructure.

Studio supplies the content schema, reducer logic, validation, scoped views,
subscription requirements and migrations. The host supplies membership and
role policy. The server must enforce **read isolation as well as write
authorization**. Filtering a public Journal subscription in the Horizon client
is not an organization-private Databank. Include drafts, article bodies,
attachments, search results and presence in isolation tests.

For an upgrade, compare the module requirements with the deployed schema and
document versions. Identify additive changes, required backfills, compatibility
windows and recovery steps. For example, introducing workspace ownership
requires an explicit mapping for existing Journal records, checks for unowned
rows and tests that old articles remain readable. Do not infer that existing
public posts belong to a private organization.

Rehearse changes on a disposable database with representative records. Verify
record counts, content, revisions, permissions and reconnect behavior before
seeking deployment approval. A layout rollback does not undo a schema migration
or a published article. Keep deployment approval and recovery outside editable
layouts.

## Builder integration

The proposed **Module Library** sits alongside components, compositions and
templates. For example, an author could insert a Horizon card, a calendar
panel, a Databank page template, or the complete Publishing Studio.

A module manifest should declare a stable ID, version and compatibility range;
available embeds; required and optional services; typed inputs, actions and
events; theme and asset requirements; server schema and migration versions;
and preview support. The exact manifest syntax and Rust API remain open.
Start with a registry of approved implementations compiled into the host.

When an author inserts Studio, the Builder should:

1. Offer **Editor**, **Editor + toolbar**, **Reader** or **Publishing Studio**.
2. Show only the connections that embed requires. Bind the current session,
   workspace, content provider, permission policy and destinations. Offer media,
   collaboration, notifications and theme where supported.
3. Show missing requirements, incompatible versions and any proposed database
   changes before enabling the affected capability. A layout may select an
   approved policy; it cannot grant a permission.
4. Preview real navigation and presentation: page, drawer, expandable panel,
   modal, browser popup or native window. Keep write authority separate. Use
   sample state or an explicitly selected test database, never implicit live
   writes. Report unsupported or blocked presentations.
5. Save the module ID, compatible version and bindings with the layout, not
   tokens, private data or a duplicate implementation. Require separate review
   for server changes and layout publication.

### Penpot and the Horizon library

See the [component library and themes roadmap](component-library.md) for the
catalog, theme tokens, Builder workflow and extraction criteria.

Use [Horizon Home and Operations](horizon-os.md) as sources for reusable
components, not as indivisible page images. Extract the shared visual tokens
and make **Horizon OS** a Builder category for cards, panels, controls, data
displays, navigation, HUD elements and editable templates.

A contract card, for example, can expose title, category, priority, reward,
progress, expiration and action bindings. The same card could display a hauling
contract in Horizon or a maintenance assignment elsewhere. Neither the visual
preset nor a Penpot layer name should dictate a database table.

Longer term, importing a revised design could propose an **application diff**:
matched components, new patterns, bindings, actions, schema changes, migrations
and unresolved business rules. Give explicit annotations precedence over guesses.
For example, “96 / 200 members” and “8 open slots” cannot safely be treated as
the same capacity calculation. Flag the ambiguity rather than inventing a rule.
No import should automatically deploy code, alter data or grant access.

## Starting point and roadmap

Today `crates/studio` provides the editing surface, not a portable publishing
system. Journal still owns authoring state, save coordination and presence.
The shell and session are separate, the layout renderer emits typed intents,
and the Builder already supports interactive presentation previews. Those are
starting points. The module registry, portable Studio contract, organization
Databank and module upgrade lifecycle described here are **not yet built**.

| Phase | Work | Evidence needed to finish |
| --- | --- | --- |
| 1. Define the contract | Specify ownership, host services, manifests, capability negotiation, versions and failure behavior. | A host can identify all required connections and reject an incomplete configuration before mounting. |
| 2. Extract Studio | Separate Journal policy, routes and appearance from authoring, reading, publishing, media and collaboration. Package the SpaceTimeDB integration. | Existing Journal documents, private drafts, publishing, conflict handling and restart protection still work. |
| 3. Prove portability | Mount the same implementation in Journal, a Horizon OS Databank integration and a standalone test host. | No duplicated editor or toolbar, no Journal dependency in the other hosts, no second connection driver, and no cross-workspace access. |
| 4. Apply the pattern across CrabTime | Extract other capabilities where a second consumer or independent test justifies the boundary. | A host can include or omit a feature without unrelated code or schema changes. |
| 5. Integrate the Builder | Discover, configure, insert, preview and version modules. Make more of the Builder itself composable. | An author can assemble a Databank from registered pieces, reopen the layout, and upgrade it without losing content or the trusted recovery path. |

Candidates for phase 4 include the article reader, media, collaboration,
identity and permissions, navigation and presentation, notifications, search,
component library and themes, layout runtime, Builder, schema designer, Penpot
importer, updater and diagnostics. This is a reuse inventory, not a mandate to
turn every item into a separate crate.

### Portability acceptance checks

- Embed a rich-text field in an operation briefing with no publishing backend.
  Add the toolbar without importing Journal routes or credentials.
- Create, privately save, preview, publish and reopen an article in each full
  host. Verify that a later draft does not replace the published version.
- Exercise images, concurrent edits, conflicts, disconnect during save,
  reconnect and a restart request with unsaved work. Repeat without optional
  providers and check their documented fallbacks.
- Open a second view on Windows and in a browser. Confirm that the original
  session owns writes and that draft state survives navigation.
- Attempt reads and writes from another organization and after role revocation.
  Verify server rejection independently of what the UI displays.
- Upgrade a populated test database and an older saved layout. Check document
  fidelity, access boundaries and the recovery procedure.

Before implementing Horizon 2, decide who can read, author, review and publish;
how categories and draft visibility work; who owns media; and what happens to
unsaved drafts when membership changes. These are host policy decisions, not
defaults to bake into Studio.
