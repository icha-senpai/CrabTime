//! GPUI color controls shared by font color and highlight. Hex is the value
//! applied to the document; the graphical controls are another way to edit it.
use super::{Field, buffer::ColorTarget, toolbar::Ribbon};
use crate::{
    Journal,
    after_dark::{EDGE, MINT, MUTED, NIGHT, PANEL, PEACH, TEXT, action, label},
    button,
};
use crabtime_domain::blog::RgbColor;
use gpui::{
    Bounds, Context, Div, Entity, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Window, canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px,
    rgb, rgba, size,
};
use std::{cell::Cell, ops::Range, rc::Rc};

const SWATCHES: [u32; 10] = [
    0xffeee8, 0x100917, 0xff78b0, 0xffbb8b, 0xffdf6e, 0xa5f4d9, 0x77c7f7, 0xc3a4fe, 0xc84d6b,
    0x683b24,
];

#[derive(Clone, Copy)]
struct Hsv {
    hue: f32,
    saturation: f32,
    value: f32,
}

impl Hsv {
    fn from_rgb(RgbColor([r, g, b]): RgbColor, previous_hue: f32) -> Self {
        let [r, g, b] = [r, g, b].map(|channel| f32::from(channel) / 255.);
        let value = r.max(g).max(b);
        let delta = value - r.min(g).min(b);
        let hue = if delta == 0. {
            previous_hue
        } else if value == r {
            ((g - b) / delta).rem_euclid(6.) / 6.
        } else if value == g {
            ((b - r) / delta + 2.) / 6.
        } else {
            ((r - g) / delta + 4.) / 6.
        };
        Self {
            hue,
            saturation: if value == 0. { 0. } else { delta / value },
            value,
        }
    }

    fn color(self) -> RgbColor {
        let hue = self.hue.rem_euclid(1.) * 6.;
        let chroma = self.value * self.saturation;
        let second = chroma * (1. - (hue % 2. - 1.).abs());
        let channels = match hue as u8 {
            0 => [chroma, second, 0.],
            1 => [second, chroma, 0.],
            2 => [0., chroma, second],
            3 => [0., second, chroma],
            4 => [second, 0., chroma],
            _ => [chroma, 0., second],
        };
        let offset = self.value - chroma;
        RgbColor(channels.map(|channel| ((channel + offset) * 255.).round() as u8))
    }
}

fn parse_hex(text: &str) -> Option<RgbColor> {
    let text = text.trim();
    let text = text.strip_prefix('#').unwrap_or(text);
    if !text.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(text, 16).ok()?;
    match text.len() {
        3 => Some(RgbColor([
            (value >> 8) as u8 * 17,
            ((value >> 4) & 15) as u8 * 17,
            (value & 15) as u8 * 17,
        ])),
        6 => Some(RgbColor::from_rgb(value)),
        _ => None,
    }
}

fn hex(color: RgbColor) -> String {
    format!("#{:06X}", color.rgb())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    Shade,
    Hue,
}

pub(super) struct ColorPicker {
    target: ColorTarget,
    input: Entity<Field>,
    hsv: Hsv,
    // Protect the selection if a different block is clicked while this panel is open.
    selection: Range<usize>,
    generation: u64,
    drag: Option<Surface>,
}

impl ColorPicker {
    pub fn new(target: ColorTarget, body: &Entity<Field>, cx: &mut Context<Journal>) -> Self {
        let body = body.read(cx);
        let selection = body.selected_range();
        let generation = body.generation();
        let color = body
            .selection_color(target)
            .unwrap_or_else(|| match target {
                ColorTarget::Text => RgbColor::from_rgb(TEXT),
                ColorTarget::Highlight => ColorTarget::LEGACY_HIGHLIGHT,
            });
        let input = cx.new(|cx| Field::input(&hex(color), "#RRGGBB", cx));
        cx.observe(&input, |_, _, cx| cx.notify()).detach();
        Self {
            target,
            input,
            hsv: Hsv::from_rgb(color, 0.),
            selection,
            generation,
            drag: None,
        }
    }

    pub fn target(&self) -> ColorTarget {
        self.target
    }
    pub fn input(&self) -> &Entity<Field> {
        &self.input
    }

    fn hsv(&self, cx: &gpui::App) -> Hsv {
        let color = parse_hex(&self.input.read(cx).text());
        match color {
            Some(color) if color != self.hsv.color() => Hsv::from_rgb(color, self.hsv.hue),
            _ => self.hsv,
        }
    }
}

impl Journal {
    fn select_picker_color(&mut self, color: Hsv, cx: &mut Context<Self>) {
        if let Some(Ribbon::Color(picker)) = self
            .editor
            .as_mut()
            .and_then(|editor| editor.ribbon.as_mut())
        {
            picker.hsv = color;
            let text = hex(color.color());
            picker
                .input
                .update(cx, |field, cx| field.adopt_title(&text, cx));
            cx.notify();
        }
    }

