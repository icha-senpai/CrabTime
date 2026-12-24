//! Responsive Operations layout for widths below the imported design frame.
//! Reflow the named Penpot groups with GPUI flex layout, using the same content
//! and paints. Only small, intrinsic-size pieces (icons, chips, etc.) keep
//! their local Penpot coordinates. There's no screen-wide scale factor.
use super::Layer;
use crate::lab::verification::{NativeFrame, Region};
use gpui::{
    Div, Image, ObjectFit, div, img, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba,
};
use std::sync::Arc;

const INK: u32 = 0xe0f2fe;
const MUTED: u32 = 0xa9c6da;
const CYAN: u32 = 0x67e8f9;
const LINE: u32 = 0x395469;
pub(in crate::lab) const MOBILE_WIDTH: f32 = 800.;
pub(in crate::lab) const LOGO_TOP: f32 = 30.;
pub(in crate::lab) const HEADER_HEIGHT: f32 = LOGO_TOP + 56. + 10.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lab) enum MobileMenu {
    Tools,
    Navigation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Columns {
    Stacked,
    Split,
}

impl Columns {
    fn for_width(width: f32) -> Self {
        if width >= 1140. {
            Self::Split
        } else {
            Self::Stacked
        }
    }
}

/// The original frame has generic names ("Container", "Section") in several
/// places. Locate the major groups by stable Penpot ID, not a name search or
/// copied sample strings. Their small internal groups retain the export order.
struct Regions {
    hud: &'static Layer,
    header: &'static Layer,
    rail: &'static Layer,
    heading: &'static Layer,
    next: &'static Layer,
    filters: &'static Layer,
    schedule: &'static Layer,
    calendar: &'static Layer,
    focus: &'static Layer,
    joined: &'static Layer,
}

impl Regions {
    fn from_frame(frame: &'static Layer) -> Self {
        let pick = |id| frame.find_layer(id).expect("imported Operations region");
        Self {
            hud: pick("e9ccbcb4-39cc-5fc4-b20e-8a173b4857f2"),
            header: pick("3af1faf4-ad1b-5915-a67c-c4de9638ec96"),
            rail: pick("c74443ea-0983-5498-8d70-d49e57606b34"),
            heading: pick("66ef8966-31ea-59f8-a766-51ab2b7b733d"),
            next: pick("642eda20-1a1c-5eb8-ae9e-dfea820fc860"),
            filters: pick("806e31a1-56dd-57e7-9546-f9441cc11050"),
            schedule: pick("fd3e248a-6513-5259-931b-23d5e6898952"),
            calendar: pick("d7b0b690-4fb9-5753-9fdd-2ddfb0914f17"),
            focus: pick("6caaffa8-51cb-539f-9df0-de7a66f49a0e"),
            joined: pick("ba1cbb64-31c3-5a77-ac18-2f2275ed46f5"),
        }
    }
}

fn regions() -> &'static Regions {
    static REGIONS: std::sync::OnceLock<Regions> = std::sync::OnceLock::new();
    REGIONS.get_or_init(|| Regions::from_frame(super::scene()))
}

pub(in crate::lab) fn rail_logo() -> Div {
    regions().rail.children[0].children[0].piece()
}

pub(in crate::lab) fn rail() -> Div {
    regions().rail.piece()
}

pub(in crate::lab) fn mobile_header(
    width: f32,
    logo: impl IntoElement,
    hamburger: impl IntoElement,
) -> Div {
    let regions = regions();
    let hud = &regions.hud.children;
    let chrome = &regions.header.children;
    let wordmark = &chrome[0].children[2].children[0].children[0];
    let account = &chrome[2].children;
    stack()
        .flex_none()
        .h(px(HEADER_HEIGHT))
        .px(px(14.))
        .border_b_1()
        .border_color(rgb(LINE))
        .child(
            row()
                .h(px(LOGO_TOP))
                .gap_2()
                .child(hud[0].piece())
                .child(div().flex_1().h(px(1.)).bg(rgba(0xbae6fd40)))
                .child(hud[7].piece()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(logo)
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        img(wordmark.image_fill())
                            .w_full()
                            .max_w(px(215.))
                            .h(px(40.))
                            .object_fit(ObjectFit::Contain),
                    ),
                )
                .when(width >= 635., |el| el.child(account[0].piece()))
                .when(width >= 495., |el| el.child(account[2].piece()))
                .when(width >= 365., |el| el.child(account[3].piece()))
                .child(hamburger),
        )
}

