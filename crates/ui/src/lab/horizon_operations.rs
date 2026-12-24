//! GPUI implementation of the imported Horizon frames. The import preserves
//! Penpot's layer tree and resolved design coordinates. Only the original
//! photographic/logo fills are images; text and geometry are drawn by GPUI.
#[path = "horizon_operations_reflow.rs"]
pub(super) mod reflow;

use gpui::{
    AnyElement, Background, Bounds, ContentMask, Div, FillOptions, FillRule, FontWeight, Image,
    ImageFormat, ObjectFit, PathBuilder, PathStyle, Pixels, Point, Rgba, Role, SharedString,
    TextRun, Window, canvas, div, fill, font, img, linear_color_stop, linear_gradient, point,
    prelude::*, px, size, transparent_black,
};
use serde::Deserialize;
use std::sync::{Arc, OnceLock};

const LAYERS: &str = include_str!("../../../../assets/horizon-os/operations-layers.json");
const MEDIA: [&[u8]; 6] = [
    include_bytes!("../../../../assets/horizon-os/operations-media-0.webp"),
    include_bytes!("../../../../assets/horizon-os/operations-media-1.webp"),
    include_bytes!("../../../../assets/horizon-os/operations-media-2.webp"),
    include_bytes!("../../../../assets/horizon-os/welcome-media-3.webp"),
    include_bytes!("../../../../assets/horizon-os/welcome-media-4.webp"),
    include_bytes!("../../../../assets/horizon-os/welcome-media-5.webp"),
];

fn media(index: usize) -> Arc<Image> {
    static IMAGES: [OnceLock<Arc<Image>>; MEDIA.len()] = [const { OnceLock::new() }; MEDIA.len()];
    IMAGES[index]
        .get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Webp, MEDIA[index].to_vec())))
        .clone()
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Rect(f32, f32, f32, f32);

impl Rect {
    fn origin(self) -> [f32; 2] {
        [self.0, self.1]
    }

