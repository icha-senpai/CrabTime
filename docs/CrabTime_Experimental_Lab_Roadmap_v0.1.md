# 🦀 CrabTime — Experimental Application Laboratory
## Development roadmap and foundations for CrabStack

**Version:** 0.1  
**Date:** December 19, 2026  
**Status:** Proposed technical direction  
**Repository:** [icha-senpai/CrabTime](https://github.com/icha-senpai/CrabTime)  
**Successor project:** [CrabStack](https://github.com/icha-senpai/CrabStack)

---

## 1. Vision

**Build and customize CrabTime from inside CrabTime.** The goal is for people and invited agents to create lasting features in the CrabTime they use every day: change its screens, navigation, and appearance; define native SpaceTimeDB tables; and build workflows with reviewed, authorized actions. Open the same app tomorrow and the feature, its configuration, and the records it created should still be there.

That includes the Builder itself: eventually it should be possible to rearrange its workspace or add a panel using the same tools it provides. Keep a recovery path outside editable layouts so a broken Builder can be restored. Restoring a layout should not undo records or roll back the database schema.

**CrabTime proves that the technology works. CrabStack packages the proven technology into a platform other developers can use.**

The journal remains a working reference app. The **Lab** can stay a collection of isolated demos today: each experiment answers a specific technical question without putting the journal’s data at risk. The demos are steps toward lasting features in CrabTime, not a claim that the everyday app is already self-editable.

The long-term objective is a reusable, GPU-accelerated native application runtime with server-defined interfaces, relational application state, locally responsive interaction, and first-class AI integration. CrabTime is the place to test individual pieces of that vision without prematurely committing CrabStack to unstable APIs.

### Design principles

- Retain Rust, GPUI, and SpacetimeDB as the core experimental stack.
- Preserve the existing native Windows and browser clients as useful comparison targets.
- Prefer a universal renderer and reusable components over application-specific UI forks.
- Keep persistent and shared business state authoritative on the server.
- Keep latency-sensitive visual state local to the client.
- Make every action typed, permission-controlled, and observable.
- Test performance, correctness, accessibility, and failure recovery before generalizing.
- Keep experimental workloads isolated from the existing journal's persistent data.
- Document both successful and unsuccessful experiments; do not turn benchmarks into unsupported production claims.

## 2. Existing foundation

CrabTime already serves as a useful baseline rather than an empty test repository. Its documented architecture includes a shared Rust document model, GPUI UI, SpacetimeDB client bindings, native Windows client, and a WebAssembly browser client.

Current repository documentation reports:

- Real-time collaborative writing with changed-block synchronization.
- Shared drafts, editor permissions, presence, publication snapshots, and reconnect handling.
- Signed Windows development packages, browser builds, and release update workflows.
- An isolated 48-block draft benchmark with two embedded images and 12 browser editing sessions: all 504 tagged inputs persisted in the tested order, with no rejected saves in the trials.
- Under 150 ms simulated RTT and 10 Mbps downstream per session, a median 0.84-second final-revision convergence for the tested 12-editor burst.
- In a separate six-browser trial, a one-block text edit decreased total network traffic from 2.56 MB to about 11 KB after switching to changed-block updates (approximately 99.6% less traffic).

These are repository-reported local test results, not independent production adoption, independent verification, or demonstrated capacity limits. Retain the original benchmark conditions and rerun them after significant architectural changes.

References: [README](https://github.com/icha-senpai/CrabTime/blob/main/README.md) and [validation notes](https://github.com/icha-senpai/CrabTime/blob/main/docs/validation.md).

## 3. Proposed system organization

```text
                            CrabTime Lab
                                  |
                   Registry / experiment launcher
                                  |
      +------------+--------------+--------------+
      |            |              |              |
   Journal     Dynamic UI     Collaboration    AI workspace
   reference      Lab           canvas         + inspector
      |            |              |              |
      +------------+--------------+--------------+
                                  |
                   Shared GPUI component system
                   Local interaction / state layer
                   Validated UI protocol + actions
                                  |
                     SpacetimeDB client / cache
                                  |
                  Server reducers + subscriptions
                                  |
                  Isolated Lab data / assets / logs
```

This is a proposed logical architecture, not a claim that every crate or table already exists. Inspect the existing workspace before naming or restructuring modules. Prefer extending the current domain, UI, client, and server boundaries where practical.

Design the Lab launcher to discover registered experiments, display their setup and status, and open each in an isolated session. Experiments may share a renderer, reusable controls, telemetry, and protocol, but must not depend on one another's application-specific state.

## 4. Experimental roadmap

### Experiment A — Server-driven UI (foundation)

**Question:** Can a single installed GPUI runtime render changing application interfaces from validated relational data without application-specific frontend redeployment?

Represent the UI as a versioned, constrained interface description. A logical starting schema:

| Record | Purpose |
|---|---|
| Application / Screen | Stable application and route identifiers, current published revision |
| UI node | Stable ID, parent, ordering, supported component type |
| Node properties | Validated layout, style, content, accessibility, and widget configuration |
| Data binding | Authorized projection of application data into a component |
| Action binding | Typed action identifier and permitted parameter mapping |
| Interface revision | Atomic publication, schema version, history, rollback |
| Session state | Server-authoritative state shared across connected clients |

Start with a small component vocabulary: container, text, button, input, checkbox, list, grid, and image or asset reference. Add scrolling, tabs, dialogs, responsive layouts, conditional visibility, and theming after core semantics are stable.

Use stable node identities for retaining focus and ephemeral state across layout updates. Resolve parent-child ordering deterministically. Enforce limits on node counts, tree depth, property sizes, supported component types, and asset sources. Validate interface publication on the server and validate defensively in the client. Reject cycles and invalid bindings rather than failing the entire application.

**Demonstration:** Open the same experimental screen in three clients. Publish a layout or label change from the admin interface, observe each client update without reinstalling or rebuilding it, and retain valid local interaction state.

**Acceptance criteria:**
- Create, reorder, update, and remove nodes dynamically.
- Route between server-defined screens.
- Buttons dispatch typed, authorized reducer actions; no arbitrary remote code execution.
- Publish consistent interface revisions, reconnect to the latest revision, and roll back.
- Invalid definitions cannot crash the renderer or expose unauthorized state.
- Native and browser clients agree on core semantics; unsupported capabilities degrade explicitly.

### Experiment B — Application inspector (developer infrastructure)

**Question:** Can the system expose its own behavior in a way that developers and AI agents can diagnose?

Build a native debugging panel comparable in purpose to browser developer tools, but based on GPUI and SpacetimeDB:

| Panel | What to inspect |
|---|---|
| Element tree | Node identity, parentage, declared and resolved layout |
| State | Authorized local cache and projected application state |
| Network | Bytes transferred, message counts, subscription and reconnect activity |
| Actions | Typed invocations, transaction outcome, correlation IDs, errors |
| Subscriptions | Registered queries, row changes, scope and latency |
| Rendering | Instrumented frame timing, layout and update costs where available |
| Permissions | Available actions and safe authorization outcomes |
| AI activity | Proposed tool calls, approval decisions, and execution results |

Where an upstream framework does not expose a metric, add supported instrumentation or clearly mark it unavailable. Do not fabricate timings or infer private server values from incomplete client observations.

**Acceptance criteria:** A developer can trace a user action through the client, authorized reducer, committed state update, subscription notification, and visible result. Diagnostic capture is bounded, redactable, opt-in for exports, and excludes tokens, private document contents, or other secrets by default.

### Experiment C — Declarative component library (shared infrastructure)

**Question:** Can several distinct application types share a consistent accessible widget vocabulary?

Extract reusable primitive and composite components as they prove useful: inputs, menus, lists, virtualized grids, tooltips, split panes, dialogs, tabs, trees, and chart surfaces. Define typed property schemas, keyboard interactions, focus behavior, theme tokens, layout constraints, event contracts, and fallbacks.

**Acceptance criteria:** Introduce a new component once and use it from multiple declarative screens. Define component compatibility and a version-migration policy. Test keyboard navigation, text input/IME, focus retention, scaling, light/dark themes, and accessibility capabilities on supported targets.

### Experiment D — AI-controlled interface generation

**Question:** Can an AI agent build and operate applications through structured state and authorized actions instead of generating arbitrary frontend code or relying on screenshots and simulated clicks?

Expose a controlled API or optional MCP tool surface for:
- Discovering supported component types and their property schemas.
- Listing authorized data bindings and action signatures.
- Reading permitted application state and interface revisions.
- Creating and editing draft interface definitions.
- Validating a draft and previewing a rendered result.
- Requesting approval to publish or invoke consequential actions.
- Inspecting action outcomes and diagnostic traces.

Example prompt: *Create a server monitoring dashboard showing active connections, latency, and recent transactions.*

The model proposes structured records. A deterministic validator checks them. A preview shows the result before publication. Users review the change and may reject or undo it. Client agents must never receive broad database credentials merely because they can interact with an interface.

Treat text from applications and external content as untrusted data, not as instructions to the AI. Enforce least-privilege access on the server, audit modifications, restrict tool scopes, and require explicit approval for impactful actions.

**Acceptance criteria:** The agent creates a functional dashboard without editing Rust source or generating HTML; unsupported fields and unauthorized operations fail safely; a human can inspect, amend, approve, publish, and revert the draft. The interaction is observable through the inspector.

### Experiment E — Local prediction and reconciliation

**Question:** Can server-defined applications feel native even when network round-trip time is high or connectivity is interrupted?

Distinguish local visual state (hover, scroll, caret, window dimensions, intermediate drag positions) from authoritative state (permissions, publication, shared records, committed moves).

For reversible eligible actions, predict a local change, attach a unique operation ID, submit it to the server, and reconcile with the authoritative acknowledgment and revision. Handle rejected, duplicate, delayed, and conflicting actions without silently losing work. Do not optimistically confirm irreversible or security-sensitive outcomes.

Build a controlled transport impairment simulator with configurable latency, jitter, bandwidth, temporary disconnection, server restart, and connection interruption. Simulate corruption or duplication at appropriate protocol/test boundaries; do not incorrectly assume a reliable WebSocket transport delivers arbitrary out-of-order messages within one connection.

**Acceptance criteria:** Vary simulated RTT from 0 to 500 ms. Local-only interactions remain responsive; eligible predicted actions respond without waiting for RTT, and clients converge after acknowledgments or reconnection. Save conflicts and rejected actions remain visible and recoverable. Measure initial visual response separately from server acknowledgment and eventual peer convergence.

### Experiment F — Collaborative canvas

**Question:** Can the system support continuous spatial interaction and multiplayer collaboration, not merely text editing?

Build a small whiteboard or node graph featuring:
- Nodes, edges, sticky notes, selection, grouping, and simple asset references.
- Pan, zoom, dragging, resizing, and optionally rotation.
- Live cursor presence and selected-object indicators.
- Local interpolation and reconciliation during remote movement.
- Spatial indexing and viewport culling when object counts increase.
- Undo semantics that explicitly distinguish local changes from collaborative history.

Persist committed object changes separately from transient cursor and drag updates. Coalesce high-frequency presence events and bound their lifetime. Choose and document a conflict strategy; avoid premature promises of a universal conflict-free data type.

**Acceptance criteria:** Two or more authorized users can edit the same canvas; local pan and zoom do not depend on network round trips; concurrent moves converge according to a documented rule; reconnect restores committed state; large boards render without processing every off-screen object unnecessarily.

### Experiment G — Benchmark and failure laboratory

**Question:** Where do the rendering, synchronization, and database layers actually become bottlenecks?

Build reproducible automated workloads with raw results and repeatable commands.

| Scenario | Suggested test dimensions |
|---|---|
| Interface complexity | 100, 1,000, then 10,000 logical nodes; visible vs. virtualized |
| Collaboration | 2, 6, 12, then larger session counts such as 50 and 100 if resources allow |
| Data changes | Single-row edits, bursts, bulk updates, subscription fan-out |
| Documents | Small text, long rich documents, separately transferred large assets |
| Network | RTT, bandwidth caps, jitter, reconnect, server restart |
| Rendering | Native vs. browser; idle, scrolling, dragging, changing state |
| Runtime | Startup time, memory, CPU, supported GPU measurements |
| Reliability | Rejected operations, duplicate submission, recovery and persistence |

Track end-to-end latency (p50/p95/p99 with sample counts), frame time distributions, throughput, bytes per operation, memory, and correctness invariants. Record hardware, runtime versions, workload details, warm-up conditions, server/client placement, and measurement method.

These numbers are test dimensions, not capabilities already proven or guaranteed capacity targets. Increase load gradually in an authorized isolated environment.

**Acceptance criteria:** One documented command or script runs a reproducible scenario. Results include environment details, raw metrics, errors, and interpretation. Preserve regression comparisons against the journal benchmark and publish negative results as well as improvements.

### Experiment H — Application module registry

**Question:** Can the same runtime and protocol support multiple application categories without embedding application-specific rendering logic into the universal shell?

| Reference module | Capability under test |
|---|---|
| Existing journal | Rich editing, authorization and publication |
| Chat | Small, frequent state updates |
| Kanban | Ordered shared mutations and movement |
| Spreadsheet | Large tabular data, cell editing, virtualization |
| Whiteboard | Streaming presence, spatial layout and local input |
| Monitoring dashboard | Aggregated subscriptions and visualization |
| Inventory sandbox | Transactional integrity and simultaneous actions |
| File manager | Asset metadata, transfer and access controls |
| AI workspace | Schema discovery, safe tool calls, draft approval |
| Application builder | Dynamic interface composition |

Keep each module narrow and illustrative. Do not attempt to create full commercial-quality competitors to existing software. Each module should have a defined capability test, data scope, owner or session, and reset strategy. As the registry matures, identify what belongs in CrabStack and what remains reference application logic.

**Acceptance criteria:** At least three contrasting modules register behind a shared launcher, use the shared component and action protocol, and keep their own data/permissions isolated. Adding a new module does not require duplicating client connection or renderer infrastructure.

### Experiment I — Live application builder

**Question:** Can a human construct server-driven application interfaces visually using the same renderer as the applications?

Build a visual workspace with component palette, layout surface, tree, property inspector, data binding editor, action selector, preview mode, and validated publication. Support drag/drop ordering, reusable styles, screen-size previews, keyboard-accessible editing, and reversible operations.

The builder itself should increasingly consume the declarative protocol as that protocol matures. Do not make rendering the builder from its own protocol a prerequisite for the first version.

**Acceptance criteria:** A user creates a working form or dashboard, binds it to approved state and actions, previews it, publishes it to multiple connected clients, and rolls back a revision without requiring an application-specific frontend build.

### Experiment J — Time-travel debugging and replay

**Question:** Can a developer reproduce and study application failures from recorded behavior?

Record selected action IDs, revisions, projected state changes, meaningful nondeterministic inputs, and client diagnostic events with timestamps and correlation identifiers. Use bounded retention, redaction, and explicit export controls.

Replay into an isolated test database or local projection. Never replay destructive actions against production automatically. Clearly delimit replayable behavior; exact reproduction may be impossible when external services, time, randomness, or platform behavior are not captured.

**Acceptance criteria:** A sanitized captured scenario can be paused, inspected and replayed in isolation, using revision snapshots or deterministic event records where applicable. A reproduced failure can become an automated regression test. Users can delete records under the retention policy.

## 5. Parallel research: native execution without mandatory WebAssembly

The current CrabTime browser client and SpacetimeDB server module use existing WebAssembly paths. Do not misrepresent them as a completed no-Wasm architecture.

Treat native server execution as an independent research branch, not a gate for the Lab. Start by mapping the upstream module execution boundary and understanding why it exists. Compare direct linked Rust, isolated native worker processes, and other supported extension mechanisms; benchmark before asserting performance gains.

Directly executing native plugins changes the safety model and may introduce process-wide memory corruption, unsafe ABI compatibility, loss of resource metering, crashes, and reduced isolation. Retain trust boundaries, permissions, resource limits, crash recovery, transaction semantics, schema migrations, and compatibility commitments. Never load arbitrary untrusted native code into the database host process. Use OS isolation for untrusted modules where appropriate.

Keep ordinary CrabTime experiments running on the supported upstream module model until a native execution prototype has independent tests and a justified security model. Discuss architectural proposals with upstream maintainers before committing to a long-lived fork.

## 6. Development sequence and exit criteria

| Stage | Deliverables | Exit gate |
|---|---|---|
| 0 — Preserve baseline | Lab launcher, isolated dataset, baseline measurements | Journal regression tests pass; experiments cannot modify production accidentally |
| 1 — Dynamic foundation | A, B (basic), C (initial) | Multiple clients observe validated UI revisions without rebuilds |
| 2 — AI demonstration | D and expanded inspector | Model builds an authorized interface through validated drafts |
| 3 — Native interaction | E and F | Responsive local input, recoverable failures, convergent collaboration |
| 4 — Measure & generalize | G and H | Reproducible metrics, shared protocol demonstrated across distinct modules |
| 5 — Developer tooling | I and J | Builder publishes a working application; isolated replay reproduces selected failures |
| Separate research | Native server execution | Documented safety model, correctness and performance comparisons |

Priorities are intentionally dependency-driven, not fixed calendar deadlines. Benchmarking and inspector coverage should start early; stages describe when to deepen them. Do not interpret the roadmap as a requirement to ship every widget or reference module before extracting an initial CrabStack prototype.

## 7. Cross-cutting requirements

- **Security:** Verify each action and subscription server-side. Use least privilege, session scoping, input validation, resource limits, safe asset references, and audit logging. Never rely on a hidden button as access control.
- **Reliability:** Explicit revision handling, correlation IDs, defensive reconnection, idempotency where appropriate, and consistent persistence/migration checks.
- **User experience:** Keep local interactions smooth; indicate syncing, pending actions, conflicts, and unavailable functionality accurately.
- **Portability:** Share core component and action semantics across current targets; document platform-specific behavior. No-Wasm applies only to the native architecture research, not an assertion that arbitrary browsers can run native Rust binaries.
- **Accessibility:** Keyboard traversal, labels, focus semantics, scalable text, and supported platform accessibility APIs; track missing capabilities as actionable work.
- **Testing:** Unit tests for protocol validation, integration tests for reducers/subscriptions, native/browser smoke tests, and isolated benchmark harnesses.
- **Documentation:** Maintain architectural decision records, known limitations, repeatable setup instructions, feature-level acceptance tests, and change logs.
- **Licensing:** Before representing CrabTime as an open-source grant project or publishing reusable framework code, choose and record a project license and verify third-party licensing obligations. Public visibility alone is not an open-source license.

## 8. Upstream collaboration and public proof

Use technical showcases to engage Zed's GPUI community and Clockwork Labs' SpacetimeDB community. Share compact reproducible bugs, benchmark harnesses, minimal examples, and concrete architectural questions rather than asking either upstream team to implement CrabStack.

Useful destinations:
- [GPUI community](https://gpui.rs/community/)
- [GPUI GitHub Discussions](https://github.com/zed-industries/gpui/discussions)
- [SpacetimeDB community](https://spacetimedb.com/community)
- [SpacetimeDB repository](https://github.com/clockworklabs/SpacetimeDB)

Recommended flagship demonstration: **An authorized AI agent generates a native monitoring dashboard from structured component schemas and database subscriptions; three clients receive the published UI without rebuilding; the inspector exposes the action and update trace; an isolated benchmark measures the result.**

This illustrates the central CrabStack hypothesis for potential collaborators and funders without conflating proposed functionality with already-verified implementation. Report external user/adoption evidence separately from automated test sessions. Do not claim upstream endorsement or grant approval unless actually obtained.

## 9. Graduation into CrabStack

Promote technology from CrabTime to CrabStack only after answering the following:

- Does the protocol support more than one application category?
- Can independent clients interpret interface definitions consistently?
- Are permissions enforced regardless of which client or agent invokes actions?
- Are failure modes understandable and recoverable?
- Is the API documented and versioned?
- Can another developer run the example and reproduce important measurements?
- Are dependencies, licenses, and security assumptions explicit?
- Does the native architecture offer measurable advantages for the intended workloads, without concealing trade-offs?

Extract the reusable protocol, renderer, component kit, inspector, action system, test harness, and SDK patterns. Keep the journal, whiteboard, and other test modules as reference applications rather than framework dependencies.

## 10. Immediate implementation brief

For the next Codex implementation task, focus on **Stage 0 and the first vertical slice of Stage 1**:

1. Inspect the repository architecture, existing Lab, and journal smoke-test workflows.
2. Preserve current journal behavior and existing development database.
3. Introduce an isolated Dynamic UI experiment with a minimal validated schema and typed actions.
4. Render a server-defined screen using existing GPUI/client infrastructure.
5. Demonstrate a published label/layout change in multiple connected clients without rebuilding.
6. Add defensive validation, authorization tests, reconnect verification, and basic diagnostic counters.
7. Document exact commands, required environment, expected behavior, limitations and test results.
8. Report changed files, tests run, failures, and follow-up work.

Do not implement the entire roadmap in one change. No destructive schema publication to shared data, no blanket authorization permissions, and no native database fork as part of this first task.

---

**End state:** People and invited agents build and maintain lasting features in CrabTime from within CrabTime, including customizing the Builder itself. The Lab remains the proving ground, and CrabStack packages the reusable pieces for other developers.
