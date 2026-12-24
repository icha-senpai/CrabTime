//! Native rendering of the supplied Horizon OS mockup. All state is local to
//! the tab; the sample account, events, and contracts are not journal records.
use super::verification::{NativeFrame, Region};
use gpui::{
    App, Bounds, ClickEvent, Context, Div, ElementId, FontWeight, Image, ImageFormat, ObjectFit,
    Role, ScrollHandle, SharedString, Stateful, Window, canvas, div, fill, img, linear_color_stop,
    linear_gradient, point, prelude::*, px, rgb, rgba, size, svg,
};
use std::{
    borrow::Cow,
    sync::{Arc, OnceLock},
};

// The export's cool-white type, sky/cyan accents, and urgency colors.
const INK: u32 = 0xe0f2fe;
const MUTED: u32 = 0xa9c6da;
const CYAN: u32 = 0x67e8f9;
const ROSE: u32 = 0xfda4af;
const AMBER: u32 = 0xfcd34d;
const MINT: u32 = 0x7be3b3;
const EDGE: u32 = 0x3e586a;
const NIGHT: u32 = 0x07141c;
const CARD: u32 = 0x1e2a36;
const TRAY: u32 = 0x18232f;
const ROOT: &str = "Barlow Condensed";
const MONO: &str = "Share Tech Mono";
const SQUAD_BANNER_HEIGHT: f32 = 180.;
const GRID_GAP: f32 = 32.;
const HUD_GRID: usize = 56;

pub(crate) fn load_fonts(cx: &mut App) {
    let result = cx.text_system().add_fonts(vec![
        Cow::Borrowed(
            include_bytes!("../../../../assets/horizon-os/BarlowCondensed-Regular.ttf").as_slice(),
        ),
        Cow::Borrowed(
            include_bytes!("../../../../assets/horizon-os/BarlowCondensed-Bold.ttf").as_slice(),
        ),
        Cow::Borrowed(
            include_bytes!("../../../../assets/horizon-os/BarlowCondensed-Medium.ttf").as_slice(),
        ),
        Cow::Borrowed(
            include_bytes!("../../../../assets/horizon-os/BarlowCondensed-SemiBold.ttf").as_slice(),
        ),
        Cow::Borrowed(
            include_bytes!("../../../../assets/horizon-os/ShareTechMono-Regular.ttf").as_slice(),
        ),
    ]);
    debug_assert!(
        result.is_ok(),
        "Horizon fonts could not be loaded: {result:?}"
    );
}

macro_rules! image {
    ($file:literal, $format:ident) => {{
        static ART: OnceLock<Arc<Image>> = OnceLock::new();
        img(ART
            .get_or_init(|| {
                Arc::new(Image::from_bytes(
                    ImageFormat::$format,
                    include_bytes!(concat!("../../../../assets/horizon-os/", $file)).to_vec(),
                ))
            })
            .clone())
    }};
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Home,
    Operations,
    Squadrons,
    Members,
    Contracts,
    Databank,
    Apps,
}

impl Page {
    const NAV: [Self; 7] = [
        Self::Home,
        Self::Operations,
        Self::Squadrons,
        Self::Members,
        Self::Contracts,
        Self::Databank,
        Self::Apps,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Home => "HOME",
            Self::Operations => "OPERATIONS",
            Self::Squadrons => "SQUADRONS",
            Self::Members => "MEMBERS",
            Self::Contracts => "MARKETPLACE",
            Self::Databank => "DATABANK",
            Self::Apps => "ALL APPS",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    Operation,
    Notice,
    Squad,
    Contract(usize),
    Comms,
    Settings,
    Beacon,
    FontLicenses,
}

use super::horizon_operations::reflow::{self, MobileMenu};
#[path = "horizon_welcome.rs"]
mod welcome;

#[derive(Default)]
pub(super) struct Portal {
    pub(super) inspection: NativeFrame,
    page: Page,
    mobile_menu: Option<MobileMenu>,
    detail: Option<Detail>,
    joined: bool,
    scroll: ScrollHandle,
    operation: Operation,
}

/// Home renders data; Operations imports the design's static sample content.
pub(super) struct Operation {
    pub title: String,
    pub schedule: String,
    pub summary: String,
    pub countdown: String,
    pub leader: String,
    pub signed_up: u8,
    pub capacity: u8,
}

impl Default for Operation {
    fn default() -> Self {
        Self {
            title: "Beginners Guide to Horizon".into(),
            schedule: "Wed 23 Dec · 17:00 · Stanton › Seraphim Station".into(),
            summary: "Wed 23 Dec · 17:00 · Seraphim Station · Leader: Saloon".into(),
            countdown: "2d 22:14:49".into(),
            leader: "Saloon".into(),
            signed_up: 10,
            capacity: 50,
        }
    }
}

impl Portal {
    pub fn new(operation: Operation) -> Self {
        Self {
            operation,
            ..Self::default()
        }
    }

    fn open(&mut self, page: Page) {
        self.page = page;
        self.mobile_menu = None;
        self.detail = None;
    }