pub(in crate::lab) fn gutters(width: f32) -> (f32, f32) {
    let side_rail = width >= MOBILE_WIDTH;
    let left = if side_rail {
        (width * 0.05).max(84.)
    } else {
        14.
    };
    let right = if side_rail {
        (width * 0.05).min((width - 1350.).max(24.))
    } else {
        14.
    };
    (left, right)
}

pub(in crate::lab) fn backdrop() -> Div {
    let background = &super::scene().children[0];
    div().absolute().inset_0().children(
        background
            .fills
            .iter()
            .map(|paint| background.fill(paint, 1., px(0.))),
    )
}

pub(in crate::lab) fn render(
    width: f32,
    detail: Option<Div>,
    inspection: &NativeFrame,
    masthead: impl FnOnce(f32) -> gpui::AnyElement,
) -> Div {
    let regions = regions();
    let columns = Columns::for_width(width);
    let side_rail = width >= MOBILE_WIDTH;
    let (left, right) = gutters(width);
    let available = width - left - right;
    let main_width = if columns == Columns::Split {
        available - 432.
    } else {
        available
    };
    let main = stack()
        .gap_6()
        .when(columns == Columns::Split, |el| el.flex_1())
        .when(columns == Columns::Stacked, |el| el.w_full())
        .child(next_operation(regions.next, main_width))
        .child(filters(regions.filters, main_width))
        .child(schedule(regions.schedule, main_width));
    let sidebar = if columns == Columns::Split {
        stack()
            .flex_none()
            .gap_6()
            .child(regions.calendar.piece())
            .child(regions.focus.piece())
            .child(regions.joined.piece())
    } else {
        stack()
            .gap_5()
            .w_full()
            .child(
                div()
                    .flex()
                    .gap_5()
                    .flex_wrap()
                    .child(calendar(regions.calendar).flex_1().min_w(px(272.)))
                    .child(focus_filters(regions.focus).flex_1().min_w(px(260.))),
            )
            .child(joined_operations(regions.joined))
    };

    stack()
        .w_full()
        .relative()
        .child(backdrop())
        .text_color(rgb(INK))
        .font_family("Barlow Condensed")
        .when(side_rail, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(12.))
                    .top(px(338.5))
                    .child(regions.rail.piece()),
            )
        })
        .child(
            stack()
                .w_full()
                .pl(px(left))
                .pr(px(right))
                .pb_6()
                .gap_6()
                .when(side_rail, |el| el.child(masthead(available)))
                .when(!side_rail, |el| el.pt_4())
                .children(detail)
                .child(page_heading(regions.heading, available))
                .child(
                    div()
                        .flex()
                        .min_w(px(0.))
                        .gap_8()
                        .items_start()
                        .when(columns == Columns::Stacked, |el| el.flex_col())
                        .child(inspection.region(Region::Schedule, main))
                        .child(inspection.region(Region::Sidebar, sidebar)),
                ),
        )
}

fn stack() -> Div {
    div().flex().flex_col().min_w(px(0.))
}

fn row() -> Div {
    div().flex().flex_wrap().items_center().min_w(px(0.))
}

pub(in crate::lab) fn header(width: f32, navigation: Div, account: Div) -> Div {
    let regions = regions();
    let hud = &regions.hud.children;
    let chrome = &regions.header.children;
    let inline = width >= 1220.;
    let scale = if inline { (width / 1530.).min(1.) } else { 1. };
    let (center, below) = if inline {
        (Some(navigation), None)
    } else {
        (None, Some(navigation.mx_auto()))
    };
    let divider = || div().flex_1().h(px(1.)).bg(rgba(0xbae6fd40));
    stack()
        .w_full()
        .pt_4()
        .gap_2()
        .child(
            row()
                .gap_2()
                .child(hud[0].piece())
                .child(divider())
                .child(hud[2].piece())
                .child(hud[3].piece())
                .child(div().w(px(width * 0.30)))
                .child(hud[4].piece())
                .child(hud[5].piece())
                .child(divider())
                .child(hud[7].piece()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(chrome[0].scaled_piece(scale))
                .children(center)
                .child(account),
        )
        .children(below)
}

fn page_heading(layer: &'static Layer, width: f32) -> Div {
    if width >= 510. {
        return row()
            .justify_between()
            .child(layer.children[0].piece())
            .child(layer.children[1].piece());
    }
    let content = &layer.children[0].children;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .child(
            stack()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(content[0].piece())
                        .child(content[1].piece()),
                )
                .child(content[2].piece()),
        )
        .child(layer.children[1].scaled_piece(((width - 168.) / 156.).clamp(0.75, 1.)))
}

