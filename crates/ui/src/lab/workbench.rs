mod desk;
use super::Lab;
use super::{
    DynamicLab, Tab,
    kit::Tokens,
    render::{Condition, EditSelection, LayoutData, LayoutMode, SampleState, Surface, ViewState},
};
use crabtime_domain::lab::{
    APPROVALS, Action, Binding, BuilderTool as EditorPane, Component, DASHBOARD, DataSet,
    Interface, KIT_VERSION, Layout, Metric, Node, OpenAs, Presentation, Screen, Section, TRIAGE,
    Theme, Tone, blank_workspace, presentation_example, workspace_example,
};
use crabtime_stdb_client::{LabWrite, LabWriteError};
use gpui::{Context, Div, ElementId, ScrollHandle, div, point, prelude::*, px};

pub(super) struct Workbench {
    desk: desk::Desk,
    live: Option<desk::Desk>,
    draft: Option<Draft>,
    pub preview_view: ViewState,
    pub gallery_view: ViewState,
    gallery: Interface,
    samples: SampleState,
    gallery_samples: SampleState,
    stress: Condition,
    narrow: bool,
    preview_only: bool,
    preview_data: PreviewData,
    choose_draft: bool,
    pane: EditorPane,
    editor_scroll: ScrollHandle,
    preview_scroll: ScrollHandle,
    binding: DataSet,
    publication: Publication,
    pub(super) preview_epoch: u64,
}

impl Default for Workbench {
    fn default() -> Self {
        let gallery = workspace_example();
        let mut gallery_view = ViewState::default();
        gallery_view.adopt(&gallery);
        Self {
            desk: desk::Desk::default(),
            live: None,
            draft: None,
            gallery,
            gallery_view,
            preview_view: ViewState::default(),
            samples: SampleState::default(),
            gallery_samples: SampleState::default(),
            stress: Condition::Normal,
            narrow: false,
            preview_only: false,
            preview_data: PreviewData::Samples,
            choose_draft: false,
            pane: EditorPane::Outline,
            editor_scroll: ScrollHandle::new(),
            preview_scroll: ScrollHandle::new(),
            binding: DataSet::Incidents,
            publication: Publication::default(),
            preview_epoch: 0,
        }
    }
}

impl Workbench {
    pub(super) fn definition(&self, surface: Surface) -> Option<&Interface> {
        match surface {
            Surface::Gallery => Some(&self.gallery),
            Surface::Draft => self.draft.as_ref().map(|draft| &draft.interface),
            _ => None,
        }
    }

    pub(super) fn sample_mut(&mut self, surface: Surface) -> Option<&mut SampleState> {
        match surface {
            Surface::Draft if self.preview_data == PreviewData::Samples => Some(&mut self.samples),
            Surface::Gallery if self.stress == Condition::Normal => Some(&mut self.gallery_samples),
            _ => None,
        }
    }

