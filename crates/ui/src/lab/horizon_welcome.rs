//! Home composition from the Welcome export. Keep painted subtrees intact
//! where they fit; let GPUI wrap the variable-width text and move whole cards.
use super::*;
use crate::lab::horizon_operations::{Layer, welcome};

fn dashboard() -> &'static [Layer] {
    welcome().parts()[4].parts()[1].parts()
}

pub(super) fn operation_card() -> &'static Layer {
    &dashboard()[0].parts()[0].parts()[1]
}

pub(super) struct Layout {
    pub main: f32,
    pub squad: f32,
    pub contracts: f32,
}

impl Layout {
    pub fn new(width: f32) -> Self {
        let panels = dashboard();
        let squad = panels[1].width();
        let contracts = panels[2].width();
        if width >= 1120. {
            let contracts = contracts.min(width * 0.27);
            let squad = squad.min(width * 0.23);
            Self {
                main: width - squad - contracts - 2. * GRID_GAP,
                squad,
                contracts,
            }
        } else if width >= 735. {
            Self {
                main: width,
                squad,
                contracts: width - squad - GRID_GAP,
            }
        } else {
            Self {
                main: width,
                squad: width,
                contracts: width,
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Go(Page),
    Tab(Page, bool),
    Show(Detail, &'static str),
}

// Bind the actual Penpot nodes, so each click target moves with its artwork.
fn interactive(
    layer: &'static Layer,
    scale: f32,
    actions: &[(&Layer, Action)],
    cx: &Context<Portal>,
) -> Div {
    layer.group(scale, &|node, element| {
        let Some((_, action)) = actions
            .iter()
            .find(|(target, _)| std::ptr::eq(*target, node))
        else {
            return element.into_any_element();
        };
        let button = element
            .role(Role::Button)
            .tab_index(0)
            .cursor_pointer()
            .hover(|style| style.bg(rgba(0x67e8f926)))
            .focus(|style| style.bg(rgba(0x67e8f946)));
        match *action {
            Action::Go(page) => button.aria_label(page.label()).on_click(navigate(page, cx)),
            Action::Tab(page, selected) => button
                .aria_label(page.label())
                .when(selected, |el| {
                    el.bg(rgba(0x67e8f91a)).child(
                        div()
                            .absolute()
                            .left(px(8. * scale))
                            .right(px(8. * scale))
                            .top(px((46. - (36. - node.height()) / 2.) * scale))
                            .h(px(2. * scale))
                            .bg(rgb(CYAN)),
                    )
                })
                .on_click(navigate(page, cx)),
            Action::Show(detail, label) => button.aria_label(label).on_click(reveal(detail, cx)),
        }
        .into_any_element()
    })
}

pub(super) fn rail(cx: &Context<Portal>) -> Div {
    let rail = &welcome().parts()[5];
    let tools = rail.parts();
    interactive(
        rail,
        1.,
        &[
            (&tools[1], Action::Show(Detail::Comms, "Comms")),
            (&tools[6], Action::Go(Page::Apps)),
            (&tools[7], Action::Go(Page::Operations)),
            (&tools[8], Action::Show(Detail::Settings, "Settings")),
            (&tools[10], Action::Show(Detail::Beacon, "Beacon")),
        ],
        cx,
    )
}

pub(super) fn operations(
    width: f32,
    detail: Option<Div>,
    inspection: &NativeFrame,
    cx: &Context<Portal>,
) -> Div {
    let frame = crate::lab::horizon_operations::scene();
    if width >= frame.width() {
        let parts = frame.parts();
        return flow()
            .relative()
            .w(px(frame.width()))
            .mx_auto()
            .overflow_hidden()
            .min_h(px(frame.height()))
            .child(parts[0].piece().absolute())
            .child(parts[1].piece().absolute())
            .child(inspection.region(Region::Header, masthead(Page::Operations, 1728., cx)))
            .children(detail)
            .child(inspection.region(Region::OperationsFrame, parts[4].piece()))
            .child(
                div()
                    .absolute()
                    .left(px(12.))
                    .top(px(338.5))
                    .child(parts[5].piece()),
            );
    }
    reflow::render(width, detail, inspection, |available| {
        inspection.region(Region::Header, masthead(Page::Operations, available, cx))
    })
}

fn header_actions(active: Page) -> Vec<(&'static Layer, Action)> {
    let header = &welcome().parts()[3];
    let parts = header.parts();
    let nav = &parts[1].parts()[0];
    let account = &parts[2];
    let icons = account.parts()[0].parts();
    let mut actions: Vec<_> = nav.parts()[2..9]
        .iter()
        .zip(Page::NAV)
        .map(|(node, page)| (node, Action::Tab(page, active == page)))
        .collect();
    actions.extend([
        (&icons[0], Action::Show(Detail::Notice, "Notices")),
        (&icons[1], Action::Show(Detail::Settings, "Settings")),
        (&account.parts()[3], Action::Go(Page::Members)),
    ]);
    actions
}

pub(super) fn masthead(active: Page, width: f32, cx: &Context<Portal>) -> Div {
    let frame = welcome();
    let header = &frame.parts()[3];
    let nav = &header.parts()[1].parts()[0];
    let account = &header.parts()[2];
    let actions = header_actions(active);
    if width >= 1728. {
        return flow()
            .flex_none()
            .items_center()
            .child(frame.parts()[2].piece())
            .child(interactive(header, 1., &actions, cx));
    }
    let inline = width >= 1220.;
    let scale = if inline { (width / 1530.).min(1.) } else { 1. };
    let nav_scale = if inline {
        scale
    } else {
        (width / nav.width()).min(1.)
    };
    reflow::header(
        width,
        interactive(nav, nav_scale, &actions, cx),
        interactive(account, scale, &actions, cx),
    )
}

impl Portal {
    pub(super) fn welcome(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let frame = welcome();
        let width = width.min(frame.width());
        let (left, right) = reflow::gutters(width);
        let available = width - left - right;
        let heading = frame.parts()[4].parts()[0].parts();
        let buttons = heading[1].parts();
        let desktop = width >= reflow::MOBILE_WIDTH;
        let footer = &frame.parts()[1].parts()[1];
        flow()
            .relative()
            .w_full()
            .min_h_full()
            .font_family(ROOT)
            .text_color(rgb(INK))
            .bg(rgb(NIGHT))
            .child(frame.parts()[0].artwork(0.))
            .child(
                flow()
                    .w(px(width))
                    .mx_auto()
                    .relative()
                    .when(desktop, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(12.))
                                .top(px(338.5))
                                .child(rail(cx)),
                        )
                    })
                    .child(
                        flow()
                            .pl(px(left))
                            .pr(px(right))
                            .pb_6()
                            .when(desktop, |el| {
                                el.child(
                                    self.inspection.region(
                                        Region::Header,
                                        masthead(Page::Home, available, cx),
                                    ),
                                )
                            })
                            .child(
                                flow()
                                    .pt(px(if desktop { 32. } else { 16. }))
                                    .gap_6()
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .justify_between()
                                            .gap_3()
                                            .child(if available >= heading[0].width() {
                                                heading[0].piece()
                                            } else {
                                                row().child(heading[0].parts()[0].piece()).child(
                                                    heading[0].parts()[1]
                                                        .caption()
                                                        .text_size(px(22.)),
                                                )
                                            })
                                            .child(interactive(
                                                &heading[1],
                                                1.,
                                                &[
                                                    (&buttons[0], Action::Go(Page::Operations)),
                                                    (&buttons[1], Action::Go(Page::Members)),
                                                ],
                                                cx,
                                            )),
                                    )
                                    .when_some(self.detail, |el, detail| {
                                        el.child(detail_card(detail, &self.operation, cx))
                                    })
                                    .child(self.horizon_home(available, cx)),
                            )
                            .child(if available >= footer.width() {
                                footer.piece().mt(px(92.))
                            } else {
                                row()
                                    .mt_6()
                                    .child(rule())
                                    .child(footer.parts()[1].parts()[1].piece())
                                    .child(rule())
                            }),
                    ),
            )
    }
}

