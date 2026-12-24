use super::*;
use gpui::{ClickEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Stateful};

pub(super) fn row() -> Div {
    div().flex().flex_wrap().items_center().gap_1()
}
pub(super) fn stack() -> Div {
    div().flex().flex_col().min_w(px(0.)).gap_2()
}
pub(super) fn scroll(id: String, content: impl IntoElement) -> Stateful<Div> {
    div()
        .id(key(id))
        .flex_1()
        .min_h(px(0.))
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(content)
}

struct Help(String);
impl Render for Help {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x20242c))
            .text_color(rgb(0xdce1eb))
            .p_2()
            .rounded_md()
            .text_sm()
            .child(self.0.clone())
    }
}

impl Lab {
    pub(super) fn tool(
        &self,
        id: impl Into<String>,
        title: impl Into<String>,
        cmd: Command,
        active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let title = title.into();
        let shortcut = match &cmd {
            Command::Duplicate => "Ctrl+D",
            Command::Copy => "Ctrl+C",
            Command::Cut => "Ctrl+X",
            Command::Paste => "Ctrl+V",
            Command::Undo(false) => "Ctrl+Z",
            Command::Undo(true) => "Ctrl+Y",
            Command::EditText => "F2",
            Command::Project(project::Operation::Run) => "F5",
            Command::Solo(Pane::Editor) => "F6",
            _ => "",
        };
        let kit = self.desk().profile.kit();
        let blocked = self.blocked(&cmd);
        let enabled = blocked.is_none();
        let help = blocked.map_or_else(|| title.clone(), |why| format!("{title} · {why}"));
        #[cfg(target_arch = "wasm32")]
        if (self.desk().pending.is_none() || matches!(cmd, Command::Confirm | Command::Cancel))
            && (self.desk().inline.is_none()
                || matches!(cmd, Command::Rename | Command::CancelText))
        {
            let cmd = cmd.clone();
            self.access.add(&help, None, enabled, move |lab, w, cx| {
                lab.dispatch(cmd.clone(), w, cx)
            });
        }
        div()
            .id(key(id.into()))
            .role(Role::Button)
            .aria_label(help.clone())
            .flex_none()
            .flex()
            .items_center()
            .min_h(px((14. + kit.space * 1.5).max(28.)))
            .px_2()
            .rounded(px(2. + kit.space / 4.))
            .text_size(px(13.))
            .border_1()
            .border_color(rgb(if active && enabled {
                kit.accent
            } else {
                kit.surface
            }))
            .bg(rgb(if active && enabled {
                kit.accent
            } else {
                kit.surface
            }))
            .text_color(rgb(if !enabled {
                kit.muted
            } else if active {
                kit.on_accent
            } else {
                kit.text
            }))
            .tooltip(move |_, cx| {
                cx.new(|_| {
                    Help(if shortcut.is_empty() {
                        help.clone()
                    } else {
                        format!("{help}   ·   {shortcut}")
                    })
                })
                .into()
            })
            .when(enabled, |el| {
                el.cursor_pointer()
                    .tab_index(0)
                    .hover(move |s| {
                        if active {
                            s.border_color(rgb(kit.text))
                        } else {
                            s.bg(rgb(kit.inset)).text_color(rgb(kit.text))
                        }
                    })
                    .focus(move |s| {
                        s.border_color(rgb(if active { kit.on_accent } else { kit.accent }))
                    })
                    .active(move |s| s.border_color(rgb(kit.text)).border_2())
                    .on_click(cx.listener(move |lab, event: &ClickEvent, window, cx| {
                        if let Command::Pick(target) = &cmd
                            && target.node.is_some()
                            && lab.desk().activity == Activity::Design
                        {
                            lab.click_layer(*target, event, window, cx);
                        } else {
                            lab.dispatch(cmd.clone(), window, cx)
                        }
                    }))
            })
            .child(
                div()
                    .text_color(rgb(if !enabled {
                        kit.muted
                    } else if active {
                        kit.on_accent
                    } else {
                        kit.text
                    }))
                    .child(title),
            )
    }