    pub(super) fn layout_data<'a>(
        &'a self,
        lab: &'a DynamicLab,
        surface: Surface,
    ) -> Option<LayoutData<'a>> {
        let interface = self.definition(surface)?;
        let (sample, condition) = match surface {
            Surface::Gallery => (Some(&self.gallery_samples), self.stress),
            Surface::Draft if self.preview_data == PreviewData::Samples => {
                (Some(&self.samples), Condition::Normal)
            }
            Surface::Draft => (
                None,
                if !lab.workflow_ready {
                    Condition::Offline
                } else if !lab.projection.initialized() && lab.native.sources.is_empty() {
                    Condition::Empty
                } else {
                    Condition::Normal
                },
            ),
            _ => return None,
        };
        let simulate = sample.is_some() && condition == Condition::Normal;
        Some(LayoutData {
            interface,
            projection: sample.map_or(&lab.projection, |sample| &sample.projection),
            native: &lab.native,
            mode: LayoutMode {
                surface,
                skin: None,
                condition,
                can_operate: false,
                can_counter: simulate,
                simulate,
                counter: sample.map_or(lab.counter, |sample| Some(sample.counter)),
                confirmation: sample
                    .filter(|_| simulate)
                    .and_then(|sample| sample.confirmation),
            },
        })
    }

    pub(super) fn can_restart(&self, published: Option<&Interface>) -> bool {
        self.live.as_ref().is_none_or(|d| !d.has_form())
            && self.desk.project_can_restart()
            && (self.draft.is_none()
                || self
                    .publication_interface()
                    .is_ok_and(|app| Some(&app) == published))
    }

    pub fn has_draft(&self) -> bool {
        self.draft.is_some() && !self.choose_draft
    }

    fn open_pane(&mut self, pane: EditorPane) {
        self.pane = pane;
        self.editor_scroll.set_offset(point(px(0.), px(0.)));
    }

    pub fn observed(&mut self, revision: u64, interface: &Interface) {
        self.refresh_live_project(interface);
        let submitted = match &self.publication {
            Publication::Waiting { submission, .. } if revision >= submission.revision => {
                let matched = revision == submission.revision && interface == &submission.interface;
                self.publication = if matched {
                    Publication::Live(revision)
                } else {
                    Publication::Failed(
                        "A different layout is live. Review it before publishing again.".into(),
                    )
                };
                matched
            }
            _ => false,
        };
        // Edits made while waiting are descendants of the submitted layout.
        let identical = self
            .publication_interface()
            .is_ok_and(|app| &app == interface);
        if identical {
            self.desk.mark_published();
        }
        if let Some(draft) = &mut self.draft
            && (submitted || identical)
        {
            draft.base = revision;
        }
    }

    pub fn interrupt_publication(&mut self) {
        if let Publication::Waiting { interrupted, .. } = &mut self.publication {
            *interrupted = true;
        }
    }

    pub fn publication_result(&mut self, attempt: u64, result: &Result<f64, LabWriteError>) {
        if !matches!(
            &self.publication,
            Publication::Waiting { submission, .. } if submission.attempt == attempt
        ) {
            return;
        }
        match result {
            // Only the matching subscription update marks the draft live.
            Ok(_) => {}
            Err(LabWriteError::Unconfirmed) => self.interrupt_publication(),
            Err(LabWriteError::Rejected(reason)) => {
                self.publication = Publication::Failed(format!("Publish rejected: {reason}"));
            }
        }
    }

    fn publish_block(&self, lab: &DynamicLab, live: bool, base: u64) -> Option<&'static str> {
        if self.publication.is_sending() {
            Some("Publishing… waiting for the live workspace to confirm this layout.")
        } else if let Some(reason) = lab.layout_write_block(live) {
            Some(reason)
        } else if base != lab.revision {
            Some("The published layout changed. Copy it or choose the new base before publishing.")
        } else if base == u64::MAX {
            Some("No further layout revisions are available.")
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PreviewData {
    #[default]
    Samples,
    Live,
}

#[derive(Default)]
enum Publication {
    #[default]
    Idle,
    Waiting {
        submission: Submission,
        interrupted: bool,
    },
    Live(u64),
    Failed(String),
}

impl Publication {
    fn is_sending(&self) -> bool {
        matches!(
            self,
            Self::Waiting {
                interrupted: false,
                ..
            }
        )
    }
}

struct Submission {
    attempt: u64,
    revision: u64,
    interface: Interface,
}

#[derive(Clone)]
struct Draft {
    interface: Interface,
    base: u64,
    screen: u16,
    section: Option<u16>,
    node: Option<u16>,
    next_node: u16,
}

impl Draft {
    fn new(mut interface: Interface, base: u64) -> Self {
        interface.version = KIT_VERSION;
        let screen = interface.home;
        let section = interface
            .screen(screen)
            .and_then(|screen| screen.sections.first())
            .map(|section| section.id);
        let next_node = interface
            .screens
            .iter()
            .flat_map(|screen| &screen.sections)
            .flat_map(|section| &section.nodes)
            .map(|node| node.id)
            .max()
            .unwrap_or_default();
        Self {
            interface,
            base,
            screen,
            section,
            node: None,
            next_node,
        }
    }

    fn choose_screen(&mut self, id: u16) {
        if self.screen == id || self.interface.screen(id).is_none() {
            return;
        }
        self.screen = id;
        self.section = self
            .interface
            .screen(id)
            .and_then(|screen| screen.sections.first())
            .map(|section| section.id);
        self.node = None;
    }

    fn choose_section(&mut self, id: u16) {
        self.section = Some(id);
        self.node = None;
    }

    fn choose_title(&mut self) {
        self.section = None;
        self.node = None;
    }

    fn selection(&self) -> EditSelection {
        EditSelection {
            screen: self.screen,
            section: self.section,
            node: self.node,
        }
    }

    fn selected_section_index(&self) -> Option<usize> {
        let id = self.section?;
        self.interface
            .screen(self.screen)?
            .sections
            .iter()
            .position(|section| section.id == id)
    }

    /// Index in the renderer's direct children: title, then ordered sections.
    fn preview_item(&self) -> usize {
        self.selected_section_index().map_or(0, |index| index + 1)
    }

    fn selected_node(&self) -> Option<&Node> {
        let section = self
            .interface
            .screen(self.screen)?
            .sections
            .get(self.selected_section_index()?)?;
        let id = self.node?;
        section.nodes.iter().find(|node| node.id == id)
    }

    fn selected_component_mut(&mut self) -> Option<&mut Component> {
        let id = self.node?;
        self.section_mut()?
            .nodes
            .iter_mut()
            .find(|node| node.id == id)
            .map(|node| &mut node.component)
    }

    fn selection_label(&self) -> String {
        let Some(index) = self.selected_section_index() else {
            return "Screen title".into();
        };
        match self.selected_node() {
            Some(node) => format!("Section {} · {}", index + 1, node.component.label()),
            None => format!("Section {}", index + 1),
        }
    }

    fn payload(&self) -> Result<String, String> {
        self.interface.publication_payload().map_err(|issue| match issue {
            "Invalid number of sections" => self.interface.screens.iter()
                .find(|screen| screen.sections.is_empty())
                .map(|screen| format!("Add a component to “{}” before publishing.", screen.title))
                .unwrap_or_else(|| issue.into()),
            "A section must contain a component" => self.interface.screens.iter()
                .find_map(|screen| screen.sections.iter().position(|section| section.nodes.is_empty())
                    .map(|index| format!("Section {} in “{}” is empty. Add a component or remove that section.", index + 1, screen.title)))
                .unwrap_or_else(|| issue.into()),
            "Filters, record details and record actions need a matching collection on the same screen" => {
                self.missing_collection().map_or_else(|| issue.into(), |(screen, node, source)| {
                    format!("“{}” on “{}” needs a {} collection on the same screen.",
                        node.component.label(), screen.title, source.name())
                })
            }
            _ => issue.into(),
        })
    }

    fn missing_collection(&self) -> Option<(&Screen, &Node, DataSet)> {
        self.interface.screens.iter().find_map(|screen| {
            let (node, source) = screen.missing_collection()?;
            Some((screen, node, source))
        })
    }

    fn add_missing_collection(&mut self, screen: u16, source: DataSet) {
        if self
            .interface
            .screen(screen)
            .and_then(Screen::missing_collection)
            .map(|(_, data)| data)
            != Some(source)
        {
            return;
        }
        self.choose_screen(screen);
        self.add(Component::Collection {
            label: source.name().into(),
            source,
        });
    }

    fn section_mut(&mut self) -> Option<&mut Section> {
        let id = self.section?;
        self.interface
            .screen_mut(self.screen)?
            .sections
            .iter_mut()
            .find(|section| section.id == id)
    }

    fn add_section(&mut self) {
        let Some(screen) = self.interface.screen_mut(self.screen) else {
            return;
        };
        if screen.sections.len() >= 6 {
            return;
        }
        let Some(id) = screen
            .sections
            .iter()
            .map(|section| section.id)
            .max()
            .unwrap_or_default()
            .checked_add(1)
        else {
            return;
        };
        screen.sections.push(Section {
            id,
            layout: Layout::Stack,
            nodes: Vec::new(),
        });
        self.section = Some(id);
        self.node = None;
    }

    fn add_screen(&mut self) {
        if self.interface.screens.len() >= 6 {
            return;
        }
        let Some(id) = self
            .interface
            .screens
            .iter()
            .map(|screen| screen.id)
            .max()
            .unwrap_or_default()
            .checked_add(1)
        else {
            return;
        };
        self.interface.screens.push(Screen {
            id,
            title: format!("Screen {id}"),
            sections: Vec::new(),
        });
        self.choose_screen(id);
    }

    fn add(&mut self, component: Component) {
        let count = self
            .interface
            .screens
            .iter()
            .flat_map(|screen| &screen.sections)
            .map(|section| section.nodes.len())
            .sum::<usize>();
        if count >= 64 {
            return;
        }
        if self.section.is_none() {
            self.add_section();
        }
        let Some(id) = self.next_node.checked_add(1) else {
            return;
        };
        let Some(section) = self.section_mut() else {
            return;
        };
        section.nodes.push(Node { id, component });
        self.next_node = id;
        self.node = Some(id);
    }

    fn order(&mut self, earlier: bool) {
        let Some(id) = self.node else { return };
        let Some(section) = self.section_mut() else {
            return;
        };
        let Some(index) = section.nodes.iter().position(|node| node.id == id) else {
            return;
        };
        swap_neighbor(&mut section.nodes, index, earlier);
    }

    fn move_node(&mut self, target: u16) {
        let (Some(source), Some(node)) = (self.section, self.node) else {
            return;
        };
        if source == target {
            return;
        }
        let Some(screen) = self.interface.screen_mut(self.screen) else {
            return;
        };
        let Some(target_index) = screen
            .sections
            .iter()
            .position(|section| section.id == target)
        else {
            return;
        };
        let Some(from) = screen
            .sections
            .iter_mut()
            .find(|section| section.id == source)
        else {
            return;
        };
        let Some(index) = from.nodes.iter().position(|item| item.id == node) else {
            return;
        };
        let moved = from.nodes.remove(index);
        screen.sections[target_index].nodes.push(moved);
        self.section = Some(target);
    }

    fn section_order(&mut self, earlier: bool) {
        let Some(id) = self.section else { return };
        let Some(screen) = self.interface.screen_mut(self.screen) else {
            return;
        };
        let Some(index) = screen.sections.iter().position(|section| section.id == id) else {
            return;
        };
        swap_neighbor(&mut screen.sections, index, earlier);
    }

    fn remove(&mut self) {
        let Some(id) = self.node.take() else { return };
        if let Some(section) = self.section_mut() {
            section.nodes.retain(|node| node.id != id);
        }
    }

    fn remove_section(&mut self) {
        let Some(id) = self.section else { return };
        let Some(screen) = self.interface.screen_mut(self.screen) else {
            return;
        };
        screen.sections.retain(|section| section.id != id);
        self.section = screen.sections.first().map(|section| section.id);
        self.node = None;
    }

    fn label(&mut self, label: String) {
        if let Some(id) = self.node {
            if let Some(node) = self
                .section_mut()
                .and_then(|section| section.nodes.iter_mut().find(|node| node.id == id))
            {
                node.component.set_label(label);
            }
        } else if let Some(screen) = self.interface.screen_mut(self.screen) {
            screen.title = label;
        }
    }

    fn tone(&mut self, tone: Tone) {
        if let Some(component) = self.selected_component_mut() {
            component.set_tone(tone);
        }
    }

    fn bind(&mut self, binding: Binding) {
        if let Some(component) = self.selected_component_mut() {
            component.bind(binding);
            if !component.is_legacy() {
                self.interface.version = KIT_VERSION;
            }
        }
    }
}

fn swap_neighbor<T>(items: &mut [T], index: usize, earlier: bool) {
    let neighbor = if earlier {
        index.checked_sub(1)
    } else {
        Some(index + 1)
    };
    if let Some(neighbor) = neighbor.filter(|index| *index < items.len()) {
        items.swap(index, neighbor);
    }
}

fn key(text: String) -> ElementId {
    ElementId::Name(text.into())
}

impl Lab {
    pub(crate) fn render_lab_gallery(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let bench = &self.dynamic_lab.workbench;
        let theme = bench.gallery.theme;
        let kit: Tokens = theme.into();
        let chrome = Tokens::from(Theme::Operations);
        let layout = bench
            .layout_data(&self.dynamic_lab, Surface::Gallery)
            .expect("gallery has a built-in layout");
        let renderer = layout
            .renderer(&bench.gallery_view, Self::layout_intents(cx))
            .inspect(&self.verification.frame);
        let disposition = match bench.stress {
            Condition::Normal => "Sample records. Actions do not write to the database.",
            Condition::Loading => "Simulated loading · awaiting first snapshot.",
            Condition::Empty => "Simulated empty · no matching records.",
            Condition::Offline => "Simulated offline · cached data, writes disabled.",
            Condition::Conflict => "Simulated conflict · another operator changed the record.",
        };
        let controls = chrome
            .panel()
            .flex()
            .flex_col()
            .gap_3()
            .child(chrome.caption("PATTERN"))
            .child(
                div().flex().flex_wrap().gap_1().children(
                    [
                        (TRIAGE, "Queue + detail"),
                        (APPROVALS, "Approval review"),
                        (DASHBOARD, "Dashboard"),
                    ]
                    .into_iter()
                    .map(|(id, label)| {
                        chrome.tab(
                            key(format!("gallery-pattern-{id}")),
                            label,
                            bench.gallery_view.screen == Some(id),
                            cx.listener(move |board, _, _, cx| {
                                board.dynamic_lab.workbench.gallery_view.screen = Some(id);
                                cx.notify();
                            }),
                        )
                    }),
                ),
            )
            .child(chrome.caption("THEME"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .children(Theme::ALL.into_iter().map(|choice| {
                        chrome.tab(
                            key(format!("gallery-theme-{}", choice.label())),
                            choice.label(),
                            choice == theme,
                            cx.listener(move |board, _, _, cx| {
                                board.dynamic_lab.workbench.gallery.theme = choice;
                                cx.notify();
                            }),
                        )
                    })),
            )
            .child(chrome.caption("SIMULATED STATE"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_1()
                    .children(Condition::ALL.into_iter().map(|choice| {
                        chrome.tab(
                            key(format!("gallery-mode-{}", choice.label())),
                            choice.label(),
                            bench.stress == choice,
                            cx.listener(move |board, _, _, cx| {
                                board.dynamic_lab.workbench.stress = choice;
                                cx.notify();
                            }),
                        )
                    })),
            )
            .child(chrome.caption("VIEWPORT"))
            .child(
                div().flex().flex_wrap().gap_1().children(
                    [(false, "Fit"), (true, "Narrow")]
                        .into_iter()
                        .map(|(narrow, label)| {
                            chrome.tab(
                                key(format!("gallery-viewport-{label}")),
                                label,
                                bench.narrow == narrow,
                                cx.listener(move |board, _, _, cx| {
                                    board.dynamic_lab.workbench.narrow = narrow;
                                    cx.notify();
                                }),
                            )
                        }),
                ),
            );
        let preview = div()
            .w_full()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                chrome
                    .toolbar()
                    .child(chrome.caption("COMPONENT PREVIEW"))
                    .child(chrome.caption(if bench.narrow {
                        "Up to 430 px"
                    } else {
                        "Fit available width"
                    })),
            )
            .child(
                div()
                    .w_full()
                    .when(bench.narrow, |el| el.max_w(px(430.)).mx_auto())
                    .child(
                        kit.panel()
                            .p_0()
                            .overflow_hidden()
                            .child(kit.notice(
                                disposition,
                                if bench.stress == Condition::Conflict {
                                    Tone::Danger
                                } else {
                                    Tone::Neutral
                                },
                            ))
                            .child(renderer.interface(&bench.gallery)),
                    ),
            )
            .child(
                chrome
                    .panel()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(chrome.caption("STATUS TONES"))
                    .children(Tone::ALL.into_iter().enumerate().map(|(index, tone)| {
                        renderer.component(
                            TRIAGE,
                            &Node {
                                id: 200 + index as u16,
                                component: Component::Badge {
                                    label: tone.label().into(),
                                    tone,
                                },
                            },
                        )
                    })),
            );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(chrome.title("Component library"))
                    .child(
                        chrome.secondary("Try the same components that run published workspaces."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .items_start()
                    .when(!wide, |el| el.flex_col())
                    .child(
                        div()
                            .when(wide, |el| el.w(px(236.)).flex_none())
                            .when(!wide, |el| el.w_full())
                            .child(controls),
                    )
                    .child(div().min_w(px(0.)).flex_1().w_full().child(preview)),
            )
    }

    pub(crate) fn render_lab_compose(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let lab = &self.dynamic_lab;
        let bench = &lab.workbench;
        let current = lab.revision;
        let kit = Tokens::from(Theme::Operations);
        let role = if !lab.ready {
            "Layout feed unavailable"
        } else if lab.can_write {
            "Layout admin"
        } else {
            "Read-only session"
        };
        let header = div().flex().flex_col().gap_3().child(
            kit.toolbar()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(kit.title("Workspace builder"))
                        .child(kit.secondary("Compose locally. Publish when the layout is ready.")),
                )
                .child(kit.badge(role, Tone::Neutral))
                .when_some(self.schema_editor, |el, open| {
                    el.child(kit.control(
                        "compose-native-schema",
                        "Native schema",
                        Tone::Neutral,
                        false,
                        true,
                        move |_, _, _| open(),
                    ))
                })
                .when(
                    bench.draft.is_some() && !bench.publication.is_sending(),
                    |el| {
                        el.child(kit.tab(
                            "compose-choose-source",
                            if bench.choose_draft {
                                "Keep draft"
                            } else {
                                "Replace draft"
                            },
                            bench.choose_draft,
                            cx.listener(|board, _, _, cx| {
                                board.dynamic_lab.workbench.choose_draft =
                                    !board.dynamic_lab.workbench.choose_draft;
                                cx.notify();
                            }),
                        ))
                    },
                ),
        );
        if bench.draft.is_none() || bench.choose_draft {
            let options = [
                (
                    "compose-blank",
                    "Blank layout",
                    "Start with an empty screen and choose your own components.",
                    Some(blank_workspace as fn() -> Interface),
                ),
                (
                    "compose-patterns",
                    "Sample workspace",
                    "Start with incident triage, inventory approvals, and the dashboard.",
                    Some(workspace_example as fn() -> Interface),
                ),
                (
                    "compose-presentations",
                    "Presentation test",
                    "Try a page, panel, drawer, modal, or popup with the same interactive details.",
                    Some(presentation_example as fn() -> Interface),
                ),
                (
                    "compose-live",
                    "Published layout",
                    "Make a local copy of what connected clients are using now.",
                    None,
                ),
            ];
            return div().flex().flex_col().gap_4().child(header)
                .when_some(lab.layout_write_block(self.connection.live), |el, reason| {
                    el.child(kit.secondary(reason))
                })
                .when(bench.choose_draft, |el| el.child(kit.notice(
                    "Choosing a starting point replaces this session's draft. The published layout is unaffected.",
                    Tone::Warning,
                )).child(kit.control("discard-local-layout", "Discard local draft", Tone::Danger, false,
                    !bench.publication.is_sending(), cx.listener(|lab, _, _, cx| {
                        let bench = &mut lab.dynamic_lab.workbench;
                        bench.draft = None;
                        bench.desk.new_document();
                        bench.choose_draft = false;
                        bench.preview_epoch = bench.preview_epoch.wrapping_add(1);
                        bench.publication = Publication::Idle;
                        bench.preview_view = ViewState::default();
                        bench.samples = SampleState::default();
                        cx.notify();
                    }))))
                .child(div().flex().flex_wrap().gap_3().children(options.into_iter().map(|(id, title, detail, factory)| {
                    div().flex_1().min_w(px(245.)).child(kit.panel().p_5().flex().flex_col().gap_3()
                        .child(kit.heading(title))
                        .child(kit.secondary(detail))
                        .child(div().child(kit.control(
                            id, if id == "compose-live" && lab.displayed.is_none() { "Not published yet" } else { "Use layout" },
                            if id == "compose-patterns" { Tone::Accent } else { Tone::Neutral }, false,
                            factory.is_some() || lab.displayed.is_some(),
                            cx.listener(move |board, _, _, cx| {
                                let source = factory.map(|make| make()).or_else(|| {
                                    board.dynamic_lab.displayed.as_ref().map(|(_, interface)| interface.clone())
                                });
                                if let Some(interface) = source { board.load_lab_draft(interface, cx); }
                            }),
                        ))))
                })));
        }
        let Some(draft) = &bench.draft else {
            return div().child(header);
        };
        let Some(screen) = draft.interface.screen(draft.screen) else {
            return div().child(header);
        };
        let validation = draft.payload().and_then(|_| {
            let app = lab.workbench.publication_interface()?;
            lab.native.validate(&app)?;
            app.publication_payload().map_err(str::to_owned)
        });
        let block = bench.publish_block(lab, self.connection.live, draft.base);
        let can_publish = validation.is_ok() && block.is_none();
        let header = header
            .child(
                kit.toolbar()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                kit.caption(format!(
                                    "Base rev {} · live rev {current}",
                                    draft.base
                                )),
                            )
                            .when(validation.is_ok(), |el| {
                                el.child(kit.badge("Valid layout", Tone::Success))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(kit.control(
                                "compose-publish",
                                if bench.publication.is_sending() {
                                    "Publishing…"
                                } else {
                                    "Publish draft"
                                },
                                Tone::Accent,
                                false,
                                can_publish,
                                cx.listener(|board, _, _, cx| board.publish_lab_draft(cx)),
                            ))
                            .child(kit.control(
                                "compose-preview",
                                if bench.preview_only {
                                    "Back to editor"
                                } else if wide {
                                    "Expand preview"
                                } else {
                                    "Preview draft"
                                },
                                Tone::Neutral,
                                bench.preview_only,
                                true,
                                cx.listener(|board, _, _, cx| {
                                    board.dynamic_lab.workbench.preview_only =
                                        !board.dynamic_lab.workbench.preview_only;
                                    cx.notify();
                                }),
                            ))
                            .when(
                                draft.base != current
                                    && lab.ready
                                    && !bench.publication.is_sending(),
                                |el| {
                                    el.child(kit.control(
                                        "compose-rebase",
                                        format!("Use revision {current} as new base"),
                                        Tone::Warning,
                                        false,
                                        true,
                                        cx.listener(move |board, _, _, cx| {
                                            if board.dynamic_lab.revision == current {
                                                board.edit_lab_draft(
                                                    |draft| draft.base = current,
                                                    false,
                                                    cx,
                                                );
                                            }
                                        }),
                                    ))
                                },
                            ),
                    ),
            )
            .when_some(block, |el, reason| el.child(kit.secondary(reason)))
            .child(match &bench.publication {
                Publication::Live(revision) => kit
                    .toolbar()
                    .child(kit.badge(format!("Last published revision {revision}"), Tone::Success))
                    .child(kit.control(
                        "compose-open-live",
                        "Open workspace",
                        Tone::Neutral,
                        false,
                        true,
                        cx.listener(|board, _, _, cx| board.open_lab_tab(Tab::Published, cx)),
                    )),
                Publication::Failed(reason) => kit.notice(reason.clone(), Tone::Danger),
                Publication::Waiting {
                    interrupted: true, ..
                } => kit.notice(
                    "Publication was not confirmed. Check the current workspace before retrying.",
                    Tone::Warning,
                ),
                _ => div(),
            })
            .when_some(validation.err(), |el, reason| {
                el.child(kit.notice(reason, Tone::Warning)).when_some(
                    draft.missing_collection(),
                    |el, (screen, _, source)| {
                        let id = screen.id;
                        el.child(div().child(kit.control(
                            "compose-add-required-collection",
                            format!("Add {} collection", lab.native.name(source)),
                            Tone::Neutral,
                            false,
                            true,
                            cx.listener(move |board, _, _, cx| {
                                board.edit_lab_draft(
                                    |draft| draft.add_missing_collection(id, source),
                                    true,
                                    cx,
                                );
                            }),
                        )))
                    },
                )
            });
        let layout = bench
            .layout_data(lab, Surface::Draft)
            .expect("draft was checked above");
        let preview = |cx: &Context<Self>| {
            layout
                .renderer(&bench.preview_view, Self::layout_intents(cx))
                .inspect(&self.verification.frame)
        };
        let preview_header = |cx: &mut Context<Self>| {
            kit.toolbar()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(kit.caption("LIVE PREVIEW"))
                        .child(kit.secondary(format!(
                            "{}  /  {}",
                            screen.title,
                            draft.selection_label()
                        ))),
                )
                .child(
                    div().flex().flex_wrap().items_center().gap_1().children(
                        [
                            (PreviewData::Samples, "Sample data"),
                            (PreviewData::Live, "Live rows"),
                        ]
                        .into_iter()
                        .map(|(data, label)| {
                            kit.tab(
                                key(format!("draft-preview-{label}")),
                                label,
                                bench.preview_data == data,
                                cx.listener(move |board, _, _, cx| {
                                    let bench = &mut board.dynamic_lab.workbench;
                                    if bench.preview_data != data {
                                        bench.preview_data = data;
                                        bench.preview_epoch = bench.preview_epoch.wrapping_add(1);
                                        bench.samples = SampleState::default();
                                        bench.preview_view = ViewState::default();
                                        if let Some(draft) = &bench.draft {
                                            bench.preview_view.screen = Some(draft.screen);
                                        }
                                        cx.notify();
                                    }
                                }),
                            )
                        }),
                    ),
                )
                .when(bench.preview_data == PreviewData::Live, |el| {
                    el.child(kit.caption(if !lab.workflow_ready {
                        if lab.projection.initialized() {
                            "Cached rows · offline"
                        } else {
                            "Live data unavailable"
                        }
                    } else if !lab.projection.initialized() {
                        "No workflow rows yet · first publish initializes the test data"
                    } else {
                        "Connected · preview cannot write"
                    }))
                })
        };
        let preview_frame = |content: Div| {
            let themed = Tokens::from(draft.interface.theme);
            themed
                .panel()
                .p_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .when(wide, |el| el.flex_1().min_h(px(0.)))
                .child(content.id("builder-preview-scroll").when(wide, |el| {
                    el.flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .track_scroll(&bench.preview_scroll)
                }))
        };
        let preview_canvas = |cx: &mut Context<Self>| {
            let preview = preview(cx);
            if bench.preview_only {
                preview.interface(&draft.interface)
            } else {
                preview.editor_interface(&draft.interface, draft.selection())
            }
        };
        if bench.preview_only {
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .when(wide, |el| el.flex_1().min_h(px(0.)))
                .child(header.flex_none())
                .child(preview_header(cx))
                .child(preview_frame(preview_canvas(cx)));
        }
        let mut editor = div().flex().flex_col().gap_3();
        if bench.pane == EditorPane::Outline {
            editor = editor
                .child(kit.caption("SCREENS"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .children(draft.interface.screens.iter().map(|screen| {
                            let id = screen.id;
                            kit.control(
                                key(format!("compose-screen-{id}")),
                                screen.title.clone(),
                                Tone::Neutral,
                                draft.screen == id,
                                true,
                                cx.listener(move |board, _, _, cx| {
                                    board.edit_lab_draft(|draft| draft.choose_screen(id), true, cx);
                                }),
                            )
                        }))
                        .child(kit.control(
                            "compose-add-screen",
                            "+ Screen",
                            Tone::Neutral,
                            false,
                            draft.interface.screens.len() < 6,
                            cx.listener(|board, _, _, cx| {
                                board.edit_lab_draft(Draft::add_screen, true, cx)
                            }),
                        ))
                        .child(kit.control(
                            "compose-set-home",
                            "Make home",
                            Tone::Neutral,
                            false,
                            draft.interface.home != draft.screen,
                            cx.listener(|board, _, _, cx| {
                                board.edit_lab_draft(
                                    |draft| draft.interface.home = draft.screen,
                                    false,
                                    cx,
                                )
                            }),
                        )),
                )
                .child(kit.caption("WORKSPACE THEME"))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .children(Theme::ALL.into_iter().map(|theme| {
                            kit.control(
                                key(format!("compose-theme-{}", theme.label())),
                                theme.label(),
                                Tone::Neutral,
                                draft.interface.theme == theme,
                                true,
                                cx.listener(move |board, _, _, cx| {
                                    board.edit_lab_draft(
                                        |draft| draft.interface.theme = theme,
                                        false,
                                        cx,
                                    );
                                }),
                            )
                        })),
                )
                .child(self.chrome_properties(kit, draft, cx))
                .child(kit.caption("ON THIS SCREEN"))
                .child(kit.tab(
                    "compose-select-title",
                    "Screen title",
                    draft.section.is_none(),
                    cx.listener(|board, _, _, cx| {
                        board.edit_lab_draft(Draft::choose_title, true, cx)
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .children(screen.sections.iter().enumerate().map(|(index, section)| {
                            let id = section.id;
                            kit.control(
                                key(format!("compose-section-{id}")),
                                format!("Section {}", index + 1),
                                Tone::Neutral,
                                draft.section == Some(id),
                                true,
                                cx.listener(move |board, _, _, cx| {
                                    board.edit_lab_draft(
                                        |draft| draft.choose_section(id),
                                        true,
                                        cx,
                                    );
                                }),
                            )
                        }))
                        .child(kit.control(
                            "compose-add-section",
                            "+ Section",
                            Tone::Neutral,
                            false,
                            screen.sections.len() < 6,
                            cx.listener(|board, _, _, cx| {
                                board.edit_lab_draft(Draft::add_section, true, cx)
                            }),
                        )),
                );
            if let Some(section) = draft
                .selected_section_index()
                .and_then(|index| screen.sections.get(index))
            {
                editor = editor
                    .child(kit.caption(if section.nodes.is_empty() {
                        "This section is empty. Use Add to place a component."
                    } else {
                        "COMPONENTS IN THIS SECTION"
                    }))
                    .children(section.nodes.iter().map(|node| {
                        let id = node.id;
                        kit.tab(
                            key(format!("compose-node-{id}")),
                            format!("{} · {}", node.component.kind(), node.component.label()),
                            draft.node == Some(id),
                            cx.listener(move |board, _, _, cx| {
                                board.edit_lab_draft(|draft| draft.node = Some(id), true, cx);
                            }),
                        )
                    }));
            }
        }
        if let Some(section) = screen
            .sections
            .iter()
            .find(|section| Some(section.id) == draft.section)
            && bench.pane == EditorPane::Properties
        {
            if let Some(tone) = section
                .nodes
                .iter()
                .find(|node| Some(node.id) == draft.node)
                .and_then(|node| node.component.tone())
            {
                editor = editor.child(div().flex().flex_wrap().gap_2().children(
                    Tone::ALL.into_iter().map(|choice| {
                        kit.control(
                            key(format!("compose-tone-{}", choice.label())),
                            choice.label(),
                            choice,
                            tone == choice,
                            true,
                            cx.listener(move |board, _, _, cx| {
                                board.edit_lab_draft(|draft| draft.tone(choice), false, cx);
                            }),
                        )
                    }),
                ));
            }
            if draft.node.is_none() {
                editor = editor.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(kit.secondary("Section layout"))
                        .child(
                            div().flex().flex_wrap().gap_2().children(
                                [
                                    (Layout::Stack, "Stack"),
                                    (Layout::Row, "Row"),
                                    (Layout::Split, "Split"),
                                    (Layout::Grid, "Grid"),
                                ]
                                .into_iter()
                                .map(|(layout, label)| {
                                    kit.control(
                                        key(format!("compose-layout-{label}")),
                                        label,
                                        Tone::Neutral,
                                        section.layout == layout,
                                        true,
                                        cx.listener(move |board, _, _, cx| {
                                            board.edit_lab_draft(
                                                |draft| {
                                                    if let Some(section) = draft.section_mut() {
                                                        section.layout = layout;
                                                    }
                                                },
                                                false,
                                                cx,
                                            );
                                        }),
                                    )
                                }),
                            ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(kit.control(
                                    "compose-section-up",
                                    "Move section up",
                                    Tone::Neutral,
                                    false,
                                    true,
                                    cx.listener(|board, _, _, cx| {
                                        board.edit_lab_draft(
                                            |draft| draft.section_order(true),
                                            false,
                                            cx,
                                        )
                                    }),
                                ))
                                .child(kit.control(
                                    "compose-section-down",
                                    "Move section down",
                                    Tone::Neutral,
                                    false,
                                    true,
                                    cx.listener(|board, _, _, cx| {
                                        board.edit_lab_draft(
                                            |draft| draft.section_order(false),
                                            false,
                                            cx,
                                        )
                                    }),
                                ))
                                .child(kit.control(
                                    "compose-section-delete",
                                    "Remove section",
                                    Tone::Danger,
                                    false,
                                    true,
                                    cx.listener(|board, _, _, cx| {
                                        board.edit_lab_draft(Draft::remove_section, true, cx)
                                    }),
                                )),
                        ),
                );
            }
            if let Some(node) = draft.selected_node() {
                let index = section.nodes.iter().position(|other| other.id == node.id);
                editor = editor.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(kit.control(
                            "compose-up",
                            "Move earlier",
                            Tone::Neutral,
                            false,
                            index.is_some_and(|index| index > 0),
                            cx.listener(|board, _, _, cx| {
                                board.edit_lab_draft(|draft| draft.order(true), false, cx)
                            }),
                        ))
                        .child(kit.control(
                            "compose-down",
                            "Move later",
                            Tone::Neutral,
                            false,
                            index.is_some_and(|index| index + 1 < section.nodes.len()),
                            cx.listener(|board, _, _, cx| {
                                board.edit_lab_draft(|draft| draft.order(false), false, cx)
                            }),
                        ))
                        .child(kit.control(
                            "compose-remove",
                            "Remove component",
                            Tone::Danger,
                            false,
                            true,
                            cx.listener(|board, _, _, cx| {
                                board.edit_lab_draft(Draft::remove, true, cx)
                            }),
                        )),
                );
            }
        }
        if bench.pane == EditorPane::Properties && (draft.section.is_none() || draft.node.is_some())
        {
            editor = editor.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(kit.secondary(if draft.node.is_some() {
                        "Component label"
                    } else {
                        "Screen title"
                    }))
                    .child(self.lab_label.clone())
                    .child(div().flex().flex_wrap().gap_2().child(kit.control(
                        "compose-label",
                        "Apply text",
                        Tone::Neutral,
                        false,
                        true,
                        cx.listener(|board, _, _, cx| {
                            let text = board.lab_label.read(cx).text();
                            board.edit_lab_draft(
                                |draft| draft.label(text.trim().to_string()),
                                false,
                                cx,
                            );
                        }),
                    ))),
            );
        }
        if bench.pane == EditorPane::Properties
            && let Some(node) = draft.selected_node()
        {
            editor = editor
                .when_some(node.component.binding(), |el, binding| {
                    el.child(self.lab_binding_properties(kit, &draft.interface, binding, cx))
                })
                .when(screen.sections.len() > 1, |el| {
                    el.child(kit.caption("MOVE TO SECTION")).child(
                        div().flex().flex_wrap().gap_2().children(
                            screen
                                .sections
                                .iter()
                                .enumerate()
                                .filter(|(_, section)| Some(section.id) != draft.section)
                                .map(|(index, section)| {
                                    let id = section.id;
                                    kit.control(
                                        key(format!("compose-move-to-{id}")),
                                        format!("Section {}", index + 1),
                                        Tone::Neutral,
                                        false,
                                        true,
                                        cx.listener(move |board, _, _, cx| {
                                            board.edit_lab_draft(
                                                |draft| draft.move_node(id),
                                                true,
                                                cx,
                                            );
                                        }),
                                    )
                                }),
                        ),
                    )
                });
        }
        if bench.pane == EditorPane::Add {
            editor = editor.child(self.lab_palette(kit, draft, cx));
        }
        let editor = kit
            .panel()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex_none()
                    .child(kit.caption("EDITING"))
                    .child(kit.heading(draft.selection_label()))
                    .child(
                        div().flex().flex_wrap().gap_1().children(
                            draft
                                .interface
                                .chrome
                                .builder_tools
                                .into_iter()
                                .map(|pane| {
                                    let label = pane.label();
                                    kit.tab(
                                        key(format!("builder-pane-{label}")),
                                        label,
                                        bench.pane == pane,
                                        cx.listener(move |board, _, _, cx| {
                                            board.dynamic_lab.workbench.open_pane(pane);
                                            cx.notify();
                                        }),
                                    )
                                }),
                        ),
                    ),
            )
            .child(
                div()
                    .id("builder-editor-scroll")
                    .when(wide, |el| {
                        el.flex_1()
                            .min_h(px(0.))
                            .overflow_y_scroll()
                            .track_scroll(&bench.editor_scroll)
                    })
                    .child(editor),
            );
        let body = if wide {
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .gap_4()
                .child(
                    div()
                        .w(px(350.))
                        .min_h(px(0.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .child(editor.flex_1()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(preview_header(cx))
                        .child(preview_frame(preview_canvas(cx))),
                )
        } else {
            editor
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .when(wide, |el| el.flex_1().min_h(px(0.)))
            .child(header.flex_none())
            .child(body)
    }

    fn lab_binding_properties(
        &self,
        kit: Tokens,
        interface: &Interface,
        binding: Binding,
        cx: &mut Context<Self>,
    ) -> Div {
        let native = &self.dynamic_lab.native;
        let destination = match binding {
            Binding::Trigger(action) => action.destination(),
            _ => None,
        };
        let (title, description, options): (_, _, Vec<(String, Binding)>) = match binding {
            Binding::Records(_) => (
                "DATA SOURCE",
                "Use the same source for a collection, its filter, and its details.",
                DataSet::ALL
                    .into_iter()
                    .map(|source| (source.name().into(), Binding::Records(source)))
                    .chain(native.sources.iter().map(|source| {
                        (
                            source.label.clone(),
                            Binding::Records(DataSet::Native(source.id)),
                        )
                    }))
                    .collect(),
            ),
            Binding::Measure(_) => (
                "LIVE METRIC",
                "Choose a measure computed from the workspace subscription.",
                Metric::ALL
                    .into_iter()
                    .map(|metric| (metric.label().into(), Binding::Measure(metric)))
                    .collect(),
            ),
            Binding::Trigger(_) => (
                "BUTTON ACTION",
                "Record actions use the selected row from a matching collection. The server checks access.",
                Action::SERVER_ACTIONS
                    .into_iter()
                    .map(|action| (action.label().into(), Binding::Trigger(action)))
                    .chain(native.sources.iter().map(|source| {
                        (
                            format!("{} · {}", source.label, source.action_label),
                            Binding::Trigger(Action::Native {
                                source: source.id,
                                action: source.action_id,
                            }),
                        )
                    }))
                    .chain(interface.screens.iter().map(|screen| {
                        (
                            format!("Open {}", screen.title),
                            Binding::Trigger(Action::open(
                                screen.id,
                                destination
                                    .map_or_else(Presentation::default, |(_, appearance)| {
                                        appearance
                                    }),
                            )),
                        )
                    }))
                    .collect(),
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(kit.caption(title))
            .child(kit.secondary(description))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(
                        options
                            .into_iter()
                            .enumerate()
                            .map(|(index, (label, option))| {
                                kit.control(
                                    key(format!("compose-binding-option-{index}")),
                                    label,
                                    Tone::Neutral,
                                    option == binding,
                                    true,
                                    cx.listener(move |board, _, _, cx| {
                                        board.edit_lab_draft(|draft| draft.bind(option), false, cx);
                                    }),
                                )
                            }),
                    ),
            )
            .when_some(destination, |panel, (screen, appearance)| {
                panel.child(self.presentation_properties(kit, screen, appearance, cx))
            })
    }

    fn chrome_properties(&self, kit: Tokens, draft: &Draft, cx: &mut Context<Self>) -> Div {
        let tabs = draft.interface.chrome.screen_tabs;
        let tools = draft.interface.chrome.builder_tools;
        let screen_index = draft
            .interface
            .screens
            .iter()
            .position(|screen| screen.id == draft.screen)
            .unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(kit.caption("WORKSPACE CHROME"))
            .child(kit.secondary(
                "Optional screen tabs follow screen order. Lab navigation and recovery stay fixed.",
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(kit.control(
                        "screen-tabs",
                        if tabs {
                            "Hide screen tabs"
                        } else {
                            "Show screen tabs"
                        },
                        Tone::Neutral,
                        tabs,
                        true,
                        cx.listener(|lab, _, _, cx| {
                            lab.edit_lab_draft(
                                |draft| {
                                    draft.interface.chrome.screen_tabs =
                                        !draft.interface.chrome.screen_tabs;
                                    draft.interface.version = KIT_VERSION;
                                },
                                true,
                                cx,
                            );
                        }),
                    ))
                    .children(
                        [(true, "Move screen earlier"), (false, "Move screen later")]
                            .into_iter()
                            .map(|(earlier, label)| {
                                kit.control(
                                    key(label.into()),
                                    label,
                                    Tone::Neutral,
                                    false,
                                    if earlier {
                                        screen_index > 0
                                    } else {
                                        screen_index + 1 < draft.interface.screens.len()
                                    },
                                    cx.listener(move |lab, _, _, cx| {
                                        lab.edit_lab_draft(
                                            |draft| {
                                                if let Some(index) =
                                                    draft.interface.screens.iter().position(
                                                        |screen| screen.id == draft.screen,
                                                    )
                                                {
                                                    swap_neighbor(
                                                        &mut draft.interface.screens,
                                                        index,
                                                        earlier,
                                                    );
                                                }
                                            },
                                            false,
                                            cx,
                                        );
                                    }),
                                )
                            }),
                    ),
            )
            .child(kit.caption("BUILDER TOOL ORDER"))
            .child(
                kit.secondary("The first tool opens by default. All three tools remain available."),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(tools.into_iter().enumerate().map(|(index, tool)| {
                        kit.control(
                            key(format!("builder-start-{}", tool.label())),
                            format!("Start with {}", tool.label()),
                            Tone::Neutral,
                            index == 0,
                            true,
                            cx.listener(move |lab, _, _, cx| {
                                lab.edit_lab_draft(
                                    |draft| {
                                        let tools = &mut draft.interface.chrome.builder_tools;
                                        if let Some(index) =
                                            tools.iter().position(|candidate| *candidate == tool)
                                        {
                                            tools[..=index].rotate_right(1);
                                            draft.interface.version = KIT_VERSION;
                                        }
                                    },
                                    false,
                                    cx,
                                );
                            }),
                        )
                    })),
            )
    }

    fn presentation_properties(
        &self,
        kit: Tokens,
        screen: u16,
        appearance: Presentation,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(kit.caption("OPEN AS"))
            .children(
                [
                    ("Default", Some(appearance.default)),
                    ("Browser override", appearance.browser),
                    ("Desktop override", appearance.desktop),
                ]
                .into_iter()
                .enumerate()
                .map(|(host, (label, active))| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(kit.secondary(label))
                        .child(
                            div().flex().flex_wrap().gap_1().children(
                                (host != 0)
                                    .then_some(None)
                                    .into_iter()
                                    .chain(OpenAs::ALL.into_iter().map(Some))
                                    .enumerate()
                                    .map(|(index, mode)| {
                                        kit.control(
                                            key(format!("presentation-{host}-{index}")),
                                            mode.map_or("Use default", OpenAs::label),
                                            Tone::Neutral,
                                            mode == active,
                                            true,
                                            cx.listener(move |lab, _, _, cx| {
                                                let mut appearance = appearance;
                                                match host {
                                                    0 => {
                                                        appearance.default =
                                                            mode.unwrap_or_default()
                                                    }
                                                    1 => appearance.browser = mode,
                                                    _ => appearance.desktop = mode,
                                                }
                                                lab.edit_lab_draft(
                                                    |draft| {
                                                        draft.bind(Binding::Trigger(Action::open(
                                                            screen, appearance,
                                                        )))
                                                    },
                                                    false,
                                                    cx,
                                                );
                                            }),
                                        )
                                    }),
                            ),
                        )
                }),
            )
    }

    fn available_parts(&self, draft: &Draft) -> (DataSet, Vec<Component>) {
        use Component::*;
        let native = &self.dynamic_lab.native;
        let source = match self.dynamic_lab.workbench.binding {
            DataSet::Native(id) if native.source(id).is_none() => DataSet::Incidents,
            source => source,
        };
        let mut parts = vec![
            Heading {
                label: "Section heading".into(),
            },
            Text {
                label: "Explain what belongs in this section.".into(),
            },
            Badge {
                label: "In review".into(),
                tone: Tone::Accent,
            },
            Notice {
                label: "Review the record before submitting.".into(),
                tone: Tone::Warning,
            },
            Progress {
                label: "Completion".into(),
                source,
            },
            Filter {
                label: "Filter status".into(),
                source,
            },
            Collection {
                label: format!("{} queue", native.name(source)),
                source,
            },
            Record {
                label: "Selected record".into(),
                source,
            },
        ];
        let action = match source {
            DataSet::Incidents => Some(("Assign to me", Action::AssignIncident)),
            DataSet::Inventory => Some(("Review and approve", Action::ApproveRequest)),
            DataSet::Native(id) => native.source(id).map(|source| {
                (
                    source.action_label.as_str(),
                    Action::Native {
                        source: id,
                        action: source.action_id,
                    },
                )
            }),
        };
        if let Some((label, action)) = action {
            parts.push(Button {
                label: label.into(),
                action,
                tone: Some(Tone::Accent),
            });
        }
        parts.extend(
            crabtime_domain::lab::Metric::ALL
                .into_iter()
                .map(|metric| Metric {
                    label: metric.label().into(),
                    metric,
                }),
        );
        parts.extend(draft.interface.screens.iter().map(|screen| Button {
            label: format!("Open {}", screen.title),
            action: Action::Navigate { screen: screen.id },
            tone: Some(Tone::Neutral),
        }));
        (source, parts)
    }

    fn lab_palette(&self, kit: Tokens, draft: &Draft, cx: &mut Context<Self>) -> Div {
        let native = &self.dynamic_lab.native;
        let (source, parts) = self.available_parts(draft);
        let destination = draft
            .interface
            .screen(draft.screen)
            .and_then(|screen| {
                let id = draft.section?;
                let index = screen
                    .sections
                    .iter()
                    .position(|section| section.id == id)?;
                Some(format!(
                    "Adding to section {} of “{}”",
                    index + 1,
                    screen.title
                ))
            })
            .unwrap_or_else(|| "Adding a component here creates a new section.".into());
        kit.panel()
            .flex()
            .flex_col()
            .gap_2()
            .child(kit.heading("Add components"))
            .child(kit.caption(destination))
            .child(kit.secondary(
                "Choose a data source for the filter, queue, details, progress, and action.",
            ))
            .when(matches!(source, DataSet::Native(_)), |el| {
                el.child(kit.secondary(
                    "Native sources preview current Lab records. Preview actions stay disabled.",
                ))
            })
            .child(
                div().flex().flex_wrap().gap_2().children(
                    DataSet::ALL
                        .into_iter()
                        .chain(
                            native
                                .sources
                                .iter()
                                .map(|source| DataSet::Native(source.id)),
                        )
                        .map(|choice| {
                            kit.control(
                                key(format!("compose-binding-{choice:?}")),
                                native.name(choice).to_owned(),
                                Tone::Neutral,
                                source == choice,
                                true,
                                cx.listener(move |board, _, _, cx| {
                                    board.dynamic_lab.workbench.binding = choice;
                                    cx.notify();
                                }),
                            )
                        }),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(parts.into_iter().enumerate().map(|(index, component)| {
                        let label = if matches!(
                            component,
                            Component::Metric { .. } | Component::Button { .. }
                        ) {
                            component.label().to_owned()
                        } else {
                            component.kind().to_string()
                        };
                        kit.control(
                            key(format!("compose-add-component-{index}")),
                            label,
                            Tone::Neutral,
                            false,
                            true,
                            cx.listener(move |board, _, _, cx| {
                                board.edit_lab_draft(
                                    |draft| draft.add(component.clone()),
                                    true,
                                    cx,
                                );
                            }),
                        )
                    })),
            )
    }

    fn load_lab_draft(&mut self, mut interface: Interface, cx: &mut Context<Self>) {
        let lab = &mut self.dynamic_lab;
        if lab.workbench.publication.is_sending() {
            return;
        }
        lab.workbench.desk.new_document();
        if let Some(project) = interface.project.take() {
            lab.workbench.binding = project.source;
            lab.workbench.desk.load_tools(project);
        }
        let draft = Draft::new(interface, lab.revision);
        lab.workbench.preview_view = ViewState::default();
        lab.workbench.preview_epoch = lab.workbench.preview_epoch.wrapping_add(1);
        lab.workbench.samples = SampleState::default();
        lab.workbench.preview_only = false;
        lab.workbench.choose_draft = false;
        lab.workbench.open_pane(if draft.section.is_none() {
            EditorPane::Add
        } else {
            draft.interface.chrome.builder_tools[0]
        });
        lab.workbench
            .preview_scroll
            .set_offset(point(px(0.), px(0.)));
        lab.workbench.publication = Publication::Idle;
        lab.workbench.preview_view.adopt(&draft.interface);
        lab.workbench.draft = Some(draft);
        self.sync_lab_label(cx);
        cx.notify();
    }

    fn publish_lab_draft(&mut self, cx: &mut Context<Self>) {
        let lab = &self.dynamic_lab;
        let Some(draft) = &lab.workbench.draft else {
            return;
        };
        if lab
            .workbench
            .publish_block(lab, self.connection.live, draft.base)
            .is_some()
        {
            return;
        }
        let Ok(interface) = lab.workbench.publication_interface() else {
            return;
        };
        let Ok(payload) = interface.publication_payload() else {
            return;
        };
        if lab.native.validate(&interface).is_err() {
            return;
        }
        let base = draft.base;
        let publication = match self.queue_lab(base, LabWrite::Publish(payload), cx) {
            Some(attempt) => Publication::Waiting {
                submission: Submission {
                    attempt,
                    revision: base + 1,
                    interface,
                },
                interrupted: false,
            },
            None => Publication::Failed(self.dynamic_lab.status.clone()),
        };
        self.dynamic_lab.workbench.publication = publication;
        cx.notify();
    }

    fn edit_lab_draft(
        &mut self,
        edit: impl FnOnce(&mut Draft),
        refresh_label: bool,
        cx: &mut Context<Self>,
    ) {
        let bench = &mut self.dynamic_lab.workbench;
        if let Some(draft) = &mut bench.draft {
            let previous = (draft.selection(), draft.preview_item());
            let snapshot = draft.clone();
            edit(draft);
            if draft.interface != snapshot.interface {
                bench.desk.record(snapshot);
                bench.preview_epoch = bench.preview_epoch.wrapping_add(1);
                bench.samples.confirmation = None;
            }
            if previous.0 != draft.selection() || refresh_label {
                bench.preview_view.screen = Some(draft.screen);
            }
            bench.preview_view.adopt(&draft.interface);
            if refresh_label || previous != (draft.selection(), draft.preview_item()) {
                bench.preview_scroll.scroll_to_item(
                    draft.preview_item() + usize::from(draft.interface.chrome.screen_tabs),
                );
            }
        }
        if refresh_label {
            self.sync_lab_label(cx);
        }
        cx.notify();
    }

    pub(super) fn navigate_lab_preview(
        &mut self,
        surface: Surface,
        target: u16,
        cx: &mut Context<Self>,
    ) {
        if let Some(view) = self.dynamic_lab.view_mut(surface) {
            view.screen = Some(target);
            view.opened = None;
            view.issue = None;
            if surface == Surface::Draft {
                self.dynamic_lab
                    .workbench
                    .preview_scroll
                    .set_offset(point(px(0.), px(0.)));
            }
            cx.notify();
        }
    }

    fn sync_lab_label(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = &self.dynamic_lab.workbench.draft else {
            return;
        };
        let Some(screen) = draft.interface.screen(draft.screen) else {
            return;
        };
        let label = draft
            .node
            .and_then(|id| {
                screen
                    .sections
                    .iter()
                    .flat_map(|section| &section.nodes)
                    .find(|node| node.id == id)
                    .map(|node| node.component.label())
            })
            .unwrap_or(&screen.title);
        self.lab_label
            .update(cx, |field, cx| field.adopt_title(label, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_workflow_rebinds_controls_and_moves_without_changing_node_identity() {
        let mut draft = Draft::new(blank_workspace(), 1);
        draft.add(Component::Filter {
            label: "Request status".into(),
            source: DataSet::Incidents,
        });
        let filter = draft.node.unwrap();
        draft.bind(Binding::Records(DataSet::Inventory));
        assert!(
            draft
                .payload()
                .unwrap_err()
                .contains("Inventory collection")
        );

        let screen = draft.screen;
        draft.add_missing_collection(screen, DataSet::Inventory);
        let collection = draft.node.unwrap();
        assert!(draft.payload().is_ok());
        let first_section = draft.section.unwrap();
        draft.add_section();
        let second_section = draft.section.unwrap();
        draft.add(Component::Record {
            label: "Review selected request".into(),
            source: DataSet::Inventory,
        });
        draft.choose_section(first_section);
        draft.node = Some(collection);
        draft.move_node(second_section);
        assert_eq!(draft.section, Some(second_section));
        assert_eq!(draft.selected_node().unwrap().id, collection);
        assert!(
            matches!(draft.interface.screen(screen).unwrap().sections[0].nodes.as_slice(),
            [node] if node.id == filter)
        );
        assert!(draft.payload().is_ok());
    }

    #[test]
    fn preview_selection_tracks_stable_ids_across_reordering_and_screen_changes() {
        let mut draft = Draft::new(workspace_example(), 1);
        draft.choose_section(4);
        let node = draft.section_mut().unwrap().nodes[1].id;
        draft.node = Some(node);
        assert_eq!(draft.preview_item(), 4);
        assert_eq!(draft.selected_node().unwrap().id, node);
        draft.section_order(true);
        assert_eq!(
            draft.selection(),
            EditSelection {
                screen: TRIAGE,
                section: Some(4),
                node: Some(node)
            }
        );
        assert_eq!(draft.preview_item(), 3);

        draft.choose_screen(APPROVALS);
        assert_eq!(
            draft.selection(),
            EditSelection {
                screen: APPROVALS,
                section: Some(1),
                node: None
            }
        );
        assert_eq!(draft.preview_item(), 1);
        draft.choose_title();
        assert_eq!(draft.preview_item(), 0);
    }

    #[test]
    fn a_blank_draft_can_publish_and_reordering_preserves_node_identity() {
        let mut draft = Draft::new(blank_workspace(), 2);
        assert!(draft.payload().unwrap_err().contains("Untitled workspace"));
        draft.add_section();
        assert!(draft.payload().unwrap_err().contains("Section 1"));
        draft.add(Component::Heading {
            label: "Queue".into(),
        });
        draft.add(Component::Collection {
            label: "Incidents".into(),
            source: DataSet::Incidents,
        });
        let first_ids: Vec<_> = draft
            .section_mut()
            .unwrap()
            .nodes
            .iter()
            .map(|node| node.id)
            .collect();
        draft.order(true);
        let moved_ids: Vec<_> = draft
            .section_mut()
            .unwrap()
            .nodes
            .iter()
            .map(|node| node.id)
            .collect();
        assert_eq!(moved_ids, [first_ids[1], first_ids[0]]);
        assert!(draft.interface.encode().is_ok());
        assert_eq!(draft.base, 2);
        draft.remove();
        draft.add(Component::Text {
            label: "Replacement".into(),
        });
        assert!(draft.node.unwrap() > first_ids[1]);
    }

    fn publishing() -> Workbench {
        let interface = workspace_example();
        Workbench {
            draft: Some(Draft::new(interface.clone(), 4)),
            publication: Publication::Waiting {
                submission: Submission {
                    attempt: 12,
                    revision: 5,
                    interface,
                },
                interrupted: false,
            },
            ..Workbench::default()
        }
    }

    #[test]
    fn reader_offline_and_stale_states_explain_why_publish_is_blocked() {
        let mut lab = DynamicLab {
            ready: true,
            revision: 5,
            ..DynamicLab::default()
        };
        let bench = Workbench::default();
        assert!(
            bench
                .publish_block(&lab, true, 5)
                .unwrap()
                .contains("Read-only")
        );
        assert!(
            bench
                .publish_block(&lab, false, 5)
                .unwrap()
                .contains("unavailable")
        );
        lab.can_write = true;
        assert!(
            bench
                .publish_block(&lab, true, 4)
                .unwrap()
                .contains("changed")
        );
        assert_eq!(bench.publish_block(&lab, true, 5), None);
    }

    #[test]
    fn acknowledgment_is_not_publication_and_local_edits_survive_confirmation() {
        let mut bench = publishing();
        bench.publication_result(12, &Ok(1.0));
        assert!(bench.publication.is_sending());
        let draft = bench.draft.as_mut().unwrap();
        draft.interface.theme = Theme::Paper;
        bench.observed(5, &workspace_example());
        assert!(matches!(bench.publication, Publication::Live(5)));
        let draft = bench.draft.as_ref().unwrap();
        assert_eq!(draft.base, 5);
        assert_eq!(draft.interface.theme, Theme::Paper);
    }

    #[test]
    fn rejections_keep_the_draft_and_interrupted_submissions_can_be_confirmed() {
        let mut bench = publishing();
        bench.publication_result(8, &Err(LabWriteError::Rejected("old submission".into())));
        assert!(bench.publication.is_sending());
        bench.publication_result(12, &Err(LabWriteError::Rejected("stale revision".into())));
        assert!(
            matches!(bench.publication, Publication::Failed(ref reason) if reason.contains("stale revision"))
        );
        assert_eq!(bench.draft.as_ref().unwrap().base, 4);

        let mut bench = publishing();
        bench.interrupt_publication();
        assert!(!bench.publication.is_sending());
        bench.observed(5, &workspace_example());
        assert!(matches!(bench.publication, Publication::Live(5)));
    }

    #[test]
    fn a_different_live_layout_does_not_confirm_a_submission() {
        let mut bench = publishing();
        let mut other = workspace_example();
        other.theme = Theme::Paper;
        bench.observed(5, &other);
        assert!(matches!(bench.publication, Publication::Failed(_)));
        assert_eq!(bench.draft.as_ref().unwrap().base, 4);
    }
}