fn section_bar(layer: &'static Layer) -> Div {
    let leaves = &layer.children;
    // The long Penpot divider is the only child that needs to stretch.
    row().gap_2().children(leaves.iter().map(|leaf| {
        if leaf.name == "Horizontal Divider" {
            div().h(px(1.)).flex_1().min_w(px(12.)).bg(rgb(LINE))
        } else {
            leaf.piece()
        }
    }))
}

pub(in crate::lab) fn hangar(content: Div) -> Div {
    let card = &regions().next.children[1];
    let image = &card.children[0];
    let wash = &card.children[1];
    let radius = px(card.radius);
    stack()
        .relative()
        .min_h(px(260.))
        .rounded(radius)
        .bg(rgb(0x18232f))
        .overflow_hidden()
        .children(
            image
                .fills
                .iter()
                .map(|paint| image.fill(paint, 1., radius)),
        )
        .children(wash.fills.iter().map(|paint| wash.fill(paint, 1., radius)))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(rgba(0x07141c55), 0.),
                    linear_color_stop(rgba(0x07141c00), 1.),
                )),
        )
        .child(content)
        .children(card.strokes.iter().map(|stroke| stroke.element(1., radius)))
}

fn next_operation(layer: &'static Layer, width: f32) -> Div {
    let fields = &layer.children[1].children[2].children;
    let stats = &fields[3].children[0].children;
    stack()
        .gap_2()
        .child(section_bar(&layer.children[0]))
        .child(hangar(
            stack()
                .p(px(if width >= 640. { 24. } else { 16. }))
                .gap_3()
                .child(
                    stack()
                        .child(fields[0].caption())
                        .child(fields[1].caption().line_height(px(36.)))
                        .child(fields[2].caption()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_end()
                        .mt(px(if width >= 640. { 30. } else { 4. }))
                        .gap(px(if width >= 640. { 32. } else { 12. }))
                        .children(stats.iter().map(Layer::piece)),
                )
                .child(
                    row()
                        .gap_2()
                        .children(fields[4].children.iter().map(Layer::piece)),
                ),
        ))
}

fn filters(layer: &'static Layer, width: f32) -> Div {
    row()
        .gap_2()
        .child(layer.children[0].children[0].piece())
        .child(div().flex_1().h(px(1.)).bg(rgb(LINE)))
        .child(
            stack()
                .when(width >= 735., |el| el.flex_row().items_center())
                .when(width < 735., |el| el.w_full())
                .gap_3()
                .child(
                    row()
                        .gap_2()
                        .justify_between()
                        .children(layer.children[1..4].iter().map(Layer::piece)),
                )
                .child(
                    row().gap_2().justify_between().children(
                        layer.children[4..]
                            .iter()
                            .map(|item| item.scaled_piece(((width - 8.) / 320.).min(1.))),
                    ),
                ),
        )
}

fn schedule(layer: &'static Layer, width: f32) -> Div {
    let list = &layer.children[1];
    stack()
        .gap_2()
        .child(section_bar(&layer.children[0]))
        .child(
            list.panel()
                .p_3()
                .gap_3()
                .children(list.children.iter().map(|row| operation(row, width))),
        )
}

fn operation(layer: &'static Layer, width: f32) -> Div {
    let fields = &layer.children;
    let description = &fields[1].children;
    let title = &description[1].children;
    let locked = title[0].name == "Img";
    let lead = row()
        .gap_3()
        .child(fields[0].scaled_piece(if width < 560. { 0.82 } else { 1. }))
        .child(
            stack()
                .min_w(px(160.))
                .max_w_full()
                .flex_1()
                .gap_1()
                .child(if locked {
                    description[0].piece()
                } else {
                    description[0].caption()
                })
                .child(if locked {
                    row().gap_2().child(title[0].piece()).child(
                        title[1]
                            .caption()
                            .text_size(px(if width < 560. { 19. } else { 24. })),
                    )
                } else {
                    row()
                        .gap_2()
                        .child(title[0].caption().text_size(px(if width < 560. {
                            19.
                        } else {
                            24.
                        })))
                        .child(title[1].piece())
                })
                .child(if locked {
                    description[2].piece().max_w_full().overflow_hidden()
                } else {
                    description[2].caption()
                }),
        );
    let metadata = row()
        .gap_2()
        .justify_between()
        .child(
            fields[2]
                .piece()
                .w(px(if width < 560. { 86. } else { 112. })),
        )
        .when(width >= 420., |el| {
            el.child(fields[3].scaled_piece(((width - 300.) / 194.).clamp(0.6, 1.)))
        })
        .child(
            row()
                .gap_2()
                .child(fields[4].piece())
                .child(fields[5].piece()),
        );
    let card = layer.panel().px_4().py_3().gap_2();
    if width >= 930. {
        card.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(lead.flex_1())
                .child(metadata.flex_none()),
        )
    } else {
        card.child(lead)
            .when(width < 420., |el| el.child(fields[3].piece()))
            .child(metadata.border_t_1().border_color(rgba(0xbae6fd25)).pt_2())
    }
}