    fn placement(self, parent: [f32; 2], scale: f32) -> Div {
        div()
            .absolute()
            .left(px((self.0 - parent[0]) * scale))
            .top(px((self.1 - parent[1]) * scale))
            .w(px(self.2 * scale))
            .h(px(self.3 * scale))
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct Ink(u32, f32);

impl Ink {
    fn rgba(self) -> Rgba {
        Rgba {
            r: ((self.0 >> 16) & 255) as f32 / 255.,
            g: ((self.0 >> 8) & 255) as f32 / 255.,
            b: (self.0 & 255) as f32 / 255.,
            a: self.1,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Paint {
    Solid(Ink),
    Linear(Gradient),
    Radial(Gradient),
    Image(usize),
}

#[derive(Debug, Deserialize)]
struct Gradient {
    start: [f32; 2],
    end: [f32; 2],
    stops: Vec<(f32, Ink)>,
}

impl Gradient {
    fn axis(&self) -> Axis {
        if self.start[0] != self.end[0] {
            Axis::X
        } else {
            Axis::Y
        }
    }

    fn position(&self, x: f32, y: f32, radial: bool) -> f32 {
        let [sx, sy] = self.start;
        let [ex, ey] = self.end;
        if radial {
            (x - sx).hypot(y - sy) / (ex - sx).hypot(ey - sy)
        } else {
            match self.axis() {
                Axis::X => (x - sx) / (ex - sx),
                Axis::Y => (y - sy) / (ey - sy),
            }
        }
    }

    fn sample(&self, position: f32) -> Rgba {
        let &(first, color) = self.stops.first().expect("gradient has stops");
        if position < first {
            return color.rgba();
        }
        let mut left = (first, color);
        for &right in &self.stops[1..] {
            if position < right.0 {
                let t = (position - left.0) / (right.0 - left.0);
                let a = left.1.rgba();
                let b = right.1.rgba();
                let mix = |x, y| x + t * (y - x);
                return Rgba {
                    r: mix(a.r, b.r),
                    g: mix(a.g, b.g),
                    b: mix(a.b, b.b),
                    a: mix(a.a, b.a),
                };
            }
            left = right;
        }
        left.1.rgba()
    }
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

impl Axis {
    /// GPUI gradients use CSS angles: right is 90°, down is 180°.
    fn angle(self) -> f32 {
        match self {
            Self::X => 90.,
            Self::Y => 180.,
        }
    }

    fn clip(self, bounds: Bounds<Pixels>, start: f32, end: f32) -> Bounds<Pixels> {
        match self {
            Self::X => Bounds::new(
                bounds.origin + point(bounds.size.width * start, px(0.)),
                size(bounds.size.width * (end - start), bounds.size.height),
            ),
            Self::Y => Bounds::new(
                bounds.origin + point(px(0.), bounds.size.height * start),
                size(bounds.size.width, bounds.size.height * (end - start)),
            ),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Stroke {
    width: f32,
    paint: Paint,
}

#[derive(Debug, Deserialize)]
struct Ring {
    width: f32,
    ink: Ink,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Segment {
    Move([f32; 2]),
    Line([f32; 2]),
    Cubic([f32; 6]),
    Close,
}

#[derive(Debug, Deserialize)]
struct Fragment {
    text: String,
    family: String,
    weight: u16,
    size: f32,
    ink: Ink,
    #[serde(rename = "box")]
    bounds: Rect,
}

#[derive(Debug, Deserialize)]
pub(super) struct Layer {
    id: String,
    name: String,
    bounds: Rect,
    #[serde(default)]
    radius: f32,
    #[serde(default)]
    clip: bool,
    #[serde(default)]
    fills: Vec<Paint>,
    #[serde(default)]
    strokes: Vec<Stroke>,
    #[serde(default)]
    rings: Vec<Ring>,
    #[serde(default)]
    children: Vec<Layer>,
    #[serde(default)]
    path: Vec<Segment>,
    #[serde(default)]
    text: Vec<Fragment>,
    mask: Option<Gradient>,
    shadow: Option<(f32, f32, Ink)>,
}

pub(super) fn welcome() -> &'static Layer {
    static HOME: OnceLock<Layer> = OnceLock::new();
    HOME.get_or_init(|| {
        let mut frame: Layer = serde_json::from_str(include_str!(
            "../../../../assets/horizon-os/welcome-layers.json"
        ))
        .expect("valid Horizon Welcome import");
        // The export bakes the selected state into HOME. Preserve its slot,
        // but paint selection at render time instead of resizing the links.
        let nav = &mut frame.children[3].children[1].children[0];
        let inactive = &nav.children[3].children[0].text[0];
        let style = (
            inactive.size,
            inactive.weight,
            inactive.ink,
            inactive.bounds,
        );
        let home = &mut nav.children[2];
        home.fills.clear();
        home.children
            .retain(|child| child.name != "Horizontal Divider");
        let label = &mut home.children[0].text[0];
        let advance = label.bounds.2 * style.0 / label.size;
        label.bounds = Rect(
            (label.bounds.2 - advance) / 2.,
            style.3.1,
            advance,
            style.3.3,
        );
        (label.size, label.weight, label.ink) = (style.0, style.1, style.2);
        frame
    })
}

pub(super) fn scene() -> &'static Layer {
    static SCENE: OnceLock<Layer> = OnceLock::new();
    SCENE.get_or_init(|| serde_json::from_str(LAYERS).expect("valid Operations import"))
}

impl Layer {
    #[cfg(test)]
    pub(super) fn label(&self) -> &str {
        &self.name
    }

    pub(super) fn parts(&self) -> &[Layer] {
        &self.children
    }

    pub(super) fn width(&self) -> f32 {
        self.bounds.2
    }

    pub(super) fn height(&self) -> f32 {
        self.bounds.3
    }

    /// A composed group keeps its local coordinates when moved into a flex row.
    /// The host binds controls directly to individual imported nodes.
    pub(super) fn group(
        &'static self,
        scale: f32,
        bind: &dyn Fn(&Layer, gpui::Stateful<Div>) -> AnyElement,
    ) -> Div {
        div()
            .relative()
            .flex_none()
            .w(px(self.width() * scale))
            .h(px(self.height() * scale))
            .child(self.bound_element(self.bounds.origin(), scale, None, bind))
    }

    pub(super) fn artwork(&'static self, radius: f32) -> Div {
        div().absolute().inset_0().children(
            self.fills
                .iter()
                .map(|paint| self.fill(paint, 1., px(radius))),
        )
    }

    fn element(
        &'static self,
        parent: [f32; 2],
        scale: f32,
        rounded_clip: Option<(Rect, f32)>,
    ) -> AnyElement {
        self.bound_element(parent, scale, rounded_clip, &|_, el| el.into_any_element())
    }

    fn bound_element(
        &'static self,
        parent: [f32; 2],
        scale: f32,
        rounded_clip: Option<(Rect, f32)>,
        bind: &dyn Fn(&Layer, gpui::Stateful<Div>) -> AnyElement,
    ) -> AnyElement {
        let placement = self.bounds.placement(parent, scale).id(self.id.clone());
        if !self.text.is_empty() {
            return placement
                .children(
                    self.text
                        .iter()
                        .enumerate()
                        .map(|(index, text)| text.element(index, scale)),
                )
                .into_any_element();
        }
        let radius = rounded_clip.map_or(self.radius, |(outer, r)| {
            // Penpot's full-bleed hero image and its color wash extend into
            // the enclosing rounded corners. Carry that inset radius onto
            // the image/paint; GPUI's scroll/content mask itself is rectangular.
            let inner = self.bounds;
            let inset = (inner.0 - outer.0)
                .max(inner.1 - outer.1)
                .max(outer.0 + outer.2 - inner.0 - inner.2)
                .max(outer.1 + outer.3 - inner.1 - inner.3);
            self.radius.max(r - inset.max(0.))
        });
        let rounded = px(radius * scale);
        let content_clip = if self.clip && self.radius > 0. {
            Some((self.bounds, self.radius))
        } else {
            rounded_clip
        };
        let content =
            div()
                .size_full()
                .when(self.clip, |el| el.overflow_hidden())
                .children(self.children.iter().map(|child| {
                    child.bound_element(self.bounds.origin(), scale, content_clip, bind)
                }));
        let painted = placement
            .when_some(self.shadow, |el, (offset, blur, ink)| {
                el.shadow(vec![gpui::BoxShadow {
                    inset: false,
                    color: ink.rgba().into(),
                    offset: point(px(0.), px(offset * scale)),
                    blur_radius: px(blur * scale),
                    spread_radius: px(0.),
                }])
            })
            .children(self.rings.iter().map(|ring| ring.element(scale, rounded)))
            .children(
                self.fills
                    .iter()
                    .map(|paint| self.fill(paint, scale, rounded)),
            )
            .child(content)
            .children(
                self.strokes
                    .iter()
                    .map(|stroke| stroke.element(scale, rounded)),
            );
        bind(self, painted)
    }

    fn fill(&'static self, paint: &'static Paint, scale: f32, radius: Pixels) -> AnyElement {
        match paint {
            Paint::Image(index) => img(media(*index))
                .absolute()
                .inset_0()
                .size_full()
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
                .role(Role::Image)
                .aria_label(self.name.clone())
                .into_any_element(),
            Paint::Solid(color) if self.path.is_empty() => div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(color.rgba())
                .into_any_element(),
            _ => canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    if let Some(mask) = &self.mask
                        && let Paint::Linear(gradient) = paint
                    {
                        paint_masked_guide(window, bounds, gradient, mask);
                    } else if self.path.is_empty() {
                        paint.background(window, bounds, |window, color| {
                            window.paint_quad(fill(bounds, color).corner_radii(radius));
                        });
                    } else {
                        let mut path =
                            PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
                                fill_rule: FillRule::NonZero,
                            }));
                        let position = |x, y| bounds.origin + point(px(x * scale), px(y * scale));
                        for segment in &self.path {
                            match *segment {
                                Segment::Move([x, y]) => path.move_to(position(x, y)),
                                Segment::Line([x, y]) => path.line_to(position(x, y)),
                                Segment::Cubic([ax, ay, bx, by, x, y]) => {
                                    path.cubic_bezier_to(
                                        position(x, y),
                                        position(ax, ay),
                                        position(bx, by),
                                    );
                                }
                                Segment::Close => path.close(),
                            }
                        }
                        if let Ok(path) = path.build() {
                            paint.background(window, bounds, |window, color| {
                                window.paint_path(path.clone(), color);
                            });
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .into_any_element(),
        }
    }
}

impl Fragment {
    fn element(&'static self, index: usize, scale: f32) -> AnyElement {
        let Rect(x, bottom, width, height) = self.bounds;
        let font_size = px(self.size * scale);
        let color = self.ink.rgba().into();
        Rect(x, bottom - height, width, height)
            .placement([0., 0.], scale)
            .id(index)
            .role(Role::Label)
            .aria_label(self.text.clone())
            .child(
                canvas(
                    move |_, window, _| {
                        let mut font = font(self.family.clone());
                        font.weight = FontWeight(f32::from(self.weight));
                        let text_system = window.text_system();
                        let font_id = text_system.resolve_font(&font);
                        let descent = text_system.descent(font_id, font_size).abs();
                        let line = text_system.shape_line(
                            SharedString::from(self.text.clone()),
                            font_size,
                            &[TextRun {
                                len: self.text.len(),
                                font,
                                color,
                                ..Default::default()
                            }],
                            None,
                        );
                        (line, descent)
                    },
                    move |bounds, (line, descent), window, _| {
                        let glyph_count: usize = line.runs.iter().map(|run| run.glyphs.len()).sum();
                        // The export stores the resolved advance including tracking. Keep
                        // native shaping/kerning and distribute just the residual spacing.
                        let tracking =
                            (bounds.size.width - line.width()) / glyph_count.max(1) as f32;
                        let baseline = bounds.origin.y + bounds.size.height - descent;
                        for (index, (id, glyph)) in line
                            .runs
                            .iter()
                            .flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)))
                            .enumerate()
                        {
                            let origin = point(
                                bounds.origin.x + glyph.position.x + tracking * index as f32,
                                baseline + glyph.position.y,
                            );
                            let _ = if glyph.is_emoji {
                                window.paint_emoji(origin, id, glyph.id, font_size)
                            } else {
                                window.paint_glyph(origin, id, glyph.id, font_size, color)
                            };
                        }
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}

impl Ring {
    fn element(&'static self, scale: f32, radius: Pixels) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let spread = px(self.width * scale);
                let outer = Bounds::new(
                    bounds.origin - point(spread, spread),
                    bounds.size + size(spread * 2., spread * 2.),
                );
                window.paint_quad(
                    fill(outer, transparent_black())
                        .corner_radii(radius + spread)
                        .border_widths(spread)
                        .border_color(self.ink.rgba()),
                );
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Stroke {
    fn element(&'static self, scale: f32, radius: Pixels) -> impl IntoElement {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                let width = px(self.width * scale);
                if let Paint::Solid(color) = self.paint {
                    window.paint_quad(
                        fill(bounds, transparent_black())
                            .corner_radii(radius)
                            .border_widths(width)
                            .border_color(color.rgba()),
                    );
                } else {
                    // Keep an inner stroke hollow so the gradient can't paint
                    // over the row's text, icons, or translucent background.
                    let mut path = PathBuilder::fill();
                    let inner = Bounds::new(
                        bounds.origin + point(width, width),
                        size(
                            bounds.size.width - 2. * width,
                            bounds.size.height - 2. * width,
                        ),
                    );
                    path.add_polygon(&rounded_outline(bounds, radius), true);
                    let mut cutout = rounded_outline(inner, (radius - width).max(px(0.)));
                    cutout.reverse();
                    path.add_polygon(&cutout, true);
                    if let Ok(path) = path.build() {
                        self.paint.background(window, bounds, |window, color| {
                            window.paint_path(path.clone(), color);
                        });
                    }
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

fn rounded_outline(bounds: Bounds<Pixels>, radius: Pixels) -> Vec<Point<Pixels>> {
    let [x, y, w, h] = [
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    ];
    let r = f32::from(radius).min(w / 2.).min(h / 2.).max(0.);
    [
        (x + w - r, y + r),
        (x + w - r, y + h - r),
        (x + r, y + h - r),
        (x + r, y + r),
    ]
    .into_iter()
    .enumerate()
    .flat_map(|(corner, (x, y))| {
        (0..=8).map(move |i| {
            let angle = std::f32::consts::FRAC_PI_2 * (corner as f32 - 1. + i as f32 / 8.);
            point(px(x + r * angle.cos()), px(y + r * angle.sin()))
        })
    })
    .collect()
}

impl Paint {
    fn background(
        &self,
        window: &mut Window,
        bounds: Bounds<Pixels>,
        mut draw: impl FnMut(&mut Window, Background),
    ) {
        match self {
            Self::Solid(color) => draw(window, color.rgba().into()),
            Self::Linear(gradient) => {
                let axis = gradient.axis();
                let coord = |t| {
                    let key = if matches!(axis, Axis::X) { 0 } else { 1 };
                    gradient.start[key] + t * (gradient.end[key] - gradient.start[key])
                };
                let mut stops: Vec<_> =
                    gradient.stops.iter().map(|&(p, c)| (coord(p), c)).collect();
                if coord(0.) > coord(1.) {
                    stops.reverse();
                }
                if stops.len() == 2 && stops[0].0 < stops[1].0 {
                    draw(window, ramp(axis, stops[0], stops[1]));
                } else {
                    // GPUI backgrounds have two stops. Clip the same rounded
                    // quad/path into spans so every Penpot stop is represented.
                    let (a, b) = (stops[0], stops[stops.len() - 1]);
                    stops.insert(0, (0., a.1));
                    stops.push((1., b.1));
                    for span in stops.windows(2) {
                        let (from, to) = (span[0].0.max(0.), span[1].0.min(1.));
                        if from < to {
                            window.with_content_mask(
                                Some(ContentMask {
                                    bounds: axis.clip(bounds, from, to),
                                }),
                                |window| {
                                    draw(window, ramp(axis, span[0], span[1]));
                                },
                            );
                        }
                    }
                }
            }
            Self::Radial(gradient) => {
                // The subtle background glows are GPUI quads, not baked
                // textures. Sample the ellipse across short horizontal ramps.
                const ROWS: usize = 64;
                const COLS: usize = 40;
                for row in 0..ROWS {
                    let y = row as f32 / ROWS as f32;
                    let next_y = (row + 1) as f32 / ROWS as f32;
                    let row_bounds = Axis::Y.clip(bounds, y, next_y);
                    let sample = |x| gradient.sample(gradient.position(x, (y + next_y) / 2., true));
                    let mut left = sample(0.);
                    for col in 0..COLS {
                        let right = sample((col + 1) as f32 / COLS as f32);
                        if left.a > 0. || right.a > 0. {
                            let strip = Axis::X.clip(
                                row_bounds,
                                col as f32 / COLS as f32,
                                (col + 1) as f32 / COLS as f32,
                            );
                            window.paint_quad(fill(
                                strip,
                                linear_gradient(
                                    90.,
                                    linear_color_stop(left, 0.),
                                    linear_color_stop(right, 1.),
                                ),
                            ));
                        }
                        left = right;
                    }
                }
            }
            Self::Image(_) => unreachable!("images are GPUI image elements, not paint"),
        }
    }
}

fn ramp(axis: Axis, a: (f32, Ink), b: (f32, Ink)) -> Background {
    linear_gradient(
        axis.angle(),
        linear_color_stop(a.1.rgba(), a.0),
        linear_color_stop(b.1.rgba(), b.0),
    )
}

fn paint_masked_guide(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    guide: &Gradient,
    mask: &Gradient,
) {
    // The imported guide is a short hard-stop edge. Only paint its visible
    // strip, sampling the exported alpha mask along the long dimension.
    let along = match guide.axis() {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    };
    let edge = guide.stops[0].0;
    let mut color = guide.stops[0].1.rgba();
    let strip = guide.axis().clip(bounds, 0., edge);
    let alpha_at = |p| {
        let (x, y) = match along {
            Axis::X => (p, edge / 2.),
            Axis::Y => (edge / 2., p),
        };
        mask.sample(mask.position(x, y, true)).a
    };
    for index in 0..32 {
        let a = index as f32 / 32.;
        let b = (index + 1) as f32 / 32.;
        let base_alpha = guide.stops[0].1.1;
        color.a = base_alpha * alpha_at(a);
        let left = color;
        color.a = base_alpha * alpha_at(b);
        window.paint_quad(fill(
            along.clip(strip, a, b),
            linear_gradient(
                along.angle(),
                linear_color_stop(left, 0.),
                linear_color_stop(color, 1.),
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_operations_retains_layers_and_real_text() {
        let scene: Layer = serde_json::from_str(LAYERS).unwrap();
        let mut pending = vec![&scene];
        let mut fragments = Vec::new();
        let mut images = std::collections::BTreeSet::new();
        let mut paths = 0;
        while let Some(layer) = pending.pop() {
            pending.extend(&layer.children);
            fragments.extend(layer.text.iter().map(|fragment| fragment.text.as_str()));
            paths += usize::from(!layer.path.is_empty());
            for paint in &layer.fills {
                if let Paint::Image(index) = paint {
                    images.insert(*index);
                }
            }
        }
        assert_eq!(scene.name, "NOVA.os - Operations Redesign");
        assert_eq!(images.into_iter().collect::<Vec<_>>(), [0, 1, 2]);
        assert_eq!(paths, 30);
        assert_eq!(fragments.len(), 171);
        for expected in [
            "OPERATIONS",
            "DECEMBER 2026",
            "Beginners Guide to NO-HO-HO-VA",
        ] {
            assert!(fragments.contains(&expected), "missing {expected}");
        }
    }
}