    fn signup(&self) -> (u8, &'static str) {
        if self.joined {
            (
                self.operation
                    .signed_up
                    .saturating_add(1)
                    .min(self.operation.capacity),
                "LEAVE",
            )
        } else {
            (self.operation.signed_up, "JOIN")
        }
    }
}

const SQUAD: &str = "Horizon Armed Forces";
const SQUAD_DESCRIPTION: &str = "The defensive backbone of Horizon. Fleet escorts, station defence and rapid-response patrols across Stanton and Nyx.";
const BULLETIN: &str = "Server patch 4.0.2 – ops paused tonight";
const BULLETIN_BODY: &str = "All 22:00 ops are moved to Monday. Check your squad channel for updated times and re-confirm your signup.";

struct Contract {
    code: &'static str,
    title: &'static str,
    kind: &'static str,
    reward: &'static str,
    urgency: &'static str,
    due: &'static str,
    filled: u8,
    capacity: u8,
    color: u32,
}

const CONTRACTS: [Contract; 4] = [
    Contract {
        code: "CT-4471",
        title: "Quantanium Haul – Lyria to Area 18",
        kind: "Hauling & trade · 12 SCU escort required",
        reward: "480,000 aUEC",
        urgency: "CRITICAL",
        due: "2D 06H",
        filled: 3,
        capacity: 6,
        color: ROSE,
    },
    Contract {
        code: "CT-4468",
        title: "Wreck Salvage – Yela Belt Cluster",
        kind: "Salvage · Reclaimer crew needed",
        reward: "215,000 aUEC",
        urgency: "HIGH",
        due: "4D",
        filled: 2,
        capacity: 4,
        color: AMBER,
    },
    Contract {
        code: "CT-4462",
        title: "Convoy Escort – Seraphim to Orison",
        kind: "Escort · Fighters & medics",
        reward: "160,000 aUEC",
        urgency: "HIGH",
        due: "5D",
        filled: 5,
        capacity: 8,
        color: AMBER,
    },
    Contract {
        code: "CT-4459",
        title: "Medical Rescue Standby – Nyx",
        kind: "Medical & rescue · On call",
        reward: "95,000 aUEC",
        urgency: "ELEVATED",
        due: "6D",
        filled: 1,
        capacity: 3,
        color: CYAN,
    },
];

fn columns(width: f32) -> usize {
    if width >= 1190. {
        3
    } else if width >= 840. {
        2
    } else {
        1
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Calendar,
    Mic,
    Search,
    Settings,
    Signal,
    User,
}

impl Icon {
    fn render(self, color: u32) -> impl IntoElement {
        macro_rules! glyph {
            ($path:literal) => {
                concat!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path fill='none' stroke='white' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' d='", $path, "'/></svg>").as_bytes()
            };
        }
        let art = match self {
            Self::Calendar => glyph!("M4 6h16v14H4zm0 4h16M8 4v4m8-4v4"),
            Self::Mic => {
                glyph!("M9 10V6a3 3 0 0 1 6 0v4a3 3 0 0 1-6 0zm-3 0a6 6 0 0 0 12 0m-6 6v5m-3 0h6")
            }
            Self::Search => glyph!("M16 10a6 6 0 1 1-12 0 6 6 0 0 1 12 0zm-2 5 6 6"),
            Self::Settings => glyph!(
                "M9 5l1-2h4l1 2 2 1 2-.2 2 3-1 2v2l1 2-2 3-2-.2-2 1-1 2h-4l-1-2-2-1-2 .2-2-3 1-2v-2l-1-2 2-3 2 .2zm6 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"
            ),
            Self::Signal => glyph!("M4 10v4m4-7v10m4-13v16m4-13v10m4-7v4"),
            Self::User => glyph!("M15 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0zm-9 13v-2a6 6 0 0 1 12 0v2z"),
        };
        svg()
            .data(art)
            .size(px(14.))
            .flex_none()
            .text_color(rgb(color))
    }
}

impl Render for Portal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width);
        self.inspection.begin(
            self.page.label(),
            window,
            &[Region::Header, Region::Content],
        );
        match self.page {
            Page::Home => {
                self.inspection.expect(&[
                    Region::Operation,
                    Region::Signup,
                    Region::Bulletin,
                    Region::Squadron,
                    Region::Contracts,
                ]);
                let (count, _) = self.signup();
                let valid = count <= self.operation.capacity
                    && self.operation.signed_up.checked_add(u8::from(self.joined)) == Some(count);
                self.inspection.check(
                    "Local signup and capacity",
                    valid
                        .then_some(())
                        .ok_or("Signup count inconsistent with membership or capacity"),
                );
            }
            Page::Operations if width >= 1920. => {
                self.inspection.expect(&[Region::OperationsFrame])
            }
            Page::Operations => self.inspection.expect(&[Region::Schedule, Region::Sidebar]),
            _ => {}
        }
        if width < reflow::MOBILE_WIDTH {
            self.inspection.expect(&[Region::MobileMenu]);
            let body = self.render_horizon(window, cx);
            return self.mobile_layout(width, body, cx).into_any_element();
        }
        self.mobile_menu = None;
        div()
            .id("horizon-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                self.inspection
                    .region(Region::Content, self.render_horizon(window, cx)),
            )
            .into_any_element()
    }
}