fn calendar(layer: &'static Layer) -> Div {
    let shell = &layer.children[1];
    let (title, weekdays, dates, legend) = (
        &shell.children[0],
        &shell.children[1],
        &shell.children[2],
        &shell.children[3],
    );
    let days = date_order(dates);
    stack()
        .gap_2()
        .child(section_bar(&layer.children[0]))
        .child(
            shell
                .panel()
                .p_2()
                .gap_2()
                .child(
                    row()
                        .justify_between()
                        .children(title.children.iter().map(Layer::piece)),
                )
                .child(
                    div().flex().gap_1().children(
                        weekdays
                            .children
                            .iter()
                            .map(|day| day.caption().flex_1().min_w(px(0.)).text_center()),
                    ),
                )
                .children(days.chunks(7).map(|week| {
                    div()
                        .flex()
                        .gap_1()
                        .children(week.iter().map(|day| calendar_day(day)))
                }))
                .child(
                    row()
                        .gap_2()
                        .children(legend.children.iter().map(Layer::piece)),
                ),
        )
}

fn date_order(layer: &Layer) -> Vec<&Layer> {
    // Penpot draws selected days last to put the selection ring on top.
    // Place the dates by grid coordinates, not paint order.
    let mut days: Vec<_> = layer.children.iter().collect();
    days.sort_by(|a, b| {
        a.bounds
            .1
            .total_cmp(&b.bounds.1)
            .then_with(|| a.bounds.0.total_cmp(&b.bounds.0))
    });
    days
}

fn calendar_day(day: &'static Layer) -> Div {
    let label = day
        .children
        .iter()
        .find(|child| !child.text.is_empty())
        .expect("calendar label");
    let marker = day
        .children
        .iter()
        .find(|child| !child.fills.is_empty() && child.bounds.2 <= 6.);
    let highlighted = day.children.iter().any(|child| !child.rings.is_empty());
    day.panel()
        .flex_1()
        .min_w(px(0.))
        .h(px(37.))
        .items_center()
        .justify_center()
        .when(highlighted, |el| {
            el.rounded_md().border_1().border_color(rgb(CYAN))
        })
        .child(label.caption())
        .when_some(marker, |el, mark| el.child(mark.piece()))
}

fn focus_filters(layer: &'static Layer) -> Div {
    let tags = &layer.children[1];
    stack()
        .gap_2()
        .child(section_bar(&layer.children[0]))
        .child(
            tags.panel().p_3().child(
                row()
                    .gap_2()
                    .children(tags.children.iter().map(Layer::piece)),
            ),
        )
}

