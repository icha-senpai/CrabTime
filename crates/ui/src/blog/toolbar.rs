//! The Studio's writing ribbon. All edits still go through the shared Field.
use super::{
    Editor, Field, Inspector,
    buffer::{BlockEdit, BlockInsert, ColorTarget, Mark},
    colors::ColorPicker,
    field::InsertMatchingBlock,
};
use crate::{
    Journal,
    after_dark::{EDGE, MINT, MUTED, PEACH, PINK, TEXT},
    cards,
};
use crabtime_domain::blog::{BlockKind, ImageSide, RgbColor};
use gpui::{
    Anchor, AnchoredPositionMode, App, Bounds, ClickEvent, Context, Div, Entity, FontWeight,
    PathBuilder, Render, Window, anchored, canvas, deferred, div, point, prelude::*, px, rgb, rgba,
    size,
};
use std::{cell::Cell, rc::Rc};

const SHELL: u32 = 0x21142b;
const WELL: u32 = 0x190f23;
const SEAM: u32 = 0x3f294b;
const ACTIVE: u32 = 0x512647;
const HOVER: u32 = 0x35233e;
const QUIET: u32 = 0xa891aa;
const DISABLED: u32 = 0x856d87;

#[derive(Clone, Copy)]
struct BlockChoice {
    id: &'static str,
    glyph: &'static str,
    title: &'static str,
    hint: &'static str,
}

const BLOCKS: [(BlockKind, BlockChoice); 11] = [
    (
        BlockKind::Paragraph,
        BlockChoice {
            id: "paragraph",
            glyph: "¶",
            title: "Paragraph",
            hint: "Regular body text",
        },
    ),
    (
        BlockKind::Heading,
        BlockChoice {
            id: "heading",
            glyph: "H1",
            title: "Heading 1",
            hint: "A main section · # space",
        },
    ),
    (
        BlockKind::Subheading,
        BlockChoice {
            id: "subheading",
            glyph: "H2",
            title: "Heading 2",
            hint: "A smaller heading · ## space",
        },
    ),
    (
        BlockKind::Heading3,
        BlockChoice {
            id: "heading-3",
            glyph: "H3",
            title: "Heading 3",
            hint: "Section detail · ### space",
        },
    ),
    (
        BlockKind::Heading4,
        BlockChoice {
            id: "heading-4",
            glyph: "H4",
            title: "Heading 4",
            hint: "Nested detail · #### space",
        },
    ),
    (
        BlockKind::Heading5,
        BlockChoice {
            id: "heading-5",
            glyph: "H5",
            title: "Heading 5",
            hint: "Small heading · ##### space",
        },
    ),
    (
        BlockKind::Heading6,
        BlockChoice {
            id: "heading-6",
            glyph: "H6",
            title: "Heading 6",
            hint: "Smallest heading · ###### space",
        },
    ),
    (
        BlockKind::Bullet,
        BlockChoice {
            id: "bullet",
            glyph: "•",
            title: "Bulleted list",
            hint: "An unordered item · - space",
        },
    ),
    (
        BlockKind::Numbered,
        BlockChoice {
            id: "numbered",
            glyph: "1.",
            title: "Numbered list",
            hint: "A step in a list · 1. space",
        },
    ),
    (
        BlockKind::Quote,
        BlockChoice {
            id: "quote",
            glyph: "❝",
            title: "Quote",
            hint: "Set off a quotation · > space",
        },
    ),
    (
        BlockKind::Code,
        BlockChoice {
            id: "code",
            glyph: "<>",
            title: "Code block",
            hint: "Monospace text · ``` space",
        },
    ),
];

const PRESETS: [(BlockInsert, BlockChoice); 2] = [
    (
        BlockInsert::Section,
        BlockChoice {
            id: "section",
            glyph: "H1+",
            title: "New section",
            hint: "A heading with a paragraph ready below",
        },
    ),
    (
        BlockInsert::Callout,
        BlockChoice {
            id: "callout",
            glyph: "!",
            title: "Note callout",
            hint: "A quote block with a bold Note: label",
        },
    ),
];

fn text_style_choices() -> impl Iterator<Item = (BlockKind, BlockChoice)> {
    BLOCKS.into_iter().filter(|(kind, _)| is_text_style(*kind))
}

fn text_style_label(kind: Option<BlockKind>) -> &'static str {
    text_style_choices()
        .find_map(|(block, choice)| (Some(block) == kind).then_some(choice.title))
        .unwrap_or("Text style")
}

fn is_text_style(kind: BlockKind) -> bool {
    kind == BlockKind::Paragraph || kind.heading_level().is_some()
}

