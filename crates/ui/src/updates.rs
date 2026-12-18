//! Release feed contract and the shared Setup / Update now experience.
use crate::{
    CRAB_MARK,
    after_dark::{
        self, Cover, EDGE, MINT, MUTED, NIGHT, PEACH, PINK, TEXT, action, artwork, label,
    },
};
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, FontWeight, Task, TitlebarOptions, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, rgb, size, svg,
};
use serde::Deserialize;
use std::{rc::Rc, time::Duration};

pub const MAX_FEED_BYTES: u64 = 32 * 1024;
pub const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;
pub const CURRENT_REVISION: Option<&str> = option_env!("CRABTIME_RELEASE_REVISION");

fn release_label(revision: u32) -> String {
    let channel = match option_env!("CRABTIME_RELEASE_TRACK") {
        Some("dev") => "DEV RELEASE",
        _ => "RELEASE",
    };
    format!("{channel} {revision:04}")
}

pub(crate) fn build_label() -> String {
    CURRENT_REVISION
        .and_then(|revision| revision.parse().ok())
        .map_or_else(|| "LOCAL BUILD".into(), release_label)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseEnvelope {
    /// The exact UTF-8 bytes of this string are signed, not re-encoded JSON.
    pub manifest: String,
    pub signature: String,
}

impl ReleaseEnvelope {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() as u64 > MAX_FEED_BYTES {
            return Err("Release feed is too large.".into());
        }
        serde_json::from_slice(bytes).map_err(|_| "Invalid release feed.".into())
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub schema: u32,
    pub revision: u32,
    pub site: String,
    pub notes: String,
    pub windows_x64: Option<Package>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub bytes: u64,
    pub sha256: String,
}

impl Release {
    pub fn parse(manifest: &str) -> Result<Self, String> {
        let release: Self =
            serde_json::from_str(manifest).map_err(|_| "Invalid release manifest.".to_owned())?;
        if release.schema != 1
            || release.revision == 0
            || release.site.is_empty()
            || release.site.len() > 1024
            || release.site.chars().any(char::is_control)
            || release.notes.len() > 2_000
            || release.notes.trim().is_empty()
            || release.windows_x64.as_ref().is_some_and(|package| {
                package.bytes == 0
                    || package.bytes > MAX_PACKAGE_BYTES
                    || package.sha256.len() != 64
                    || !package.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
        {
            return Err("Unsupported or invalid release manifest.".into());
        }
        Ok(release)
    }

    pub fn windows_path(&self) -> String {
        format!("releases/{}/CrabTime.msix", self.revision)
    }
}

pub type ApplyUpdate = Box<dyn FnOnce(&mut App) -> Task<Result<(), String>> + Send>;
pub type CheckForUpdate = fn(&mut App) -> Task<Result<Option<Release>, String>>;
pub type StageUpdate = fn(Release, &mut App) -> Task<Result<ApplyUpdate, String>>;

/// The UI controls timing and protects drafts. The platform controls fetching,
/// signature checks, and what an explicit approval actually does.
#[derive(Clone, Copy)]
pub struct UpdateBackend {
    pub current: u32,
    pub check: CheckForUpdate,
    pub stage: StageUpdate,
    pub windows: bool,
}

type CanApply = Rc<dyn Fn(&App) -> bool>;

pub(crate) struct UpdatePanel {
    backend: UpdateBackend,
    can_apply: CanApply,
    setup: bool,
    checked: bool,
    checking: bool,
    release: Option<Release>,
    staged: Option<ApplyUpdate>,
    staging: bool,
    applying: bool,
    handoff_focus: FocusHandle,
    dismissed: u32,
    message: Option<String>,
}

impl UpdatePanel {
    pub(crate) fn new(
        backend: UpdateBackend,
        setup: bool,
        can_apply: CanApply,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            loop {
                if view.update(cx, |panel, cx| panel.check(cx)).is_err() {
                    break;
                }
                clock.timer(Duration::from_secs(20)).await;
            }
        })
        .detach();
        Self {
            backend,
            can_apply,
            setup,
            checked: false,
            checking: false,
            release: None,
            staged: None,
            staging: false,
            applying: false,
            handoff_focus: cx.focus_handle(),
            dismissed: 0,
            message: None,
        }
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if self.checking || self.staging || self.applying || self.staged.is_some() {
            return;
        }
        self.checking = true;
        let task = (self.backend.check)(cx);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |panel, cx| {
                panel.checking = false;
                panel.checked = true;
                // A check may have been in flight when the user accepted an offer.
                if panel.staging || panel.applying || panel.staged.is_some() {
                    return;
                }
                match result {
                    Ok(release) => {
                        let release = release.filter(|r| r.revision > panel.backend.current);
                        if panel.release != release {
                            panel.release = release;
                            panel.message = None;
                        }
                    }
                    Err(message) if panel.setup && panel.release.is_none() => {
                        panel.message = Some(message)
                    }
                    Err(_) => {} // Updates being unavailable must not interrupt the journal.
                }
                cx.notify();
            });
        })
        .detach();
        if self.setup {
            cx.notify();
        }
    }

    fn approve(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.applying {
            return;
        }
        if !(self.can_apply)(cx) {
            self.message = Some("Save or discard your changes before updating.".into());
            cx.notify();
            return;
        }
        if let Some(apply) = self.staged.take() {
            if self.backend.windows {
                window.focus(&self.handoff_focus, cx);
            }
            self.apply(apply, cx);
            return;
        }
        let Some(release) = self.release.clone().filter(|_| !self.staging) else {
            return;
        };
        self.staging = true;
        self.message = None;
        let task = (self.backend.stage)(release, cx);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |panel, cx| {
                panel.staging = false;
                match result {
                    Ok(apply) => {
                        // Recheck: someone can start writing while a package downloads.
                        if panel.backend.windows {
                            panel.staged = Some(apply);
                        } else if (panel.can_apply)(cx) {
                            panel.apply(apply, cx);
                        } else {
                            panel.staged = Some(apply);
                            panel.message =
                                Some("Save or discard your changes before updating.".into());
                        }
                    }
                    Err(message) => panel.message = Some(message),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, apply: ApplyUpdate, cx: &mut Context<Self>) {
        self.applying = true;
        self.message = None;
        let task = apply(cx);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |panel, cx| {
                panel.applying = false;
                match result {
                    Ok(()) if panel.backend.windows => cx.quit(),
                    Ok(()) => {}
                    Err(message) => panel.message = Some(message),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for UpdatePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.applying && self.backend.windows {
            // The last approval already checked the draft. Don't accept new
            // edits while Windows is opening the installer and the app may quit.
            return div()
                .id("installer-handoff")
                .absolute()
                .inset_0()
                .occlude()
                .track_focus(&self.handoff_focus)
                .on_key_down(cx.listener(|_, _: &gpui::KeyDownEvent, _, cx| cx.stop_propagation()))
                .flex()
                .items_center()
                .justify_center()
                .bg(rgb(NIGHT))
                .text_color(rgb(TEXT))
                .child(
                    after_dark::panel()
                        .child(label("SIGNED PACKAGE VERIFIED"))
                        .child("Opening Windows App Installer…"),
                )
                .into_any_element();
        }
        let Some(status) = self
            .release
            .as_ref()
            .filter(|r| r.revision > self.dismissed)
            .map(|release| release_label(release.revision))
            .or_else(|| self.setup.then(|| "PRIVATE DESKTOP EDITION".into()))
        else {
            return div().into_any_element();
        };
        let heading = if self.setup {
            "CrabTime Setup."
        } else {
            "A new signal is live."
        };
        let detail = if self.staging {
            "Downloading and verifying the signed package…"
        } else if self.staged.is_some() && self.backend.windows {
            "Package verified. Windows will ask for final approval."
        } else if self.release.is_some() && self.backend.windows {
            "Signed for Windows. Your journal stays where it is."
        } else if self.release.is_some() {
            "Reload the web app in place. Temporary editor sessions may need to sign in again."
        } else if self.checking || !self.checked {
            "Looking for the latest signed Windows release…"
        } else {
            "No signed Windows release is available on this channel."
        };
        let primary = if self.staging {
            "Verifying…"
        } else if self.staged.is_some() && self.backend.windows {
            "Open Windows installer"
        } else if self.setup {
            "Install CrabTime"
        } else {
            "Update now"
        };

        let card = after_dark::panel()
            .id("crabtime-release-panel")
            .overflow_y_scroll()
            .rounded_lg()
            .border_color(rgb(EDGE))
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(if self.setup { 180. } else { 76. }))
                    .rounded_md()
                    .overflow_hidden()
                    .child(artwork(if self.setup {
                        Cover::Hero
                    } else {
                        Cover::Track(1)
                    }))
                    .child(
                        div()
                            .absolute()
                            .left_3()
                            .bottom_3()
                            .px_2()
                            .py_1()
                            .rounded_sm()
                            .bg(rgb(NIGHT))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(svg().data(CRAB_MARK).size(px(22.)).text_color(rgb(PINK)))
                            .child(label("// AFTER-HOURS SIGNAL")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(6.)).rounded_full().bg(rgb(MINT)))
                    .child(div().text_xs().text_color(rgb(MINT)).child(status)),
            )
            .child(
                div()
                    .text_size(px(if self.setup { 36. } else { 23. }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(heading),
            )
            .child(div().text_sm().text_color(rgb(MUTED)).child(detail))
            .when_some(self.release.as_ref(), |card, release| {
                card.child(
                    div()
                        .id("release-notes")
                        .max_h(px(116.))
                        .overflow_y_scroll()
                        .p_3()
                        .rounded_md()
                        .bg(rgb(after_dark::INSET))
                        .child(label("WHAT'S NEW"))
                        .children(
                            release
                                .notes
                                .lines()
                                .map(|line| div().text_sm().child(line.to_owned())),
                        ),
                )
            })
            .when_some(self.message.as_ref(), |card, message| {
                card.child(
                    div()
                        .text_sm()
                        .text_color(rgb(PEACH))
                        .child(message.clone()),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when(self.release.is_some(), |row| {
                        row.child(action(
                            "accept-update",
                            primary,
                            true,
                            !self.staging,
                            cx.listener(|panel, _, window, cx| panel.approve(window, cx)),
                        ))
                    })
                    .when(self.setup, |row| {
                        row.child(action(
                            "check-update",
                            "Check again",
                            false,
                            !self.checking && !self.staging && self.staged.is_none(),
                            cx.listener(|panel, _, _, cx| panel.check(cx)),
                        ))
                    })
                    .when(!self.setup, |row| {
                        row.child(action(
                            "dismiss-update",
                            "Later",
                            false,
                            !self.staging,
                            cx.listener(|panel, _, _, cx| {
                                panel.dismissed =
                                    panel.release.as_ref().map_or(0, |release| release.revision);
                                panel.staged = None;
                                panel.message = None;
                                cx.notify();
                            }),
                        ))
                    }),
            );
        if self.setup {
            div()
                .size_full()
                .overflow_hidden()
                .bg(rgb(NIGHT))
                .text_color(rgb(TEXT))
                .p_5()
                .child(card.h_full().mx_auto().max_w(px(620.)))
                .into_any_element()
        } else {
            div()
                .absolute()
                .bottom_4()
                .right_4()
                .left_4()
                .flex()
                .justify_end()
                .text_color(rgb(TEXT))
                .child(card.max_w(px(420.)).max_h(px(440.)))
                .into_any_element()
        }
    }
}

pub fn open_setup(backend: UpdateBackend, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(650.), px(625.)), cx);
    let result = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(380.), px(420.))),
            titlebar: Some(TitlebarOptions {
                title: Some("CrabTime Setup".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        move |_, cx| {
            cx.new(|cx| {
                UpdatePanel::new(
                    UpdateBackend {
                        current: 0,
                        ..backend
                    },
                    true,
                    Rc::new(|_| true),
                    cx,
                )
            })
        },
    );
    cx.spawn(async move |_| {
        let _: gpui::Result<_> = result.await;
    })
    .detach();
    cx.activate(true);
}

pub(crate) fn in_app(
    backend: UpdateBackend,
    can_apply: CanApply,
    cx: &mut App,
) -> Entity<UpdatePanel> {
    cx.new(|cx| UpdatePanel::new(backend, false, can_apply, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_known_bounded_manifests_and_derives_package_path() {
        let json = r#"{"schema":1,"revision":27,"site":"https://org.example/","notes":"New tool","windows_x64":null}"#;
        let release = Release::parse(json).unwrap();
        assert_eq!(release.windows_path(), "releases/27/CrabTime.msix");
        assert!(Release::parse(&json.replace("\"revision\":27", "\"revision\":0")).is_err());
        assert!(Release::parse(&json.replace("\"schema\":1", "\"schema\":2")).is_err());
        assert!(Release::parse(&json.replace("null", r#"{"bytes":1,"sha256":"00"}"#)).is_err());
        assert!(ReleaseEnvelope::parse(&vec![0; MAX_FEED_BYTES as usize + 1]).is_err());
    }
}
