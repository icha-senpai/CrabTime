//! A bounded, purely local visual package. None of these fields are layout
//! data or action inputs, and none of this state is sent to SpaceTimeDB.
use super::Lab;
use super::kit::Tokens;
use crabtime_domain::lab::{Theme, Tone};
use gpui::{Context, Div, Window, div, prelude::*};
use serde::{Deserialize, Serialize};

pub(super) const HORIZON: &str = include_str!("../../../../assets/horizon.skin.json");
const MAX_PACKAGE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(
    tag = "style",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub(super) enum ActionStyle {
    #[default]
    Plain,
    Brackets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(
    tag = "style",
    content = "parameters",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub(super) enum PanelStyle {
    #[default]
    Plain,
    Chamfered {
        cut: u8,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    schema: u32,
    id: String,
    name: String,
    version: u32,
    palette: Palette,
    panel: PanelStyle,
    action: ActionStyle,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Palette {
    canvas: Color,
    surface: Color,
    inset: Color,
    border: Color,
    text: Color,
    muted: Color,
    accent: Color,
    on_accent: Color,
    success: Color,
    warning: Color,
    danger: Color,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(try_from = "String")]
struct Color(u32);

impl TryFrom<String> for Color {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let digits = text
            .strip_prefix('#')
            .filter(|digits| {
                digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
            })
            .ok_or("Colors must use #RRGGBB")?;
        u32::from_str_radix(digits, 16)
            .map(Self)
            .map_err(|_| "Invalid color")
    }
}

impl Color {
    fn luminance(self) -> f64 {
        let channel = |shift: u8| {
            let value = f64::from((self.0 >> shift) & 0xff) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }

    fn contrast(self, other: Self) -> f64 {
        let a = self.luminance();
        let b = other.luminance();
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Skin {
    id: String,
    name: String,
    version: u32,
    pub tokens: Tokens,
}

impl Skin {
    pub fn decode(body: &str) -> Result<Self, String> {
        if body.len() > MAX_PACKAGE_BYTES {
            return Err("Skin package exceeds 8 KiB".into());
        }
        let package: Package = serde_json::from_str(body).map_err(|error| {
            // Avoid echoing clipboard contents, including unknown field names.
            format!(
                "Invalid skin package at line {}, column {}",
                error.line(),
                error.column()
            )
        })?;
        if package.schema != 1 {
            return Err("This client supports skin schema 1 only".into());
        }
        if package.id.is_empty()
            || package.id.len() > 32
            || !package
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || package.name.trim().is_empty()
            || package.name.chars().count() > 48
            || package.name.chars().any(char::is_control)
            || package.version == 0
        {
            return Err(
                "Use a lowercase package ID, a display name, and a positive version".into(),
            );
        }
        if matches!(package.panel, PanelStyle::Chamfered { cut } if !(4..=24).contains(&cut)) {
            return Err("Panel chamfer must be between 4 and 24 pixels".into());
        }
        let p = package.palette;
        for (role, ink) in [
            ("text", p.text),
            ("muted", p.muted),
            ("accent", p.accent),
            ("success", p.success),
            ("warning", p.warning),
            ("danger", p.danger),
        ] {
            for (surface, background) in [
                ("canvas", p.canvas),
                ("surface", p.surface),
                ("inset", p.inset),
            ] {
                if ink.contrast(background) < 4.5 {
                    return Err(format!(
                        "Palette {role} on {surface} must have at least 4.5:1 contrast"
                    ));
                }
            }
        }
        if p.on_accent.contrast(p.accent) < 4.5 {
            return Err("Palette on_accent on accent must have at least 4.5:1 contrast".into());
        }
        if [p.canvas, p.surface, p.inset]
            .into_iter()
            .any(|background| p.border.contrast(background) < 3.0)
        {
            return Err("Palette border must have at least 3:1 contrast against the canvas, surface, and inset".into());
        }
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