pub(super) fn squad(width: f32, cx: &mut Context<Portal>) -> Div {
    let section = &dashboard()[1];
    let card = &section.parts()[1];
    let fields = card.parts()[1].parts();
    let targets = [
        (
            &section.parts()[0].parts()[0].parts()[2],
            Action::Go(Page::Squadrons),
        ),
        (&fields[8], Action::Show(Detail::Squad, "View squadron")),
    ];
    if (width - section.width()).abs() < 0.1 {
        return interactive(section, 1., &targets, cx);
    }
    let banner = card.parts()[0].parts();
    let scale = ((width - 24.) / fields[8].width()).min(1.);
    flow()
        .w(px(width))
        .gap_2()
        .child(super::section(
            "SQUAD SPOTLIGHT",
            "ALL SQUADS",
            "horizon-all-squads",
            Page::Squadrons,
            cx,
        ))
        .child(
            card.panel()
                .overflow_hidden()
                .child(
                    flow()
                        .relative()
                        .items_center()
                        .justify_end()
                        .h(px(190.))
                        .child(banner[0].artwork(0.))
                        .child(
                            div()
                                .absolute()
                                .bottom_0()
                                .w_full()
                                .h(px(112.))
                                .child(banner[0].parts()[0].artwork(0.)),
                        )
                        .child(banner[1].piece()),
                )
                .child(
                    flow()
                        .p_3()
                        .gap_2()
                        .items_center()
                        .text_center()
                        .child(fields[0].caption())
                        .child(fields[1].scaled_piece(scale))
                        .child(fields[2].piece())
                        .child(fields[3].scaled_piece(scale))
                        .child(fields[4].scaled_piece(scale))
                        .child(fields[5].scaled_piece(scale))
                        .child(fields[6].caption())
                        .child(fields[7].scaled_piece(scale))
                        .child(interactive(&fields[8], scale, &targets, cx))
                        .child(fields[9].scaled_piece(scale)),
                ),
        )
}

