//! Native rendering of the supplied Horizon OS mockup. All state is local to
//! the tab; the sample account, events, and contracts are not journal records.
use crate::Board;
use gpui::{
    App, Bounds, ClickEvent, Context, Div, ElementId, FontWeight, Image, ImageFormat, ObjectFit,
    Role, SharedString, Stateful, Window, canvas, div, fill, img, linear_color_stop,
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
const CARD: u32 = 0x172432;
const TRAY: u32 = 0x182432;
const ROOT: &str = "Barlow Condensed";
const MONO: &str = "Share Tech Mono";
// The screenshot is a denser wide layout than the export's 1440px frame.
const HERO_HEIGHT: f32 = 242.; // 295px in the export
const SQUAD_BANNER_HEIGHT: f32 = 156.; // 190px in the export
const GRID_GAP: f32 = 26.; // 32px in the export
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

#[derive(Default)]
pub(super) struct Portal {
    page: Page,
    detail: Option<Detail>,
    joined: bool,
}

impl Portal {
    fn open(&mut self, page: Page) {
        self.page = page;
        self.detail = None;
    }

    fn signup(&self) -> (u8, &'static str) {
        if self.joined {
            (11, "LEAVE")
        } else {
            (10, "JOIN")
        }
    }
}

const MISSION: &str = "Beginners Guide to NO-HO-HO-VA";
const SQUAD: &str = "Horizon Armed Forces";
const SQUAD_DESCRIPTION: &str = "The defensive backbone of Horizon. Fleet escorts, station defence and rapid-response patrols across Stanton and Nyx.";
const BULLETIN: &str = "Server patch 4.0.2 — ops paused tonight";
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
    Bell,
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
            Self::Bell => glyph!("M5 17h14l-2-3V9A5 5 0 0 0 7 9v5zm5 3h4"),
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

impl Board {
    pub(super) fn render_horizon(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width);
        let cols = columns(width);
        let rail = width >= 840.;
        let wide = cols == 3;
        let gutter = if wide {
            (width * 0.05).min(78.)
        } else if rail {
            60.
        } else {
            14.
        };
        let state = &self.dynamic_lab.horizon;
        let heading = row()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(
                row()
                    .flex_wrap()
                    .gap_3()
                    .child(div().w(px(3.)).h(px(20.)).bg(rgb(CYAN)))
                    .child(title(
                        if state.page == Page::Home {
                            "WELCOME BACK, IRON_WOLVE"
                        } else {
                            state.page.label()
                        },
                        21.,
                    ))
                    .when(state.page == Page::Home, |el| {
                        el.child(telemetry("MEMBER", INK))
                    }),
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
            Page::Home => self.horizon_home(cols, cx),
            Page::Operations => flow().child(self.horizon_operation(cx)),
            Page::Squadrons => flow().max_w(px(530.)).child(squadron(cx)),
            Page::Members => panel(CYAN).max_w(px(600.)).p_5().child(
                flow()
                    .child(telemetry("FLIGHT DOSSIER · APFN-7912", CYAN))
                    .child(title("IRON_WOLVE", 34.))
                    .child(text("Member · Horizon Interstellar · Stanton", 18., MUTED))
                    .child(text(
                        format!(
                            "Upcoming signup: {}",
                            if state.joined { MISSION } else { "None" }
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
            .bg(rgb(NIGHT))
            .font_family(ROOT)
            .text_color(rgb(INK))
            .text_size(px(17.))
            .line_height(px(21.))
            .child(div().absolute().inset_0().child(grid_background()))
            .child(
                div()
                    .relative()
                    .max_w(px(1650.))
                    .mx_auto()
                    .w_full()
                    .px(px(gutter))
                    .pt_2()
                    .pb_6()
                    .child(hud(true))
                    .child(header(state.page, wide, cx))
                    .child(
                        flow()
                            .min_w(px(0.))
                            .pt_5()
                            .gap_4()
                            .child(heading)
                            .when_some(state.detail, |el, detail| el.child(detail_card(detail, cx)))
                            .child(content)
                            .when(!rail, |el| el.child(toolbar(false, cx))),
                    )
                    .child(div().pt_4().child(hud(false)))
                    .when(rail, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(9.))
                                .top(px(217.))
                                .child(toolbar(true, cx)),
                        )
                    }),
            )
    }

    fn horizon_home(&self, cols: usize, cx: &mut Context<Self>) -> Div {
        let ops = flow()
            .flex_1()
            .min_w(px(0.))
            .gap_5()
            .child(self.horizon_operation(cx))
            .child(bulletin(cols > 1, cx));
        if cols == 1 {
            return flow()
                .gap_6()
                .child(ops)
                .child(squadron(cx))
                .child(contracts(cx));
        }
        let squad = squadron(cx);
        if cols == 2 {
            flow()
                .gap_5()
                .child(
                    div()
                        .flex()
                        .gap_5()
                        .child(ops)
                        .child(squad.w(px(230.)).flex_none()),
                )
                .child(contracts(cx))
        } else {
            div()
                .flex()
                .items_stretch()
                .gap(px(GRID_GAP))
                .child(ops.flex_grow(50.))
                .child(squad.flex_1().flex_grow(20.).min_w(px(0.)))
                .child(contracts(cx).flex_1().flex_grow(26.).min_w(px(0.)))
        }
    }

    fn horizon_operation(&self, cx: &mut Context<Self>) -> Div {
        let (count, action) = self.dynamic_lab.horizon.signup();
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
                panel(CYAN)
                    .relative()
                    .rounded_lg()
                    .overflow_hidden()
                    .child(
                        image!("hangar.jpg", Jpeg)
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(gradient(90., 0x102e3caa, 0x17232569)),
                    )
                    .child(
                        flow()
                            .relative()
                            .min_h(px(HERO_HEIGHT))
                            .p_5()
                            .justify_between()
                            .child(
                                flow()
                                    .gap_1()
                                    .child(text(
                                        if count == 11 {
                                            "Joined · local demo"
                                        } else {
                                            "Open for signup"
                                        },
                                        13.,
                                        INK,
                                    ))
                                    .child(telemetry("OPERATION · HORIZON", CYAN))
                                    .child(title(MISSION, 25.))
                                    .child(text(
                                        "Wed 23 Dec · 17:00 · Stanton › Seraphim Station",
                                        13.,
                                        INK,
                                    )),
                            )
                            .child(
                                flow()
                                    .mt_5()
                                    .gap_2()
                                    .child(
                                        row()
                                            .items_end()
                                            .flex_wrap()
                                            .gap_4()
                                            .child(
                                                flow()
                                                    .child(telemetry("T-MINUS", CYAN))
                                                    .child(title("2d 22:14:49", 29.)),
                                            )
                                            .child(
                                                flow()
                                                    .child(telemetry("LEADER", CYAN))
                                                    .child(title("Saloon", 17.)),
                                            )
                                            .child(
                                                flow()
                                                    .w(px(152.))
                                                    .max_w_full()
                                                    .child(
                                                        row()
                                                            .justify_between()
                                                            .child(text(
                                                                format!("{count} / 50"),
                                                                13.,
                                                                INK,
                                                            ))
                                                            .child(text(
                                                                format!("{}%", count * 2),
                                                                13.,
                                                                INK,
                                                            )),
                                                    )
                                                    .child(segments(count, 50, INK)),
                                            ),
                                    )
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .gap_2()
                                            .child(button(
                                                "horizon-signup",
                                                action,
                                                true,
                                                cx.listener(|board, _, _, cx| {
                                                    let portal = &mut board.dynamic_lab.horizon;
                                                    portal.joined = !portal.joined;
                                                    cx.notify();
                                                }),
                                            ))
                                            .child(details(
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

fn header(active: Page, wide: bool, cx: &mut Context<Board>) -> Div {
    row()
        .flex_wrap()
        .justify_between()
        .gap_3()
        .min_h(px(65.))
        .child(
            row()
                .gap_3()
                .child(symbol(48.))
                .child(div().h(px(42.)).w(px(1.)).bg(rgb(EDGE)))
                .child(
                    flow()
                        .gap_1()
                        .child(
                            image!("wordmark.png", Png)
                                .w(px(176.))
                                .h(px(33.))
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(telemetry(
                            "PORTAL.OS  |  mobiGlas link · v4.0.1 · Sec A-12",
                            CYAN,
                        )),
                ),
        )
        .child(
            row()
                .relative()
                .flex_wrap()
                .justify_center()
                .gap_2()
                .px(px(if wide { 38. } else { 0. }))
                .py_2()
                .when(wide, |el| {
                    el.child(div().absolute().inset_0().child(nav_frame()))
                })
                .children(Page::NAV.into_iter().enumerate().map(|(i, page)| {
                    link(
                        key(format!("horizon-nav-{i}")),
                        page.label(),
                        page,
                        page == active,
                        cx,
                    )
                    .when(page != Page::Apps, |el| {
                        el.relative()
                            .rounded_none()
                            .border_0()
                            .bg(rgba(if page == active { 0x84e6ff29 } else { 0 }))
                            .text_color(rgb(INK))
                            .when(page == active, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .bottom(px(-6.))
                                        .left_2()
                                        .right_2()
                                        .h(px(2.))
                                        .bg(rgb(CYAN)),
                                )
                            })
                            .when(page == Page::Contracts && wide, |el| {
                                el.child(
                                    telemetry("NEW", NIGHT)
                                        .absolute()
                                        .top(px(-5.))
                                        .right_0()
                                        .px_1()
                                        .bg(rgb(CYAN)),
                                )
                            })
                    })
                })),
        )
        .child(
            row()
                .gap_2()
                .child(icon_details(
                    "horizon-notices",
                    "Notices",
                    Icon::Bell,
                    Detail::Notice,
                    cx,
                ))
                .child(icon_details(
                    "horizon-header-settings",
                    "Settings",
                    Icon::Settings,
                    Detail::Settings,
                    cx,
                ))
                .child(div().w(px(1.)).h(px(27.)).bg(rgb(EDGE)))
                .child(
                    flow()
                        .items_end()
                        .child(telemetry("SIGNED-IN AS:", MUTED))
                        .child(
                            row()
                                .child(telemetry("MEMBER", CYAN))
                                .child(title("IRON_WOLVE", 16.)),
                        ),
                )
                .child(
                    div()
                        .relative()
                        .size(px(32.))
                        .rounded_sm()
                        .bg(rgb(INK))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::User.render(NIGHT))
                        .child(
                            div()
                                .absolute()
                                .bottom_0()
                                .right_0()
                                .size(px(6.))
                                .rounded_full()
                                .bg(rgb(MINT)),
                        ),
                ),
        )
}

fn toolbar(vertical: bool, cx: &mut Context<Board>) -> Div {
    div()
        .relative()
        .rounded_xl()
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(0x0e1b2a))
        .p_1()
        .flex_none()
        .when(vertical, |el| {
            el.w(px(46.)).child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(13.))
                    .w(px(18.))
                    .h(px(2.))
                    .bg(rgb(CYAN)),
            )
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_1()
                .max_w_full()
                .when(vertical, |el| el.flex_col().gap_2().py_1())
                .child(symbol(30.))
                .child(
                    icon_details("horizon-comms", "Comms", Icon::Mic, Detail::Comms, cx)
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

fn bulletin(wide: bool, cx: &mut Context<Board>) -> Div {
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

fn squadron(cx: &mut Context<Board>) -> Div {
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
                .rounded_lg()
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

fn contracts(cx: &mut Context<Board>) -> Div {
    flow()
        .gap_2()
        .child(section(
            "ORG CONTRACTS · HIGH PRIORITY",
            "ALL CONTRACTS",
            "horizon-all-contracts",
            Page::Contracts,
            cx,
        ))
        .child(flow().gap_2().bg(rgb(TRAY)).flex_1().p_3().children(
            CONTRACTS.iter().enumerate().map(|(index, c)| {
                detail_control(
                    panel(c.color).px_3().py_2().flex_1(),
                    key(format!("horizon-contract-{index}")),
                    c.title,
                    Detail::Contract(index),
                    cx,
                )
                .child(
                    flow()
                        .gap_1()
                        .child(
                            row()
                                .justify_between()
                                .flex_wrap()
                                .gap_1()
                                .child(telemetry(c.urgency, c.color))
                                .child(telemetry(format!("{} · EXPIRES {}", c.code, c.due), MUTED)),
                        )
                        .child(title(c.title, 17.))
                        .child(text(c.kind, 12., MUTED))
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
            }),
        ))
}

fn detail_card(detail: Detail, cx: &mut Context<Board>) -> Div {
    let (heading, body) = match detail {
        Detail::Operation => (
            MISSION,
            "Wed 23 Dec · 17:00 · Seraphim Station · Leader: Saloon",
        ),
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
                        .child(title(heading, 24.))
                        .child(text(body, 17., MUTED)),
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
                                board.dynamic_lab.horizon.detail = None;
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
    text(value, 9., color).font_family(MONO)
}

fn panel(accent: u32) -> Div {
    div()
        .border_1()
        .border_l(px(3.))
        .border_color(rgba((accent << 8) | 0x70))
        .bg(gradient(90., tinted_card(accent), (CARD << 8) | 0xff))
}

fn tinted_card(accent: u32) -> u32 {
    // Bake the export's faint left-edge overlay into one opaque gradient.
    [16, 8, 0].into_iter().fold(0, |rgba, shift| {
        let base = (CARD >> shift) & 255;
        let tint = (accent >> shift) & 255;
        (rgba << 8) | ((base * 94 + tint * 6) / 100)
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
    cx: &mut Context<Board>,
) -> Div {
    row()
        .flex_wrap()
        .gap_1()
        .child(telemetry(format!(":: {heading}"), INK))
        .child(rule())
        .child(
            link(id, all, page, false, cx)
                .font_family(MONO)
                .text_size(px(9.))
                .line_height(px(12.))
                .rounded_none()
                .border_0()
                .p_0()
                .bg(rgba(0))
                .hover(|el| el.text_color(rgb(CYAN)))
                .focus(|el| el.bg(rgb(EDGE))),
        )
}

fn hud(top: bool) -> Div {
    let labels = if top {
        ["SYS.NODE ST-6323-DU", "·   ||||", "UTC 18:45  |  STANTON"]
    } else {
        [
            "USER LOG APFN-7912 / ADDR 0XE18CB4E",
            "UPLINK 84%",
            "CARRIER |||  /  NODE ST-63.2FN",
        ]
    };
    row()
        .flex_wrap()
        .gap_2()
        .py_1()
        .when(!top, |el| el.child(symbol(22.)))
        .child(telemetry(labels[0], CYAN))
        .child(rule())
        .child(telemetry(labels[1], if top { ROSE } else { CYAN }))
        .child(rule())
        .child(telemetry(labels[2], if top { MINT } else { MUTED }))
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
    cx: &Context<Board>,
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
    cx: &Context<Board>,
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
    cx: &Context<Board>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |board, _, _, cx| {
        board.dynamic_lab.horizon.open(page);
        board.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    })
}

fn link(
    id: impl Into<ElementId>,
    label: &'static str,
    page: Page,
    active: bool,
    cx: &mut Context<Board>,
) -> Stateful<Div> {
    button(id, label, active, navigate(page, cx))
}

fn details(
    id: impl Into<ElementId>,
    label: &'static str,
    detail: Detail,
    cx: &mut Context<Board>,
) -> Stateful<Div> {
    button(id, label, false, reveal(detail, cx))
}

fn detail_control(
    base: Div,
    id: impl Into<ElementId>,
    label: &'static str,
    detail: Detail,
    cx: &Context<Board>,
) -> Stateful<Div> {
    control(base, id, label, reveal(detail, cx))
}

fn reveal(
    detail: Detail,
    cx: &Context<Board>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |board, _, _, cx| {
        let state = &mut board.dynamic_lab.horizon;
        state.detail = (state.detail != Some(detail)).then_some(detail);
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

fn nav_frame() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let mut path = gpui::PathBuilder::stroke(px(1.));
            let at = |x, y| bounds.origin + point(px(x), px(y));
            path.move_to(at(0., h - 1.));
            path.line_to(at(26., 0.));
            path.move_to(at(26., h - 1.));
            path.line_to(at(w - 26., h - 1.));
            path.move_to(at(w - 26., 0.));
            path.line_to(at(w, h - 1.));
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(EDGE));
            }
        },
    )
    .size_full()
}

fn grid_background() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            window.paint_quad(fill(bounds, gradient(180., 0x09151eff, 0x0c1c28ff)));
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
