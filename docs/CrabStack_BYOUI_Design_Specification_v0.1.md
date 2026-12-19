# CrabStack: Bring Your Own UI
**Architecture proposal v0.1 | CrabTime Lab companion | December 2026**

## 1. Vision
CrabStack should not impose a visual identity. It should host unlimited visual identities through a universal GPUI runtime. Applications define what components do; designers, developers and AI define how they look. The same application state, permissions and actions should support a compact industrial dashboard, a minimalist productivity interface or an ornamental game UI without changing business logic.

This is a proposed architecture, not an existing integrated CrabTime feature. CrabTime is the experimental laboratory; CrabStack is the eventual reusable platform.

## 2. Separate behavior from appearance
Define semantic component contracts for buttons, inputs, cards, panels, tables, dialogs, navigation, tooltips, charts and window decorations. A button exposes focus, activation, disabled state, keyboard behavior and an authorized action. Its visual implementation may be replaced independently. Preserve accessible names, focus order, keyboard navigation and error states across skins.

For example, a Fleet Operations card displays 24 active vessels and 92% readiness with a Deploy Fleet action. A cyberpunk skin may use angular cyan frames; a minimalist skin may use rounded white cards; a fantasy skin may use ornamental gold borders. All three consume the same data and dispatch the same action.

## 3. Customization tiers
| Tier | Capabilities | Deployment |
|---|---|---|
| Themes | Colors, typography, spacing, radii, borders, design tokens | Data-only package; no client rebuild |
| Declarative components | Custom geometry, layouts, compositions, state variants and bounded animations | Data-only package within runtime capabilities |
| Native extensions | New widgets, rendering algorithms and specialized interactions | Trusted installation or runtime rebuild |

Native extensions are an escape hatch, not a requirement for ordinary applications. Prefer statically linked extensions initially; arbitrary downloaded native libraries would undermine the universal shell's trust boundary. A later extension ABI or isolated process model requires separate research.

## 4. Geometry and rendering
Expose a controlled set of GPUI drawing and layout capabilities: vector paths, irregular panels, decorative borders, gradients, shadows, textures, SVG assets, clipping, state transitions and custom compositions. Support normalized coordinates and scalable geometry, with explicit content insets and minimum sizes. Nine-slice or equivalent scalable frames can preserve ornamental corners as panels resize.

Distinguish layout bounds, painted geometry, clipping geometry and hit-test regions. A visually cut-off corner should not accidentally remain clickable unless explicitly intended. GPUI path drawing does not by itself guarantee arbitrary clipping or shape-aware hit testing; prototype these independently. Bound path complexity, image sizes, animation rates and GPU resource usage.

## 5. Component registry and design tokens
The runtime resolves a semantic component identifier to a compatible visual implementation. Each component declares typed properties, named content slots, supported states, event contracts and accessibility requirements. Themes supply semantic tokens such as surface, accent, text, danger, spacing and typography. Component-specific overrides may extend these tokens without changing reducer contracts.

Suggested precedence: runtime defaults, application package, compatible user theme, then accessibility overrides. Missing components or incompatible versions fall back to safe defaults. Application-required geometry or behavior must not be silently overridden by a theme.

## 6. Package format
A hypothetical package layout:

```text
horizon-ui/
  manifest.toml
  tokens/
    colors.json
    typography.json
    spacing.json
  components/
    button.crab
    fleet-card.crab
    command-panel.crab
    navigation.crab
  geometry/
    angular-panel.svg
    decorative-frame.svg
  assets/
    fonts/
    icons/
    textures/
  previews/
```

The manifest should declare package identity, version, protocol compatibility, component contracts, asset hashes, dependencies and licensing. The `.crab` extension is illustrative; choose a typed, versioned serialization format after experimentation. Packages must not contain executable scripts by default. Use validated state expressions and bounded declarative animations instead.

Packages can be distributed through CrabHub or ordinary HTTPS hosting. Cache immutable versions by content hash. Support previews, explicit activation, atomic version changes and rollback. Applications can select a preferred package; users can choose compatible alternatives.

## 7. Penpot and designer workflows
Pheried's Penpot designs provide a useful real-world test case. Build a CrabStudio importer that extracts supported vectors, layouts, reusable components, typography and tokens, then converts them into Crab component packages. Preserve original design assets and source identifiers for traceability.

Pipeline: Penpot export → parse design structure → map supported primitives → report unsupported features → preview responsive layout → bind semantic actions and data → validate → publish.

Do not treat a static SVG as a complete interactive component. Responsive constraints, accessibility, state variants and data bindings may require human or AI-assisted mapping. Report conversion fidelity and unsupported effects instead of silently flattening everything. Start with one Horizon panel and one reusable button before attempting complete designs.

## 8. AI-generated design systems
An agent should be able to discover the component schema, available tokens and permitted assets, then propose a complete visual package from a natural-language request. Example: a dark industrial science-fiction design with angular panels, amber status indicators, compact typography and animated status lights.

The agent generates structured definitions rather than arbitrary frontend code. Validate the proposal, preview it against representative data, run accessibility and resource checks, show a diff, and require authorized publication. Keep application permissions independent of visual packages. Agents can also extend existing packages while preserving their design language.

## 9. Security, accessibility and performance
| Risk | Design response |
|---|---|
| Untrusted package content | Schema validation, bounded assets, no executable scripts, explicit trust for native extensions |
| Misleading controls | Preserve semantic action labels, confirmation behavior and permission checks |
| Broken keyboard or screen-reader support | Mandatory semantic roles, accessible names, focus states and platform accessibility testing |
| Excessive GPU or memory use | Resource budgets, caching, virtualization and bounded geometry |
| Incompatible package updates | Version negotiation, preview, atomic activation and rollback |
| Poor responsive behavior | Minimum sizes, scalable frames, layout constraints and viewport tests |
| Asset licensing problems | Manifest attribution and license metadata; verify redistribution rights |

The server remains authoritative for authorization. A theme must never grant a reducer permission, expose hidden data or bypass confirmation requirements. Respect reduced motion, high contrast and font scaling where supported; investigate GPUI platform accessibility gaps explicitly.

## 10. CrabTime Lab implementation roadmap
| Experiment | Acceptance criteria |
|---|---|
| Theme engine | Switch three distinct themes without restarting or changing application logic |
| Component registry | Replace a button and card skin while preserving keyboard and action behavior |
| Custom geometry | Render angular and ornamental panels at multiple sizes; test clipping and hit regions |
| SVG integration | Import reusable vector assets with documented supported features |
| Package loader | Load valid external packages; reject malformed and incompatible packages |
| Live styling | Update visual definitions via subscriptions; activate atomically and roll back |
| Penpot importer | Convert representative Horizon components and report fidelity gaps |
| AI design generator | Generate a valid package, preview it and publish only after approval |
| Native extension | Demonstrate one trusted specialized Rust widget without weakening ordinary package isolation |

Recommended sequence: theme tokens and semantic contracts; component registry; geometry and assets; package validation and versioning; live updates; Penpot import; AI generation; native extension research. Keep the existing CrabTime journal operational and place experiments in an isolated Lab.

## 11. Graduation into CrabStack
Extract only proven contracts and reusable components. Require reproducible examples, documented limitations, accessibility checks, resource measurements, compatibility tests and a clear security boundary. Benchmark native and browser targets where relevant to CrabTime; the eventual native-only CrabStack client is a separate deployment target. No performance or compatibility claim should be treated as established until measured.

**Core principle:** the runtime supplies the grammar; developers, designers and AI decide what to say with it.