    fn commands(&self, cx: &App) -> Vec<(String, Command)> {
        let d = self.desk();
        let mut items = vec![];
        if !d.quick {
            items.extend(
                Activity::ALL
                    .into_iter()
                    .map(|a| (format!("Workspace   /   {}", a.label()), Command::Go(a))),
            );
            items.extend(
                [
                    ("Journal", Command::Journal),
                    ("Classic Lab", Command::Legacy(Tab::Published)),
                    ("Shared draft", Command::Legacy(Tab::Shared)),
                    ("Components", Command::Legacy(Tab::Gallery)),
                    ("Schema designer", Command::Schema),
                    ("Restore saved arrangement", Command::Restore),
                    ("Save arrangement", Command::Save),
                    ("Start guided tutorial", Command::Guidance(Guidance::Guided)),
                    ("Blank layout", Command::Start(0)),
                ]
                .map(|(s, c)| (s.into(), c)),
            );
            items.extend(
                experience::SETTINGS
                    .into_iter()
                    .enumerate()
                    .map(|(i, label)| (format!("Settings / {label}"), Command::SettingsSection(i))),
            );
            for t in crabtime_domain::lab::runtime::Template::ALL {
                items.push((
                    format!("Start / {}", t.name()),
                    Command::Module(modules::Edit::Start(t)),
                ));
            }
        }
        if let Some(draft) = &self.dynamic_lab.workbench.draft {
            if !d.project_mode {
                for t in crabtime_domain::lab::runtime::Template::ALL {
                    items.push((
                        format!("Mount module   /   {}", t.name()),
                        Command::Module(modules::Edit::Add(t)),
                    ));
                }
                if !d.quick {
                    items.push((
                        "Run application".into(),
                        Command::Project(project::Operation::Run),
                    ));
                    for m in &d.project.modules {
                        for (i, flow) in m.flows.iter().enumerate() {
                            items.push((
                                format!("Workflow / {} / {}", m.title, flow.name),
                                Command::Module(modules::Edit::ShowFlow(m.key.clone(), i)),
                            ));
                        }
                        items.push((
                            format!("Module   /   {}   /   Fields", m.title),
                            Command::Module(modules::Edit::Inspect(m.key.clone(), false)),
                        ));
                        items.push((
                            format!("Module   /   {}   /   Workflows", m.title),
                            Command::Module(modules::Edit::Inspect(m.key.clone(), true)),
                        ));
                    }
                }
            }
            if !d.quick {
                items.extend(
                    [
                        ("Undo", Command::Undo(false)),
                        ("Redo", Command::Undo(true)),
                        ("Duplicate selection", Command::Duplicate),
                        ("Copy selection", Command::Copy),
                        ("Cut selection", Command::Cut),
                        ("Rename selection", Command::EditText),
                        ("Focus canvas", Command::Solo(Pane::Editor)),
                        ("Paste fragment", Command::Paste),
                        ("Preview", Command::Preview),
                        ("Open preview window", Command::Detach),
                        ("New section", Command::Section),
                        ("New screen", Command::Screen),
                        ("Remove selection", Command::Remove),
                        ("Move earlier", Command::Move(true)),
                        ("Move later", Command::Move(false)),
                    ]
                    .map(|(s, c)| (s.into(), c)),
                );
                items.extend(
                    Pane::ALL
                        .into_iter()
                        .map(|p| (format!("Panel   /   {}", p.title()), Command::Panel(p))),
                );
                for screen in &draft.interface.screens {
                    let target = EditSelection {
                        screen: screen.id,
                        section: None,
                        node: None,
                    };
                    items.push((
                        format!("Screen   /   {}", screen.title),
                        Command::Pick(target),
                    ));
                    for sec in &screen.sections {
                        for node in &sec.nodes {
                            items.push((
                                format!(
                                    "{}   /   {}   /   {}",
                                    screen.title,
                                    node.component.kind(),
                                    node.component.label()
                                ),
                                Command::Pick(EditSelection {
                                    section: Some(sec.id),
                                    node: Some(node.id),
                                    ..target
                                }),
                            ));
                        }
                    }
                }
                for source in self.sources() {
                    items.push((
                        format!("Data   /   {}", self.dynamic_lab.native.name(source)),
                        Command::Source(source),
                    ));
                }
            }
            items.extend(self.available_parts(draft).1.into_iter().map(|c| {
                (
                    format!("Insert   /   {}   /   {}", c.kind(), c.label()),
                    Command::Add(c),
                )
            }));
        }
        let query = self.command_query.read(cx).text().trim().to_lowercase();
        items.retain(|(name, cmd)| {
            query
                .split_whitespace()
                .all(|word| name.to_lowercase().contains(word))
                && (!d.project_mode || self.project_allowed(cmd))
        });
        if !query.is_empty() {
            items.sort_by_key(|(name, _)| !name.to_lowercase().ends_with(&query));
        }
        items
    }

