# CrabTime documentation

Start with the task, not the roadmap. The [repository README](../README.md#run-on-windows)
owns installation, pinned prerequisites and the first isolated Journal. Run
commands from the repository root unless a guide specifies another directory.
Use disposable data for Lab experiments; building a client is not permission
to publish a module, change the shared Journal or activate a release.

## Current guides

See the [UX initiative, baseline audit and acceptance scorecard](ux-initiative.md).

| I want to… | Start here | Scope |
| --- | --- | --- |
| Test load, revocation and interrupted sessions | [Operational readiness](operational-readiness.md) | 100-client recovery, Studio write guards and known limits |
| Understand the technical claims or reproduce a result | [SpaceTimeDB and GPUI FAQ](faq.md) | Architecture, contention, snapshot costs, browser rendering and open tests |
| Write, collaborate, preview or publish an article | [Journal and Studio](blog.md) | Draft privacy, editor credentials, conflicts, article publishing and upgrades |
| Arrange tools, edit a canvas or publish an application | [Workbench guide](workbench-guide.md) | Activity shell, commands, project slots, publication boundaries and phase coverage |
| Build an app with private records and typed workflows | [Application modules](application-modules.md) | Forms, visual expressions, role checks, schema evolution and rollback |
| Trace a route, subscription or pending write | [App architecture](app-architecture.md) | Shell, session, feature ownership, detached views and recovery |
| Build a target or extend a feature | [Build and extend](build-and-extend.md) · [Compatibility](compatibility.md) | Source map, target matrix, bindings and SDK constraints |
| Try the original server-driven counter | [Dynamic UI Lab](dynamic-lab.md) | V1 example, isolated Lab admin and revision rollback |
| Compose a workflow or test a popup | [UI workbench](ui-workbench.md) · [Interaction model](interaction-model.md) | V2 screens, actions, previews, presentation and write boundaries |
| Check a draft or inspect a rendered component | [Verify a layout](verification.md#verify-a-layout) | Local checks, dependency impact, GPUI observations and JSON reports |
| Inspect Studio, Horizon or a popup | [Native and detached verification](verification.md#native-features-and-secondary-windows) | Named regions, child geometry and revision scope |
| Analyze a Rust edit or compare captures | [Source graph](verification.md#source-dependency-analysis) · [Visual suite](verification.md#automated-screenshot-comparisons) · [Publication gates](verification.md#enforced-publication-gates) | Offline CLI, Chromium capture and blocking checks |
| Invite an agent to edit a draft | [Shared draft](agent-workbench.md) | Scoped edits, review and human publication; not the local Builder draft |
| Change one client's look | [BYOUI Lab](byoui-lab.md) | Local skin, validation and restore |
| Use or reimport the Horizon designs | [Horizon OS](horizon-os.md) · [Penpot to GPUI](penpot-to-gpui.md) | Page behavior, original assets, extraction and responsive fidelity |
| Plan a data change | [Data modeling](data-modeling.md) | From a visible requirement to a reviewed schema and migration plan |
| Exercise a real schema change | [Browser schema](browser-schema.md) · [Native Lab](native-lab.md) | Disposable publisher or Equipment handoff; not production deployment |
| Check results or reproduce failures | [Validation](validation.md) · [Diagnostics](diagnostics.md) | Recorded runs, regression checks and local crash evidence |
| Package or activate a client release | [Releases and Setup](releases.md) | Signed client delivery, distinct from database or layout publication |

## Direction and decisions

| Document | Status | Question it answers |
| --- | --- | --- |
| [Project vision](project-vision.md) | Approved direction | What should CrabTime become, and what would prove it? |
| [Platform history and comparisons](platform-history.md) | Historical and comparative | What did earlier tools make possible, what has CrabTime proved, and where does it differ? |
| [Platform TODO](platform-todo.md) | Proposed priorities | What needs implementation, where does the code live, and how will we know it works? |
| [Development principles](development-principles.md) | Approved direction | What should a new feature own and how should it integrate? |
| [Workbench design](workbench-design.md) | Approved direction | How should the creative environment, activities, commands and writing experience fit together? |
| [Workbench roadmap](workbench-roadmap.md) | Approved direction | In what order should we build the ten phases, preserve existing work and verify each change? |
| [Lab implementation map](lab-implementation.md) | Partial, by area | Which parts of the original plans exist, and what remains? |
| [Portable modules](portable-modules.md) | Approved direction | How could Studio serve both Journal and a future Horizon 2 Databank? |
| [Component library and themes](component-library.md) | Approved direction | How could a Horizon card become a reusable, editable Builder preset? |
| [Verification architecture](verification.md) | Partial | What can the local layout verifier check, and what evidence should travel with a feature? |
| [Interaction decisions](interaction-model.md#open-decisions) | Deferred | Which shared behaviors still need product decisions? |

Keep the two original v0.1 documents as **historical design inputs**, not
current API references: [Experimental Lab roadmap](CrabTime_Experimental_Lab_Roadmap_v0.1.md)
and [CrabStack BYOUI specification](CrabStack_BYOUI_Design_Specification_v0.1.md).
Track progress in the implementation map rather than rewriting those originals.

## Status vocabulary

| Status | Meaning |
| --- | --- |
| Implemented | Present in this source tree; not necessarily released or deployed. |
| Verified | Exercised under stated conditions. See the specific run, target and limitations. |
| Partial | A working subset exists. The missing part must be named. |
| Approved direction | Agreed goal, not a promise that an API, schema or schedule is settled. |
| Proposed | A candidate design or example awaiting a decision. |
| Deferred | Intentionally left for later discussion or implementation. |
| Historical | Evidence or design context for an earlier version. |
| Superseded | Replaced by a newer approach; follow the linked replacement. |

Status applies to the claim, not necessarily the whole document. For example,
real popup presentation is implemented; a general plugin registry is not.
When behavior changes, update its owning guide and the implementation map.
Record new evidence in Validation rather than editing old numbers. Cross-link
the canonical instructions instead of copying commands into every roadmap.
