//! A secondary layout view, not a second CrabTime app session. Native windows
//! use the same GPUI app; the browser host bridges render data and typed intents
//! into a separate document because GPUI Web supports one window per document.
use super::{
    ClosePresentation, Lab, NextControl, PreviousControl, bind_keys,
    kit::Tokens,
    render::{
        Intent, Intents, LayoutData, LayoutMode, NativeProjection, Opened, Projection, Surface,
        ViewState,
    },
};
use crate::workspace::Pane;
use crabtime_domain::lab::{DataSet, Interface, OpenAs, Theme, Tone};
use gpui::{
    App, Bounds, Context, ScrollHandle, Task, TitlebarOptions, Window, WindowBounds, WindowOptions,
    div, point, prelude::*, px, rgb, size,
};
use serde::{Deserialize, Serialize};
use std::{rc::Rc, time::Duration};

pub type PopupHost = fn(PopupSource, PopupLaunch) -> Result<(), String>;

#[derive(Clone, Serialize, Deserialize)]
pub struct PopupLaunch {
    target: u16,
    selection: Vec<(DataSet, u16)>,
}

impl PopupLaunch {
    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("layout launch is serializable")
    }

    pub fn decode(serialized: &str) -> Option<Self> {
        serde_json::from_str(serialized).ok()
    }
}

#[derive(Clone)]
pub struct PopupSource {
    read: Rc<dyn Fn() -> Option<Scene>>,
    send: Rc<dyn Fn(Intent)>,
    tool: Option<Rc<dyn Fn(ToolRequest)>>,
    forward: Option<Rc<dyn Fn(String)>>,
}

impl PopupSource {
    pub fn read_wire(&self) -> Option<String> {
        serde_json::to_string(&(self.read)()?).ok()
    }

    pub fn send_wire(&self, message: &str) {
        if let Some(forward) = &self.forward {
            if message.len() <= 2048 {
                forward(message.to_string());
            }
            return;
        }
        if let Some(tool) = &self.tool {
            if message.len() <= 256
                && let Ok(request) = serde_json::from_str(message)
            {
                tool(request);
            }
            return;
        }
        if message.len() <= 2048
            && let Ok(intent) = serde_json::from_str(message)
        {
            (self.send)(intent);
        }
    }

    pub fn from_wire(
        read: impl Fn() -> Option<String> + 'static,
        send: impl Fn(String) + 'static,
    ) -> Self {
        let send = Rc::new(send);
        let tool_send = send.clone();
        Self {
            forward: Some(send.clone()),
            read: Rc::new(move || serde_json::from_str(&read()?).ok()),
            tool: Some(Rc::new(move |request| {
                if let Ok(message) = serde_json::to_string(&request) {
                    tool_send(message)
                }
            })),
            send: Rc::new(move |intent| {
                if let Ok(message) = serde_json::to_string(&intent) {
                    send(message);
                }
            }),
        }
    }
}

#[derive(PartialEq, Serialize, Deserialize)]
struct Scene {
    tool: Option<ToolSnapshot>,
    shared_revision: Option<u64>,
    native_ready: bool,
    interface: Interface,
    projection: Projection,
    native: NativeProjection,
    mode: LayoutMode,
    issue: Option<String>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct ToolSnapshot {
    pub pane: Pane,
    pub generation: u64,
    pub rows: Vec<String>,
    pub selection: (u16, Option<u16>, Option<u16>),
    pub source: DataSet,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct ToolRequest {
    pub generation: u64,
    pub index: usize,
    pub selection: (u16, Option<u16>, Option<u16>),
    pub source: DataSet,
}

impl Scene {
    fn data(&self) -> LayoutData<'_> {
        LayoutData {
            interface: &self.interface,
            projection: &self.projection,
            native: &self.native,
            mode: self.mode,
        }
    }
}

impl Lab {
    /// Tools receive display rows, never the SDK or live records. Resolve
    /// requests against the owner, not an arbitrary serialized host command.
    pub(super) fn open_tool_window(&self, pane: Pane, cx: &mut Context<Self>) {
        let entity = cx.entity().downgrade();
        let app = cx.to_async();
        let session = self.tool_session();
        let read = Rc::new(move || {
            let entity = entity.upgrade()?;
            app.update(|cx| {
                let lab = entity.read(cx);
                if lab.tool_session() != session {
                    return None;
                }
                let tool = lab.tool_snapshot(pane)?;
                let mut mode = lab.layout_data(Surface::Draft)?.mode;
                mode.confirmation = None;
                mode.counter = None;
                Some(Scene {
                    tool: Some(tool),
                    interface: crabtime_domain::lab::blank_workspace(),
                    projection: Default::default(),
                    native: Default::default(),
                    mode,
                    shared_revision: None,
                    native_ready: false,
                    issue: None,
                })
            })
        });
        let entity = cx.entity().downgrade();
        let app = cx.to_async();
        let tool = Rc::new(move |request: ToolRequest| {
            let entity = entity.clone();
            app.spawn(async move |cx| {
                let _ = entity.update(cx, |lab, cx| {
                    if lab.tool_session() == session {
                        lab.tool_select(pane, request, cx);
                    }
                });
            })
            .detach();
        });
        let opening = open_in_host(
            cx,
            PopupSource {
                read,
                send: Rc::new(|_| {}),
                tool: Some(tool),
                forward: None,
            },
            PopupLaunch {
                target: 0,
                selection: vec![],
            },
            self.popup,
        );
        cx.spawn(async move |weak, cx| {
            if let Err(reason) = opening.await {
                let _ = weak.update(cx, |lab, cx| lab.tool_issue(reason, cx));
            }
        })
        .detach();
    }

