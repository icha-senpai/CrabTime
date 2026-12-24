# Project vision

**Approved direction.** Build and customize CrabTime from inside CrabTime,
and make the useful parts portable to other applications.

Today CrabTime is a collaborative writing and publishing application plus an
experimental Lab. The target is a modular application-building platform using
Rust, GPUI and SpaceTimeDB. It should be possible to start with a design, reuse
existing features, connect approved data and actions, and change a running
application without giving a layout unrestricted control of the host.

## How the pieces fit

| Role | Today | What would prove the next step |
| --- | --- | --- |
| Journal | Working reference for private editing, collaboration and public publication | Upgrade Studio without losing existing drafts, articles or access boundaries. |
| Horizon OS | Native design and interaction testbed using two Penpot exports and local sample state | Reuse a card and its visual language in a different workflow without copying the whole page. |
| Builder and runtime | Bounded layouts, interactive previews, publishing, rollback and some editable navigation | Assemble an editable application from registered components, templates and features, with a trusted way back. |
| SpaceTimeDB Lab | Typed actions, stable projections and reviewed schema experiments on disposable data | Explain and verify a migration against existing records before any persistent deployment. |
| Horizon 2 Databank | Future integration target, not a deployed service | Embed the same Studio used in Journal under organization-specific read and publishing policies. |

CrabTime is where these ideas are exercised. [CrabStack](https://github.com/icha-senpai/CrabStack)
is the intended home for parts that prove reusable. A roadmap entry alone
does not justify moving code, adding a crate or creating another database.

## The intended authoring experience

1. Start blank, choose a template or import a design. Identify existing
   components before adding new ones. Keep text and layout editable.
2. Connect properties to data and actions. Show the difference between a
   field already available, a calculated value and a proposed schema change.
3. Open the real destination in preview. Try the appropriate browser or
   Windows presentation without silently writing to live data.
4. Invite collaborators for scoped changes. Review the actual definition or
   compiled artifact, not just an image of the result.
5. Publish through the appropriate authority. Observe the change in another
   open client. Recover a prior layout without undoing committed business data.

This sequence is a goal, not one existing end-to-end command. Today the
[Penpot import](penpot-to-gpui.md), [local Builder](ui-workbench.md),
[shared draft](agent-workbench.md) and [schema publisher](browser-schema.md)
are separate paths. Automatic design-to-schema conversion, portable module
installation and unrestricted self-editing are **not implemented**.

## Boundaries that must survive self-editing

Editable layouts cannot grant roles, select arbitrary deployment targets,
execute unreviewed code or remove recovery controls. An organization-private
article must never depend on a client filter over a public feed. The ability
to publish a layout is not permission to publish an article, install a server
module or ship a client release.

See [development principles](development-principles.md) for implementation
choices, the [Lab map](lab-implementation.md) for current gaps, and the
[module](portable-modules.md) and [component](component-library.md) roadmaps
for the two levels of reuse.