impl Portal {
    fn toggle_menu(&mut self, menu: MobileMenu, cx: &mut Context<Self>) {
        self.mobile_menu = (self.mobile_menu != Some(menu)).then_some(menu);
        cx.notify();
    }

    fn mobile_layout(&self, width: f32, body: Div, cx: &mut Context<Self>) -> Div {
        let tools = self.mobile_menu == Some(MobileMenu::Tools);
        let navigation = self.mobile_menu == Some(MobileMenu::Navigation);
        let logo = control(
            div()
                .relative()
                .w(px(56.))
                .h(px(56.))
                .flex_none()
                .rounded(px(16.))
                .bg(rgb(0x111e26))
                .border_1()
                .border_color(rgb(EDGE))
                .flex()
                .items_center()
                .justify_center(),
            "operations-tools",
            if tools { "Close tools" } else { "Open tools" },
            cx.listener(|portal, _, _, cx| portal.toggle_menu(MobileMenu::Tools, cx)),
        )
        .child(reflow::rail_logo())
        .child(
            div()
                .absolute()
                .top(px(0.))
                .left(px(15.))
                .w(px(24.))
                .h(px(2.))
                .bg(rgb(CYAN)),
        );
        let hamburger = control(
            flow()
                .size(px(44.))
                .flex_none()
                .rounded_lg()
                .items_center()
                .justify_center()
                .gap_1()
                .border_1()
                .border_color(rgb(if navigation { CYAN } else { EDGE }))
                .bg(rgb(CARD)),
            "operations-navigation",
            if navigation {
                "Close navigation"
            } else {
                "Open navigation"
            },
            cx.listener(|portal, _, _, cx| portal.toggle_menu(MobileMenu::Navigation, cx)),
        )
        .children((0..3).map(|_| div().w(px(20.)).h(px(2.)).rounded_full().bg(rgb(INK))));

        flow()
            .relative()
            .size_full()
            .bg(rgb(NIGHT))
            .font_family(ROOT)
            .on_action(cx.listener(|portal, _: &super::ClosePresentation, _, cx| {
                portal.mobile_menu = None;
                cx.notify();
            }))
            .child(
                self.inspection.region(
                    Region::Header,
                    reflow::mobile_header(
                        width,
                        logo,
                        self.inspection
                            .control(Region::MobileMenu, Some(true), hamburger),
                    ),
                ),
            )
            .child(
                div()
                    .id("horizon-scroll")
                    .min_h(px(0.))
                    .flex_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(self.inspection.region(Region::Content, body)),
            )
            .when_some(self.mobile_menu, |el, menu| {
                let dismiss = div()
                    .id("operations-menu-dismiss")
                    .absolute()
                    .inset_0()
                    .top(px(reflow::HEADER_HEIGHT))
                    .bg(rgba(0x030c1455))
                    .occlude()
                    .on_click(cx.listener(move |portal, _, _, cx| portal.toggle_menu(menu, cx)));
                let overlay = match menu {
                    MobileMenu::Tools => {
                        let operations = self.page == Page::Operations;
                        let rail = if operations {
                            reflow::rail()
                        } else if self.page == Page::Home {
                            welcome::rail(cx)
                        } else {
                            toolbar(cx)
                        };
                        div()
                            .id("operations-tools-overlay")
                            .absolute()
                            .left(px(14.))
                            .top(px(reflow::LOGO_TOP))
                            .bottom(px(0.))
                            .w(px(56.))
                            .max_h(px(403.))
                            .overflow_y_scroll()
                            .occlude()
                            .child(div().relative().child(rail).child(control(
                                div().absolute().inset_0().h(px(if operations {
                                    56.
                                } else {
                                    40.
                                })),
                                "operations-tools-close",
                                "Close tools",
                                cx.listener(|portal, _, _, cx| {
                                    portal.toggle_menu(MobileMenu::Tools, cx)
                                }),
                            )))
                            .into_any_element()
                    }
                    MobileMenu::Navigation => div()
                        .id("operations-nav-overlay")
                        .absolute()
                        .right(px(14.))
                        .top(px(reflow::HEADER_HEIGHT))
                        .bottom(px(0.))
                        .max_h(px(326.))
                        .w(px(224.))
                        .overflow_y_scroll()
                        .occlude()
                        .rounded_lg()
                        .bg(rgb(0x111e26))
                        .border_1()
                        .border_color(rgb(EDGE))
                        .child(flow().p_2().gap_1().children(Page::NAV.map(|page| {
                            let active = page == self.page;
                            control(
                                div()
                                    .h(px(40.))
                                    .px_3()
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .when(active, |el| {
                                        el.bg(rgba(0x67e8f91a)).border_l_2().border_color(rgb(CYAN))
                                    }),
                                ElementId::Name(format!("operations-nav-{}", page.label()).into()),
                                page.label(),
                                navigate(page, cx),
                            )
                            .child(text(
                                page.label(),
                                17.,
                                if active { CYAN } else { INK },
                            ))
                        })))
                        .into_any_element(),
                };
                el.child(dismiss).child(overlay)
            })
    }

