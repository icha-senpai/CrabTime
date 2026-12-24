//! GPUI controls used by the live renderer, gallery and composition workbench.
use super::appearance::{ActionStyle, PanelStyle};
use crabtime_domain::lab::{Theme, Tone};
use gpui::{
    App, Bounds, ClickEvent, Div, ElementId, FontWeight, IntoElement, PathBuilder, Pixels, Role,
    SharedString, Window, canvas, div, point, prelude::*, px, relative, rgb,
};

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Tokens {
    pub canvas: u32,
    pub surface: u32,
    pub(super) inset: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub(super) accent: u32,
    pub(super) on_accent: u32,
    pub(super) success: u32,
    pub(super) warning: u32,
    pub(super) danger: u32,
    pub(super) space: f32,
    pub(super) panel_style: PanelStyle,
    pub(super) action_style: ActionStyle,
}

impl From<Theme> for Tokens {
    fn from(theme: Theme) -> Self {
        match theme {
            Theme::AfterHours => Self {
                canvas: crate::after_dark::NIGHT,
                surface: crate::after_dark::PANEL,
                inset: crate::after_dark::INSET,
                border: 0x624262,
                text: crate::after_dark::TEXT,
                muted: crate::after_dark::MUTED,
                accent: crate::after_dark::PINK,
                on_accent: crate::after_dark::NIGHT,
                success: crate::after_dark::MINT,
                warning: 0xffc58e,
                danger: 0xff9caa,
                space: 16.,
                panel_style: PanelStyle::Plain,
                action_style: ActionStyle::Plain,
            },
            Theme::Operations => Self {
                canvas: 0x11151e,
                surface: 0x191f2b,
                inset: 0x141a24,
                border: 0x30394a,
                text: 0xeff2f8,
                muted: 0xa8b3c7,
                accent: 0xa5b8ff,
                on_accent: 0x171e34,
                success: 0x92e1bb,
                warning: 0xf4cb86,
                danger: 0xffa8ab,
                space: 14.,
                panel_style: PanelStyle::Plain,
                action_style: ActionStyle::Plain,
            },
            Theme::Paper => Self {
                canvas: 0xf7f0e1,
                surface: 0xfffcf7,
                inset: 0xf1e8d8,
                border: 0x9b896f,
                text: 0x302316,
                muted: 0x695742,
                accent: 0x794330,
                on_accent: 0xffffff,
                success: 0x235f44,
                warning: 0x7a480d,
                danger: 0x9d3232,
                space: 20.,
                panel_style: PanelStyle::Plain,
                action_style: ActionStyle::Plain,
            },
        }
    }
}

impl Tokens {
    pub fn field_palette(self) -> crabtime_studio::Palette {
        crabtime_studio::Palette {
            surface: self.inset,
            border: self.border,
            accent: self.accent,
            muted: self.muted,
            link: self.accent,
            warning: self.warning,
            overlay: self.surface,
            code: self.inset,
            selection: if self.canvas > 0x808080 {
                0xe3c9af
            } else {
                0x483950
            },
        }
    }
    pub fn selection_ink(self) -> u32 {
        self.accent
    }

    fn ink(self, tone: Tone) -> u32 {
        match tone {
            Tone::Neutral => self.muted,
            Tone::Accent => self.accent,
            Tone::Success => self.success,
            Tone::Warning => self.warning,
            Tone::Danger => self.danger,
        }
    }

    pub fn canvas(self) -> Div {
        div()
            .w_full()
            .min_w(px(0.))
            .bg(rgb(self.canvas))
            .text_color(rgb(self.text))
            .p(px(self.space))
            .rounded_lg()
            .flex()
            .flex_col()
            .gap(px(self.space))
    }