    pub(super) fn open_layout_window(
        &self,
        surface: Surface,
        origin: u16,
        target: u16,
        cx: &mut Context<Self>,
    ) {
        let host = self.popup;
        let epoch = self.dynamic_lab.workbench.preview_epoch;
        let launch = PopupLaunch {
            target,
            selection: self.dynamic_lab.view(surface).selected(origin),
        };

        let app = cx.to_async();
        let lab = cx.entity().downgrade();
        let read = Rc::new(move || {
            let lab = lab.upgrade()?;
            app.update(|app| {
                let lab = lab.read(app);
                if surface == Surface::Draft && lab.dynamic_lab.workbench.preview_epoch != epoch {
                    return None;
                }
                let data = lab.layout_data(surface)?;
                Some(Scene {
                    tool: None,
                    shared_revision: if surface == Surface::Shared {
                        lab.dynamic_lab.shared.revision()
                    } else {
                        None
                    },
                    native_ready: lab.dynamic_lab.native_ready,
                    interface: data.interface.clone(),
                    projection: data.projection.clone(),
                    native: data.native.clone(),
                    mode: data.mode,
                    issue: lab.dynamic_lab.view(surface).issue.clone(),
                })
            })
        });

        let lab = cx.entity().downgrade();
        let app = cx.to_async();
        let send = Rc::new(move |intent: Intent| {
            // The child has no client. The parent pins the surface and checks
            // its current layout, permission and revision before any write.
            if !match intent {
                Intent::Activate { action, .. } => action.destination().is_none(),
                Intent::Confirm(command) => command.surface == surface,
                Intent::CancelConfirmation => true,
                _ => false,
            } {
                return;
            }
            let lab = lab.clone();
            app.spawn(async move |cx| {
                let _ = lab.update(cx, |lab, cx| {
                    if surface != Surface::Draft || lab.dynamic_lab.workbench.preview_epoch == epoch
                    {
                        lab.layout_intent(surface, intent, cx);
                    }
                });
            })
            .detach();
        });

        let opening = open_in_host(
            cx,
            PopupSource {
                read,
                send,
                tool: None,
                forward: None,
            },
            launch,
            host,
        );
        cx.spawn(async move |lab, cx| {
            if let Err(issue) = opening.await {
                let _ = lab.update(cx, |lab, cx| {
                    if let Some(view) = lab.dynamic_lab.view_mut(surface) {
                        view.issue = Some(issue);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}

fn open_in_host(
    cx: &mut App,
    source: PopupSource,
    launch: PopupLaunch,
    host: Option<PopupHost>,
) -> Task<Result<(), String>> {
    if let Some(host) = host {
        // Must happen inside the original click to preserve browser user activation.
        return Task::ready(host(source, launch));
    }
    if cfg!(target_arch = "wasm32") {
        return Task::ready(Err("This browser host does not support popups.".into()));
    }
    open_view(cx, source, launch, host)
}

pub fn open_popup_view(cx: &mut App, source: PopupSource, launch: PopupLaunch, host: PopupHost) {
    bind_keys(cx);
    let opening = open_view(cx, source, launch, Some(host));
    cx.spawn(async move |_| -> gpui::Result<()> {
        opening.await.map_err(std::io::Error::other)?;
        Ok(())
    })
    .detach_and_log_err(cx);
    cx.activate(true);
}

fn open_view(
    cx: &mut App,
    source: PopupSource,
    launch: PopupLaunch,
    host: Option<PopupHost>,
) -> Task<Result<(), String>> {
    let window = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(720.), px(600.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("CrabTime · Layout detail".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        move |window, cx| {
            #[cfg(windows)]
            recover_display(window, cx);
            #[cfg(not(windows))]
            let _ = window;
            cx.new(|cx| Detached::new(source, launch, host, cx))
        },
    );
    cx.spawn(async move |_| {
        window
            .await
            .map(|_| ())
            .map_err(|error| format!("Could not open layout window: {error}"))
    })
}

#[cfg(windows)]
fn recover_display(window: &Window, cx: &App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow},
        UI::WindowsAndMessaging::{
            IsIconic, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
        },
    };
    let mut context = window.to_async(cx);
    let clock = cx.background_executor().clone();
    cx.spawn(async move |_| {
        loop {
            clock.timer(Duration::from_secs(1)).await;
            if context
                .update(|window, _| {
                    let Ok(handle) = HasWindowHandle::window_handle(window) else {
                        return;
                    };
                    let RawWindowHandle::Win32(win) = handle.as_raw() else {
                        return;
                    };
                    let hwnd = win.hwnd.get() as *mut _;
                    // SAFETY: this update owns a live GPUI window on its UI thread.
                    // A missing monitor means no intersection with any display;
                    // leave minimized and partially visible windows alone.
                    unsafe {
                        if IsIconic(hwnd) == 0
                            && MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL).is_null()
                        {
                            SetWindowPos(
                                hwnd,
                                std::ptr::null_mut(),
                                32,
                                32,
                                0,
                                0,
                                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                            );
                        }
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

struct Detached {
    verification: super::verification::Monitor,
    source: PopupSource,
    host: Option<PopupHost>,
    view: ViewState,
    scene: Option<Scene>,
    ended: bool,
    scroll: ScrollHandle,
    _refresh: Task<()>,
}

impl Detached {
    fn new(
        source: PopupSource,
        launch: PopupLaunch,
        host: Option<PopupHost>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = ViewState::default();
        view.screen = Some(launch.target);
        for (data, record) in launch.selection {
            view.select(launch.target, data, record);
        }
        let read = source.read.clone();
        let clock = cx.background_executor().clone();
        let refresh = cx.spawn(async move |view, cx| {
            loop {
                let next = read();
                let ended = next.is_none();
                if view.update(cx, |view, cx| view.observe(next, cx)).is_err() || ended {
                    break;
                }
                clock.timer(Duration::from_millis(200)).await;
            }
        });
        Self {
            verification: Default::default(),
            source,
            host,
            view,
            scene: None,
            ended: false,
            scroll: ScrollHandle::new(),
            _refresh: refresh,
        }
    }

    fn observe(&mut self, scene: Option<Scene>, cx: &mut Context<Self>) {
        self.ended = scene.is_none();
        if self.scene != scene || self.ended {
            if self.ended
                || self.scene.as_ref().and_then(|s| s.shared_revision)
                    != scene.as_ref().and_then(|s| s.shared_revision)
            {
                self.verification = Default::default();
            } else if self.scene.as_ref().map(|s| &s.interface)
                != scene.as_ref().map(|s| &s.interface)
            {
                self.verification.close();
            }
            if let Some(scene) = &scene {
                self.view.adopt(&scene.interface);
            }
            self.scene = scene;
            cx.notify();
        }
    }

    fn input(&mut self, intent: Intent, cx: &mut Context<Self>) {
        match intent {
            Intent::Navigate(target) => {
                if self.scene.as_ref().is_some_and(|scene| {
                    scene.interface.chrome.screen_tabs && scene.interface.screen(target).is_some()
                }) {
                    self.navigate(self.view.screen.unwrap_or(target), target);
                }
            }
            Intent::Filter {
                screen,
                source,
                filter,
            } => self.view.filter(screen, source, filter),
            Intent::Select {
                screen,
                source,
                record,
            } => self.view.select(screen, source, record),
            Intent::Dismiss => {
                self.view.opened = None;
                self.view.issue = None;
            }
            Intent::Activate {
                screen,
                node,
                action,
                ..
            } if action.destination().is_some() => {
                let (target, appearance) = action.destination().expect("destination checked above");
                if self
                    .scene
                    .as_ref()
                    .is_none_or(|scene| scene.interface.screen(target).is_none())
                {
                    return;
                }
                let mode = appearance.resolve(cfg!(target_arch = "wasm32"));
                match mode {
                    OpenAs::Page => {
                        self.navigate(screen, target);
                    }
                    OpenAs::SeparateWindow => {
                        let launch = PopupLaunch {
                            target,
                            selection: self.view.selected(screen),
                        };
                        let opening = open_in_host(cx, self.source.clone(), launch, self.host);
                        cx.spawn(async move |view, cx| {
                            if let Err(issue) = opening.await {
                                let _ = view.update(cx, |view, cx| {
                                    view.view.issue = Some(issue);
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    }
                    _ => self.view.open(Opened {
                        origin: (screen, node),
                        screen: target,
                        mode,
                    }),
                }
            }
            _ => (self.source.send)(intent),
        }
        cx.notify();
    }

    fn navigate(&mut self, origin: u16, target: u16) {
        self.view.carry_selection(origin, target);
        self.view.screen = Some(target);
        self.view.opened = None;
        self.view.issue = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
    }
}

impl Render for Detached {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = Tokens::from(
            self.scene
                .as_ref()
                .map_or(Theme::Operations, |scene| scene.interface.theme),
        );
        let mut root = div()
            .id("detached-layout")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(kit.canvas))
            .text_color(rgb(kit.text))
            .key_context("CrabTimeLab")
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx));
        if let Some(tool) = self.scene.as_ref().and_then(|scene| scene.tool.as_ref()) {
            let generation = tool.generation;
            let selection = tool.selection;
            let source = tool.source;
            let pane = tool.pane;
            return root
                .child(
                    kit.toolbar()
                        .p_3()
                        .child(kit.heading(pane.title()))
                        .child(kit.caption("Linked view · close this window to return")),
                )
                .child(
                    div()
                        .id("detached-tool")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .child(div().flex().flex_col().gap_1().p_3().children(
                            tool.rows.iter().enumerate().map(|(index, label)| {
                                if matches!(pane, Pane::Activity | Pane::Inspector)
                                    || pane == Pane::Library && matches!(source, DataSet::Native(_))
                                {
                                    return kit.secondary(label.clone()).into_any_element();
                                }
                                kit.tab(
                                    format!("tool-{index}"),
                                    label.clone(),
                                    false,
                                    cx.listener(move |view, _, _, _| {
                                        if let Some(send) = &view.source.tool {
                                            send(ToolRequest {
                                                generation,
                                                index,
                                                selection,
                                                source,
                                            });
                                        }
                                    }),
                                )
                                .into_any_element()
                            }),
                        )),
                );
        }
        if self.scene.is_some() {
            root = root.child(div().flex_none().p_1().child(kit.tab(
                "detached-verify",
                if self.verification.is_open() {
                    "Back to layout"
                } else {
                    "Verify window"
                },
                self.verification.is_open(),
                cx.listener(|view, _, window, cx| {
                    if view.verification.is_open() {
                        view.verification.close();
                    } else if let Some(scene) = &view.scene {
                        view.verification.inspect_detached(
                            &scene.data(),
                            scene.native_ready,
                            scene.shared_revision.unwrap_or_default(),
                            window,
                        );
                    }
                    cx.notify();
                }),
            )));
        }
        if let Some(panel) = self
            .verification
            .panel(kit, cx, |view| &mut view.verification)
        {
            return root.child(panel);
        }
        self.verification.frame = Default::default();
        let (body, overlay) = if let Some(scene) = &self.scene {
            let weak = cx.entity().downgrade();
            let intents = Intents::new(move |_, intent, _, cx| {
                let _ = weak.update(cx, |view, cx| view.input(intent, cx));
            });
            let data = scene.data();
            let renderer = data
                .renderer(&self.view, intents)
                .inspect(&self.verification.frame);
            (
                div()
                    .when_some(scene.issue.clone(), |el, issue| {
                        el.child(kit.notice(issue, Tone::Warning))
                    })
                    .child(renderer.interface(&scene.interface)),
                renderer.overlay(&scene.interface),
            )
        } else {
            (
                kit.notice(
                    if self.ended {
                        "This layout is no longer available. Reopen it from its workspace."
                    } else {
                        "Opening layout…"
                    },
                    Tone::Neutral,
                ),
                None,
            )
        };
        root.on_action(
            cx.listener(|view, _: &ClosePresentation, _, cx| view.input(Intent::Dismiss, cx)),
        )
        .child(
            div()
                .id("detached-layout-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .p_4()
                .child(body),
        )
        .children(overlay)
    }
}