    fn shortcut(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let ctrl = k.modifiers.control || k.modifiers.platform;
        let field = &self.command_query.read(cx).focus;
        let d = self.desk();
        if d.inline.is_some()
            || (self.lab_label.read(cx).focus.is_focused(w)
                && !d.palette
                && d.pending.is_none()
                && d.configure.is_none())
        {
            if self.lab_label.read(cx).input_busy() {
                return;
            }
            let cmd = match k.key.as_str() {
                "enter" => Command::Rename,
                "escape" => Command::CancelText,
                _ => return,
            };
            cx.stop_propagation();
            w.prevent_default();
            self.dispatch(cmd, w, cx);
            return;
        }
        if let Some([confirm, cancel]) = d.dialog.as_ref().filter(|_| d.pending.is_some())
            && k.key == "tab"
        {
            cx.stop_propagation();
            w.focus(
                if confirm.is_focused(w) {
                    cancel
                } else {
                    confirm
                },
                cx,
            );
            return;
        }
        if self.module_typing(w, cx) && d.pending.is_none() && !d.palette {
            return;
        }
        if self.notes.read(cx).focus.is_focused(w) && !d.palette && d.pending.is_none() {
            return;
        }
        let command = if d.pending.is_some() || d.configure.is_some() {
            if k.key != "escape" {
                return;
            }
            Command::Cancel
        } else if d.palette {
            match k.key.as_str() {
                "escape" => Command::Cancel,
                "enter" | "up" | "down" => {
                    let results = self.commands(cx);
                    if results.is_empty() {
                        return;
                    }
                    let i = d.cursor.min(results.len() - 1);
                    if k.key != "enter" {
                        self.desk_mut().cursor = if k.key == "up" {
                            i.saturating_sub(1)
                        } else {
                            (i + 1).min(results.len() - 1)
                        };
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    results[i].1.clone()
                }
                _ => return,
            }
        } else if ctrl && k.key == "k" && k.modifiers.shift == d.profile.alternate_keys {
            if d.project_mode {
                if !d.project.commands {
                    return;
                }
                Command::Project(project::Operation::Commands)
            } else {
                Command::Palette(false)
            }
        } else if (field.is_focused(w) || self.lab_label.read(cx).focus.is_focused(w))
            && k.key != "escape"
        {
            return;
        } else if !d.project_mode
            && ctrl
            && k.modifiers.shift
            && !k.modifiers.alt
            && let Ok(key) = k.key.parse::<u8>()
            && let Some((&activity, _)) = d.profile.shortcuts.iter().find(|(_, v)| **v == key)
        {
            Command::Go(activity)
        } else if k.key == "escape" && self.dynamic_lab.view(self.app_surface()).opened.is_some() {
            self.layout_intent(self.app_surface(), Intent::Dismiss, cx);
            cx.stop_propagation();
            return;
        } else if k.key == "escape" && d.preview {
            Command::Preview
        } else if k.key == "escape"
            && let Some(p) = d.solo
        {
            Command::Solo(p)
        } else if k.key == "f5" && !event.is_held {
            Command::Project(if d.project_mode {
                project::Operation::Exit
            } else {
                project::Operation::Run
            })
        } else if !d.project_mode && k.modifiers.alt && k.key == "left" {
            Command::Back
        } else if !d.project_mode && k.modifiers.alt && k.key == "right" {
            Command::Forward
        } else if !d.project_mode
            && matches!(
                d.activity,
                Activity::Data | Activity::Logic | Activity::Style
            )
            && ctrl
            && matches!(k.key.as_str(), "z" | "y")
        {
            Command::Undo(k.key == "y" || k.modifiers.shift)
        } else if d.activity != Activity::Design || d.preview || d.project_mode {
            return;
        } else {
            match (ctrl, k.key.as_str()) {
                (false, "/") => Command::Palette(true),
                (false, "f2") => Command::EditText,
                (false, "f6") => Command::Solo(Pane::Editor),
                (true, "x") => Command::Cut,
                (true, "a") => Command::SelectAll,
                (false, "backspace") => Command::Remove,
                (true, "d") => Command::Duplicate,
                (true, "c") => Command::Copy,
                (true, "v") => Command::Paste,
                (true, "z") => Command::Undo(k.modifiers.shift),
                (true, "y") => Command::Undo(true),
                (false, "delete") => Command::Remove,
                _ => return,
            }
        };
        cx.stop_propagation();
        w.prevent_default();
        self.dispatch(command, w, cx);
    }

    fn overlay_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.desk();
        let kit = d.profile.kit();
        let mut panel = stack()
            .w_full()
            .max_w(px(550.))
            .p_4()
            .rounded_lg()
            .border_1()
            .border_color(rgb(kit.border))
            .bg(rgb(kit.surface));
        if let Some(cmd) = &d.pending {
            let message=match cmd {
                Command::Form(modules::FormAction::Reload(..))=>"Discard your unsaved edits and load the latest record? This cannot be undone.".into(),
                Command::Module(modules::Edit::RenameField(from,to))=>format!("Rename {from} to {to} in this draft and all its workflow references? This resets sample data. Published records are not migrated."),
                Command::Module(modules::Edit::ApplyDock)=>"Apply the application's dock to your Design workspace? The previous profile is saved as a recovery checkpoint.".into(),
                Command::Module(modules::Edit::Detach(key))=>format!("Detach {key}? Published records are retained. Local simulation data will be cleared."),
                Command::Module(modules::Edit::Install(module))=>format!("Mount {} ({}) with {} fields and {} flows? The same key reuses existing operator records after publication.",module.title,module.key,module.defaults.len(),module.flows.len()),
                Command::Form(modules::FormAction::Run(call))=>format!("Run {} on {} at revision {}? {}",call.flow,call.module,call.expected,if self.dynamic_lab.workbench.live.is_some(){"This writes to the live database."}else{"Simulation only."}),
                Command::Project(project::Operation::Save)=>format!("Save the current layout and tools to local slot {}? This replaces any previous copy.",project::PROJECTS[d.project_slot]),
                Command::Project(project::Operation::DiscardTools)=>"Discard all modules, simulated records, panel choices, conditions and style overrides? The layout stays open.".into(),
                Command::SaveBrief=>"Save this brief on this device for this database? It is not encrypted. Do not store private or sensitive material.".into(),
                Command::DiscardBrief=>"Replace local edits with the last saved brief? If none exists the brief will be cleared.".into(),
                Command::Project(project::Operation::Accept)=>format!("Replace the current draft with this local project? {}. Check data bindings before publishing.",d.imported.as_ref().map_or(String::new(),|p|p.summary())),
                Command::Publish=>format!("Publish this application to {DATABASE}? This replaces the active layout and its tools for connected users."),
                Command::Import(part)=>format!("Paste {}? Local record bindings will use this workspace. No records are copied.",part.summary()),
                Command::Reset=>"Reset this profile's appearance and panels? Your draft is unchanged.".into(),
                Command::Remove=>"Remove the selected item and its children? You can undo this local edit.".into(),
                _=>"Replace the working draft and its undo history? Unpublished edits will be lost.".into(),
            };
            #[cfg(target_arch = "wasm32")]
            self.access
                .status
                .replace(format!("Confirm change. {message}"));
            panel = panel
                .child(
                    div()
                        .id("confirmation-title")
                        .role(Role::Alert)
                        .aria_label(message.clone())
                        .child(kit.heading("Confirm change")),
                )
                .child(kit.secondary(message))
                .child(
                    row()
                        .child(
                            self.tool("confirm-change", "Confirm", Command::Confirm, true, cx)
                                .when_some(d.dialog.as_ref(), |el, h| el.track_focus(&h[0])),
                        )
                        .child(
                            self.tool("cancel-change", "Cancel", Command::Cancel, false, cx)
                                .when_some(d.dialog.as_ref(), |el, h| el.track_focus(&h[1])),
                        ),
                );
        } else if let Some(pane) = d.configure {
            panel = panel.child(kit.heading(pane.title())).child(
                row()
                    .when(pane == Pane::Inspector && !d.project_mode, |el| {
                        el.child(self.tool(
                            "ctx-duplicate",
                            "Duplicate",
                            Command::Duplicate,
                            false,
                            cx,
                        ))
                        .child(self.tool("ctx-copy", "Copy", Command::Copy, false, cx))
                        .child(self.tool("ctx-rename", "Rename", Command::EditText, false, cx))
                        .child(self.tool("ctx-cut", "Cut", Command::Cut, false, cx))
                        .child(self.tool(
                            "ctx-remove",
                            "Remove",
                            Command::Remove,
                            false,
                            cx,
                        ))
                    })
                    .child(self.tool(
                        "maximize",
                        "Maximize / restore",
                        Command::Solo(pane),
                        false,
                        cx,
                    ))
                    .when(pane == Pane::Editor, |e| {
                        e.child(self.tool(
                            "detach-panel",
                            "Open preview window",
                            Command::Detach,
                            false,
                            cx,
                        ))
                    })
                    .when(pane != Pane::Editor && !d.project_mode, |e| {
                        e.child(self.tool(
                            "open-tool",
                            "Open in window",
                            Command::ToolWindow(pane),
                            false,
                            cx,
                        ))
                    })
                    .when(pane != Pane::Editor, |e| {
                        e.children(
                            [
                                ("Dock left", Place::Left),
                                ("Dock right", Place::Split(Pane::Editor, false)),
                                ("Dock below", Place::Split(Pane::Editor, true)),
                                ("Tab with canvas", Place::Tab(Pane::Editor)),
                                ("Float", Place::Float),
                                ("Hide", Place::Hide),
                            ]
                            .into_iter()
                            .map(|(label, place)| {
                                self.tool(
                                    format!("place-{label}"),
                                    label,
                                    Command::Place(pane, place),
                                    false,
                                    cx,
                                )
                            }),
                        )
                    })
                    .child(self.tool("close-placement", "Close", Command::Cancel, false, cx)),
            );
        } else if d.palette {
            let commands = self.commands(cx);
            let index = d.cursor.min(commands.len().saturating_sub(1));
            panel =
                panel
                    .child(
                        kit.toolbar()
                            .child(kit.caption(if d.quick {
                                "QUICK INSERT"
                            } else {
                                "COMMANDS AND RESOURCES"
                            }))
                            .child(self.tool("palette-exit", "Esc", Command::Cancel, false, cx)),
                    )
                    .child(self.command_query.clone())
                    .when(commands.is_empty(), |el| {
                        el.child(kit.secondary(
                            "No matches. Try a screen name, activity or shortcut setting.",
                        ))
                    })
                    .child(
                        div()
                            .id("command-results")
                            .max_h(px(310.))
                            .overflow_y_scroll()
                            .child(
                                stack().gap_1().children(
                                    commands
                                        .into_iter()
                                        .enumerate()
                                        .skip(index.saturating_sub(6))
                                        .map(|(i, (name, cmd))| {
                                            let text = self.blocked(&cmd).map_or_else(
                                                || name.clone(),
                                                |r| format!("{name}  ·  {r}"),
                                            );
                                            self.tool(format!("cmd-{i}"), text, cmd, index == i, cx)
                                                .w_full()
                                        }),
                                ),
                            ),
                    );
        } else {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .bg(gpui::rgba(0x05060bb0))
                .flex()
                .justify_center()
                .items_start()
                .p_3()
                .child(panel.id("desk-menu").max_h_full().overflow_y_scroll())
                .into_any_element(),
        )
    }