fn insertion_choices(query: &str) -> impl Iterator<Item = (BlockInsert, BlockChoice)> + '_ {
    let query = query.trim().to_lowercase();
    BLOCKS
        .into_iter()
        .map(|(kind, choice)| (BlockInsert::Style(kind), choice))
        .chain(PRESETS)
        .filter(move |(_, choice)| {
            let text = format!(
                "{} {} {} {}",
                choice.id, choice.glyph, choice.title, choice.hint
            )
            .to_lowercase();
            query.split_whitespace().all(|word| text.contains(word))
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelKind {
    Styles,
    Insert,
    Blocks,
    Color(ColorTarget),
}

pub(super) enum Ribbon {
    Styles,
    Insert(Entity<Field>),
    Blocks,
    Color(ColorPicker),
}

impl Ribbon {
    fn kind(&self) -> PanelKind {
        match self {
            Self::Styles => PanelKind::Styles,
            Self::Insert(_) => PanelKind::Insert,
            Self::Blocks => PanelKind::Blocks,
            Self::Color(picker) => PanelKind::Color(picker.target()),
        }
    }
}

impl Journal {
    pub(super) fn toggle_ribbon(
        &mut self,
        kind: PanelKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor
            .ribbon
            .as_ref()
            .is_some_and(|panel| panel.kind() == kind)
        {
            self.close_ribbon(window, cx);
            return;
        }
        editor.ribbon = Some(match kind {
            PanelKind::Styles => Ribbon::Styles,
            PanelKind::Blocks => Ribbon::Blocks,
            PanelKind::Insert => {
                let query = cx.new(|cx| Field::input("", "Find a block or preset…", cx));
                cx.observe(&query, |_, _, cx| cx.notify()).detach();
                window.focus(&query.read(cx).focus.clone(), cx);
                Ribbon::Insert(query)
            }
            PanelKind::Color(target) => {
                let picker = ColorPicker::new(target, &editor.body.clone(), cx);
                window.focus(&picker.input().read(cx).focus.clone(), cx);
                Ribbon::Color(picker)
            }
        });
        if !matches!(kind, PanelKind::Insert | PanelKind::Color(_)) {
            window.focus(&editor.body.read(cx).focus.clone(), cx);
        }
        cx.notify();
    }

    pub(super) fn close_ribbon(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(editor) = &mut self.editor
            && editor.ribbon.take().is_some()
        {
            window.focus(&editor.body.read(cx).focus.clone(), cx);
            cx.notify();
            true
        } else {
            false
        }
    }

    fn insert_from_ribbon(
        &mut self,
        choice: BlockInsert,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_ribbon(window, cx);
        self.edit_body(window, cx, |field, w, cx| field.insert_block(choice, w, cx));
    }

    fn style_dropdown(kind: Option<BlockKind>, open: bool, cx: &mut Context<Self>) -> Div {
        let button_bounds = Rc::new(Cell::new(None::<Bounds<gpui::Pixels>>));
        let capture = button_bounds.clone();
        div()
            .relative()
            .on_children_prepainted(move |children, _, _| capture.set(children.first().copied()))
            .child(
                control(
                    "block-style",
                    Face::Dropdown(text_style_label(kind), open),
                    "Paragraph and headings",
                    open,
                    true,
                    cx.listener(|board, _, w, cx| board.toggle_ribbon(PanelKind::Styles, w, cx)),
                )
                .w(px(150.))
                .justify_between()
                .bg(rgb(WELL))
                .border_color(rgb(if open { 0x98527f } else { SEAM })),
            )
            .when(open, |trigger| {
                trigger.child(deferred(
                    anchored()
                        .position_mode(AnchoredPositionMode::Local)
                        .attach(
                            Bounds::new(point(px(0.), px(0.)), size(px(150.), px(31.))),
                            Anchor::BottomLeft,
                        )
                        .offset(point(px(0.), px(6.)))
                        .child(
                            div()
                                .id("text-style-dropdown")
                                .occlude()
                                .w(px(204.))
                                .p_1()
                                .rounded_md()
                                .border_1()
                                .border_color(rgb(EDGE))
                                .bg(rgb(WELL))
                                .flex()
                                .flex_col()
                                .on_mouse_down_out(cx.listener(
                                    move |board, event: &gpui::MouseDownEvent, _, cx| {
                                        if !button_bounds
                                            .get()
                                            .is_some_and(|bounds| bounds.contains(&event.position))
                                            && let Some(editor) = &mut board.editor
                                            && matches!(editor.ribbon, Some(Ribbon::Styles))
                                        {
                                            editor.ribbon = None;
                                            cx.notify();
                                        }
                                    },
                                ))
                                .children(text_style_choices().map(|(style, choice)| {
                                    let active = kind == Some(style);
                                    div()
                                        .id(choice.id)
                                        .tab_index(0)
                                        .cursor_pointer()
                                        .h(px(36.))
                                        .px_2()
                                        .rounded_sm()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .when(active, |el| el.bg(rgb(ACTIVE)))
                                        .hover(|el| el.bg(rgb(HOVER)))
                                        .focus(|el| el.bg(rgb(HOVER)))
                                        .on_click(cx.listener(move |board, _, w, cx| {
                                            board.close_ribbon(w, cx);
                                            board.edit_body(w, cx, |field, _, cx| {
                                                field.set_kind(style, cx)
                                            });
                                        }))
                                        .child(
                                            div()
                                                .w(px(25.))
                                                .text_xs()
                                                .text_color(rgb(PEACH))
                                                .child(choice.glyph),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .text_size(px(style.heading_level().map_or(
                                                    14.,
                                                    |level| {
                                                        [21., 19., 17., 16., 15., 14.][level - 1]
                                                    },
                                                )))
                                                .when(style != BlockKind::Paragraph, |el| {
                                                    el.font_weight(FontWeight::SEMIBOLD)
                                                })
                                                .child(choice.title),
                                        )
                                        .child(
                                            div()
                                                .w(px(13.))
                                                .text_xs()
                                                .text_color(rgb(PINK))
                                                .child(if active { "✓" } else { "" }),
                                        )
                                })),
                        ),
                ))
            })
    }

    pub(super) fn render_editor_tools(
        editor: &Editor,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let body = editor.body.read(cx);
        let kind = body.kind();
        let current_panel = editor.ribbon.as_ref().map(Ribbon::kind);
        let can_undo = body.can_undo();
        let can_redo = body.can_redo();
        let picture = body
            .paragraph_image()
            .map(|image| (image.side, image.width_percent));
        let marking = [
            (Mark::Bold, "bold", "Bold · Ctrl+B"),
            (Mark::Italic, "italic", "Italic · Ctrl+I"),
            (Mark::Underline, "underline", "Underline · Ctrl+U"),
            (Mark::Strike, "strike", "Strikethrough · Ctrl+Shift+S"),
        ]
        .map(|(mark, id, tip)| (mark, id, tip, body.mark_active(mark)));
        let colors = [
            (ColorTarget::Text, "font-color", "Text color"),
            (ColorTarget::Highlight, "highlight", "Highlight color"),
        ]
        .map(|(target, id, tip)| (target, id, tip, body.selection_color(target)));

        let formatting = strip()
            .child(Self::style_dropdown(
                kind,
                current_panel == Some(PanelKind::Styles),
                cx,
            ))
            .child(
                segment().children(
                    BLOCKS
                        .into_iter()
                        .filter(|(style, _)| !is_text_style(*style))
                        .map(|(style, choice)| {
                            let active = kind == Some(style);
                            control(
                                choice.id,
                                Face::Icon(match style {
                                    BlockKind::Bullet => Icon::Bullet,
                                    BlockKind::Numbered => Icon::Numbered,
                                    BlockKind::Quote => Icon::Quote,
                                    _ => Icon::Code,
                                }),
                                choice.title,
                                active,
                                true,
                                cx.listener(move |board, _, w, cx| {
                                    board.close_ribbon(w, cx);
                                    board.edit_body(w, cx, |field, _, cx| {
                                        field.set_kind(
                                            if active { BlockKind::Paragraph } else { style },
                                            cx,
                                        )
                                    });
                                }),
                            )
                        }),
                ),
            )
            .child(control(
                "insert-blocks",
                Face::Labeled(Icon::Plus, "Insert"),
                "Insert a block or preset · Ctrl+/",
                current_panel == Some(PanelKind::Insert),
                true,
                cx.listener(|board, _, w, cx| board.toggle_ribbon(PanelKind::Insert, w, cx)),
            ))
            .child(control(
                "block-actions",
                Face::Labeled(Icon::Blocks, "Blocks"),
                "Move, duplicate or delete the current blocks",
                current_panel == Some(PanelKind::Blocks),
                true,
                cx.listener(|board, _, w, cx| board.toggle_ribbon(PanelKind::Blocks, w, cx)),
            ))
            .child(
                segment().children(marking.into_iter().map(|(mark, id, tip, active)| {
                    control(
                        id,
                        Face::Mark(mark),
                        tip,
                        active,
                        true,
                        cx.listener(move |board, _, w, cx| {
                            board.edit_body(w, cx, |field, _, cx| field.toggle(mark, cx));
                        }),
                    )
                })),
            )
            .child(
                segment().children(colors.into_iter().map(|(target, id, tip, color)| {
                    control(
                        id,
                        Face::Color(target, color),
                        tip,
                        current_panel == Some(PanelKind::Color(target)),
                        true,
                        cx.listener(move |board, _, window, cx| {
                            board.toggle_ribbon(PanelKind::Color(target), window, cx)
                        }),
                    )
                })),
            )
            .child(segment().child(control(
                "clear-format",
                Face::Text("Clear"),
                "Clear formatting",
                false,
                true,
                cx.listener(|board, _, w, cx| {
                    board.edit_body(w, cx, |field, _, cx| field.clear_formatting(cx))
                }),
            )))
            .child(
                segment().children(
                    [
                        ("undo", Icon::Undo, "Undo · Ctrl+Z", false, can_undo),
                        ("redo", Icon::Redo, "Redo · Ctrl+Shift+Z", true, can_redo),
                    ]
                    .into_iter()
                    .map(|(id, icon, title, redo, enabled)| {
                        control(
                            id,
                            Face::Icon(icon),
                            title,
                            false,
                            enabled,
                            cx.listener(move |board, _, w, cx| {
                                board.edit_body(w, cx, |field, w, cx| field.restore(redo, w, cx));
                            }),
                        )
                    }),
                ),
            );

        let ribbon = editor
            .ribbon
            .as_ref()
            .filter(|panel| !matches!(panel, Ribbon::Styles))
            .map(|panel| Self::render_ribbon_panel(editor, panel, window, cx));

        let actions = strip()
            .child(
                strip()
                    .gap_1()
                    .child(control(
                        "find-draft",
                        Face::Labeled(Icon::Find, "Find & replace"),
                        "Find & replace · Ctrl+F",
                        editor.find.is_some(),
                        true,
                        cx.listener(|b, _, w, cx| b.focus_find(w, cx)),
                    ))
                    .child(control(
                        "draft-outline-toggle",
                        Face::Labeled(Icon::Outline, "Outline"),
                        "Jump to a heading",
                        editor.outline,
                        true,
                        cx.listener(|b, _, _, cx| {
                            if let Some(editor) = &mut b.editor {
                                editor.outline = !editor.outline;
                                cx.notify();
                            }
                        }),
                    ))
                    .when(kind.is_some_and(BlockKind::is_list), |el| {
                        el.child(
                            segment().children(
                                [
                                    ("outdent-list", Icon::Outdent, "Outdent list", false),
                                    ("indent-list", Icon::Indent, "Indent list", true),
                                ]
                                .into_iter()
                                .map(
                                    |(id, icon, title, deeper)| {
                                        control(
                                            id,
                                            Face::Icon(icon),
                                            title,
                                            false,
                                            true,
                                            cx.listener(move |b, _, w, cx| {
                                                b.edit_body(w, cx, |field, _, cx| {
                                                    field.indent(deeper, cx)
                                                });
                                            }),
                                        )
                                    },
                                ),
                            ),
                        )
                    }),
            )
            .child(
                strip()
                    .gap_1()
                    .child(control(
                        "set-link",
                        Face::Labeled(Icon::Link, "Link"),
                        "Add or edit HTTPS link",
                        matches!(editor.inspector, Some(Inspector::Link { .. })),
                        true,
                        cx.listener(|b, _, w, cx| b.open_inspector(true, w, cx)),
                    ))
                    .child(control(
                        "insert-picture",
                        Face::Labeled(
                            Icon::Image,
                            if picture.is_some() {
                                "Replace image"
                            } else {
                                "Add image"
                            },
                        ),
                        "Choose a local image",
                        false,
                        true,
                        cx.listener(|b, _, w, cx| b.choose_picture(w, cx)),
                    )),
            );

        div()
            .id("editor-tools")
            .rounded_lg()
            .border_1()
            .border_color(rgb(SEAM))
            .bg(rgb(SHELL))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .px_3()
                    .pt_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(3.)).h(px(11.)).rounded_sm().bg(rgb(PINK)))
                            .child(caption("EDITOR TOOLS")),
                    )
                    .child(div().text_xs().text_color(rgb(QUIET)).child("RICH TEXT")),
            )
            .child(formatting.px_3().pt_2().pb_2())
            .children(ribbon)
            .child(
                actions
                    .justify_between()
                    .px_3()
                    .py_1()
                    .border_t_1()
                    .border_color(rgb(SEAM)),
            )
            .when_some(picture, |el, (side, width)| {
                el.child(Self::render_image_tools(editor, side, width, cx))
            })
    }

    fn render_ribbon_panel(
        editor: &Editor,
        ribbon: &Ribbon,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let width = f32::from(window.viewport_size().width);
        let title = match ribbon {
            Ribbon::Styles => return div(),
            Ribbon::Insert(_) => "INSERT A BLOCK",
            Ribbon::Blocks => "BLOCK ACTIONS",
            Ribbon::Color(picker) => return Self::render_color_picker(picker, cx),
        };
        let panel = div()
            .p_3()
            .bg(rgb(WELL))
            .border_t_1()
            .border_color(rgb(SEAM))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                strip()
                    .justify_between()
                    .child(caption(title))
                    .child(control(
                        "close-ribbon",
                        Face::Text("Close"),
                        "Close the panel · Esc",
                        false,
                        true,
                        cx.listener(|board, _, w, cx| {
                            board.close_ribbon(w, cx);
                        }),
                    )),
            );
        match ribbon {
            Ribbon::Styles | Ribbon::Color(_) => {
                unreachable!("These panels are rendered separately")
            }
            Ribbon::Insert(query) => {
                let matches = insertion_choices(&query.read(cx).text()).collect::<Vec<_>>();
                panel
                    .child(div().text_xs().text_color(rgb(MUTED))
                        .child("Insert below your selection, or fill an empty block. Enter inserts the first match."))
                    .child(div().key_context("CrabTimeInsertSearch").child(query.clone())
                        .on_action(cx.listener(|board, _: &InsertMatchingBlock, w, cx| {
                            let choice = board.editor.as_ref().and_then(|editor| match &editor.ribbon {
                                Some(Ribbon::Insert(query)) => insertion_choices(&query.read(cx).text())
                                    .next().map(|(choice, _)| choice),
                                _ => None,
                            });
                            if let Some(choice) = choice { board.insert_from_ribbon(choice, w, cx); }
                        })))
                    .when(matches.is_empty(), |el| el.child(div().text_sm().text_color(rgb(MUTED))
                        .child("No blocks match that search.")))
                    .child(palette_grid(width, matches.into_iter().map(|(insert, choice)| {
                        block_card(choice, false, cx.listener(move |board, _, w, cx| {
                            board.insert_from_ribbon(insert, w, cx);
                        }))
                    })))
            }
            Ribbon::Blocks => {
                let (count, can_up, can_down) = editor.body.read(cx).block_summary();
                panel
                    .child(div().text_xs().text_color(rgb(MUTED)).child(if count == 1 {
                        "One block selected. Actions include its formatting and image.".to_owned()
                    } else {
                        format!("{count} blocks selected. Actions apply to all of them.")
                    }))
                    .child(
                        strip().children(
                            [
                                (
                                    BlockEdit::MoveUp,
                                    "move-block-up",
                                    Icon::ArrowUp,
                                    "Move up",
                                    can_up,
                                ),
                                (
                                    BlockEdit::MoveDown,
                                    "move-block-down",
                                    Icon::ArrowDown,
                                    "Move down",
                                    can_down,
                                ),
                                (
                                    BlockEdit::Duplicate,
                                    "duplicate-blocks",
                                    Icon::Duplicate,
                                    "Duplicate",
                                    true,
                                ),
                                (
                                    BlockEdit::Delete,
                                    "delete-blocks",
                                    Icon::Trash,
                                    "Delete blocks",
                                    true,
                                ),
                            ]
                            .into_iter()
                            .map(|(edit, id, icon, label, enabled)| {
                                control(
                                    id,
                                    Face::Labeled(icon, label),
                                    label,
                                    false,
                                    enabled,
                                    cx.listener(move |board, _, w, cx| {
                                        board.edit_body(w, cx, |field, w, cx| {
                                            field.edit_blocks(edit, w, cx)
                                        });
                                    }),
                                )
                            }),
                        ),
                    )
            }
        }
    }

    fn render_image_tools(
        editor: &Editor,
        side: ImageSide,
        width: u8,
        cx: &mut Context<Self>,
    ) -> Div {
        strip()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(rgb(SEAM))
            .bg(rgb(WELL))
            .rounded_b_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .mr_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .size(px(31.))
                            .bg(rgb(ACTIVE))
                            .child(vector(Icon::Image, PINK)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Image layout"),
                            )
                            .child(div().text_xs().text_color(rgb(QUIET)).child(
                                if matches!(side, ImageSide::Free(_)) {
                                    "Custom placement"
                                } else {
                                    "Drag for custom placement"
                                },
                            )),
                    ),
            )
            .child(
                segment().children(
                    [
                        (
                            ImageSide::Left,
                            "picture-left",
                            "Left",
                            "Place image on the left",
                            Icon::FloatLeft,
                        ),
                        (
                            ImageSide::Center,
                            "picture-center",
                            "Center",
                            "Center the image",
                            Icon::FloatCenter,
                        ),
                        (
                            ImageSide::Right,
                            "picture-right",
                            "Right",
                            "Place image on the right",
                            Icon::FloatRight,
                        ),
                    ]
                    .into_iter()
                    .map(|(next, id, text, tooltip, icon)| {
                        control(
                            id,
                            Face::Labeled(icon, text),
                            tooltip,
                            next == side,
                            true,
                            cx.listener(move |b, _, w, cx| {
                                b.change_image(w, cx, |mut image| {
                                    image.side = next;
                                    Some(image)
                                })
                            }),
                        )
                    }),
                ),
            )
            .child(
                segment()
                    .child(control(
                        "picture-smaller",
                        Face::Icon(Icon::Minus),
                        "Shrink image by 5 percentage points",
                        false,
                        width > 15,
                        cx.listener(|b, _, w, cx| {
                            b.change_image(w, cx, |mut image| {
                                image.width_percent = image.width_percent.saturating_sub(5).max(15);
                                Some(image)
                            })
                        }),
                    ))
                    .child(
                        div()
                            .w(px(43.))
                            .text_sm()
                            .text_center()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(PEACH))
                            .child(format!("{width}%")),
                    )
                    .child(control(
                        "picture-larger",
                        Face::Icon(Icon::Plus),
                        "Grow image by 5 percentage points",
                        false,
                        width < 65,
                        cx.listener(|b, _, w, cx| {
                            b.change_image(w, cx, |mut image| {
                                image.width_percent = (image.width_percent + 5).min(65);
                                Some(image)
                            })
                        }),
                    )),
            )
            .child(
                strip()
                    .gap_1()
                    .child(control(
                        "picture-alt",
                        Face::Text("Alt text"),
                        "Edit image description",
                        matches!(editor.inspector, Some(Inspector::Alt { .. })),
                        true,
                        cx.listener(|b, _, w, cx| b.open_inspector(false, w, cx)),
                    ))
                    .child(control(
                        "picture-remove",
                        Face::Icon(Icon::Trash),
                        "Remove image from this paragraph",
                        false,
                        true,
                        cx.listener(|b, _, w, cx| b.change_image(w, cx, |_| None)),
                    )),
            )
    }
}

