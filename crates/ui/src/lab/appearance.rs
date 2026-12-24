//! Client skin overrides and conversion of validated project skins to GPUI tokens.
use super::Lab;
use super::kit::Tokens;
use crabtime_domain::lab::{Theme, Tone};
use gpui::{Context, Div, Window, div, prelude::*};

pub(super) const HORIZON: &str = include_str!("../../../../assets/horizon.skin.json");
#[cfg(test)]
use crabtime_domain::lab::skin::MAX_PACKAGE_BYTES;
pub(super) use crabtime_domain::lab::skin::{ActionStyle, PanelStyle};
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Skin {
    id: String,
    name: String,
    version: u32,
    pub tokens: Tokens,
}

impl Skin {
    pub fn decode(body: &str) -> Result<Self, String> {
        let package = crabtime_domain::lab::skin::decode(body)?;
        let p = package.palette;
        Ok(Self {
            id: package.id,
            name: package.name,
            version: package.version,
            tokens: Tokens {
                canvas: p.canvas.0,
                surface: p.surface.0,
                inset: p.inset.0,
                border: p.border.0,
                text: p.text.0,
                muted: p.muted.0,
                accent: p.accent.0,
                on_accent: p.on_accent.0,
                success: p.success.0,
                warning: p.warning.0,
                danger: p.danger.0,
                panel_style: package.panel,
                action_style: package.action,
                ..Tokens::from(Theme::Operations)
            },
        })
    }

    fn caption(&self) -> String {
        format!("{} · v{}", self.name, self.version)
    }
}

#[derive(Default)]
pub(super) struct Appearance {
    pub open: bool,
    active: Option<Skin>,
    candidate: Option<Skin>,
    previous: Option<Option<Skin>>,
    issue: Option<String>,
    reading: bool,
}

impl Appearance {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if !self.open {
            self.candidate = None;
        }
    }

    pub fn tokens(&self) -> Option<Tokens> {
        self.candidate
            .as_ref()
            .or(self.active.as_ref())
            .map(|skin| skin.tokens)
    }

    pub fn previewing(&self) -> bool {
        self.candidate.is_some()
    }

    fn preview(&mut self, body: &str) {
        self.reading = false;
        match Skin::decode(body) {
            Ok(skin) => {
                self.candidate = Some(skin);
                self.issue = None;
            }
            Err(issue) => {
                self.candidate = None;
                self.issue = Some(issue);
            }
        }
    }

    fn activate(&mut self) {
        if let Some(next) = self.candidate.take()
            && self.active.as_ref() != Some(&next)
        {
            self.previous = Some(self.active.replace(next));
        }
    }

    fn restore(&mut self) {
        if let Some(previous) = self.previous.take() {
            self.active = previous;
        }
        self.issue = None;
    }
}

impl Lab {
    fn import_skin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.dynamic_lab.appearance.preview(&text);
            cx.notify();
            return;
        }
        let clipboard = cx.read_from_clipboard_async();
        self.dynamic_lab.appearance.reading = true;
        cx.spawn_in(window, async move |board, cx| {
            let text = clipboard.await.ok().flatten().and_then(|item| item.text());
            let _ = board.update_in(cx, |board, _, cx| {
                let state = &mut board.dynamic_lab.appearance;
                state.reading = false;
                if state.open && board.dynamic_lab.tab == super::Tab::Published {
                    if let Some(text) = text {
                        state.preview(&text);
                    } else {
                        state.issue = Some("Couldn't read skin JSON from the clipboard".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_appearance(&self, kit: Tokens, cx: &mut Context<Self>) -> Div {
        let state = &self.dynamic_lab.appearance;
        kit.panel().flex().flex_col().gap_2()
            .child(kit.toolbar().child(kit.heading("Appearance"))
                .child(kit.badge(state.active.as_ref().map_or_else(|| "Workspace default".into(), Skin::caption), Tone::Neutral)))
            .child(kit.secondary("Skins affect only this client. They cannot change data, actions, or permissions."))
            .when_some(state.issue.as_ref(), |el, issue| el.child(kit.notice(issue.clone(), Tone::Warning)))
            .when_some(state.candidate.as_ref(), |el, skin| el.child(kit.notice(
                format!("Previewing {} below. Record actions are paused until you apply or discard it.", skin.caption()), Tone::Accent,
            )))
            .child(div().flex().flex_wrap().gap_2()
                .child(kit.control("skin-import", if state.reading { "Reading clipboard…" } else { "Preview pasted package" },
                    Tone::Neutral, false, !state.reading,
                    cx.listener(|board, _, window, cx| board.import_skin(window, cx))))
                .child(kit.control("skin-sample", "Preview Horizon sample", Tone::Neutral, false, !state.reading,
                    cx.listener(|board, _, _, cx| {
                        board.dynamic_lab.appearance.preview(HORIZON);
                        cx.notify();
                    })))
                .when(state.previewing(), |el| el
                    .child(kit.control("skin-apply", "Apply to this client", Tone::Accent, false, !state.reading,
                        cx.listener(|board, _, _, cx| {
                            board.dynamic_lab.appearance.activate();
                            cx.notify();
                        })))
                    .child(kit.control("skin-discard", "Discard preview", Tone::Neutral, false, !state.reading,
                        cx.listener(|board, _, _, cx| {
                            board.dynamic_lab.appearance.candidate = None;
                            cx.notify();
                        }))))
                .when(state.previous.is_some() && !state.previewing(), |el| el.child(kit.control(
                    "skin-restore", "Restore previous look", Tone::Neutral, false, !state.reading,
                    cx.listener(|board, _, _, cx| {
                        board.dynamic_lab.appearance.restore();
                        cx.notify();
                    }),
                ))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_unsupported_and_unreadable_packages() {
        assert!(Skin::decode(HORIZON).is_ok());
        for bad in [
            HORIZON.replace("\"schema\": 1", "\"schema\": 2"),
            HORIZON.replace("\"cut\": 18", "\"cut\": 200"),
            HORIZON.replace("\"#fff3d9\"", "\"#101b1d\""),
            HORIZON.replace("\"#fff3d9\"", "\"#xxxxxx\""),
            HORIZON.replace("\"brackets\"", "\"script\""),
            HORIZON.replace(
                "\"style\": \"brackets\"",
                "\"style\": \"brackets\", \"action\": \"assign\"",
            ),
            HORIZON.replace("\"style\": \"chamfered\"", "\"style\": \"plain\""),
            HORIZON.replace("\"schema\": 1", "\"schema\": 1, \"scripts\": []"),
            " ".repeat(MAX_PACKAGE_BYTES + 1),
        ] {
            assert!(Skin::decode(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn preview_apply_rejection_and_restore_do_not_share_state_between_clients() {
        let observer = Appearance::default();
        let mut editor = Appearance::default();
        editor.preview(HORIZON);
        assert!(editor.previewing());
        assert!(editor.active.is_none());
        editor.activate();
        assert!(!editor.previewing());
        assert_eq!(editor.active.as_ref().unwrap().id, "horizon");
        assert!(observer.tokens().is_none());
        let active = editor.tokens();
        editor.preview("Invalid");
        assert!(!editor.previewing());
        assert_eq!(editor.tokens(), active);
        editor.restore();
        assert!(editor.tokens().is_none());
    }
}