    pub(super) fn render_horizon(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width);
        if self.page == Page::Operations {
            let detail = self
                .detail
                .map(|detail| detail_card(detail, &self.operation, cx));
            return flow()
                .w_full()
                .bg(rgb(NIGHT))
                .font_family(ROOT)
                .child(welcome::operations(width, detail, &self.inspection, cx));
        }
        if self.page == Page::Home {
            return self.welcome(width, cx);
        }
        let cols = columns(width);
        let rail = width >= reflow::MOBILE_WIDTH;
        let (left, right) = reflow::gutters(width.min(1920.));
        let available = width.min(1920.) - left - right;
        let state = self;
        let heading = row()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(
                row()
                    .flex_wrap()
                    .gap_3()
                    .child(div().w(px(4.)).h(px(20.)).bg(rgb(CYAN)))
                    .child(title(
                        state.page.label(),
                        if width < 420. { 22. } else { 28. },
                    )),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .child(icon_link(
                        "horizon-welcome-ops",
                        "OPERATIONS",
                        Icon::Calendar,
                        Page::Operations,
                        true,
                        cx,
                    ))
                    .child(
                        icon_link(
                            "horizon-welcome-member",
                            "MY DOSSIER",
                            Icon::User,
                            Page::Members,
                            true,
                            cx,
                        )
                        .bg(rgb(0x344250)),
                    ),
            );
        let content = match state.page {
            Page::Home | Page::Operations => unreachable!("Penpot pages have their own layouts"),
            Page::Squadrons => flow().max_w(px(530.)).child(squadron(cx)),
            Page::Members => panel(CYAN).max_w(px(600.)).p_5().child(
                flow()
                    .child(telemetry("FLIGHT DOSSIER · APFN-7912", CYAN))
                    .child(title("IRON_WOLVE", 34.))
                    .child(text("Member · Horizon Interstellar · Stanton", 18., MUTED))
                    .child(text(
                        format!(
                            "Upcoming signup: {}",
                            if state.joined {
                                state.operation.title.as_str()
                            } else {
                                "None"
                            }
                        ),
                        18.,
                        INK,
                    )),
            ),
            Page::Contracts => contracts(cx),
            Page::Databank => flow().child(bulletin(cols > 1, cx)),
            Page::Apps => panel(CYAN).p_5().child(
                flow()
                    .child(telemetry("PORTAL.OS · APP DIRECTORY", CYAN))
                    .child(row().flex_wrap().gap_3().children(
                        Page::NAV[..6].iter().copied().enumerate().map(|(i, page)| {
                            link(
                                key(format!("horizon-directory-{i}")),
                                page.label(),
                                page,
                                false,
                                cx,
                            )
                        }),
                    )),
            ),
        };
        div()
            .relative()
            .w_full()
            .min_w(px(0.))
            .min_h_full()
            .bg(rgb(NIGHT))
            .font_family(ROOT)
            .text_color(rgb(INK))
            .text_size(px(17.))
            .line_height(px(21.))
            .child(reflow::backdrop())
            .child(div().absolute().inset_0().child(grid_background()))
            .child(
                div()
                    .relative()
                    .max_w(px(1920.))
                    .mx_auto()
                    .w_full()
                    .pl(px(left))
                    .pr(px(right))
                    .pb_6()
                    .when(rail, |el| {
                        el.child(
                            self.inspection.region(
                                Region::Header,
                                welcome::masthead(state.page, available, cx),
                            ),
                        )
                    })
                    .child(
                        flow()
                            .min_w(px(0.))
                            .pt(px(if rail { 24. } else { 16. }))
                            .gap_6()
                            .child(heading)
                            .when_some(state.detail, |el, detail| {
                                el.child(detail_card(detail, &state.operation, cx))
                            })
                            .child(content),
                    )
                    .child(div().pt_5().child(footer()))
                    .when(rail, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(12.))
                                .top(px(338.5))
                                .child(toolbar(cx)),
                        )
                    }),
            )
    }

    fn horizon_home(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let layout = welcome::Layout::new(width);
        let squad = welcome::squad(layout.squad, cx);
        let contracts = welcome::priority(layout.contracts, cx);
        let ops = flow()
            .w(px(layout.main))
            .min_w(px(0.))
            .gap_6()
            .child(
                self.inspection
                    .region(Region::Operation, self.horizon_operation(cx)),
            )
            .child(
                self.inspection
                    .region(Region::Bulletin, welcome::news(layout.main, cx)),
            );
        div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(GRID_GAP))
            .child(ops)
            .child(self.inspection.region(Region::Squadron, squad))
            .child(self.inspection.region(Region::Contracts, contracts))
    }

    fn horizon_operation(&self, cx: &mut Context<Self>) -> Div {
        let (count, action) = self.signup();
        let card = welcome::operation_card();
        let fields = card.parts()[2].parts();
        flow()
            .gap_2()
            .child(section(
                "YOUR NEXT OP",
                "ALL OPS",
                "horizon-all-ops",
                Page::Operations,
                cx,
            ))
            .child(
                card.panel()
                    .overflow_hidden()
                    .child(card.parts()[0].artwork(12.))
                    .child(card.parts()[1].artwork(12.))
                    .child(
                        flow()
                            .relative()
                            .min_h(px(card.height()))
                            .p_6()
                            .justify_between()
                            .child(
                                flow()
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .child(fields[0].parts()[0].piece())
                                            .child(if self.joined {
                                                text("Joined", 14., MINT)
                                            } else {
                                                fields[0].parts()[1].piece()
                                            }),
                                    )
                                    .child(fields[1].caption().mt_2())
                                    .child(
                                        title(self.operation.title.clone(), 30.)
                                            .text_color(rgb(0xffffff)),
                                    )
                                    .child(text(self.operation.schedule.clone(), 14., INK)),
                            )
                            .child(
                                flow()
                                    .mt_5()
                                    .gap_3()
                                    .child(
                                        row()
                                            .items_end()
                                            .flex_wrap()
                                            .gap_8()
                                            .child(
                                                flow().child(telemetry("T-MINUS", INK)).child(
                                                    title(self.operation.countdown.clone(), 36.)
                                                        .text_color(rgb(0xffffff)),
                                                ),
                                            )
                                            .child(flow().child(telemetry("LEADER", INK)).child(
                                                text(self.operation.leader.clone(), 18., INK),
                                            ))
                                            .child(
                                                flow()
                                                    .w(px(208.))
                                                    .max_w_full()
                                                    .child(
                                                        row()
                                                            .justify_between()
                                                            .child(text(
                                                                format!(
                                                                    "{count} / {}",
                                                                    self.operation.capacity
                                                                ),
                                                                13.,
                                                                INK,
                                                            ))
                                                            .child(text(
                                                                format!(
                                                                    "{}%",
                                                                    u16::from(count) * 100
                                                                        / u16::from(
                                                                            self.operation
                                                                                .capacity
                                                                                .max(1)
                                                                        )
                                                                ),
                                                                13.,
                                                                INK,
                                                            )),
                                                    )
                                                    .child(segments(
                                                        count.min(self.operation.capacity),
                                                        self.operation.capacity.max(1),
                                                        INK,
                                                    )),
                                            ),
                                    )
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .gap_2()
                                            .child(
                                                self.inspection.control(
                                                    Region::Signup,
                                                    Some(true),
                                                    control(
                                                        fields[5].parts()[0]
                                                            .panel()
                                                            .w(px(78.))
                                                            .h(px(34.))
                                                            .items_center()
                                                            .justify_center(),
                                                        "horizon-signup",
                                                        action,
                                                        cx.listener(|portal, _, _, cx| {
                                                            portal.joined = !portal.joined;
                                                            cx.notify();
                                                        }),
                                                    )
                                                    .child(
                                                        text(action, 16., NIGHT)
                                                            .font_weight(FontWeight::SEMIBOLD),
                                                    ),
                                                ),
                                            )
                                            .child(detail_control(
                                                fields[5].parts()[1].piece(),
                                                "horizon-operation-detail",
                                                "DETAILS",
                                                Detail::Operation,
                                                cx,
                                            )),
                                    ),
                            ),
                    ),
            )
    }
}