fn caption(text: &'static str) -> Div {
    div()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(MUTED))
        .child(text)
}

fn strip() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}

fn segment() -> Div {
    div()
        .flex()
        .items_center()
        .gap_px()
        .p(px(2.))
        .rounded_md()
        .bg(rgb(WELL))
        .border_1()
        .border_color(rgb(SEAM))
}

fn block_card(
    choice: BlockChoice,
    active: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div().flex_1().min_w(px(0.)).child(
        div()
            .id(choice.id)
            .h_full()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(if active { 0x98527f } else { SEAM }))
            .bg(rgb(if active { ACTIVE } else { SHELL }))
            .flex()
            .items_center()
            .gap_3()
            .cursor_pointer()
            .tab_index(0)
            .focus(|el| el.border_color(rgb(MINT)))
            .hover(|el| el.bg(rgb(HOVER)))
            .on_click(click)
            .child(
                div()
                    .w(px(38.))
                    .h(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .bg(rgb(WELL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if active { PINK } else { PEACH }))
                    .child(choice.glyph),
            )
            .child(
                div()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(choice.title),
                    )
                    .child(div().text_xs().text_color(rgb(MUTED)).child(choice.hint)),
            ),
    )
}

fn palette_grid(width: f32, choices: impl IntoIterator<Item = Div>) -> impl IntoElement {
    div()
        .id("style-gallery")
        .max_h(px(235.))
        .overflow_y_scroll()
        .child(cards::grid(width, choices))
}

