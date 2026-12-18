//! The same article card for the public journal and the private Studio library.
use crate::after_dark::{self, Cover, MUTED, PEACH, artwork, label};
use gpui::{Div, FontWeight, SharedString, div, prelude::*, px, rgb};

#[derive(Clone, Copy)]
pub(crate) struct Teaser<'a> {
    pub title: &'a str,
    pub metadata: &'a str,
    pub excerpt: &'a str,
    pub track: usize,
}

impl Teaser<'_> {
    pub fn card(self, badge: impl Into<SharedString>, controls: Div) -> Div {
        div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_md()
            .border_1()
            .border_color(rgb(after_dark::EDGE))
            .bg(rgb(after_dark::PANEL))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .h(px(118.))
                    .overflow_hidden()
                    .child(artwork(Cover::Track(self.track % 3)))
                    .child(
                        div()
                            .absolute()
                            .bottom_2()
                            .left_2()
                            .px_2()
                            .py_1()
                            .bg(rgb(after_dark::NIGHT))
                            .child(label(badge)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .p_4()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .when(!self.metadata.is_empty(), |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(rgb(PEACH))
                                .child(self.metadata.to_owned()),
                        )
                    })
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.to_owned()),
                    )
                    .when(!self.excerpt.is_empty(), |el| {
                        el.child(
                            div()
                                .text_sm()
                                .text_color(rgb(MUTED))
                                .child(self.excerpt.to_owned()),
                        )
                    })
                    .child(div().flex_1())
                    .child(controls.flex().flex_wrap().gap_2()),
            )
    }
}

pub(crate) fn grid(width: f32, cards: impl IntoIterator<Item = Div>) -> Div {
    let columns = if width >= 910. {
        3
    } else if width >= 620. {
        2
    } else {
        1
    };
    let mut cards = cards.into_iter().peekable();
    let rows = std::iter::from_fn(move || {
        cards.peek()?;
        let mut row = div().flex().gap_3();
        for _ in 0..columns {
            row = row.child(cards.next().unwrap_or_else(|| div().flex_1().min_w(px(0.))));
        }
        Some(row)
    });
    div().flex().flex_col().gap_3().children(rows)
}