fn toolbar(cx: &mut Context<Portal>) -> Div {
    div()
        .relative()
        .rounded_xl()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(0x111e26))
        .p_1()
        .flex_none()
        .w(px(56.))
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(15.))
                .w(px(24.))
                .h(px(2.))
                .bg(rgb(CYAN)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .max_w_full()
                .flex_col()
                .gap_3()
                .py_2()
                .child(reflow::rail_logo())
                .child(
                    icon_details("horizon-comms", "Comms", Icon::Mic, Detail::Comms, cx)
                        .size(px(40.))
                        .rounded_full()
                        .bg(rgb(0x366987)),
                )
                .child(Icon::Signal.render(CYAN))
                .child(
                    flow()
                        .items_center()
                        .py_1()
                        .child(Icon::User.render(INK))
                        .child(telemetry("40", INK)),
                )
                .child(
                    icon_link(
                        "horizon-tools-directory",
                        "App directory",
                        Icon::Search,
                        Page::Apps,
                        false,
                        cx,
                    )
                    .px_2()
                    .rounded_sm(),
                )
                .child(
                    icon_link(
                        "horizon-tools-calendar",
                        "Operations",
                        Icon::Calendar,
                        Page::Operations,
                        false,
                        cx,
                    )
                    .px_2()
                    .rounded_sm(),
                )
                .child(icon_details(
                    "horizon-settings",
                    "Settings",
                    Icon::Settings,
                    Detail::Settings,
                    cx,
                ))
                .child(
                    icon_details("horizon-beacon", "Beacon", Icon::Signal, Detail::Beacon, cx)
                        .bg(rgb(0x302536))
                        .border_color(rgb(0x624455)),
                ),
        )
}