enum Face {
    Text(&'static str),
    Dropdown(&'static str, bool),
    Labeled(Icon, &'static str),
    Icon(Icon),
    Mark(Mark),
    Color(ColorTarget, Option<RgbColor>),
}

fn control(
    id: &'static str,
    face: Face,
    tip: &'static str,
    active: bool,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    let foreground = if !enabled {
        DISABLED
    } else if active {
        PINK
    } else {
        TEXT
    };
    let content = match face {
        Face::Text(text) => div().child(text).into_any_element(),
        Face::Dropdown(text, open) => div()
            .w_full()
            .flex()
            .justify_between()
            .items_center()
            .gap_2()
            .child(text)
            .child(vector(
                if open {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                foreground,
            ))
            .into_any_element(),
        Face::Labeled(icon, text) => div()
            .flex()
            .items_center()
            .gap_2()
            .child(vector(icon, foreground))
            .child(text)
            .into_any_element(),
        Face::Icon(icon) => vector(icon, foreground).into_any_element(),
        Face::Color(target, chosen) => div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(1.))
            .child(match target {
                ColorTarget::Text => div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(16.))
                    .child("A")
                    .into_any_element(),
                ColorTarget::Highlight => vector(Icon::Marker, foreground).into_any_element(),
            })
            .child(
                div()
                    .w(px(15.))
                    .h(px(3.))
                    .rounded_sm()
                    .bg(rgb(chosen.map_or(
                        if target == ColorTarget::Text {
                            TEXT
                        } else {
                            PEACH
                        },
                        RgbColor::rgb,
                    ))),
            )
            .into_any_element(),
        Face::Mark(mark) => match mark {
            Mark::Bold => div()
                .font_weight(FontWeight::BOLD)
                .child("B")
                .into_any_element(),
            Mark::Italic => div()
                .italic()
                .font_weight(FontWeight::SEMIBOLD)
                .child("I")
                .into_any_element(),
            Mark::Underline => div().underline().child("U").into_any_element(),
            Mark::Strike => div().line_through().child("S").into_any_element(),
            Mark::Highlight => {
                vector(Icon::Marker, if active { PINK } else { PEACH }).into_any_element()
            }
        },
    };
    div()
        .id(id)
        .min_w(px(31.))
        .h(px(31.))
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_sm()
        .text_color(rgb(foreground))
        .border_1()
        .border_color(if active {
            rgb(0x98527f)
        } else {
            rgba(0x00000000)
        })
        .when(active, |el| el.bg(rgb(ACTIVE)))
        .tooltip(move |_, cx| cx.new(|_| Hint(tip)).into())
        .when(enabled, |el| {
            el.tab_index(0)
                .cursor_pointer()
                .focus(|style| style.border_color(rgb(MINT)))
                .hover(|style| style.bg(rgb(if active { 0x603154 } else { HOVER })))
                .on_click(click)
        })
        .child(content)
}

struct Hint(&'static str);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(WELL))
            .text_color(rgb(TEXT))
            .border_1()
            .border_color(rgb(EDGE))
            .text_xs()
            .child(self.0)
    }
}

#[derive(Clone, Copy)]
enum Icon {
    ChevronDown,
    ChevronUp,
    Undo,
    Redo,
    Find,
    Outline,
    Link,
    Image,
    Indent,
    Outdent,
    FloatLeft,
    FloatCenter,
    FloatRight,
    Minus,
    Plus,
    Trash,
    Marker,
    Blocks,
    ArrowUp,
    ArrowDown,
    Duplicate,
    Bullet,
    Numbered,
    Quote,
    Code,
}

fn vector(icon: Icon, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let paths: &[&[(f32, f32)]] = match icon {
                Icon::ChevronDown | Icon::ChevronUp => &[&[(4., 6.), (8., 10.), (12., 6.)]],
                Icon::Undo | Icon::Redo => &[
                    &[(6., 3.), (2.5, 6.5), (6., 10.)],
                    &[(3., 6.5), (10., 6.5), (13., 8.5), (13., 13.)],
                ],
                Icon::Find => &[
                    &[
                        (11., 6.5),
                        (10.5, 4.2),
                        (8.7, 2.7),
                        (6.5, 2.2),
                        (4.2, 2.7),
                        (2.7, 4.5),
                        (2.2, 6.7),
                        (2.8, 9.),
                        (4.5, 10.5),
                        (6.7, 11.),
                        (9., 10.4),
                        (10.5, 8.7),
                        (11., 6.5),
                    ],
                    &[(10., 10.), (14., 14.)],
                ],
                Icon::Outline => &[
                    &[(3., 4.), (13., 4.)],
                    &[(6., 8.), (13., 8.)],
                    &[(6., 12.), (13., 12.)],
                    &[(3., 8.), (3.4, 8.)],
                    &[(3., 12.), (3.4, 12.)],
                ],
                Icon::Link => &[
                    &[
                        (7., 5.),
                        (9.5, 2.5),
                        (12., 2.5),
                        (13.5, 4.),
                        (13.5, 6.5),
                        (11., 9.),
                    ],
                    &[
                        (9., 11.),
                        (6.5, 13.5),
                        (4., 13.5),
                        (2.5, 12.),
                        (2.5, 9.5),
                        (5., 7.),
                    ],
                    &[(5.7, 10.3), (10.3, 5.7)],
                ],
                Icon::Image => &[
                    &[(2., 3.), (14., 3.), (14., 13.), (2., 13.), (2., 3.)],
                    &[(2., 11.), (5.5, 7.5), (8., 10.), (11., 7.), (14., 10.)],
                    &[(10., 5.), (10.6, 5.)],
                ],
                Icon::Indent | Icon::Outdent => &[
                    &[(2., 3.), (14., 3.)],
                    &[(2., 13.), (14., 13.)],
                    &[(8., 6.), (14., 6.)],
                    &[(8., 10.), (14., 10.)],
                    &[(3., 6.), (5., 8.), (3., 10.)],
                ],
                Icon::FloatCenter => &[
                    &[(5., 3.), (11., 3.), (11., 9.), (5., 9.), (5., 3.)],
                    &[(2., 12.5), (14., 12.5)],
                ],
                Icon::FloatLeft | Icon::FloatRight => &[
                    &[(2., 3.), (7., 3.), (7., 9.), (2., 9.), (2., 3.)],
                    &[(10., 4.), (14., 4.)],
                    &[(10., 8.), (14., 8.)],
                    &[(2., 12.5), (14., 12.5)],
                ],
                Icon::Minus => &[&[(4., 8.), (12., 8.)]],
                Icon::Plus => &[&[(4., 8.), (12., 8.)], &[(8., 4.), (8., 12.)]],
                Icon::Trash => &[
                    &[(3., 4.5), (13., 4.5)],
                    &[(6., 4.5), (6., 2.5), (10., 2.5), (10., 4.5)],
                    &[(4., 5.), (4.8, 13.), (11.2, 13.), (12., 5.)],
                    &[(7., 7.), (7., 11.)],
                    &[(9., 7.), (9., 11.)],
                ],
                Icon::Marker => &[
                    &[(6., 10.), (10.8, 3.), (13.5, 5.), (8.5, 12.), (6., 10.)],
                    &[(6., 10.), (5., 12.5), (7., 12.5), (8.5, 12.)],
                    &[(2.5, 14.), (13., 14.)],
                ],
                Icon::Blocks => &[
                    &[(2., 3.), (14., 3.), (14., 7.), (2., 7.), (2., 3.)],
                    &[(2., 10.), (14., 10.), (14., 14.), (2., 14.), (2., 10.)],
                ],
                Icon::ArrowUp | Icon::ArrowDown => {
                    &[&[(4., 7.), (8., 3.), (12., 7.)], &[(8., 3.), (8., 13.)]]
                }
                Icon::Duplicate => &[
                    &[(5., 5.), (13., 5.), (13., 14.), (5., 14.), (5., 5.)],
                    &[(2., 11.), (2., 2.), (10., 2.)],
                ],
                Icon::Bullet => &[
                    &[(2., 4.), (3., 4.)],
                    &[(6., 4.), (14., 4.)],
                    &[(2., 8.), (3., 8.)],
                    &[(6., 8.), (14., 8.)],
                    &[(2., 12.), (3., 12.)],
                    &[(6., 12.), (14., 12.)],
                ],
                Icon::Numbered => &[
                    &[(2., 3.), (3.5, 2.), (3.5, 6.)],
                    &[(7., 4.), (14., 4.)],
                    &[(2., 9.), (4.5, 9.), (4.5, 10.5), (2., 13.), (5., 13.)],
                    &[(7., 11.), (14., 11.)],
                ],
                Icon::Quote => &[
                    &[(6., 4.), (3., 7.), (3., 12.), (7., 12.), (7., 8.), (3., 8.)],
                    &[
                        (13., 4.),
                        (10., 7.),
                        (10., 12.),
                        (14., 12.),
                        (14., 8.),
                        (10., 8.),
                    ],
                ],
                Icon::Code => &[
                    &[(5.5, 5.), (2., 8.), (5.5, 11.)],
                    &[(9.5, 3.5), (6.5, 12.5)],
                    &[(10.5, 5.), (14., 8.), (10.5, 11.)],
                ],
            };
            let flip_x = matches!(icon, Icon::Redo | Icon::FloatRight);
            let flip_y = matches!(icon, Icon::ChevronUp | Icon::ArrowDown);
            let p = |x, y| {
                bounds.origin
                    + point(
                        px(if flip_x { 16. - x } else { x }),
                        px(if flip_y { 16. - y } else { y }),
                    )
            };
            for (index, points) in paths.iter().enumerate() {
                let mirror_arrow = matches!(icon, Icon::Outdent) && index == 4;
                let p = |x, y| p(if mirror_arrow { 8. - x } else { x }, y);
                let mut path = PathBuilder::stroke(px(1.3));
                let (x, y) = points[0];
                path.move_to(p(x, y));
                for &(x, y) in &points[1..] {
                    path.line_to(p(x, y));
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    )
    .size(px(16.))
    .flex_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropdown_label_only_names_styles_available_in_the_dropdown() {
        let choices: Vec<_> = text_style_choices()
            .map(|(kind, choice)| (kind, choice.title))
            .collect();
        assert_eq!(
            choices,
            [
                (BlockKind::Paragraph, "Paragraph"),
                (BlockKind::Heading, "Heading 1"),
                (BlockKind::Subheading, "Heading 2"),
                (BlockKind::Heading3, "Heading 3"),
                (BlockKind::Heading4, "Heading 4"),
                (BlockKind::Heading5, "Heading 5"),
                (BlockKind::Heading6, "Heading 6"),
            ]
        );
        for (kind, title) in choices {
            assert_eq!(text_style_label(Some(kind)), title);
        }
        for kind in [
            BlockKind::Bullet,
            BlockKind::Numbered,
            BlockKind::Quote,
            BlockKind::Code,
        ] {
            assert_eq!(text_style_label(Some(kind)), "Text style");
        }
        assert_eq!(text_style_label(None), "Text style");
    }

    #[test]
    fn insert_search_matches_styles_shortcuts_and_presets() {
        assert_eq!(insertion_choices("").count(), BLOCKS.len() + PRESETS.len());
        assert_eq!(
            insertion_choices("   NUMBER   list ").next().unwrap().1.id,
            "numbered"
        );
        assert_eq!(insertion_choices("h2").next().unwrap().1.id, "subheading");
        assert_eq!(insertion_choices("note").next().unwrap().1.id, "callout");
        assert!(insertion_choices("image table").next().is_none());
    }
}
