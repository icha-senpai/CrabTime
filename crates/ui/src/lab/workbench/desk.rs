//! Activity shell over the existing Lab model. Nothing here creates a client
//! or gives an authored button access to a workstation command.
mod editing;
mod experience;
mod modules;
mod panels;
mod project;
mod shell;

use super::*;
use crate::lab::render::EditSelection;
use crate::lab::{
    ClosePresentation, DATABASE, Intent, Intents, Navigate, NextControl, PreviousControl, Route,
};
use crate::workspace::{self, Dock, Pane, Place, Tree};
use editing::Fragment;
use gpui::{AnyElement, App, ClipboardItem, FocusHandle, KeyDownEvent, Role, Window, rgb};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
enum Activity {
    #[default]
    Home,
    Design,
    Data,
    Logic,
    Style,
    Verify,
    Monitor,
    Publish,
    Settings,
}
impl Activity {
    const ALL: [Self; 9] = [
        Self::Home,
        Self::Design,
        Self::Data,
        Self::Logic,
        Self::Style,
        Self::Verify,
        Self::Monitor,
        Self::Publish,
        Self::Settings,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Design => "Design",
            Self::Data => "Data",
            Self::Logic => "Logic",
            Self::Style => "Style",
            Self::Verify => "Verify",
            Self::Monitor => "Monitor",
            Self::Publish => "Publish",
            Self::Settings => "Settings",
        }
    }
    fn needs_draft(self) -> bool {
        !matches!(self, Self::Home | Self::Settings | Self::Monitor)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
enum Density {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
enum Appearance {
    #[default]
    Graphite,
    Paper,
    Contrast,
}
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
enum Guidance {
    Guided,
    #[default]
    Standard,
    Advanced,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Profile {
    appearance: Appearance,
    guidance: Guidance,
    density: Density,
    blue: bool,
    docks: BTreeMap<Activity, Dock>,
    alternate_keys: bool,
    shortcuts: BTreeMap<Activity, u8>,
}
impl Profile {
    fn valid(&self) -> bool {
        self.docks.values().all(Dock::valid)
            && self.shortcuts.values().all(|key| (1..=9).contains(key))
            && self
                .shortcuts
                .values()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.shortcuts.len()
    }
    fn assign(&mut self, activity: Activity, key: u8) -> Result<(), String> {
        if key == 0 {
            self.shortcuts.remove(&activity);
        } else if !(1..=9).contains(&key) {
            return Err("Choose a number from 1 to 9".into());
        } else if let Some((other, _)) = self
            .shortcuts
            .iter()
            .find(|(a, k)| **a != activity && **k == key)
        {
            return Err(format!(
                "Ctrl Shift {key} already opens {}. Clear it first.",
                other.label()
            ));
        } else {
            self.shortcuts.insert(activity, key);
        }
        Ok(())
    }
    fn kit(&self) -> Tokens {
        let mut kit = Tokens {
            canvas: 0x101216,
            surface: 0x171a20,
            inset: 0x20242c,
            border: 0x343a45,
            text: 0xdce1eb,
            muted: 0x9aa4b6,
            accent: if self.blue { 0x83ccfb } else { 0xfb839d },
            on_accent: 0x24141b,
            success: 0x6cd7aa,
            warning: 0xf0c47a,
            danger: 0xfa8797,
            space: match self.density {
                Density::Compact => 8.,
                Density::Standard => 12.,
                Density::Comfortable => 16.,
            },
            ..Theme::Operations.into()
        };
        match self.appearance {
            Appearance::Graphite => (),
            Appearance::Paper => {
                kit = Tokens {
                    space: kit.space,
                    ..Theme::Paper.into()
                };
                if self.blue {
                    kit.accent = 0x164a88;
                }
            }
            Appearance::Contrast => {
                kit.canvas = 0;
                kit.surface = 0x080808;
                kit.inset = 0x191919;
                kit.text = 0xffffff;
                kit.muted = 0xeeeeee;
                kit.border = 0xaaaaaa;
                kit.accent = if self.blue { 0x68efff } else { 0xffe566 };
                kit.on_accent = 0;
            }
        }
        kit
    }
}

const SLOTS: [&str; 3] = ["Personal", "Review", "Presentation"];
fn slot_key(slot: usize, backup: bool) -> String {
    format!("workbench-v1-{slot}-{backup}")
}

#[derive(Default)]
pub(super) struct Desk {
    open: bool,
    activity: Activity,
    back: Vec<(Activity, Option<EditSelection>)>,
    forward: Vec<(Activity, Option<EditSelection>)>,
    selection: Vec<u16>,
    inline: Option<EditSelection>,
    settings_section: usize,
    experience: bool,
    tabs: Vec<u16>,
    profile: Profile,
    slot: usize,
    focus: Option<FocusHandle>,
    restore_focus: Option<FocusHandle>,
    palette: bool,
    quick: bool,
    cursor: usize,
    preview: bool,
    viewport: Option<u16>,
    resizing_canvas: Option<(f32, u16)>,
    zoom: i8,
    solo: Option<Pane>,
    narrow: Option<Pane>,
    configure: Option<Pane>,
    undo: Vec<Draft>,
    redo: Vec<Draft>,
    pending: Option<Command>,
    dialog: Option<[FocusHandle; 2]>,
    dialog_origin: Option<FocusHandle>,
    note: String,
    filter: usize,
    result: usize,
    graph_mode: bool,
    binding_open: bool,
    advanced: bool,
    pinned: Option<EditSelection>,
    clipboard: Option<Fragment>,
    generation: u64,
    session: u64,
    drag: Option<Resize>,
    floating_drag: Option<([f32; 2], [u16; 2])>,
    recent: Vec<Component>,
    details: bool,
    report_only: bool,
    evidence: Vec<Run>,
    brief: bool,
    project_mode: bool,
    run_origin: Option<Activity>,
    runtime: modules::Runtime,
    project: project::Tools,
    project_slot: usize,
    project_dock: Dock,
    project_dirty: bool,
    imported: Option<project::Package>,
    flow_source: Option<EditSelection>,
    review: Option<(Interface, u64)>,
}

#[derive(Clone, Copy)]
struct Resize {
    index: usize,
    vertical: bool,
    start: f32,
    initial: f32,
    length: f32,
}

struct Run {
    generation: u64,
    failed: usize,
    missing: usize,
    passed: usize,
}

impl Desk {
    pub(super) fn has_form(&self) -> bool {
        self.runtime.form.is_some()
    }
    pub(super) fn mark_published(&mut self) {
        self.project_dirty = false;
    }
    pub(super) fn load_tools(&mut self, app: crabtime_domain::lab::project::Application) {
        self.project = app.tools;
        self.project_dock = app.dock;
    }
    pub(super) fn new_document(&mut self) {
        self.runtime = Default::default();
        self.undo.clear();
        self.session = self.session.wrapping_add(1);
        self.redo.clear();
        self.back.clear();
        self.forward.clear();
        self.selection.clear();
        self.inline = None;
        self.tabs.clear();
        self.recent.clear();
        self.evidence.clear();
        self.pending = None;
        self.pinned = None;
        self.project_mode = false;
        self.run_origin = None;
        self.project = Default::default();
        self.project_dock = Default::default();
        self.project_dirty = false;
        self.imported = None;
        self.flow_source = None;
        self.preview = false;
        self.review = None;
        self.generation = self.generation.wrapping_add(1);
    }
    pub(super) fn record(&mut self, draft: Draft) {
        self.selection.clear();
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push(draft);
        self.redo.clear();
        self.review = None;
        self.generation = self.generation.wrapping_add(1);
    }
    pub(super) fn project_can_restart(&self) -> bool {
        !self.project_dirty && self.runtime.form.is_none()
    }
    fn dock(&self) -> Dock {
        if self.project_mode {
            self.project_dock.clone()
        } else {
            self.profile
                .docks
                .get(&self.activity)
                .cloned()
                .unwrap_or_default()
        }
    }
    fn dock_mut(&mut self) -> &mut Dock {
        if self.project_mode {
            &mut self.project_dock
        } else {
            self.profile.docks.entry(self.activity).or_default()
        }
    }
    fn store(&mut self, cx: &App) {
        if self.project_mode {
            self.project_dirty = true;
            return;
        }
        if !workspace::save(cx, &slot_key(self.slot, false), &self.profile) {
            self.note = "Preferences are in memory only · storage unavailable".into();
        }
    }
    fn load(&mut self, slot: usize, backup: bool, cx: &App) {
        let restored =
            workspace::read::<Profile>(cx, &slot_key(slot, backup)).filter(Profile::valid);
        if backup && restored.is_none() {
            self.note = "No saved checkpoint for this profile".into();
            return;
        }
        self.profile = restored.unwrap_or_else(|| {
            if let Some(previous) =
                workspace::read::<Profile>(cx, &slot_key(slot, true)).filter(Profile::valid)
            {
                self.note = "Recovered saved arrangement".into();
                return previous;
            }
            Profile::default()
        });
        self.slot = slot;
        self.solo = None;
        self.configure = None;
        self.narrow = None;
        self.drag = None;
        workspace::save(cx, "workbench-active-v1", &slot);
    }
}

#[derive(Clone, Debug)]
enum Command {
    Module(modules::Edit),
    Form(modules::FormAction),
    Go(Activity),
    Back,
    Forward,
    Appearance(Appearance),
    Guidance(Guidance),
    SettingsSection(usize),
    Experience,
    EditText,
    CancelText,
    Cut,
    Extend(EditSelection, bool),
    SelectAll,
    CloseTab(u16),
    Group(Layout),
    Legacy(Tab),
    Journal,
    Palette(bool),
    Start(usize),
    Preview,
    Live(bool),
    Detach,
    Pick(EditSelection),
    Panel(Pane),
    Options(Pane),
    Place(Pane, Place),
    Solo(Pane),
    Resize(usize, f32),
    Source(DataSet),
    Add(Component),
    Section,
    Screen,
    Home,
    Rename,
    Move(bool),
    Remove,
    Layout(Layout),
    Tone(Tone),
    Theme(Theme),
    Copy,
    Paste,
    Import(Fragment),
    Duplicate,
    Undo(bool),
    Pin,
    Advanced,
    Width(Option<u16>),
    Zoom(i8),
    Density(Density),
    Accent,
    Keys,
    Profile(usize),
    Save,
    Restore,
    Reset,
    CheckFilter(usize),
    Result(usize),
    Export,
    Publish,
    Confirm,
    Cancel,
    Schema,
    Drop(panels::Drag, EditSelection),
    InsertAt(EditSelection),
    Details,
    ReportOnly,
    MoveTo(u16),
    DockTab(Pane, Pane),
    ResetZoom,
    Project(project::Operation),
    Context(EditSelection),
    Connect(EditSelection),
    Destination(u16),
    InspectRecord(u16),
    WidthDelta(i16),
    ToolWindow(Pane),
    Brief,
    SaveBrief,
    DiscardBrief,
    Condition(u16, Option<project::Rule>),
    GraphMode,
    BindingPanel,
    BindActivity(Activity, u8),
}

impl Workbench {
    pub(super) fn refresh_live_project(&mut self, interface: &Interface) {
        if let Some(mut live) = self.live.take()
            && let Some(app) = interface.project.clone()
        {
            let form = live.runtime.form.take();
            let mut next = Desk {
                focus: live.focus,
                profile: live.profile,
                activity: Activity::Design,
                project_mode: true,
                open: true,
                ..Default::default()
            };
            next.load_tools(app);
            next.runtime.form = form;
            self.live = Some(next);
        }
    }
    pub(in crate::lab) fn close_live_project(&mut self) {
        self.live = None;
    }
}

impl Lab {
    fn sync_workbench_theme(&self, cx: &mut Context<Self>) {
        let palette = self.desk().profile.kit().field_palette();
        for field in [&self.command_query, &self.notes, &self.lab_label] {
            field.update(cx, |field, cx| field.set_palette(palette, cx));
        }
        self.desk().runtime.apply_palette(palette, cx);
    }
    pub(in crate::lab) fn open_live_project(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(app) = self
            .dynamic_lab
            .displayed
            .as_ref()
            .and_then(|(_, layout)| layout.project.clone())
        else {
            return;
        };
        self.verification.close();
        self.command_query
            .update(cx, |field, cx| field.clear(w, cx));
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let mut live = Desk {
            focus: Some(focus),
            activity: Activity::Design,
            project_mode: true,
            open: true,
            ..Default::default()
        };
        live.load_tools(app);
        self.dynamic_lab.workbench.live = Some(live);
        cx.notify();
    }
    fn app_surface(&self) -> Surface {
        if self.dynamic_lab.workbench.live.is_some()
            && let Some((revision, _)) = &self.dynamic_lab.displayed
        {
            Surface::Live(*revision)
        } else {
            Surface::Draft
        }
    }
    pub(in crate::lab) fn query_changed(&mut self) {
        self.desk_mut().cursor = 0;
    }
    fn desk(&self) -> &Desk {
        let b = &self.dynamic_lab.workbench;
        b.live.as_ref().unwrap_or(&b.desk)
    }
    fn desk_mut(&mut self) -> &mut Desk {
        let b = &mut self.dynamic_lab.workbench;
        b.live.as_mut().unwrap_or(&mut b.desk)
    }
    pub(in crate::lab) fn in_workbench(&self) -> bool {
        self.desk().open
    }
    pub(in crate::lab) fn enter_workbench(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.verification.close();
        self.dynamic_lab.tab = Tab::Compose;
        let desk = self.desk_mut();
        if desk.focus.is_none() {
            desk.focus = Some(cx.focus_handle());
            let slot = workspace::read::<usize>(cx, "workbench-active-v1")
                .filter(|s| *s < SLOTS.len())
                .unwrap_or(0);
            desk.load(slot, false, cx);
        }
        desk.open = true;
        desk.preview = false;
        desk.configure = None;
        desk.solo = None;
        desk.narrow = None;
        desk.activity = Activity::Home;
        desk.back.clear();
        desk.forward.clear();
        self.dynamic_lab.workbench.choose_draft = false;
        if let Some(d) = self.dynamic_lab.workbench.draft.as_ref() {
            let screen = d.screen;
            self.dynamic_lab.workbench.preview_view.screen = Some(screen);
            self.dynamic_lab.workbench.preview_view.opened = None;
        }
        let desk = self.desk();
        window.focus(desk.focus.as_ref().unwrap(), cx);
        self.sync_workbench_theme(cx);
        cx.notify();
    }
    fn goto(&mut self, next: Activity, remember: bool, cx: &mut Context<Self>) {
        let selection = self
            .dynamic_lab
            .workbench
            .draft
            .as_ref()
            .map(Draft::selection);
        let next = if next.needs_draft() && selection.is_none() {
            Activity::Home
        } else {
            next
        };
        if next == Activity::Design
            && let Some(s) = selection
        {
            let b = &mut self.dynamic_lab.workbench;
            b.preview_view.screen = Some(s.screen);
            b.preview_view.opened = None;
        }
        if next == Activity::Verify {
            if self.verification.is_open() {
                return;
            }
            self.toggle_verification(cx);
            let counts = self
                .verification
                .results()
                .fold([0usize; 3], |mut a, (s, _, _, _)| {
                    a[match s {
                        "Failed" => 0,
                        "Unverified" => 1,
                        _ => 2,
                    }] += 1;
                    a
                });
            let d = self.desk_mut();
            if d.evidence.len() >= 16 {
                d.evidence.remove(0);
            }
            d.evidence.push(Run {
                generation: d.generation,
                failed: counts[0],
                missing: counts[1],
                passed: counts[2],
            });
        } else {
            self.verification.close();
        }
        let source = self
            .dynamic_lab
            .workbench
            .draft
            .as_ref()
            .and_then(Draft::selected_node)
            .and_then(|n| match n.component.binding() {
                Some(Binding::Records(s)) => Some(s),
                Some(Binding::Trigger(a)) => a.source(),
                Some(Binding::Measure(m)) => Some(m.source()),
                _ => None,
            });
        if let Some(source) = source
            && next == Activity::Data
        {
            self.dynamic_lab.workbench.binding = source;
        }
        let d = self.desk_mut();
        if remember && next != d.activity {
            d.forward.clear();
            if d.back.len() >= 32 {
                d.back.remove(0);
            }
            d.back.push((d.activity, selection));
        }
        d.activity = next;
        d.inline = None;
        d.selection.clear();
        d.experience = false;
        d.flow_source = None;
        d.project_mode = false;
        d.solo = None;
        d.narrow = None;
        d.configure = None;
        d.drag = None;
        d.resizing_canvas = None;
        d.preview = false;
        d.review = None;
        d.report_only = false;
        d.result = 0;
        if next == Activity::Publish {
            let bench = &mut self.dynamic_lab.workbench;
            bench.desk.review = bench
                .publication_interface()
                .ok()
                .zip(bench.draft.as_ref().map(|draft| draft.base));
        }
    }

    fn blocked(&self, command: &Command) -> Option<String> {
        let bench = &self.dynamic_lab.workbench;
        let d = self.desk();
        match command {
            Command::Module(
                modules::Edit::Field(_) | modules::Edit::Blank | modules::Edit::NewFlow(_),
            ) if !d.runtime.has_name() => Some("Choose Enter a name first".into()),
            Command::Undo(_)
                if matches!(d.activity, Activity::Data | Activity::Logic)
                    && bench.publication.is_sending() =>
            {
                Some("Waiting for publication".into())
            }
            Command::Undo(redo) if matches!(d.activity, Activity::Data | Activity::Logic) => {
                d.runtime.history_block(*redo)
            }
            Command::Module(modules::Edit::RenameField(old, new)) if old == new => {
                Some("Choose a different name".into())
            }
            Command::Module(_) if bench.publication.is_sending() => {
                Some("Waiting for publication".into())
            }
            Command::Form(action) => self.form_block(action),
            Command::Project(project::Operation::Exit) if d.runtime.form.is_some() => {
                Some("Close or discard the open form first".into())
            }
            Command::Project(op) => self.project_block(op),
            Command::Detach if d.project_mode => {
                Some("Open a separate layout preview from Design".into())
            }
            Command::Go(a) if a.needs_draft() && bench.draft.is_none() => {
                Some("Open a layout first".into())
            }
            Command::Go(Activity::Verify) if !self.can_verify() => {
                Some("Open a draft before verification".into())
            }
            Command::Remove if bench.draft.as_ref().is_none_or(|d| d.section.is_none()) => {
                Some("Choose a component or section".into())
            }
            Command::Screen
                if bench
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.interface.screens.len() >= 6) =>
            {
                Some("Maximum of six screens".into())
            }
            Command::Section
                if bench
                    .draft
                    .as_ref()
                    .and_then(|d| d.interface.screen(d.screen))
                    .is_some_and(|s| s.sections.len() >= 6) =>
            {
                Some("Maximum of six sections".into())
            }
            Command::Undo(false) if d.undo.is_empty() => Some("No edits to undo".into()),
            Command::Undo(true) if d.redo.is_empty() => Some("No edits to redo".into()),
            Command::Back if d.back.is_empty() => Some("No previous activity".into()),
            Command::Forward if d.forward.is_empty() => Some("No next activity".into()),
            Command::EditText
                if bench
                    .draft
                    .as_ref()
                    .is_none_or(|draft| draft.node.is_none() && draft.section.is_some()) =>
            {
                Some("Select a screen title or a component".into())
            }
            Command::Cut
                if bench
                    .draft
                    .as_ref()
                    .is_none_or(|draft| draft.section.is_none()) =>
            {
                Some("Select a section or component to cut".into())
            }
            Command::Start(_) if bench.publication.is_sending() => {
                Some("Waiting for publication".into())
            }
            Command::Start(3) if self.dynamic_lab.displayed.is_none() => {
                Some("No published layout".into())
            }
            Command::Schema if self.schema_editor.is_none() => {
                Some("Run the disposable browser schema publisher".into())
            }
            Command::Publish => {
                let Some(draft) = &bench.draft else {
                    return Some("No draft".into());
                };
                if matches!(
                    bench.publication,
                    Publication::Waiting {
                        interrupted: true,
                        ..
                    }
                ) {
                    return Some("Publication outcome unknown · review the live workspace before resubmitting".into());
                }
                if d.evidence
                    .last()
                    .is_some_and(|run| run.generation == d.generation && run.failed > 0)
                {
                    return Some("Current verification has failures · fix and verify again".into());
                }
                let app = match bench.publication_interface() {
                    Ok(app) => app,
                    Err(reason) => {
                        return Some(draft.payload().err().unwrap_or_else(|| reason.into()));
                    }
                };
                if !d
                    .review
                    .as_ref()
                    .is_some_and(|(reviewed, base)| reviewed == &app && *base == draft.base)
                {
                    return Some("Changed draft · reopen Publish for review".into());
                }
                if self
                    .dynamic_lab
                    .displayed
                    .as_ref()
                    .is_some_and(|(_, published)| published == &app)
                {
                    return Some("This definition is already live".into());
                }
                app.publication_payload()
                    .map_err(str::to_owned)
                    .err()
                    .or_else(|| {
                        self.dynamic_lab
                            .native
                            .validate(&app)
                            .err()
                            .map(str::to_owned)
                    })
                    .or_else(|| {
                        bench
                            .publish_block(&self.dynamic_lab, self.connection.live, draft.base)
                            .map(str::to_owned)
                    })
            }
            _ => None,
        }
    }

    fn dispatch(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        use Command::*;
        let confirmed = matches!(cmd, Confirm);
        let cmd = if confirmed {
            let Some(cmd) = self.desk_mut().pending.take() else {
                return;
            };
            cmd
        } else {
            cmd
        };
        if !confirmed && self.desk().pending.is_some() && !matches!(cmd, Cancel) {
            return;
        }
        if self.desk().inline.is_some() && !matches!(cmd, Rename | CancelText) {
            self.desk_mut().note = "Press Enter to apply the label or Escape to cancel.".into();
            cx.notify();
            return;
        }
        if (confirmed || matches!(cmd, Cancel))
            && let Some(focus) = self.desk_mut().dialog_origin.take()
        {
            window.focus(&focus, cx);
        }
        if self.desk().project_mode && !self.project_allowed(&cmd) {
            return;
        }
        if self.desk().palette {
            self.desk_mut().palette = false;
            if let Some(focus) = self.desk_mut().restore_focus.take() {
                window.focus(&focus, cx);
            }
        }
        cx.notify();
        if let Some(reason) = self.blocked(&cmd) {
            self.desk_mut().note = reason;
            return;
        }
        self.desk_mut().note.clear();
        self.desk_mut().configure = None;
        // A hidden name/text editor must not keep intercepting the next
        // workspace's keys, including after assistive activation.
        if matches!(
            cmd,
            Go(_) | Pick(_) | Back | Forward | SettingsSection(_) | Start(_)
        ) && let Some(focus) = &self.desk().focus
        {
            window.focus(focus, cx);
        }
        if matches!(
            cmd,
            Add(_) | Duplicate | Paste | Undo(_) | Remove | Section | Screen
        ) && !matches!(
            self.desk().activity,
            Activity::Design | Activity::Data | Activity::Logic | Activity::Style
        ) {
            self.goto(Activity::Design, true, cx);
        }
        if !confirmed
            && (matches!(
                cmd,
                Remove
                    | Reset
                    | Publish
                    | Import(_)
                    | Module(
                        modules::Edit::Detach(_)
                            | modules::Edit::RenameField(..)
                            | modules::Edit::ApplyDock
                            | modules::Edit::Install(_)
                    )
                    | Form(modules::FormAction::Run(_) | modules::FormAction::Reload(..))
            ) || matches!(cmd, SaveBrief | DiscardBrief)
                || matches!(
                    cmd,
                    Project(
                        project::Operation::Open(_)
                            | project::Operation::Save
                            | project::Operation::Accept
                            | project::Operation::DiscardTools
                    )
                )
                || matches!(cmd, Start(_) | Module(modules::Edit::Start(_)))
                    && self.dynamic_lab.workbench.draft.is_some())
        {
            let d = self.desk_mut();
            d.pending = Some(cmd);
            d.dialog_origin = window.focused(cx);
            let handles = d.dialog.get_or_insert_with(|| {
                [
                    cx.focus_handle().tab_stop(true),
                    cx.focus_handle().tab_stop(true),
                ]
            });
            window.focus(&handles[1], cx);
            return;
        }
        let theme_changed = matches!(cmd, Appearance(_) | Profile(_) | Restore | Reset | Accent);
        match cmd {
            Undo(redo) if matches!(self.desk().activity, Activity::Data | Activity::Logic) => {
                self.edit_module(
                    if redo {
                        modules::Edit::Redo
                    } else {
                        modules::Edit::Undo
                    },
                    window,
                    cx,
                );
            }
            Cancel | Confirm => {
                self.desk_mut().pending = None;
                self.desk_mut().configure = None;
                self.desk_mut().imported = None;
            }
            Go(a) => self.goto(a, true, cx),
            Appearance(mode) => {
                self.desk_mut().profile.appearance = mode;
                self.desk_mut().store(cx);
            }
            Guidance(mode) => {
                self.desk_mut().profile.guidance = mode;
                self.desk_mut().store(cx);
            }
            SettingsSection(i) => {
                self.goto(Activity::Settings, true, cx);
                self.desk_mut().settings_section = i;
            }
            Experience => self.desk_mut().experience = !self.desk().experience,
            EditText => self.begin_text(window, cx),
            CancelText => {
                self.sync_lab_label(cx);
                self.end_text(window, cx);
            }
            Rename => self.apply_text(window, cx),
            Extend(target, range) => self.extend_selection(target, range, cx),
            SelectAll => self.select_siblings(cx),
            Group(layout) => self.group_selection(layout, cx),
            CloseTab(id) => self.close_screen_tab(id, cx),
            Brief => {
                let open = !self.desk().brief;
                self.desk_mut().brief = open;
                if open
                    && self.notes.read(cx).generation() == self.saved_notes
                    && let Some(doc) =
                        workspace::read::<crabtime_domain::blog::Document>(cx, "workbench-brief-v1")
                    && doc.encode().is_ok()
                {
                    self.notes
                        .update(cx, |field, cx| field.adopt_document(&doc, cx));
                    self.saved_notes = self.notes.read(cx).generation();
                }
            }
            SaveBrief => {
                let field = self.notes.read(cx);
                if field.summary().document.encode().is_ok()
                    && workspace::save(cx, "workbench-brief-v1", field.summary().document.as_ref())
                {
                    self.saved_notes = field.generation();
                    self.desk_mut().note = "Saved local brief".into();
                } else {
                    self.desk_mut().note =
                        "Brief is invalid, exceeds 64 KiB or local storage is unavailable".into();
                }
            }
            DiscardBrief => {
                let doc =
                    workspace::read::<crabtime_domain::blog::Document>(cx, "workbench-brief-v1")
                        .filter(|doc| doc.encode().is_ok())
                        .unwrap_or_default();
                self.notes
                    .update(cx, |field, cx| field.adopt_document(&doc, cx));
                self.saved_notes = self.notes.read(cx).generation();
            }
            Project(op) => self.project_action(op, window, cx),
            Module(op) => self.edit_module(op, window, cx),
            Form(op) => self.form_action(op, window, cx),
            Condition(id, rule) => {
                let d = self.desk_mut();
                d.project_dirty = true;
                let rules = &mut d.project.rules;
                if let Some(rule) = rule {
                    rules.insert(id, rule);
                } else {
                    rules.remove(&id);
                }
            }
            Context(s) => {
                if !s.node.is_some_and(|id| self.desk().selection.contains(&id)) {
                    self.desk_mut().selection.clear();
                }
                self.pick(s, cx);
                self.desk_mut().configure = Some(Pane::Inspector);
            }
            Connect(s) => {
                self.pick(s, cx);
                self.desk_mut().flow_source = Some(s);
            }
            Destination(screen) => {
                let Some(from) = self.desk_mut().flow_source.take() else {
                    return;
                };
                self.edit_lab_draft(
                    |d| {
                        if d.interface.screen(screen).is_some() && d.select(from) {
                            let appearance = d
                                .selected_node()
                                .and_then(|n| d.interface.action(n.id))
                                .and_then(Action::destination)
                                .map(|(_, p)| p)
                                .unwrap_or_default();
                            d.bind(Binding::Trigger(Action::open(screen, appearance)));
                        }
                    },
                    true,
                    cx,
                );
            }
            InspectRecord(id) => {
                let b = &mut self.dynamic_lab.workbench;
                if let Some(d) = &b.draft {
                    b.preview_view.select(d.screen, b.binding, id);
                }
            }
            WidthDelta(delta) => {
                let d = self.desk_mut();
                d.viewport = Some(
                    d.viewport
                        .unwrap_or(768)
                        .saturating_add_signed(delta)
                        .clamp(280, 3840),
                );
                d.zoom = 0;
            }
            Back | Forward => {
                let current = (
                    self.desk().activity,
                    self.dynamic_lab
                        .workbench
                        .draft
                        .as_ref()
                        .map(Draft::selection),
                );
                let desk = self.desk_mut();
                let (from, to) = if matches!(cmd, Back) {
                    (&mut desk.back, &mut desk.forward)
                } else {
                    (&mut desk.forward, &mut desk.back)
                };
                if let Some((a, selection)) = from.pop() {
                    to.push(current);
                    if let Some(s) = selection {
                        self.pick(s, cx);
                    }
                    self.goto(a, false, cx);
                }
            }
            Journal | Legacy(_) => {
                self.desk_mut().session = self.desk().session.wrapping_add(1);
                self.verification.close();
                self.desk_mut().open = false;
                self.desk_mut().project_mode = false;
                self.open_lab_tab(
                    if let Legacy(tab) = cmd {
                        tab
                    } else {
                        Tab::Compose
                    },
                    cx,
                );
                if matches!(cmd, Journal) {
                    cx.emit(Navigate(Route::Home));
                }
            }
            Palette(quick) => {
                self.command_query
                    .update(cx, |field, cx| field.clear(window, cx));
                let d = self.desk_mut();
                d.restore_focus = window.focused(cx);
                d.quick = quick;
                d.palette = true;
                d.cursor = 0;
                window.focus(&self.command_query.read(cx).focus.clone(), cx);
            }
            Start(index) => {
                let app = match index {
                    0 => blank_workspace(),
                    1 => workspace_example(),
                    2 => presentation_example(),
                    _ => {
                        let Some((_, app)) = &self.dynamic_lab.displayed else {
                            return;
                        };
                        app.clone()
                    }
                };
                self.load_lab_draft(app, cx);
                self.goto(Activity::Design, true, cx);
            }
            Preview => {
                if self.desk().activity != Activity::Design {
                    self.goto(Activity::Design, true, cx);
                }
                let b = &mut self.dynamic_lab.workbench;
                b.desk.preview = !b.desk.preview;
                b.preview_view.opened = None;
                if let Some(draft) = &b.draft {
                    b.preview_view.screen = Some(draft.screen);
                }
            }
            Live(live) => {
                let b = &mut self.dynamic_lab.workbench;
                let next = if live {
                    PreviewData::Live
                } else {
                    PreviewData::Samples
                };
                if b.preview_data != next {
                    b.preview_data = next;
                    b.samples = Default::default();
                    b.preview_epoch = b.preview_epoch.wrapping_add(1);
                    b.preview_view = Default::default();
                    b.preview_view.screen = b.draft.as_ref().map(|d| d.screen);
                }
            }
            Detach => {
                if let Some(d) = &self.dynamic_lab.workbench.draft {
                    let selected = d.screen;
                    let screen = self
                        .dynamic_lab
                        .workbench
                        .preview_view
                        .screen
                        .unwrap_or(selected);
                    self.desk_mut().configure = None;
                    self.open_layout_window(Surface::Draft, screen, screen, cx);
                }
            }
            Pick(s) => {
                self.desk_mut().selection.clear();
                if let Some(current) = self.dynamic_lab.workbench.draft.as_ref().map(|d| d.screen)
                    && !self.desk().tabs.contains(&current)
                {
                    self.desk_mut().tabs.push(current);
                }
                if !self.desk().tabs.contains(&s.screen) {
                    self.desk_mut().tabs.push(s.screen);
                }
                self.pick(s, cx);
                if !matches!(
                    self.desk().activity,
                    Activity::Design | Activity::Style | Activity::Logic | Activity::Data
                ) {
                    self.goto(Activity::Design, true, cx);
                }
            }
            Drop(item, s) => self.drop_item(item, s, cx),
            InsertAt(s) => {
                self.pick(s, cx);
                self.dispatch(Palette(true), window, cx);
            }
            Panel(p) => {
                let d = self.desk_mut();
                d.solo = None;
                d.narrow = Some(p);
                let dock = d.dock_mut();
                if !dock.root.contains(p) {
                    dock.place(
                        p,
                        workspace::Place::Split(Pane::Editor, p == Pane::Activity),
                    );
                }
                dock.activate(p);
                d.store(cx);
            }
            ToolWindow(p) => self.open_tool_window(p, cx),
            Options(p) => self.desk_mut().configure = Some(p),
            DockTab(p, target) => {
                if self
                    .desk_mut()
                    .dock_mut()
                    .place(p, workspace::Place::Tab(target))
                {
                    self.desk_mut().store(cx);
                }
            }
            Place(p, placement) => {
                let d = self.desk_mut();
                d.configure = None;
                d.solo = None;
                d.narrow = None;
                if !d.dock_mut().place(p, placement) {
                    d.note = "Cannot move this panel there".into();
                } else {
                    d.store(cx);
                }
            }
            Solo(p) => {
                let d = self.desk_mut();
                d.solo = (d.solo != Some(p)).then_some(p);
                d.configure = None;
            }
            Resize(i, r) => {
                self.desk_mut().dock_mut().root.resize(i, r);
                self.desk_mut().store(cx);
            }
            Source(s) => {
                if !matches!(self.desk().activity, Activity::Design | Activity::Data) {
                    self.goto(Activity::Data, true, cx);
                }
                self.dynamic_lab.workbench.binding = s;
            }
            Pin => {
                let b = &mut self.dynamic_lab.workbench;
                b.desk.pinned = if b.desk.pinned.is_some() {
                    None
                } else {
                    b.draft.as_ref().map(Draft::selection)
                };
            }
            Advanced => self.desk_mut().advanced = !self.desk().advanced,
            Details => self.desk_mut().details = !self.desk().details,
            GraphMode => self.desk_mut().graph_mode = !self.desk().graph_mode,
            BindingPanel => self.desk_mut().binding_open = !self.desk().binding_open,
            ReportOnly => self.desk_mut().report_only = !self.desk().report_only,
            Width(width) => {
                self.desk_mut().viewport = width;
                self.desk_mut().zoom = 0;
            }
            ResetZoom => self.desk_mut().zoom = 0,
            Zoom(delta) => self.desk_mut().zoom = (self.desk().zoom + delta).clamp(-4, 4),
            Density(density) => {
                self.desk_mut().profile.density = density;
                self.desk_mut().store(cx);
            }
            Accent => {
                self.desk_mut().profile.blue = !self.desk().profile.blue;
                self.desk_mut().store(cx);
            }
            Keys => {
                self.desk_mut().profile.alternate_keys = !self.desk().profile.alternate_keys;
                self.desk_mut().store(cx);
            }
            BindActivity(activity, key) => {
                let d = self.desk_mut();
                match d.profile.assign(activity, key) {
                    Ok(()) => d.store(cx),
                    Err(reason) => d.note = reason,
                }
            }
            Profile(slot) => self.desk_mut().load(slot, false, cx),
            Save => {
                let d = self.desk_mut();
                if workspace::save(cx, &slot_key(d.slot, true), &d.profile) {
                    d.note = "Arrangement saved".into();
                    d.store(cx);
                } else {
                    d.note = "Couldn't save arrangement".into();
                }
            }
            Restore => {
                let d = self.desk_mut();
                d.load(d.slot, true, cx);
                d.store(cx);
            }
            Reset => {
                let d = self.desk_mut();
                d.profile = Default::default();
                d.solo = None;
                d.configure = None;
                d.store(cx);
            }
            CheckFilter(index) => {
                self.desk_mut().filter = index;
                self.desk_mut().result = 0;
            }
            Result(index) => self.desk_mut().result = index,
            Export => {
                if let Some(json) = self.verification.export() {
                    cx.write_to_clipboard(ClipboardItem::new_string(json));
                }
            }
            Publish => self.publish_lab_draft(cx),
            Schema => {
                if let Some(open) = self.schema_editor {
                    open()
                }
            }
            _ => self.edit_command(cmd, window, cx),
        }
        if theme_changed {
            self.sync_workbench_theme(cx);
        }
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;
    #[test]
    fn legacy_profiles_and_themes_preserve_contrast() {
        let legacy: Profile = serde_json::from_str(r#"{"blue":true,"density":"Compact"}"#).unwrap();
        assert_eq!(legacy.guidance, Guidance::Standard);
        assert_eq!(legacy.appearance, Appearance::Graphite);
        let luminance = |rgb: u32| {
            let linear = |shift: u32| {
                let v = ((rgb >> shift) & 255) as f64 / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
        };
        for appearance in [
            Appearance::Graphite,
            Appearance::Paper,
            Appearance::Contrast,
        ] {
            for blue in [false, true] {
                let kit = Profile {
                    appearance,
                    blue,
                    ..Default::default()
                }
                .kit();
                for (fg, bg) in [
                    (kit.text, kit.canvas),
                    (kit.muted, kit.surface),
                    (kit.on_accent, kit.accent),
                ] {
                    let (a, b) = (luminance(fg), luminance(bg));
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
                }
            }
        }
    }
    #[test]
    fn activity_shortcuts_require_explicit_conflict_resolution() {
        let mut p = Profile::default();
        p.assign(Activity::Design, 1).unwrap();
        assert!(p.assign(Activity::Data, 1).is_err());
        assert_eq!(p.shortcuts.len(), 1);
        p.assign(Activity::Design, 0).unwrap();
        p.assign(Activity::Data, 1).unwrap();
        assert!(p.valid());
        p.shortcuts.insert(Activity::Monitor, 1);
        assert!(!p.valid());
    }
}