    pub fn panel(self) -> Div {
        div()
            .w_full()
            .min_w(px(0.))
            .text_color(rgb(self.text))
            .p(px(self.space))
            .map(|el| match self.panel_style {
                PanelStyle::Plain => el
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(self.border))
                    .bg(rgb(self.surface)),
                PanelStyle::Chamfered { cut } => el
                    .relative()
                    .p(px(self.space.max(f32::from(cut) + 2.)))
                    .child(div().absolute().inset_0().child(chamfered_frame(
                        f32::from(cut),
                        self.surface,
                        self.border,
                        self.accent,
                    ))),
            })
    }

    pub fn heading(self, label: impl Into<SharedString>) -> Div {
        div()
            .text_xl()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.text))
            .child(label.into())
    }

    pub fn title(self, label: impl Into<SharedString>) -> Div {
        self.heading(label).text_3xl()
    }

    pub fn caption(self, label: impl Into<SharedString>) -> Div {
        div()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(self.muted))
            .child(label.into())
    }

    pub fn toolbar(self) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
    }

    /// Quiet navigation is deliberately distinct from a button that commits work.
    pub fn tab(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        selected: bool,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let label = label.into();
        div()
            .id(id)
            .role(Role::Tab)
            .aria_label(label.clone())
            .aria_selected(selected)
            .px_2()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(if selected { self.border } else { self.canvas }))
            .bg(rgb(if selected { self.surface } else { self.canvas }))
            .text_color(rgb(if selected { self.accent } else { self.muted }))
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .tab_index(0)
            .cursor_pointer()
            .hover(|style| style.bg(rgb(self.surface)).text_color(rgb(self.text)))
            .focus(|style| style.border_color(rgb(self.accent)))
            .on_click(click)
            .child(label)
    }

    pub fn record_row(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        status: impl Into<SharedString>,
        tone: Tone,
        selected: bool,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        div()
            .id(id)
            .w_full()
            .min_w(px(0.))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(if selected { self.accent } else { self.surface }))
            .bg(rgb(if selected { self.inset } else { self.surface }))
            .tab_index(0)
            .cursor_pointer()
            .hover(|style| style.bg(rgb(self.inset)))
            .focus(|style| style.border_color(rgb(self.accent)))
            .on_click(click)
            .child(
                div()
                    .min_w(px(0.))
                    .text_sm()
                    .text_color(rgb(self.text))
                    .child(label.into()),
            )
            .child(self.badge(status, tone))
    }

    pub fn secondary(self, label: impl Into<SharedString>) -> Div {
        div()
            .text_sm()
            .text_color(rgb(self.muted))
            .child(label.into())
    }

    pub fn badge(self, label: impl Into<SharedString>, tone: Tone) -> Div {
        div()
            .px_2()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(rgb(self.ink(tone)))
            .text_color(rgb(self.ink(tone)))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .child(label.into())
    }

    pub fn notice(self, label: impl Into<SharedString>, tone: Tone) -> Div {
        div()
            .w_full()
            .p_3()
            .rounded_md()
            .bg(rgb(self.inset))
            .border_l_4()
            .border_color(rgb(self.ink(tone)))
            .text_color(rgb(self.text))
            .text_sm()
            .child(label.into())
    }

    pub fn metric(self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
        self.panel()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(self.secondary(label))
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(value.into()),
            )
    }

    pub fn progress(self, label: impl Into<SharedString>, done: usize, total: usize) -> Div {
        let progress = if total == 0 {
            0.
        } else {
            (done.min(total) as f32) / (total as f32)
        };
        self.panel()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.heading(label))
            .child(self.secondary(format!("{done} of {total} complete")))
            .child(
                div()
                    .w_full()
                    .h(px(8.))
                    .rounded_full()
                    .bg(rgb(self.inset))
                    .border_1()
                    .border_color(rgb(self.border))
                    .child(
                        div()
                            .h_full()
                            .w(relative(progress))
                            .rounded_full()
                            .bg(rgb(self.success)),
                    ),
            )
    }

    pub fn control(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        tone: Tone,
        active: bool,
        enabled: bool,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let ink = self.ink(tone);
        let filled = enabled && (active || tone == Tone::Accent);
        let label = label.into();
        let decorated = self.action_style == ActionStyle::Brackets;
        let label_ink = if filled {
            self.on_accent
        } else if !enabled {
            self.muted
        } else {
            self.text
        };
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .px(px(if decorated { 23. } else { 12. }))
            .py(px((self.space * 0.55).max(7.)))
            .min_w(px(0.))
            .rounded_md()
            .border_1()
            .border_color(rgb(if active || enabled && tone != Tone::Neutral {
                ink
            } else {
                self.border
            }))
            .bg(rgb(if filled { self.accent } else { self.inset }))
            .text_color(rgb(label_ink))
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .when(enabled, |el| {
                el.tab_index(0)
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(self.accent)))
                    .focus(|style| {
                        style.border_color(rgb(if filled { self.on_accent } else { self.warning }))
                    })
                    .on_click(click)
            })
            .when(decorated, |el| {
                el.relative()
                    .rounded_none()
                    .child(div().absolute().inset_0().child(action_brackets(label_ink)))
            })
            .child(label)
    }
}

fn chamfered_frame(cut: f32, surface: u32, border: u32, accent: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w < 4. || h < 4. {
                return;
            }
            let cut = cut.min(w / 4.).min(h / 4.);
            let edge = [
                (1., 1.),
                (w - cut, 1.),
                (w - 1., cut),
                (w - 1., h - 1.),
                (cut, h - 1.),
                (1., h - cut),
            ];
            paint_shape(window, bounds, &edge, None, surface, true);
            paint_shape(window, bounds, &edge, Some(1.5), border, true);
            paint_shape(
                window,
                bounds,
                &[(w - cut - 28., 1.), (w - cut, 1.), (w - 1., cut)],
                Some(2.),
                accent,
                false,
            );
            paint_shape(
                window,
                bounds,
                &[(1., h - cut), (cut, h - 1.), (cut + 28., h - 1.)],
                Some(2.),
                accent,
                false,
            );
        },
    )
    .size_full()
}

// Decorative brackets are inset behind the label. The rectangular control
// and its full focus border are still visible and define the hit target.
fn action_brackets(ink: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w < 44. || h < 18. {
                return;
            }
            for x in [0., w] {
                let side = if x == 0. { 1. } else { -1. };
                paint_shape(
                    window,
                    bounds,
                    &[
                        (x + 13. * side, h / 2. - 6.),
                        (x + 7. * side, h / 2.),
                        (x + 13. * side, h / 2. + 6.),
                    ],
                    Some(1.5),
                    ink,
                    false,
                );
            }
        },
    )
    .size_full()
}

fn paint_shape(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    vertices: &[(f32, f32)],
    width: Option<f32>,
    color: u32,
    close: bool,
) {
    let mut path = width.map_or_else(PathBuilder::fill, |width| PathBuilder::stroke(px(width)));
    for (index, &(x, y)) in vertices.iter().enumerate() {
        let p = bounds.origin + point(px(x), px(y));
        if index == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    if close {
        path.close();
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(color));
    }
}
