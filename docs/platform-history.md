# CrabTime: where the ideas came from and where they lead

CrabTime started with a question about the runtime: **can one Rust application
show the same shared change on Windows and in a browser?** The question now
is about authorship: **can someone using that application change what it
does, share the change with a team and recover safely if it fails?**

Those are different achievements. A counter updating on two screens proves
that data travels. It does not prove that a team can safely install, change
and maintain an application. The [platform TODO](platform-todo.md) tracks
the work between those two points.

## Our own history

The commits below are checkpoints in repository order. A commit records
source, not necessarily an installed release. The original
[Experimental Lab roadmap](CrabTime_Experimental_Lab_Roadmap_v0.1.md) and
[BYOUI specification](CrabStack_BYOUI_Design_Specification_v0.1.md) preserve
the early proposals; the [Lab map](lab-implementation.md) tracks their status.

| Checkpoint | What changed | What it taught us |
| --- | --- | --- |
| [Integration proof](https://github.com/icha-senpai/CrabTime/commit/4caeb86) | Counter and notes exercised the path from a user action to a shared update. | Establish what the server committed and what the peer saw before claiming synchronization. |
| [Shared Journal defaults](https://github.com/icha-senpai/CrabTime/commit/d6d1368) → [collaborative Journal](https://github.com/icha-senpai/CrabTime/commit/7cd3dcd) | A real writing application put private drafts, concurrent edits, reading and publication on the same foundation. | Saving work and releasing it to an audience must be separate decisions. A lost connection cannot be treated as a rejected save. |
| [SpaceTimeDB 2.19](https://github.com/icha-senpai/CrabTime/commit/f14b7df) → [Lab, shared drafts and BYOUI](https://github.com/icha-senpai/CrabTime/commit/1c0ecfc) | The Lab made the interface itself a versioned definition. Invited editors could propose changes; clients could vary appearance. | The same workflow can have different presentations. A skin cannot grant authority, and editing a definition need not grant publication rights. |
| [Browser schema and Horizon OS](https://github.com/icha-senpai/CrabTime/commit/8ed93d7) → [native presentations and state ownership](https://github.com/icha-senpai/CrabTime/commit/95bb062) | The browser could propose constrained schema changes on disposable data. Two Penpot designs exercised native layout and reflow; secondary views exercised session ownership. | A convincing picture is not an editable component, and an editable component is not yet a data model. A second window need not create a second session. |
| [Verification and gates](https://github.com/icha-senpai/CrabTime/commit/1d12843) → [Workbench design](https://github.com/icha-senpai/CrabTime/commit/64a031f) | Runtime observations, dependency analysis and visual comparisons gave the ten-phase design a way to describe success. | A declared control, a painted control and a working action are three separate claims. |
| [Workbench integration](https://github.com/icha-senpai/CrabTime/commit/f82ffb2) · Dev 12 baseline | The docked Workbench joined Design, Data, Logic, Style, Verify, Monitor and Publish. Applications could carry tools, geometry, conditions and styling. Studio gained focus mode. | Workbench capabilities can be offered to authored apps while recovery and permissions remain outside them. Most business operations were still chosen from a fixed set. |
| [Application modules](application-modules.md) · source work after Dev 12 | Typed fields, generated forms, bounded expressions, server-executed workflows, retained records and reviewed team copies extend the package. Panel geometry can travel back into Design. | Authors can define new record behavior without a new Rust reducer per operation. A module key still names shared storage, not an independent installation. |

The last row describes the source tree at the time of writing. It does **not**
mean Dev 12 includes the new module runtime. The [release channel](releases.md)
updates clients; a SpaceTimeDB module upgrade and an application publication
are separate operations.

## Earlier systems worth learning from

These are historical comparisons, not a claim that CrabTime descends from
their source code or that every resemblance was a deliberate influence.
Each system made a different part of building software unusually accessible.

### Smalltalk at Xerox PARC — changing the environment you inhabit

In the 1970s Smalltalk brought a programming language, graphical environment
and development tools together. In the Computer History Museum's
[Dan Ingalls demonstration](https://www.computerhistory.org/collections/catalog/102738723),
he changes selection highlighting and scrolling in the running system.
His [history of Smalltalk through Squeak](https://doi.org/10.1145/3386335)
explains how the environment evolved across generations.

**CrabTime today:** a user can arrange an application's panels and explicitly
apply the geometry back to Design. The Inspector, dispatcher and renderer
are still Rust implementations. Moving a panel is not the same as changing
how that panel works.

**Where we want to go:** design an Inspector in Workbench, use it to inspect
another feature, then revise the Inspector itself. Unlike an unrestricted
live environment, an authored panel must not be able to remove the native
reset path or approve its own installation. See **SELF-1**.

### HyperCard — getting from a page to an interactive tool

Apple's [1987 HyperCard demonstration](https://www.computerhistory.org/collections/catalog/102639150)
and the museum's [account of card stacks and HyperTalk](https://computerhistory.org/blog/quicktime-and-the-rise-of-multimedia/)
illustrate a short path from arranging content to linking cards and scripting
buttons. The author could start with the thing a reader would see.

**CrabTime today:** screens, controls and destinations provide a similar
starting point. A layout button can open a page, expandable panel, drawer,
modal or secondary window. The module editor can define conditional record
changes, but its generated forms and ordinary layout controls still have
different placement and editing paths.

**Where we want to go:** let an author select a visible field, discover what
it reads and change its behavior without losing context. Keep the work as
direct as editing a card while making shared effects explicit. A click in
Design selects; a simulated click changes sample state; a live write requires
server permission. See **BUILD-1**, **IDE-1** and **FLOW-1**.

### Visual Basic — forms, controls and event handlers

The original Visual Basic arrived in [1991](https://learn.microsoft.com/en-us/shows/visualstudiodocumentary/visual-studio-documentary-part-one).
Ken Spencer's [retrospective](https://learn.microsoft.com/en-us/archive/msdn-magazine/2001/july/happy-10th-birthday-visual-basic)
describes the combination of an extensible toolbox, placing controls on
forms and responding to events. The useful unit of reuse was something an
author could place and configure, not just a source file.

**CrabTime today:** Insert, Layers and Inspector cover part of that loop.
The module runtime adds types, inputs, assignments, conditions and rejection.
It is less expressive than a general programming language. A module cannot
load an arbitrary extension into the desktop or database process.

**Where we want to go:** let authors reuse a component's events, data needs,
tests and failure behavior along with its appearance. New host services
should be explicit, versioned capabilities. A missing service should be
visible before installation, not discovered by clicking a broken button.
See **APP-2**, **BUILD-2** and **MOD-1**.

### Microsoft Access — keeping data and application design together

The [Access object model](https://learn.microsoft.com/en-us/previous-versions/office/developer/office-xp/aa188215%28v=office.10%29)
brings tables, queries, forms, reports and behavior into one authoring
environment. Its [relationship documentation](https://learn.microsoft.com/en-us/office/vba/access/concepts/structured-query-language/define-relationships-between-tables-using-access-sql)
is a useful benchmark for what it means to model related records rather
than simply display a list.

**CrabTime today:** Data can add typed fields. Parent references link records
inside one module. It can backfill a new field and refuse changes that would
discard populated fields. These module records live in bounded snapshots;
they are **not** a generated relational table per module. The separate
[browser schema Lab](browser-schema.md) really does compile and install
native tables, but only through a disposable publisher.

**Where we want to go:** an author should be able to model projects, tasks,
inventory and approvals together, see who can read each record and review
the effect of a schema change. Cross-module transactions, query design and
reporting are gaps, not features we should imply from the existence of a
Data tab. See **ACL-2**, **LIFE-1** and **FLOW-2**.

## One example that shows the difference

Consider an operator requesting the last docking kit. The historical
comparisons suggest four useful questions:

1. **HyperCard:** can the person who understands the request build the screen
   and link it to the next step?
2. **Visual Basic:** can they see what pressing **Approve** will do and reuse
   that behavior on another form?
3. **Access:** can they express the relationship between the request, its
   requester and the stock record?
4. **Smalltalk:** when the approval tool itself is awkward, can they inspect
   and improve it from the same environment?

CrabTime adds a fifth test: **what happens when two people click at once,
one disconnects and the app changes before they reconnect?**

There are three distinct answers in this repository:

- The [built-in workflow](../server/src/workbench.rs) already implements
  specific request and stock behavior in Rust. This proves that the server
  can protect a transaction, not that an author can construct it.
- The [authored Inventory starter](../crates/domain/src/lab/runtime/templates.rs)
  can test and decrement a field on one record. The [runtime](../crates/domain/src/lab/runtime.rs)
  checks types and revisions; the [server](../server/src/modules.rs) checks
  the caller and resolves the installed program. This proves useful behavior
  can be authored, not that arbitrary multi-record work is possible.
- **The next proof** is to build the original request-and-stock transaction
  entirely through Workbench. Two clients compete for one unit. Only one
  wins; the loser sees why. A reconnect does not issue it again, and restoring
  an earlier screen does not put the unit back. That would connect the
  platform's authoring, concurrency, verification and recovery goals in one test.

## What we are aiming for

The goal is not to reproduce any one predecessor. It is to make a shared
application understandable and editable by the people using it, without
letting an edit silently change who can see data or who can deploy code.

| Horizon | Evidence that would change our assessment |
| --- | --- |
| Next: independent applications | Install the same package twice with isolated records; upgrade one, roll it back and inspect the outcome on a second client. |
| Then: portable features | Mount the same collaborative Studio in Journal and a private Horizon 2 Databank under separate policies. Prove both allowed and denied reads. |
| Then: controlled self-authoring | Build a real Workbench tool using the application capabilities, use it to improve another tool, and recover from a bad change without editing source or restoring a database. |
| Graduation into CrabStack | A second host and developer can repeat the result from a documented contract, with measured costs and no dependency on Journal-specific state. |

For implementation order and code locations, use the [platform TODO](platform-todo.md).
For the original standard of proof, see [Graduation into CrabStack](CrabTime_Experimental_Lab_Roadmap_v0.1.md#9-graduation-into-crabstack).
