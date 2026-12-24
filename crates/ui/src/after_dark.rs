//! Shared editorial palette and the procedural GPUI cover art.
use gpui::{
    App, Bounds, ClickEvent, Div, FontWeight, PathBuilder, Pixels, SharedString, Window, canvas,
    div, fill, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, size,
};

pub const NIGHT: u32 = 0x100917;
pub const PANEL: u32 = 0x1c1026;
pub const INSET: u32 = 0x140c20;
pub const EDGE: u32 = 0x513153;
pub const TEXT: u32 = 0xffeee8;
pub const MUTED: u32 = 0xd2b8d0;
pub const PINK: u32 = 0xff78b0;
pub const PEACH: u32 = 0xffbb8b;
pub const MINT: u32 = 0xa5f4d9;

pub fn label(text: impl Into<SharedString>) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(PINK))
        .child(text.into())
}

pub fn panel() -> Div {
    div()
        .rounded_md()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(PANEL))
        .p_4()
}

/// A matching composition width for Studio, its preview, and the public article.
pub fn article_column() -> Div {
    div().w_full().max_w(px(1120.)).mx_auto().min_w(px(0.))
}

pub fn article_type() -> Div {
    div().w_full().min_w(px(0.)).text_lg().line_height(px(28.))
}

pub fn action(
    id: impl Into<gpui::ElementId>,
    text: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let text = text.into();
    div()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(text.clone())
        .px_3()
        .py_2()
        .rounded_sm()
        .border_1()
        .border_color(rgb(if primary && enabled { PINK } else { EDGE }))
        .bg(rgb(if primary && enabled { PINK } else { INSET }))
        .text_color(rgb(if !enabled {
            MUTED
        } else if primary {
            NIGHT
        } else {
            TEXT
        }))
        .font_weight(FontWeight::SEMIBOLD)
        .text_sm()
        .when(enabled, |el| {
            el.tab_index(0)
                .cursor_pointer()
                .focus(|style| style.border_color(rgb(MINT)))
                .hover(|style| style.bg(rgb(if primary { 0xffa8cb } else { 0x422343 })))
                .on_click(click)
        })
        .child(text)
}

#[derive(Clone, Copy)]
pub enum Cover {
    Hero,
    Track(usize),
}

pub fn artwork(cover: Cover) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint_landscape(bounds, cover, window),
    )
    .size_full()
}

fn paint_landscape(bounds: Bounds<Pixels>, cover: Cover, window: &mut Window) {
    let hero = matches!(cover, Cover::Hero);
    let (sky, horizon, top, bottom, ridge, ray) = match cover {
        Cover::Hero | Cover::Track(0) => {
            (0x1a0b29, 0x712548, 0xffe3a4, 0xff508e, 0xde568f, 0xa54d8b)
        }
        Cover::Track(1) => (0x1a113e, 0x523490, 0xecc9ff, 0x7c58f4, 0xb888ff, 0x8356ca),
        Cover::Track(_) => (0x14192d, 0x285965, 0xc5ffe0, 0x3cbdc7, 0x75cfc8, 0x467f96),
    };
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let xy = |x, y| bounds.origin + point(px(x), px(y));
    let rect = |x, y, w, h| Bounds::new(xy(x, y), size(px(w), px(h)));
    let gradient = |a, b| {
        linear_gradient(
            180.,
            linear_color_stop(rgb(a), 0.),
            linear_color_stop(rgb(b), 1.),
        )
    };
    window.paint_quad(fill(bounds, gradient(sky, horizon)));
    // Fixed stars: repainting the UI never reshuffles the sky.
    for i in 0..42 {
        let x = ((i * 127 + 31) % 97) as f32 / 97. * w;
        let y = ((i * 71 + 23) % 89) as f32 / 89. * h * 0.68;
        let s = if i % 8 == 0 { 2. } else { 1. };
        window.paint_quad(fill(rect(x, y, s, s), rgba(0xffc8df96)));
    }
    let ground = h * 0.73;
    let center = w * if hero { 0.77 } else { 0.57 };
    let cy = h * 0.45;
    let radius = (h * 0.34).min(w * if hero { 0.23 } else { 0.28 });
    let path = |points: &[(f32, f32)], stroke: Option<f32>, window: &mut Window, color| {
        let mut path = stroke.map_or_else(PathBuilder::fill, |n| PathBuilder::stroke(px(n)));
        path.move_to(xy(points[0].0, points[0].1));
        for &(x, y) in &points[1..] {
            path.line_to(xy(x, y));
        }
        if stroke.is_none() {
            path.close();
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    };
    let disc = (0..64)
        .map(|i| {
            let angle = i as f32 * std::f32::consts::TAU / 64.;
            (center + radius * angle.cos(), cy + radius * angle.sin())
        })
        .collect::<Vec<_>>();
    path(&disc, None, window, gradient(top, bottom));
    for i in 0..7 {
        let y = cy + radius * (0.07 + i as f32 * 0.13);
        let dy = y - cy;
        let half = (radius * radius - dy * dy).sqrt();
        let thickness = 1. + i as f32 * if hero { 0.7 } else { 0.3 };
        window.paint_quad(fill(
            rect(center - half, y, 2. * half, thickness),
            rgb(horizon),
        ));
    }
    let peaks = [
        (0., 0.71),
        (0.08, 0.61),
        (0.13, 0.64),
        (0.21, 0.48),
        (0.29, 0.67),
        (0.37, 0.59),
        (0.43, 0.71),
        (0.49, 0.63),
        (0.55, 0.71),
        (0.62, 0.60),
        (0.66, 0.64),
        (0.75, 0.52),
        (0.82, 0.67),
        (0.89, 0.58),
        (0.93, 0.63),
        (0.98, 0.53),
        (1., 0.63),
    ]
    .map(|(x, y)| (w * x, h * y));
    let mut mountain = peaks.to_vec();
    mountain.extend([(w, ground), (0., ground)]);
    path(&mountain, None, window, rgb(sky).into());
    path(&peaks, Some(1.25), window, rgb(ridge).into());
    window.paint_quad(fill(
        rect(0., ground, w, h - ground),
        gradient(horizon, NIGHT),
    ));
    for i in 0..7 {
        let t = i as f32 / 6.;
        let y = ground + (h - ground) * t * t;
        path(
            &[(0., y), (w, y)],
            Some(if i == 0 { 1.8 } else { 1. }),
            window,
            rgb(if i == 0 { ridge } else { ray }).into(),
        );
    }
    for i in -6..=7 {
        let x = center + i as f32 * w / 7.;
        path(
            &[(center + (x - center) * 0.21, ground), (x, h)],
            Some(1.),
            window,
            rgb(ray).into(),
        );
    }
    if hero {
        window.paint_quad(fill(
            bounds,
            linear_gradient(
                90.,
                linear_color_stop(rgb(NIGHT), 0.08),
                linear_color_stop(rgba(0x10091700), 0.73),
            ),
        ));
    }
}