pub(super) fn priority(width: f32, cx: &mut Context<Portal>) -> Div {
    let section = &dashboard()[2];
    let list = &section.parts()[1];
    let mut targets = vec![(
        &section.parts()[0].parts()[0].parts()[2],
        Action::Go(Page::Contracts),
    )];
    for (index, card) in list.parts().iter().enumerate() {
        targets.push((
            card,
            Action::Show(Detail::Contract(index), CONTRACTS[index].title),
        ));
    }
    if (width - section.width()).abs() < 0.1 {
        return interactive(section, 1., &targets, cx);
    }
    flow()
        .w(px(width))
        .gap_2()
        .child(super::section(
            "ORG CONTRACTS · HIGH PRIORITY",
            "ALL CONTRACTS",
            "horizon-all-contracts",
            Page::Contracts,
            cx,
        ))
        .child(
            list.panel()
                .p_3()
                .gap_3()
                .children(list.parts().iter().enumerate().map(|(index, card)| {
                    let data = &CONTRACTS[index];
                    let fields = card.parts();
                    let pair = |group: &'static Layer| {
                        row()
                            .justify_between()
                            .flex_wrap()
                            .children(group.parts().iter().map(Layer::piece))
                    };
                    detail_control(
                        card.panel().p_3().gap_1().min_h(px(132.)).justify_between(),
                        key(format!("horizon-contract-{index}")),
                        data.title,
                        Detail::Contract(index),
                        cx,
                    )
                    .whitespace_normal()
                    .child(pair(&fields[0]))
                    .child(fields[1].caption())
                    .child(fields[2].caption())
                    .child(pair(&fields[3]))
                    .child(segments(data.filled, data.capacity, data.color))
                })),
        )
}