fn joined_operations(layer: &'static Layer) -> Div {
    let list = &layer.children[1];
    stack()
        .gap_2()
        .child(section_bar(&layer.children[0]))
        .child(
            list.panel()
                .p_2()
                .gap_2()
                .children(list.children.iter().map(|entry| {
                    let fields = &entry.children;
                    let labels = &fields[1].children;
                    entry.panel().p_2().child(
                        row()
                            .gap_2()
                            .child(fields[0].piece())
                            .child(
                                stack()
                                    .flex_1()
                                    .min_w(px(110.))
                                    .child(labels[0].caption())
                                    .child(labels[1].caption()),
                            )
                            .child(fields[2].piece()),
                    )
                })),
        )
}

impl Layer {
    fn image_fill(&self) -> Arc<Image> {
        self.fills
            .iter()
            .find_map(|paint| match paint {
                super::Paint::Image(index) => Some(super::media(*index)),
                _ => None,
            })
            .expect("imported Operations wordmark image")
    }

    fn find_layer(&self, id: &str) -> Option<&Self> {
        if self.id == id {
            Some(self)
        } else {
            self.children.iter().find_map(|layer| layer.find_layer(id))
        }
    }

    /// A small control/mark is an intrinsic-size GPUI subtree. It can move
    /// between rows without changing its type size, stroke or hitbox.
    pub(in crate::lab) fn piece(&'static self) -> Div {
        self.scaled_piece(1.)
    }

    pub(in crate::lab) fn scaled_piece(&'static self, scale: f32) -> Div {
        div()
            .relative()
            .flex_none()
            .w(px(self.bounds.2 * scale))
            .h(px(self.bounds.3 * scale))
            .child(self.element(self.bounds.origin(), scale, None))
    }

    /// Reuse the exported card's paints, but let its content determine size.
    pub(in crate::lab) fn panel(&'static self) -> Div {
        let radius = px(self.radius);
        stack()
            .relative()
            .rounded(radius)
            .children(self.fills.iter().map(|paint| self.fill(paint, 1., radius)))
            .children(self.strokes.iter().map(|stroke| stroke.element(1., radius)))
    }

    /// Reassemble the positioned fragments as flowing GPUI text. An exported
    /// line break is not a constraint on a different viewport.
    pub(in crate::lab) fn caption(&self) -> Div {
        let mut fragments = Vec::new();
        self.fragments(&mut fragments);
        let text = fragments
            .iter()
            .map(|run| run.text.trim())
            .collect::<Vec<_>>()
            .join(" ");
        let mut label = div().min_w(px(0.)).text_color(rgb(MUTED));
        if let Some(run) = fragments.first() {
            label = label
                .font_family(run.family.clone())
                .font_weight(gpui::FontWeight(f32::from(run.weight)))
                .text_size(px(run.size.max(10.)))
                .line_height(px(run.bounds.3.max(run.size + 2.)))
                .text_color(run.ink.rgba());
        }
        label.child(text)
    }

    fn fragments<'a>(&'a self, fragments: &mut Vec<&'a super::Fragment>) {
        fragments.extend(self.text.iter());
        for child in &self.children {
            child.fragments(fragments);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_stack_before_the_sidebar_squeezes_the_schedule() {
        assert_eq!(Columns::for_width(480.), Columns::Stacked);
        assert_eq!(Columns::for_width(1139.), Columns::Stacked);
        assert_eq!(Columns::for_width(1140.), Columns::Split);
        assert_eq!(Columns::for_width(1600.), Columns::Split);
    }

    #[test]
    fn responsive_regions_and_calendar_follow_the_import() {
        let frame = Box::leak(Box::new(
            serde_json::from_str::<Layer>(super::super::LAYERS).unwrap(),
        ));
        let layout = Regions::from_frame(frame);
        assert_eq!(layout.schedule.children[1].children.len(), 4);
        assert_eq!(layout.focus.children[1].children.len(), 15);
        assert_eq!(layout.joined.children[1].children.len(), 4);
        let dates = date_order(&layout.calendar.children[1].children[2]);
        let labels = dates
            .iter()
            .map(|day| {
                let mut text = Vec::new();
                day.fragments(&mut text);
                text[0].text.parse::<u8>().unwrap()
            })
            .collect::<Vec<_>>();
        let expected = std::iter::once(30)
            .chain(1..=31)
            .chain(1..=3)
            .collect::<Vec<_>>();
        assert_eq!(labels, expected);
    }
}