fn bulletin(wide: bool, cx: &mut Context<Portal>) -> Div {
    let pinned = panel(ROSE)
        .p_4()
        .flex_1()
        .flex_grow(1.2)
        .min_w(px(0.))
        .child(
            flow()
                .h_full()
                .gap_2()
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            telemetry("PINNED · URGENT", 0xffffff)
                                .bg(rgb(0xe34567))
                                .px_2(),
                        )
                        .child(telemetry("2H AGO", MUTED)),
                )
                .child(title(BULLETIN, 25.))
                .child(text(BULLETIN_BODY, 13., MUTED))
                .child(
                    row()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .mt_auto()
                        .child(telemetry("— COMMAND · SALOON", MUTED))
                        .child(details(
                            "horizon-read-bulletin",
                            "READ MORE",
                            Detail::Notice,
                            cx,
                        )),
                ),
        );
    let rest = flow()
        .flex_1()
        .min_w(px(0.))
        .gap_2()
        .child(notice(
            "NOTICE",
            "1D AGO",
            "Winter fleet muster – sign up by Friday",
            "Fleet Office · PedroBluntoker",
            AMBER,
        ))
        .child(notice(
            "INFO",
            "3D AGO",
            "New member orientation every Wednesday",
            "Recruitment · Cpt_Shaggy",
            CYAN,
        ));
    flow()
        .gap_2()
        .child(section(
            "HORIZON BULLETIN",
            "ALL ANNOUNCEMENTS",
            "horizon-all-bulletin",
            Page::Databank,
            cx,
        ))
        .child(
            div()
                .flex()
                .gap_3()
                .bg(rgb(TRAY))
                .rounded_xl()
                .p_3()
                .when(!wide, |el| el.flex_col())
                .child(pinned)
                .child(rest),
        )
}