    fn drag_color(
        &mut self,
        surface: Surface,
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
        start: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(Ribbon::Color(picker)) = self
            .editor
            .as_mut()
            .and_then(|editor| editor.ribbon.as_mut())
        else {
            return;
        };
        if start {
            picker.drag = Some(surface);
        }
        if picker.drag != Some(surface) {
            return;
        }
        let x = ((position.x - bounds.left()) / bounds.size.width.max(px(1.))).clamp(0., 1.);
        let y = ((position.y - bounds.top()) / bounds.size.height.max(px(1.))).clamp(0., 1.);
        let mut next = picker.hsv(cx);
        match surface {
            Surface::Hue => next.hue = x,
            Surface::Shade => {
                next.saturation = x;
                next.value = 1. - y;
            }
        }
        self.select_picker_color(next, cx);
    }

    fn stop_color_drag(&mut self) {
        if let Some(Ribbon::Color(picker)) = self
            .editor
            .as_mut()
            .and_then(|editor| editor.ribbon.as_mut())
        {
            picker.drag = None;
        }
    }

    fn apply_picker_color(&mut self, reset: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let Some(Ribbon::Color(picker)) = &editor.ribbon else {
            return;
        };
        let body = editor.body.read(cx);
        if picker.generation != body.generation() || picker.selection != body.selected_range() {
            if let Some(editor) = &mut self.editor {
                editor.notice =
                    "The selection changed. Open the color picker again to apply a color.".into();
            }
            self.close_ribbon(window, cx);
            return;
        }
        let target = picker.target;
        let color = if reset {
            None
        } else {
            let Some(color) = parse_hex(&picker.input.read(cx).text()) else {
                return;
            };
            Some(color)
        };
        self.close_ribbon(window, cx);
        self.edit_body(window, cx, |field, _, cx| {
            field.apply_color(target, color, cx)
        });
    }