pub(super) fn news(width: f32, cx: &mut Context<Portal>) -> Div {
    let section = &dashboard()[0].parts()[1];
    let list = &section.parts()[1];
    let articles = list.parts();
    let pinned = articles[2].parts();
    let byline = pinned[4].parts()[0].parts();
    let targets = [
        (
            &section.parts()[0].parts()[0].parts()[2],
            Action::Go(Page::Databank),
        ),
        (&byline[1], Action::Show(Detail::Notice, "Read more")),
    ];
    if (width - section.width()).abs() < 1. {
        return interactive(section, 1., &targets, cx);
    }
    let split = width >= 680.;
    let pinned_card = articles[2]
        .panel()
        .p_4()
        .gap_3()
        .overflow_hidden()
        .min_h(px(237.))
        .when(split, |el| el.flex_1().min_w(px(0.)))
        .child(div().absolute().right_0().top_0().child(pinned[3].piece()))
        .child(
            row()
                .justify_between()
                .child(pinned[0].parts()[0].piece())
                .child(pinned[0].parts()[1].parts()[0].piece()),
        )
        .child(pinned[1].caption().line_height(px(31.)))
        .child(pinned[2].caption())
        .child(
            row()
                .mt_auto()
                .justify_between()
                .flex_wrap()
                .child(byline[0].piece())
                .child(interactive(&byline[1], 1., &targets, cx)),
        );
    let other = flow()
        .gap_3()
        .when(split, |el| el.flex_1().min_w(px(0.)))
        .children(articles[..2].iter().map(|article| {
            let labels = article.parts()[1].parts();
            article
                .panel()
                .min_h(px(113.))
                .p_3()
                .justify_center()
                .child(
                    row().gap_3().child(article.parts()[0].piece()).child(
                        flow()
                            .min_w(px(0.))
                            .flex_1()
                            .gap_1()
                            .child(
                                row()
                                    .justify_between()
                                    .children(labels[0].parts().iter().map(Layer::piece)),
                            )
                            .child(labels[1].caption())
                            .child(labels[2].caption()),
                    ),
                )
        }));
    flow()
        .gap_2()
        .child(super::section(
            "HORIZON BULLETIN",
            "ALL ANNOUNCEMENTS",
            "horizon-all-bulletin",
            Page::Databank,
            cx,
        ))
        .child(
            list.panel()
                .p_3()
                .gap_3()
                .when(split, |el| el.flex_row())
                .child(pinned_card)
                .child(other),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_pages_only_changes_selection_on_the_same_navigation_nodes() {
        let home = header_actions(Page::Home);
        for active in Page::NAV {
            let actions = header_actions(active);
            for (index, expected) in Page::NAV.into_iter().enumerate() {
                let (node, Action::Tab(page, selected)) = actions[index] else {
                    panic!("missing navigation action for {}", expected.label());
                };
                assert!(std::ptr::eq(node, home[index].0));
                assert_eq!(selected, expected == active);
                assert!(page == expected);
                let label = if page == Page::Apps {
                    &node.parts()[0].parts()[1]
                } else {
                    &node.parts()[0]
                };
                assert_eq!(label.label(), page.label());
            }
        }
    }

    #[test]
    fn welcome_columns_follow_design_and_wrap_with_the_window() {
        let grid = &welcome().parts()[4].parts()[1];
        let wide = Layout::new(grid.width());
        for (actual, panel) in [wide.main, wide.squad, wide.contracts]
            .into_iter()
            .zip(dashboard())
        {
            assert!((actual - panel.width()).abs() < 0.1);
        }
        let tablet = Layout::new(900.);
        assert_eq!(tablet.main, 900.);
        assert_eq!(tablet.squad + GRID_GAP + tablet.contracts, 900.);
        let phone = Layout::new(347.);
        assert_eq!([phone.main, phone.squad, phone.contracts], [347.; 3]);
    }

    #[test]
    fn welcome_actions_match_the_exported_cards() {
        let cards = dashboard()[2].parts()[1].parts();
        assert_eq!(cards.len(), CONTRACTS.len());
        for (card, contract) in cards.iter().zip(CONTRACTS) {
            assert_eq!(card.parts()[1].parts()[0].label(), contract.title);
        }
        assert_eq!(
            operation_card().parts()[2].parts()[2].parts()[0].label(),
            Operation::default().title
        );
    }
}