fn notice(kind: &str, age: &str, heading: &str, author: &str, color: u32) -> Div {
    panel(color).p_3().child(
        row()
            .gap_2()
            .child(
                div()
                    .flex_none()
                    .size(px(39.))
                    .border_1()
                    .border_color(rgba((color << 8) | 0xb0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        if kind == "NOTICE" {
                            Icon::Signal
                        } else {
                            Icon::User
                        }
                        .render(color),
                    ),
            )
            .child(
                flow()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_1()
                    .child(
                        row()
                            .justify_between()
                            .child(telemetry(kind.to_owned(), color))
                            .child(telemetry(age.to_owned(), MUTED)),
                    )
                    .child(title(heading.to_owned(), 16.))
                    .child(telemetry(author.to_owned(), MUTED)),
            ),
    )
}

fn squadron(cx: &mut Context<Portal>) -> Div {
    flow()
        .gap_2()
        .child(section(
            "SQUAD SPOTLIGHT",
            "ALL SQUADS",
            "horizon-all-squads",
            Page::Squadrons,
            cx,
        ))
        .child(
            panel(CYAN)
                .rounded_xl()
                .flex_1()
                .overflow_hidden()
                .child(
                    div()
                        .relative()
                        .h(px(SQUAD_BANNER_HEIGHT))
                        .overflow_hidden()
                        .child(
                            image!("squad.jpg", Jpeg)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(gradient(180., 0x101e2b10, 0x162937ee)),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .justify_end()
                                .items_center()
                                .flex_col()
                                .child(
                                    image!("crest.png", Png)
                                        .w(px(94.))
                                        .h(px(83.))
                                        .object_fit(ObjectFit::Contain),
                                ),
                        ),
                )
                .child(
                    flow()
                        .p_4()
                        .flex_1()
                        .items_center()
                        .text_center()
                        .gap_2()
                        .child(title(SQUAD, 26.))
                        .child(text("Defence · Any play style", 13., MUTED))
                        .child(
                            telemetry("RECRUITING", CYAN)
                                .px_2()
                                .border_1()
                                .border_color(rgb(EDGE)),
                        )
                        .child(text("PedroBluntoker · Commander", 13., INK))
                        .child(
                            row()
                                .w_full()
                                .justify_between()
                                .child(text("96 / 200", 13., INK))
                                .child(text("Members", 13., MUTED)),
                        )
                        .child(segments(96, 200, INK))
                        .child(text(SQUAD_DESCRIPTION, 13., INK))
                        .child(
                            row()
                                .justify_center()
                                .w_full()
                                .border_y_1()
                                .border_color(rgb(EDGE))
                                .py_2()
                                .child(title("8", 25.))
                                .child(telemetry("OPEN SLOTS", MUTED)),
                        )
                        .child(
                            details("horizon-view-squad", "VIEW SQUADRON", Detail::Squad, cx)
                                .w_full()
                                .bg(rgb(0x12374a))
                                .border_color(rgb(0x37647a)),
                        )
                        .child(telemetry(":: SQ-6146-AH  DEF", MUTED)),
                ),
        )
}

fn contracts(cx: &mut Context<Portal>) -> Div {
    flow()
        .gap_2()
        .child(section(
            "ORG CONTRACTS · HIGH PRIORITY",
            "ALL CONTRACTS",
            "horizon-all-contracts",
            Page::Contracts,
            cx,
        ))
        .child(
            flow()
                .gap_3()
                .bg(rgb(TRAY))
                .rounded_xl()
                .flex_1()
                .p_3()
                .children(CONTRACTS.iter().enumerate().map(|(index, c)| {
                    detail_control(
                        panel(c.color).px_3().py_2().flex_1(),
                        key(format!("horizon-contract-{index}")),
                        c.title,
                        Detail::Contract(index),
                        cx,
                    )
                    .whitespace_normal()
                    .child(
                        flow()
                            .gap_1()
                            .child(
                                row()
                                    .justify_between()
                                    .flex_wrap()
                                    .gap_1()
                                    .child(telemetry(c.urgency, c.color))
                                    .child(telemetry(
                                        format!("{} · EXPIRES {}", c.code, c.due),
                                        MUTED,
                                    )),
                            )
                            .child(title(c.title, 20.).font_weight(FontWeight::SEMIBOLD))
                            .child(text(c.kind, 14., MUTED))
                            .child(
                                row()
                                    .flex_wrap()
                                    .justify_between()
                                    .child(title(c.reward, 16.))
                                    .child(text(
                                        format!("{} / {} contributors", c.filled, c.capacity),
                                        12.,
                                        MUTED,
                                    )),
                            )
                            .child(segments(c.filled, c.capacity, c.color)),
                    )
                })),
        )
}

fn detail_card(detail: Detail, operation: &Operation, cx: &mut Context<Portal>) -> Div {
    let (heading, body) = match detail {
        Detail::Operation => (operation.title.as_str(), operation.summary.as_str()),
        Detail::Notice => (BULLETIN, BULLETIN_BODY),
        Detail::Squad => (SQUAD, SQUAD_DESCRIPTION),
        Detail::Contract(index) => (CONTRACTS[index].title, CONTRACTS[index].kind),
        Detail::Comms => (
            "COMMS · 40 MEMBERS",
            "The reference shows a voice toolbar. This local mockup does not open a microphone or transmit audio.",
        ),
        Detail::Settings => (
            "PORTAL SETTINGS",
            "Horizon OS is a local Lab recreation. It does not use your journal account, data, or preferences.",
        ),
        Detail::Beacon => (
            "BEACON · SIMULATION",
            "This button previews the status panel. No signal was sent.",
        ),
        Detail::FontLicenses => ("FONT LICENSES", "Barlow Condensed and Share Tech Mono"),
    };
    panel(CYAN)
        .p_4()
        .child(
            row()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(
                    flow()
                        .min_w(px(0.))
                        .gap_2()
                        .child(title(heading.to_owned(), 24.))
                        .child(text(body.to_owned(), 17., MUTED)),
                )
                .child(
                    row()
                        .flex_wrap()
                        .when(detail == Detail::Settings, |el| {
                            el.child(details(
                                "horizon-font-licenses",
                                "FONT LICENSES",
                                Detail::FontLicenses,
                                cx,
                            ))
                        })
                        .child(button(
                            "horizon-close-detail",
                            "CLOSE",
                            false,
                            cx.listener(|board, _, _, cx| {
                                board.detail = None;
                                cx.notify();
                            }),
                        )),
                ),
        )
        .when(detail == Detail::FontLicenses, |el| {
            el.child(text(
                include_str!("../../../../assets/horizon-os/barlowcondensed-OFL.txt"),
                16.,
                INK,
            ))
            .child(text(
                include_str!("../../../../assets/horizon-os/sharetechmono-OFL.txt"),
                16.,
                INK,
            ))
        })
}

fn flow() -> Div {
    div().flex().flex_col()
}

fn row() -> Div {
    div().flex().items_center().gap_2()
}

fn text(value: impl Into<SharedString>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .line_height(px(size + 3.))
        .text_color(rgb(color))
        .child(value.into())
}

fn title(value: impl Into<SharedString>, size: f32) -> Div {
    text(value, size, INK).font_weight(FontWeight::BOLD)
}

fn telemetry(value: impl Into<SharedString>, color: u32) -> Div {
    text(value, 10., color).font_family(MONO)
}

fn panel(accent: u32) -> Div {
    div()
        .rounded_xl()
        .border_1()
        .border_l(px(5.))
        .border_color(rgba((accent << 8) | 0x70))
        .bg(gradient(90., tinted_card(accent), (CARD << 8) | 0xff))
}

fn tinted_card(accent: u32) -> u32 {
    // Bake the export's faint left-edge overlay into one opaque gradient.
    [16, 8, 0].into_iter().fold(0, |rgba, shift| {
        let base = (CARD >> shift) & 255;
        let tint = (accent >> shift) & 255;
        (rgba << 8) | ((base * 86 + tint * 14) / 100)
    }) << 8
        | 0xff
}

fn symbol(side: f32) -> Div {
    // The exported mark has a transparent inset; the reference crops it.
    let inset = side * -0.275;
    div()
        .relative()
        .overflow_hidden()
        .flex_none()
        .size(px(side))
        .child(
            image!("symbol.png", Png)
                .absolute()
                .top(px(inset))
                .left(px(inset))
                .size(px(side * 1.55))
                .object_fit(ObjectFit::Contain),
        )
}

fn rule() -> Div {
    div().h(px(1.)).min_w(px(10.)).flex_1().bg(rgb(EDGE))
}

fn section(
    heading: &'static str,
    all: &'static str,
    id: &'static str,
    page: Page,
    cx: &mut Context<Portal>,
) -> Div {
    row()
        .flex_wrap()
        .gap_1()
        .child(telemetry(format!(":: {heading}"), INK))
        .child(rule())
        .child(
            link(id, all, page, false, cx)
                .font_family(MONO)
                .text_size(px(10.))
                .line_height(px(12.))
                .rounded_none()
                .border_0()
                .p_0()
                .bg(rgba(0))
                .hover(|el| el.text_color(rgb(CYAN)))
                .focus(|el| el.bg(rgb(EDGE))),
        )
}

fn footer() -> Div {
    row()
        .flex_wrap()
        .gap_2()
        .py_1()
        .child(symbol(22.))
        .child(telemetry("USER LOG APFN-7912 / ADDR 0XE18CB4E", CYAN))
        .child(rule())
        .child(telemetry("UPLINK 84%", CYAN))
        .child(rule())
        .child(telemetry("CARRIER |||  /  NODE ST-63.2FN", MUTED))
}

fn key(value: String) -> ElementId {
    ElementId::Name(value.into())
}

fn button(
    id: impl Into<ElementId>,
    value: &'static str,
    accent: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    control(
        div().px_3().py_1().rounded_full().border_1(),
        id,
        value,
        click,
    )
    .text_size(px(13.))
    .line_height(px(16.))
    .text_color(rgb(if accent { NIGHT } else { INK }))
    .font_weight(FontWeight::BOLD)
    .border_color(rgb(if accent { CYAN } else { EDGE }))
    .bg(rgb(if accent { 0x69b6d3 } else { 0x142733 }))
    .child(value)
}

fn control(
    base: Div,
    id: impl Into<ElementId>,
    label: &'static str,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    base.id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .whitespace_nowrap()
        .hover(|style| style.border_color(rgb(CYAN)))
        .focus(|style| style.border_color(rgb(AMBER)).bg(rgb(0x385368)))
        .on_click(click)
}

fn icon_link(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    page: Page,
    show_label: bool,
    cx: &Context<Portal>,
) -> Stateful<Div> {
    control(
        row()
            .border_1()
            .border_color(rgb(EDGE))
            .rounded_full()
            .px_3()
            .py_1(),
        id,
        label,
        navigate(page, cx),
    )
    .child(icon.render(INK))
    .when(show_label, |el| el.child(text(label, 13., INK)))
}

fn icon_details(
    id: &'static str,
    label: &'static str,
    icon: Icon,
    detail: Detail,
    cx: &Context<Portal>,
) -> Stateful<Div> {
    detail_control(
        div()
            .size(px(30.))
            .rounded_sm()
            .border_1()
            .border_color(rgb(EDGE))
            .flex()
            .items_center()
            .justify_center(),
        id,
        label,
        detail,
        cx,
    )
    .child(icon.render(INK))
}

fn navigate(
    page: Page,
    cx: &Context<Portal>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |board, _, _, cx| {
        board.open(page);
        board.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    })
}