    pub(super) fn render_color_picker(picker: &ColorPicker, cx: &mut Context<Self>) -> Div {
        let target = picker.target;
        let color = parse_hex(&picker.input.read(cx).text());
        let hsv = picker.hsv(cx);
        let reset_label = if target == ColorTarget::Text {
            "Default text"
        } else {
            "No highlight"
        };
        let title = if target == ColorTarget::Text {
            "Text color"
        } else {
            "Highlight color"
        };
        let sample = color.unwrap_or_else(|| hsv.color()).rgb();
        div()
            .p_3()
            .border_t_1()
            .border_color(rgb(EDGE))
            .bg(rgb(NIGHT))
            .flex()
            .flex_col()
            .gap_3()
            .on_key_down(
                cx.listener(|board, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "enter" {
                        board.apply_picker_color(false, window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .child(label("COLOR LAB"))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(title)),
                    )
                    .child(button(
                        "color-cancel",
                        "Cancel",
                        true,
                        cx.listener(|board, _, w, cx| {
                            board.close_ribbon(w, cx);
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(220.))
                            .max_w(px(460.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(Self::color_surface(Surface::Shade, hsv, cx))
                            .child(Self::color_surface(Surface::Hue, hsv, cx)),
                    )
                    .child(
                        div()
                            .min_w(px(170.))
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(label("HEX / RGB"))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .size(px(34.))
                                            .rounded_md()
                                            .border_1()
                                            .border_color(rgb(EDGE))
                                            .bg(rgb(sample)),
                                    )
                                    .child(div().w(px(142.)).child(picker.input.clone())),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(if color.is_some() { MUTED } else { PEACH }))
                                    .child(if color.is_some() {
                                        "Drag to mix, or type a hex value."
                                    } else {
                                        "Enter #RGB or #RRGGBB."
                                    }),
                            )
                            .child(
                                div().rounded_md().bg(rgb(PANEL)).px_2().py_1().child(
                                    div()
                                        .text_color(rgb(if target == ColorTarget::Text {
                                            sample
                                        } else {
                                            TEXT
                                        }))
                                        .bg(rgb(if target == ColorTarget::Highlight {
                                            sample
                                        } else {
                                            PANEL
                                        }))
                                        .child("The quick brown crab."),
                                ),
                            ),
                    ),
            )
            .child(div().flex().flex_wrap().items_center().gap_2().children(
                SWATCHES.into_iter().map(|value| {
                    div()
                        .id(format!("color-{value:06X}"))
                        .size(px(24.))
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(if color.is_some_and(|color| color.rgb() == value) {
                            MINT
                        } else {
                            EDGE
                        }))
                        .bg(rgb(value))
                        .cursor_pointer()
                        .tab_index(0)
                        .hover(|el| el.border_color(rgb(TEXT)))
                        .focus(|el| el.border_color(rgb(MINT)))
                        .on_click(cx.listener(move |board, _, _, cx| {
                            board.select_picker_color(
                                Hsv::from_rgb(RgbColor::from_rgb(value), hsv.hue),
                                cx,
                            );
                        }))
                }),
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(action(
                        "apply-color",
                        "Apply color",
                        true,
                        color.is_some(),
                        cx.listener(|board, _, w, cx| board.apply_picker_color(false, w, cx)),
                    ))
                    .child(button(
                        "reset-color",
                        reset_label,
                        true,
                        cx.listener(|board, _, w, cx| board.apply_picker_color(true, w, cx)),
                    )),
            )
    }

    fn color_surface(surface: Surface, hsv: Hsv, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = Rc::new(Cell::new(None::<Bounds<Pixels>>));
        let read_bounds = bounds.clone();
        let update_bounds = bounds.clone();
        let (id, height) = match surface {
            Surface::Shade => ("color-shade", 102.),
            Surface::Hue => ("color-hue", 18.),
        };
        div()
            .id(id)
            .w_full()
            .h(px(height))
            .rounded_md()
            .overflow_hidden()
            .cursor_crosshair()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |board, e: &MouseDownEvent, _, cx| {
                    if let Some(bounds) = read_bounds.get() {
                        board.drag_color(surface, bounds, e.position, true, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |board, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    if let Some(bounds) = update_bounds.get() {
                        board.drag_color(surface, bounds, e.position, false, cx);
                    }
                } else {
                    board.stop_color_drag();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|board, _, _, _| board.stop_color_drag()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|board, _, _, _| board.stop_color_drag()),
            )
            .child(
                canvas(
                    move |rect, _, _| bounds.set(Some(rect)),
                    move |rect, (), window, _| {
                        let marker = match surface {
                            Surface::Shade => {
                                let pure = Hsv {
                                    saturation: 1.,
                                    value: 1.,
                                    ..hsv
                                }
                                .color()
                                .rgb();
                                window.paint_quad(fill(
                                    rect,
                                    linear_gradient(
                                        90.,
                                        linear_color_stop(rgb(0xffffff), 0.),
                                        linear_color_stop(rgb(pure), 1.),
                                    ),
                                ));
                                window.paint_quad(fill(
                                    rect,
                                    linear_gradient(
                                        180.,
                                        linear_color_stop(rgba(0x00000000), 0.),
                                        linear_color_stop(rgb(0), 1.),
                                    ),
                                ));
                                point(
                                    rect.left() + rect.size.width * hsv.saturation,
                                    rect.top() + rect.size.height * (1. - hsv.value),
                                )
                            }
                            Surface::Hue => {
                                let width = rect.size.width / 6.;
                                for section in 0..6 {
                                    let start = Hsv {
                                        hue: section as f32 / 6.,
                                        saturation: 1.,
                                        value: 1.,
                                    }
                                    .color()
                                    .rgb();
                                    let end = Hsv {
                                        hue: (section + 1) as f32 / 6.,
                                        saturation: 1.,
                                        value: 1.,
                                    }
                                    .color()
                                    .rgb();
                                    let section = Bounds::new(
                                        rect.origin + point(width * section as f32, px(0.)),
                                        size(width, rect.size.height),
                                    );
                                    window.paint_quad(fill(
                                        section,
                                        linear_gradient(
                                            90.,
                                            linear_color_stop(rgb(start), 0.),
                                            linear_color_stop(rgb(end), 1.),
                                        ),
                                    ));
                                }
                                point(
                                    rect.left() + rect.size.width * hsv.hue,
                                    rect.top() + rect.size.height / 2.,
                                )
                            }
                        };
                        let marker = point(
                            marker.x.clamp(rect.left() + px(6.), rect.right() - px(6.)),
                            marker.y.clamp(rect.top() + px(6.), rect.bottom() - px(6.)),
                        );
                        window.paint_quad(fill(
                            Bounds::new(marker - point(px(6.), px(6.)), size(px(12.), px(12.))),
                            rgb(0xffffff),
                        ));
                        window.paint_quad(fill(
                            Bounds::new(marker - point(px(4.), px(4.)), size(px(8.), px(8.))),
                            rgb(0x000000),
                        ));
                        window.paint_quad(fill(
                            Bounds::new(marker - point(px(3.), px(3.)), size(px(6.), px(6.))),
                            rgb(hsv.color().rgb()),
                        ));
                    },
                )
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_accepts_short_and_full_rgb_without_alpha() {
        assert_eq!(parse_hex(" #0Fa "), Some(RgbColor([0, 255, 170])));
        assert_eq!(parse_hex("0069AE"), Some(RgbColor([0, 105, 174])));
        for invalid in ["pink", "#1", "#1234", "#ffffff00", "0x1234", "#xyZ"] {
            assert!(parse_hex(invalid).is_none());
        }
    }

    #[test]
    fn hsv_round_trips_swatches_and_preserves_hue_on_gray() {
        for value in SWATCHES.into_iter().chain([0, 0xffffff, 0xff0000]) {
            let color = RgbColor::from_rgb(value);
            assert_eq!(Hsv::from_rgb(color, 0.).color(), color);
        }
        assert_eq!(Hsv::from_rgb(RgbColor([55; 3]), 0.5).hue, 0.5);
    }
}