    pub(in crate::lab) fn render_workbench(
        &self,
        w: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let d = self.desk();
        let kit = d.profile.kit();
        let b = &self.dynamic_lab.workbench;
        let size = w.viewport_size();
        let width = f32::from(size.width);
        let header = if d.project_mode {
            kit.toolbar()
                .p_2()
                .bg(rgb(kit.surface))
                .when(!d.note.is_empty(), |el| {
                    el.child(kit.secondary(d.note.clone()))
                })
                .when(b.live.is_some(), |el| {
                    el.child(kit.secondary(self.dynamic_lab.status.clone()))
                })
                .child(kit.caption(format!(
                    "{DATABASE}   /   {}",
                    if b.live.is_some() {
                        format!(
                            "PUBLISHED r{} · {}",
                            self.dynamic_lab.revision, self.connection.status
                        )
                    } else if b.preview_data == PreviewData::Samples {
                        "SIMULATION".into()
                    } else {
                        "LIVE LAYOUT ROWS · MODULES SIMULATED".into()
                    }
                )))
                .child(self.tool(
                    "exit-app",
                    "Exit application",
                    Command::Project(project::Operation::Exit),
                    true,
                    cx,
                ))
        } else {
            kit.toolbar()
                .gap_1()
                .bg(rgb(kit.surface))
                .px_3()
                .py_1()
                .child(
                    row()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(kit.accent))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("CrabTime"),
                        )
                        .when(width > 900., |el| {
                            el.child(
                                kit.secondary(
                                    b.draft
                                        .as_ref()
                                        .and_then(|d| d.interface.screen(d.screen))
                                        .map(|s| format!("/  {}", s.title))
                                        .unwrap_or_else(|| format!("/  {DATABASE}")),
                                ),
                            )
                        })
                        .child(self.tool("go-back", "Back", Command::Back, false, cx))
                        .when(!d.forward.is_empty(), |el| {
                            el.child(self.tool(
                                "go-forward",
                                "Forward",
                                Command::Forward,
                                false,
                                cx,
                            ))
                        }),
                )
                .child(
                    row()
                        .child(self.tool(
                            "commands",
                            if d.profile.alternate_keys {
                                "Search  Ctrl Shift K"
                            } else {
                                "Search  Ctrl K"
                            },
                            Command::Palette(false),
                            false,
                            cx,
                        ))
                        .when(b.draft.is_some(), |el| {
                            let el = el.when(width > 680. || !d.project.modules.is_empty(), |e| {
                                e.child(self.tool(
                                    "run-modules",
                                    "Run application",
                                    Command::Project(project::Operation::Run),
                                    false,
                                    cx,
                                ))
                            });
                            el.child(self.tool(
                                "preview",
                                if d.preview { "Exit preview" } else { "Preview" },
                                Command::Preview,
                                d.preview,
                                cx,
                            ))
                        })
                        .when(width > 820., |e| {
                            e.child(self.tool(
                                "classic",
                                "Classic Lab",
                                Command::Legacy(Tab::Published),
                                false,
                                cx,
                            ))
                        })
                        .child(self.tool("journal", "Journal", Command::Journal, false, cx)),
                )
        };
        let tabs = row()
            .px_2()
            .py_1()
            .bg(rgb(kit.surface))
            .border_b_1()
            .border_color(rgb(kit.border))
            .children(Activity::ALL.into_iter().map(|a| {
                self.tool(
                    format!("activity-{a:?}"),
                    a.label(),
                    Command::Go(a),
                    d.activity == a,
                    cx,
                )
            }));
        let body = match d.activity {
            Activity::Home => self.home_panel(cx).into_any_element(),
            Activity::Settings => self.settings_panel(cx).into_any_element(),
            Activity::Verify if d.report_only => stack()
                .flex_1()
                .min_h(px(0.))
                .child(row().child(self.tool(
                    "summary",
                    "Back to results",
                    Command::ReportOnly,
                    false,
                    cx,
                )))
                .children(
                    self.verification
                        .panel(kit, cx, |lab| &mut lab.verification),
                )
                .into_any_element(),
            Activity::Verify => self.verify_panel(cx).into_any_element(),
            Activity::Publish => self.publish_panel(cx).into_any_element(),
            Activity::Monitor => self.monitor_panel(cx).into_any_element(),
            _ => self
                .docked(width, f32::from(size.height), cx)
                .into_any_element(),
        };
        let status = kit
            .toolbar()
            .bg(rgb(kit.surface))
            .gap_2()
            .px_3()
            .py_1()
            .child(kit.caption(format!(
                    "{}  /  Published r{}  /  {}",
                    self.connection.status,
                    self.dynamic_lab.revision,
                    b.draft
                        .as_ref()
                        .map_or("No local draft".into(), |draft| format!(
                            "Base r{}  /  {}",
                            draft.base,
                            draft.selection_label()
                        ))
                )))
            .child(kit.secondary(if !d.note.is_empty() {
                d.note.clone()
            } else if self.notes.read(cx).generation() != self.saved_notes {
                "Unsaved workspace brief · open Home".into()
            } else if d.project_dirty {
                "Unsaved local tools · save or discard in Home".into()
            } else if let Some(draft) = &b.draft {
                draft
                    .payload()
                    .err()
                    .unwrap_or_else(|| "Local draft · validated structure".into())
            } else {
                "Select a starting point".into()
            }));
        div()
            .id("workbench")
            .key_context("CrabTimeLab")
            .track_focus(d.focus.as_ref().unwrap())
            .capture_key_down(cx.listener(Self::shortcut))
            .on_action(|_: &NextControl, win, cx| win.focus_next(cx))
            .on_action(|_: &PreviousControl, win, cx| win.focus_prev(cx))
            .on_action(cx.listener(|lab, _: &ClosePresentation, window, cx| {
                if lab.desk().palette
                    || lab.desk().pending.is_some()
                    || lab.desk().configure.is_some()
                {
                    lab.dispatch(Command::Cancel, window, cx);
                } else if lab.dynamic_lab.view(lab.app_surface()).opened.is_some() {
                    lab.layout_intent(lab.app_surface(), Intent::Dismiss, cx)
                } else if lab.desk().preview {
                    lab.dispatch(Command::Preview, window, cx)
                }
            }))
            .on_mouse_move(cx.listener(|lab, e: &MouseMoveEvent, _, cx| {
                if let Some((start, width)) = lab.desk().resizing_canvas
                    && e.pressed_button == Some(MouseButton::Left)
                {
                    lab.desk_mut().viewport = Some(
                        (width as f32 + 2. * (f32::from(e.position.x) - start)).clamp(280., 3840.)
                            as u16,
                    );
                    cx.notify();
                }
                if let Some((start, origin)) = lab.desk().floating_drag
                    && e.pressed_button == Some(MouseButton::Left)
                {
                    lab.desk_mut().dock_mut().position = [
                        (origin[0] as f32 + f32::from(e.position.x) - start[0]) as u16,
                        (origin[1] as f32 + f32::from(e.position.y) - start[1]) as u16,
                    ];
                    cx.notify();
                }
                if let Some(r) = lab.desk().drag
                    && e.pressed_button == Some(MouseButton::Left)
                {
                    let pos = f32::from(if r.vertical {
                        e.position.y
                    } else {
                        e.position.x
                    });
                    lab.desk_mut()
                        .dock_mut()
                        .root
                        .resize(r.index, r.initial + (pos - r.start) / r.length);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|lab, _, _, cx| {
                    lab.desk_mut().resizing_canvas = None;
                    if lab.desk_mut().drag.take().is_some()
                        || lab.desk_mut().floating_drag.take().is_some()
                    {
                        lab.desk_mut().store(cx);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|lab, _, _, _| {
                    lab.desk_mut().resizing_canvas = None;
                    lab.desk_mut().drag = None;
                    lab.desk_mut().floating_drag = None;
                }),
            )
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(kit.canvas))
            .text_color(rgb(kit.text))
            .child(header.flex_none())
            .when(!d.preview && !d.project_mode, |el| {
                el.child(tabs.flex_none()).when(
                    d.profile.guidance == Guidance::Guided
                        && matches!(
                            d.activity,
                            Activity::Home
                                | Activity::Design
                                | Activity::Data
                                | Activity::Logic
                                | Activity::Verify
                        ),
                    |e| e.child(self.tutorial(cx).flex_none()),
                )
            })
            .child(body)
            .when(!d.project_mode, |el| el.child(status.flex_none()))
            .children(if d.preview || d.project_mode {
                let surface = self.app_surface();
                self.layout_data(surface).and_then(|layout| {
                    let mut renderer = layout
                        .renderer(self.dynamic_lab.view(surface), Self::layout_intents(cx))
                        .inspect(&self.verification.frame);
                    if surface == Surface::Draft {
                        renderer.project = Some((&d.project, b.binding));
                        if let Some(body) = &d.project.skin
                            && let Ok(skin) = crate::lab::appearance::Skin::decode(body)
                        {
                            renderer.skin = Some(skin.tokens);
                        }
                    }
                    renderer.overlay(layout.interface)
                })
            } else {
                None
            })
            .children(self.overlay_menu(cx))
    }

    fn docked(&self, width: f32, height: f32, cx: &mut Context<Self>) -> Div {
        let d = self.desk();
        let dock = d.dock();
        let min = dock.root.minimum();
        let narrow = width < min[0].max(840.) || height < min[1] + 158.;
        let mode = d
            .preview
            .then_some(Pane::Editor)
            .or(d.solo)
            .or_else(|| narrow.then_some(d.narrow.unwrap_or(Pane::Editor)));
        let mut body = stack().gap_0().flex_1().min_h(px(0.)).relative();
        if !d.preview {
            body = body.child(
                row()
                    .px_2()
                    .py_1()
                    .children(
                        Pane::ALL
                            .into_iter()
                            .filter(|p| !d.project_mode || d.project.enabled(*p))
                            .map(|pane| {
                                self.tool(
                                    format!("show-{pane:?}"),
                                    if d.project_mode {
                                        project::Tools::name(pane)
                                    } else {
                                        pane.title()
                                    },
                                    Command::Panel(pane),
                                    mode == Some(pane),
                                    cx,
                                )
                            }),
                    )
                    .when(!d.project_mode, |e| {
                        e.child(self.tool(
                            "quick-insert",
                            "+ Insert",
                            Command::Palette(true),
                            false,
                            cx,
                        ))
                        .child(self.tool("undo", "Undo", Command::Undo(false), false, cx))
                        .child(self.tool(
                            "redo",
                            "Redo",
                            Command::Undo(true),
                            false,
                            cx,
                        ))
                    })
                    .when(!d.project_mode, |el| {
                        el.child(self.tool("detach", "Open window", Command::Detach, false, cx))
                            .when(d.activity == Activity::Design, |e| {
                                e.child(self.tool(
                                    "focus-canvas",
                                    "Focus",
                                    Command::Solo(Pane::Editor),
                                    d.solo == Some(Pane::Editor),
                                    cx,
                                ))
                            })
                    })
                    .when(d.solo.is_some(), |el| {
                        el.child(self.tool(
                            "restore-solo",
                            "Restore panels",
                            Command::Panel(Pane::Editor),
                            false,
                            cx,
                        ))
                    }),
            );
        }
        let available = [width, (height - 158.).max(1.)];
        if let Some(p) = mode {
            return body.child(self.pane(p, cx));
        }
        body = body.child(self.tree(&dock.root, 1, available, cx));
        if let Some(p) = dock.floating {
            let kit = d.profile.kit();
            body = body.child(
                stack()
                    .absolute()
                    .occlude()
                    .w(px(300.))
                    .h(px((available[1] - 30.).clamp(130., 450.)))
                    .left(px((dock.position[0] as f32).min((width - 300.).max(0.))))
                    .top(px(
                        (dock.position[1] as f32).min((available[1] - 450.).max(0.))
                    ))
                    .bg(rgb(kit.surface))
                    .border_1()
                    .border_color(rgb(kit.accent))
                    .child(
                        kit.toolbar()
                            .child(
                                div()
                                    .px_2()
                                    .cursor_pointer()
                                    .child(kit.caption(format!("::  {}", p.title())))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|lab, e: &MouseDownEvent, _, cx| {
                                            lab.desk_mut().floating_drag = Some((
                                                [e.position.x.into(), e.position.y.into()],
                                                lab.desk().dock().position,
                                            ));
                                            cx.stop_propagation();
                                        }),
                                    ),
                            )
                            .child(self.tool(
                                "float-options",
                                "Redock",
                                Command::Options(p),
                                false,
                                cx,
                            )),
                    )
                    .child(self.pane(p, cx)),
            );
        }
        body
    }

    fn tree(
        &self,
        tree: &Tree,
        index: usize,
        size: [f32; 2],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.desk().profile.kit();
        match tree {
            Tree::Tabs { items, active } => stack()
                .flex_1()
                .min_h(px(0.))
                .gap_0()
                .bg(rgb(kit.surface))
                .overflow_hidden()
                .child(
                    kit.toolbar()
                        .flex_none()
                        .px_1()
                        .py_1()
                        .gap_1()
                        .border_b_1()
                        .border_color(rgb(kit.border))
                        .child(row().children(items.iter().copied().map(|p| {
                            self.tool(
                                format!("pane-{p:?}"),
                                if self.desk().project_mode {
                                    project::Tools::name(p)
                                } else if p == Pane::Editor
                                    && self.desk().activity != Activity::Design
                                {
                                    self.desk().activity.label()
                                } else {
                                    p.title()
                                },
                                Command::Panel(p),
                                false,
                                cx,
                            )
                            .when(*active == p, |el| el.text_color(rgb(kit.accent)))
                            .when(p != Pane::Editor, |el| {
                                el.on_drag(p, |pane, _, _, cx| {
                                    cx.new(|_| Help(pane.title().into()))
                                })
                            })
                            .drag_over::<Pane>(move |style, _, _, _| {
                                style.border_color(rgb(kit.accent))
                            })
                            .on_drop(cx.listener(
                                move |lab, pane: &Pane, w, cx| {
                                    lab.dispatch(Command::DockTab(*pane, p), w, cx)
                                },
                            ))
                        })))
                        .child(
                            self.tool(
                                format!("options-{index}"),
                                "•••",
                                Command::Options(*active),
                                false,
                                cx,
                            )
                            .aria_label("Arrange panel"),
                        ),
                )
                .child(self.pane(*active, cx))
                .into_any_element(),
            Tree::Split {
                first,
                second,
                ratio,
                vertical,
            } => {
                let vertical = *vertical;
                let axis = vertical as usize;
                let length = (size[axis] - 6.).max(1.);
                let split = (length * ratio)
                    .max(first.minimum()[axis])
                    .min(length - second.minimum()[axis])
                    .max(1.);
                let mut a = size;
                a[axis] = split;
                let mut b = size;
                b[axis] = length - split;
                let initial = split / length;
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .min_w(px(0.))
                    .when(vertical, |e| e.flex_col())
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .when(vertical, |e| e.h(px(split)))
                            .when(!vertical, |e| e.w(px(split)))
                            .child(self.tree(first, index * 2, a, cx)),
                    )
                    .child(
                        div()
                            .id(key(format!("split-{index}")))
                            .flex_none()
                            .bg(rgb(kit.canvas))
                            .when(vertical, |e| e.h(px(6.)).cursor_row_resize())
                            .when(!vertical, |e| e.w(px(6.)).cursor_col_resize())
                            .hover(|s| s.bg(rgb(kit.accent)))
                            .tab_index(0)
                            .aria_label("Resize panels with arrow keys")
                            .focus(|s| s.bg(rgb(kit.accent)))
                            .on_key_down(cx.listener(move |lab, e: &KeyDownEvent, w, cx| {
                                let amount = match e.keystroke.key.as_str() {
                                    "left" | "up" => -0.05,
                                    "right" | "down" => 0.05,
                                    _ => return,
                                };
                                lab.dispatch(Command::Resize(index, initial + amount), w, cx);
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |lab, e: &MouseDownEvent, _, cx| {
                                    lab.desk_mut().drag = Some(Resize {
                                        index,
                                        vertical,
                                        initial,
                                        length,
                                        start: f32::from(if vertical {
                                            e.position.y
                                        } else {
                                            e.position.x
                                        }),
                                    });
                                    cx.stop_propagation();
                                }),
                            ),
                    )
                    .child(self.tree(second, index * 2 + 1, b, cx))
                    .into_any_element()
            }
        }
    }
}