fn link(
    id: impl Into<ElementId>,
    label: &'static str,
    page: Page,
    active: bool,
    cx: &mut Context<Portal>,
) -> Stateful<Div> {
    button(id, label, active, navigate(page, cx))
}

fn details(
    id: impl Into<ElementId>,
    label: &'static str,
    detail: Detail,
    cx: &mut Context<Portal>,
) -> Stateful<Div> {
    button(id, label, false, reveal(detail, cx))
}

fn detail_control(
    base: Div,
    id: impl Into<ElementId>,
    label: &'static str,
    detail: Detail,
    cx: &Context<Portal>,
) -> Stateful<Div> {
    control(base, id, label, reveal(detail, cx))
}

fn reveal(
    detail: Detail,
    cx: &Context<Portal>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |board, _, _, cx| {
        board.detail = (board.detail != Some(detail)).then_some(detail);
        board.mobile_menu = None;
        board.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    })
}

fn segments(filled: u8, total: u8, color: u32) -> Div {
    let lit = (usize::from(filled) * 44 + usize::from(total) / 2) / usize::from(total);
    div()
        .flex()
        .w_full()
        .h(px(6.))
        .gap(px(1.))
        .children((0..44).map(|i| {
            div()
                .flex_1()
                .h_full()
                .bg(rgb(if i < lit { color } else { 0x466075 }))
        }))
}

fn gradient(angle: f32, first: u32, last: u32) -> gpui::Background {
    linear_gradient(
        angle,
        linear_color_stop(rgba(first), 0.),
        linear_color_stop(rgba(last), 1.),
    )
}

fn grid_background() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let line = rgba(0x94c8e60a);
            for x in (0..w as usize).step_by(HUD_GRID) {
                window.paint_quad(fill(
                    Bounds::new(
                        bounds.origin + point(px(x as f32), px(0.)),
                        size(px(1.), px(h)),
                    ),
                    line,
                ));
            }
            for y in (0..h as usize).step_by(HUD_GRID) {
                window.paint_quad(fill(
                    Bounds::new(
                        bounds.origin + point(px(0.), px(y as f32)),
                        size(px(w), px(1.)),
                    ),
                    line,
                ));
            }
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_signup_is_retained_when_navigating() {
        let mut portal = Portal::default();
        assert_eq!(portal.signup(), (10, "JOIN"));
        portal.joined = true;
        portal.detail = Some(Detail::Operation);
        portal.open(Page::Members);
        assert!(portal.detail.is_none());
        assert_eq!(portal.signup(), (11, "LEAVE"));
    }
}
