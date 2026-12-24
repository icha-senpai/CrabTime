use super::buffer::{
    BlockEdit, BlockInsert, BlockStyle, Buffer, Change, ColorTarget, InputMode, Mark, TextMap, Unit,
};
use super::flow::{ParagraphGeometry, TextPart, shape_paragraph};
use crate::Palette;
use crabtime_domain::blog::{
    BlockKind, Document, ImageAttachment, ImagePosition, ImageSide, ImageType, Marks, RgbColor,
    image_type,
};
use gpui::{
    App, Asset, AvailableSpace, Bounds, ClipboardItem, ContentMask, Context, DispatchPhase,
    Element, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, FontStyle, FontWeight,
    GlobalElementId, Hsla, Image, ImageFormat, InspectorElementId, KeyBinding, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point,
    RenderImage, ScrollEvent, StrikethroughStyle, Style, TextAlign, TextRun, TextStyle,
    UTF16Selection, UnderlineStyle, Window, actions, anchored, deferred, div, fill, point,
    prelude::*, px, relative, rgb, size,
};
use std::{
    cell::{OnceCell, RefCell},
    collections::{HashMap, VecDeque},
    ops::Range,
    rc::Rc,
    sync::Arc,
};
use unicode_segmentation::UnicodeSegmentation;

actions!(
    crabtime_field,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        Home,
        End,
        SelectHome,
        SelectEnd,
        StartDocument,
        EndDocument,
        SelectAll,
        Copy,
        Cut,
        Paste,
        CloseMenu,
        Undo,
        Redo,
        Bold,
        Italic,
        Underline,
        Strike,
        Highlight,
        FindInDraft,
        FindNext,
        FindPrevious,
        OpenInsertBlocks,
        InsertMatchingBlock,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        Newline,
        SaveDraft,
        SendNote
    ]
);

pub fn bind_keys(cx: &mut App) {
    const FIELD: Option<&str> = Some("CrabTimeField");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, FIELD),
        KeyBinding::new("delete", Delete, FIELD),
        KeyBinding::new("left", Left, FIELD),
        KeyBinding::new("right", Right, FIELD),
        KeyBinding::new("up", Up, FIELD),
        KeyBinding::new("down", Down, FIELD),
        KeyBinding::new("shift-left", SelectLeft, FIELD),
        KeyBinding::new("shift-right", SelectRight, FIELD),
        KeyBinding::new("shift-up", SelectUp, FIELD),
        KeyBinding::new("shift-down", SelectDown, FIELD),
        KeyBinding::new("home", Home, FIELD),
        KeyBinding::new("end", End, FIELD),
        KeyBinding::new("shift-home", SelectHome, FIELD),
        KeyBinding::new("shift-end", SelectEnd, FIELD),
        KeyBinding::new("ctrl-home", StartDocument, FIELD),
        KeyBinding::new("ctrl-end", EndDocument, FIELD),
        KeyBinding::new("ctrl-a", SelectAll, FIELD),
        KeyBinding::new("ctrl-c", Copy, FIELD),
        KeyBinding::new("ctrl-x", Cut, FIELD),
        // On the web GPUI's DOM paste event supplies the clipboard text to the
        // input handler. Consuming Ctrl+V here would suppress that event.
        #[cfg(not(target_arch = "wasm32"))]
        KeyBinding::new("ctrl-v", Paste, FIELD),
        KeyBinding::new("escape", CloseMenu, FIELD),
        KeyBinding::new("escape", CloseMenu, Some("CrabTimeDashboard")),
        KeyBinding::new("ctrl-z", Undo, FIELD),
        KeyBinding::new("ctrl-shift-z", Redo, FIELD),
        KeyBinding::new("ctrl-y", Redo, FIELD),
        KeyBinding::new("ctrl-b", Bold, FIELD),
        KeyBinding::new("ctrl-i", Italic, FIELD),
        KeyBinding::new("ctrl-u", Underline, Some("CrabTimeBody")),
        KeyBinding::new("ctrl-shift-s", Strike, Some("CrabTimeBody")),
        KeyBinding::new("ctrl-shift-h", Highlight, Some("CrabTimeBody")),
        KeyBinding::new("ctrl-left", WordLeft, FIELD),
        KeyBinding::new("ctrl-right", WordRight, FIELD),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, FIELD),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, FIELD),
        KeyBinding::new("ctrl-f", FindInDraft, Some("CrabTimeDashboard")),
        KeyBinding::new("ctrl-/", OpenInsertBlocks, Some("CrabTimeBody")),
        KeyBinding::new("enter", InsertMatchingBlock, Some("CrabTimeInsertSearch")),
        KeyBinding::new("f3", FindNext, Some("CrabTimeDashboard")),
        KeyBinding::new("shift-f3", FindPrevious, Some("CrabTimeDashboard")),
        KeyBinding::new("enter", FindNext, Some("CrabTimeFind")),
        KeyBinding::new("shift-enter", FindPrevious, Some("CrabTimeFind")),
        KeyBinding::new("enter", Newline, Some("CrabTimeBody")),
        KeyBinding::new("enter", SendNote, Some("CrabTimeNote")),
        KeyBinding::new("ctrl-s", SaveDraft, Some("CrabTimeDashboard")),
    ]);
    #[cfg(target_arch = "wasm32")]
    cx.bind_keys([
        KeyBinding::new("cmd-a", SelectAll, FIELD),
        KeyBinding::new("cmd-c", Copy, FIELD),
        KeyBinding::new("cmd-x", Cut, FIELD),
    ]);
}

struct Line {
    range: Range<usize>,
    parts: Rc<[TextPart]>,
    kind: BlockKind,
    top: Pixels,
    line_height: Pixels,
    number: Option<usize>,
    picture: Option<Picture>,
}

struct Picture {
    id: usize,
    left: Pixels,
    top: Pixels,
    width: Pixels,
    height: Pixels,
}

impl Picture {
    fn aligned_left(side: ImageSide, available: Pixels) -> Pixels {
        available * side.horizontal_fraction()
    }

    fn place(
        id: usize,
        image: &ImageAttachment,
        width: Pixels,
        ratio: f32,
        line_height: Pixels,
    ) -> Self {
        let image_width = width * (f32::from(image.width_percent) / 100.);
        let height = image_width / ratio;
        let left = Self::aligned_left(image.side, width - image_width);
        let top = match image.side {
            ImageSide::Free(position) => {
                line_height * (position.vertical as f32 / ImagePosition::VERTICAL_SCALE as f32)
            }
            _ => px(0.),
        };
        Self {
            id,
            left,
            top,
            width: image_width,
            height,
        }
    }

    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(point(self.left, self.top), size(self.width, self.height))
    }
}

struct ImageDrag {
    paragraph: usize,
    start: Point<Pixels>,
    painted: PaintedPicture,
    editor: Bounds<Pixels>,
    original: ImageAttachment,
    resize: bool,
    preview: Option<ImageDragPreview>,
}

#[derive(Clone, Copy, PartialEq)]
struct ImageDragPreview {
    picture: Bounds<Pixels>,
    width_percent: u8,
}

impl ImageDrag {
    fn at(&self, position: Point<Pixels>) -> Option<ImageDragPreview> {
        let delta = position - self.start;
        let width = self.editor.size.width;
        let mut picture = self.painted.bounds;
        if width <= px(0.) || picture.size.width <= px(0.) || picture.size.height <= px(0.) {
            return None;
        }
        let side = self.original.side;
        let mut width_percent = self.original.width_percent;
        if self.resize {
            if delta.x.abs().max(delta.y.abs()) < px(3.) {
                return None;
            }
            let anchor = side.horizontal_fraction();
            let horizontal = if anchor > 0.5 {
                -delta.x / anchor
            } else {
                delta.x / (1. - anchor)
            };
            let ratio = picture.size.width / picture.size.height;
            let vertical = delta.y * ratio;
            let change = if horizontal.abs() >= vertical.abs() {
                horizontal
            } else {
                vertical
            };
            let new_width = (picture.size.width + change).clamp(width * 0.15, width * 0.65);
            width_percent = (new_width / width * 100.).round() as u8;
            picture.origin.x += Picture::aligned_left(side, picture.size.width - new_width);
            picture.size = size(new_width, new_width / ratio);
        } else {
            if delta.x.abs().max(delta.y.abs()) < px(5.) {
                return None;
            }
            let travel = width - picture.size.width;
            if travel <= px(0.) {
                return None;
            }
            let left = (picture.left() - self.editor.left() + delta.x).clamp(px(0.), travel);
            picture.origin.x = self.editor.left() + left;
            picture.origin.y += delta.y;
        }
        Some(ImageDragPreview {
            picture,
            width_percent,
        })
    }
}

#[derive(Clone)]
struct PaintedPicture {
    slot: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    content: PictureContent,
}

impl PaintedPicture {
    fn paint(
        &self,
        slot: Bounds<Pixels>,
        bounds: Bounds<Pixels>,
        mask: Bounds<Pixels>,
        style: &TextStyle,
        w: &mut Window,
        cx: &mut App,
    ) {
        match &self.content {
            PictureContent::Image(image) => {
                let _ = w.paint_image(slot, bounds, Default::default(), image.clone(), 0, false);
            }
            PictureContent::Alt(alt) => {
                let run = TextRun {
                    len: alt.len(),
                    font: style.font(),
                    color: style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                w.with_content_mask(
                    Some(ContentMask {
                        bounds: slot.intersect(&mask),
                    }),
                    |w| {
                        let text =
                            w.text_system()
                                .shape_line(alt.clone().into(), px(13.), &[run], None);
                        let _ = text.paint(slot.origin, px(18.), TextAlign::Left, None, w, cx);
                    },
                );
            }
        }
    }
}

fn picture_outline(bounds: Bounds<Pixels>, color: Hsla, w: &mut Window) {
    for edge in [
        Bounds::new(bounds.origin, size(bounds.size.width, px(1.))),
        Bounds::new(bounds.origin, size(px(1.), bounds.size.height)),
        Bounds::new(
            point(bounds.left(), bounds.bottom() - px(1.)),
            size(bounds.size.width, px(1.)),
        ),
        Bounds::new(
            point(bounds.right() - px(1.), bounds.top()),
            size(px(1.), bounds.size.height),
        ),
    ] {
        w.paint_quad(fill(edge, color));
    }
}

#[derive(Clone)]
enum PictureContent {
    Image(Arc<RenderImage>),
    Alt(String),
}

struct AttachedImage;

impl Asset for AttachedImage {
    type Source = Arc<Image>;
    type Output = Option<Arc<RenderImage>>;

    fn load(
        source: Self::Source,
        cx: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        async move { source.to_image_data(renderer).ok() }
    }
}

impl Line {
    fn point(&self, index: usize) -> Point<Pixels> {
        let local = index.clamp(self.range.start, self.range.end) - self.range.start;
        let part = self
            .parts
            .partition_point(|part| part.range.start <= local)
            .saturating_sub(1);
        let part = &self.parts[part];
        point(part.left, part.top) + part.point(local, self.line_height)
    }

    fn height(&self) -> Pixels {
        self.text_height().max(
            self.picture
                .as_ref()
                .map_or(px(0.), |picture| picture.top + picture.height),
        )
    }

    fn text_height(&self) -> Pixels {
        self.parts
            .last()
            .map_or(px(0.), |part| part.bottom(self.line_height))
    }

    fn hit(&self, position: Point<Pixels>) -> usize {
        if self.range.is_empty() {
            return self.range.start;
        }
        let distance = |part: &TextPart| {
            let bottom = part.bottom(self.line_height);
            let outside_y = position.y < part.top || position.y >= bottom;
            let dy = (part.top - position.y).max(position.y - bottom).max(px(0.));
            let dx = (part.left - position.x)
                .max(position.x - part.right)
                .max(px(0.));
            (outside_y, f32::from(dy), f32::from(dx))
        };
        let part = self.parts.iter().min_by(|a, b| {
            let (ay, ady, adx) = distance(a);
            let (by, bdy, bdx) = distance(b);
            ay.cmp(&by)
                .then_with(|| ady.total_cmp(&bdy))
                .then_with(|| adx.total_cmp(&bdx))
        });
        self.range.start + part.map_or(0, |part| part.hit(position, self.line_height))
    }
}

struct Flow {
    lines: Vec<Line>,
    height: Pixels,
}

#[derive(PartialEq)]
struct FlowKey {
    width: Pixels,
    style: TextStyle,
    rem: Pixels,
    line_height: Pixels,
    marked: Option<Range<usize>>,
}

struct ParagraphShapes {
    style: TextStyle,
    rem: Pixels,
    paragraphs: Vec<Option<ShapedParagraph>>,
}

#[derive(Clone, PartialEq)]
struct ParagraphKey {
    kind: BlockKind,
    geometry: ParagraphGeometry,
    marked: Option<Range<usize>>,
    placeholder: bool,
}

struct ShapedParagraph {
    key: ParagraphKey,
    units: Vec<Unit>,
    parts: Rc<[TextPart]>,
    picture_top: Pixels,
}

impl ShapedParagraph {
    fn matches(&self, key: &ParagraphKey, units: &[Unit]) -> bool {
        self.key == *key && self.units == units
    }
}

struct Layout {
    bounds: Bounds<Pixels>,
    flow: Rc<Flow>,
    scroll: Pixels,
    shift: Pixels,
    painted_pictures: HashMap<usize, PaintedPicture>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Text(usize),
    Picture { paragraph: usize, caret: usize },
    BelowLastPicture(usize),
}

impl Hit {
    fn caret(self) -> usize {
        match self {
            Self::Text(at) | Self::BelowLastPicture(at) => at,
            Self::Picture { caret, .. } => caret,
        }
    }
}

impl Layout {
    fn origin(&self, line: &Line) -> Point<Pixels> {
        self.bounds.origin + point(-self.shift, line.top - self.scroll)
    }

    fn line(&self, index: usize) -> Option<&Line> {
        let index = self
            .flow
            .lines
            .partition_point(|line| line.range.end < index);
        self.flow.lines.get(index)
    }

    fn caret(&self, index: usize) -> Option<Bounds<Pixels>> {
        let line = self.line(index)?;
        Some(Bounds::new(
            self.origin(line) + line.point(index),
            size(px(2.), line.line_height),
        ))
    }

    fn picture_slot(&self, line: &Line, picture: &Picture) -> Bounds<Pixels> {
        Bounds::new(
            self.origin(line) + point(picture.left, picture.top),
            size(picture.width, picture.height),
        )
    }

    fn hit(&self, position: Point<Pixels>) -> Hit {
        let y = position.y - self.bounds.top() + self.scroll;
        let lines = &self.flow.lines;
        let index = lines.partition_point(|line| line.top + line.height() <= y);
        let Some(line) = lines.get(index) else {
            return match lines.last() {
                Some(last) if last.picture.is_some() => Hit::BelowLastPicture(last.range.end),
                Some(last) => Hit::Text(last.range.end),
                None => Hit::Text(0),
            };
        };
        if let Some(picture) = &line.picture {
            let slot = self.picture_slot(line, picture);
            let painted = self
                .painted_pictures
                .get(&line.range.start)
                .map_or(slot, |picture| picture.bounds);
            if painted.contains(&position) {
                return Hit::Picture {
                    paragraph: line.range.start,
                    caret: line.range.end,
                };
            }
            if y >= line.top + line.text_height() {
                // Neither the unused space beside the picture nor letterbox padding
                // below it is a text row belonging to the picture's paragraph.
                return lines
                    .get(index + 1)
                    .map_or(Hit::BelowLastPicture(line.range.end), |next| {
                        Hit::Text(next.range.start)
                    });
            }
        }
        Hit::Text(line.hit(position - self.origin(line)))
    }

    fn paragraph_at_y(&self, y: Pixels) -> Option<&Line> {
        let offset = y - self.bounds.top() + self.scroll;
        let lines = &self.flow.lines;
        let i = lines.partition_point(|line| line.top + line.height() <= offset);
        lines.get(i).or_else(|| lines.last())
    }

    fn text_hit(&self, position: Point<Pixels>) -> usize {
        let y = position.y - self.bounds.top() + self.scroll;
        if let Some(last) = self.flow.lines.last()
            && y >= last.top + last.height()
        {
            return last.range.end;
        }
        self.paragraph_at_y(position.y)
            .map_or(0, |line| line.hit(position - self.origin(line)))
    }

    fn drop_target(&self, picture: Bounds<Pixels>) -> Option<(&Line, ImageSide)> {
        if picture.top() >= self.bounds.bottom() || picture.bottom() <= self.bounds.top() {
            return None;
        }
        let line = self.paragraph_at_y(picture.top())?;
        let travel = (self.bounds.size.width - picture.size.width).max(px(1.));
        let horizontal = ((picture.left() - self.bounds.left()) / travel).clamp(0., 1.);
        let vertical = ((picture.top() - self.origin(line).y) / line.line_height).max(0.);
        Some((
            line,
            ImageSide::Free(ImagePosition {
                horizontal: (horizontal * f32::from(ImagePosition::HORIZONTAL_SCALE)).round()
                    as u16,
                vertical: (vertical * ImagePosition::VERTICAL_SCALE as f32).round() as u32,
            }),
        ))
    }

    fn max_scroll(&self) -> Pixels {
        (self.flow.height - self.bounds.size.height).max(px(0.))
    }

    fn visible_lines(&self, mask: Bounds<Pixels>) -> &[Line] {
        let lines = &self.flow.lines;
        let top = mask.top() - self.bounds.top() + self.scroll;
        let bottom = mask.bottom() - self.bounds.top() + self.scroll;
        let first = lines.partition_point(|line| line.top + line.height() <= top);
        let end = lines[first..].partition_point(|line| line.top < bottom) + first;
        &lines[first..end]
    }

    fn fragments(&self, range: Range<usize>, mask: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
        let mut result = Vec::new();
        for line in self.visible_lines(mask) {
            if range.start > line.range.end || range.end <= line.range.start {
                continue;
            }
            let local = range.start.saturating_sub(line.range.start)..range.end - line.range.start;
            for part in line.parts.iter() {
                let crosses_break =
                    range.end > line.range.end && part.range.end == line.range.len();
                if local.start > part.range.end
                    || local.end <= part.range.start
                    || (local.start == part.range.end && !crosses_break)
                {
                    continue;
                }
                let origin = self.origin(line) + point(part.left, part.top);
                let from = part.point(local.start, line.line_height);
                let to = part.point(local.end, line.line_height);
                let skip = ((mask.top() - origin.y - from.y) / line.line_height)
                    .floor()
                    .max(0.);
                let mut y = from.y + line.line_height * skip;
                while y <= to.y && origin.y + y < mask.bottom() {
                    let left = if y == from.y { from.x } else { px(0.) };
                    let right = if y == to.y {
                        to.x + if crosses_break { px(6.) } else { px(0.) }
                    } else {
                        part.right - part.left - px(8.)
                    };
                    if right > left {
                        result.push(Bounds::new(
                            origin + point(left, y),
                            size(right - left, line.line_height),
                        ));
                    }
                    y += line.line_height;
                }
            }
        }
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Title,
    Body,
    Article,
    Note,
    Search(&'static str),
    Find,
}

impl Mode {
    fn input_mode(self) -> InputMode {
        match self {
            Self::Note => InputMode::Line(Some((
                crabtime_domain::MAX_NOTE_CHARS,
                "The note can have at most 160 characters.",
            ))),
            Self::Body | Self::Article => InputMode::Body,
            _ => InputMode::Line(None),
        }
    }

    fn single_line(self) -> bool {
        matches!(self.input_mode(), InputMode::Line(_))
    }
}

type HistoryEntry = Vec<Change>;
type SearchMatches = (String, Rc<[Range<usize>]>);

pub struct BodySummary {
    pub document: Rc<Document>,
    pub words: usize,
}

pub struct Field {
    pub focus: FocusHandle,
    label: Option<String>,
    palette: Palette,
    body_placeholder: &'static str,
    buffer: Buffer,
    mode: Mode,
    typing: Option<Marks>,
    marked: Option<Range<usize>>,
    layout: Option<Layout>,
    flow: RefCell<Option<(FlowKey, Rc<Flow>)>>,
    shapes: RefCell<Option<ParagraphShapes>>,
    summary: OnceCell<BodySummary>,
    search_matches: RefCell<Option<SearchMatches>>,
    image_cache: RefCell<HashMap<usize, Arc<Image>>>,
    image_ratios: RefCell<HashMap<usize, f32>>,
    selected_picture: Option<usize>,
    image_drag: Option<ImageDrag>,
    remote_cursors: Vec<(usize, String)>,
    scroll: Pixels,
    scroll_pin: Option<(usize, Pixels)>,
    reveal: bool,
    preferred_x: Option<Pixels>,
    undo: VecDeque<HistoryEntry>,
    redo: VecDeque<HistoryEntry>,
    generation: u64,
    dragging: bool,
    menu: Option<Point<Pixels>>,
    pub issue: Option<&'static str>,
}

impl Field {
    pub fn title(text: &str, cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::from_title(text), Mode::Title, cx)
    }

    pub fn body(document: &Document, cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::from_document(document), Mode::Body, cx)
    }

    pub fn article(title: &str, document: &Document, cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::article(title, document), Mode::Article, cx)
    }

    pub fn note(cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::default(), Mode::Note, cx)
    }

    pub fn search(placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::default(), Mode::Search(placeholder), cx)
    }

    pub fn input(text: &str, placeholder: &'static str, cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::from_title(text), Mode::Search(placeholder), cx)
    }

    pub fn find_field(cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::default(), Mode::Find, cx)
    }

    pub fn labelled(mut self, label: &str) -> Self {
        self.label = Some(label.to_owned());
        self
    }

    pub fn themed(mut self, palette: Palette) -> Self {
        self.palette = palette;
        self
    }

    pub fn set_palette(&mut self, palette: Palette, cx: &mut Context<Self>) {
        self.palette = palette;
        self.shapes.borrow_mut().take();
        cx.notify();
    }

    pub fn with_body_placeholder(mut self, placeholder: &'static str) -> Self {
        self.body_placeholder = placeholder;
        self
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer = Buffer::default();
        self.undo.clear();
        self.redo.clear();
        self.marked = None;
        self.issue = None;
        self.invalidate_document();
        self.changed(window, cx);
    }

    fn new(buffer: Buffer, mode: Mode, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            label: None,
            palette: Palette::default(),
            body_placeholder: "Start writing your post…",
            buffer,
            mode,
            typing: None,
            marked: None,
            layout: None,
            flow: RefCell::default(),
            shapes: RefCell::default(),
            summary: OnceCell::new(),
            search_matches: RefCell::default(),
            image_cache: RefCell::default(),
            image_ratios: RefCell::default(),
            selected_picture: None,
            image_drag: None,
            remote_cursors: Vec::new(),
            scroll: px(0.),
            scroll_pin: None,
            reveal: false,
            preferred_x: None,
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            generation: 0,
            dragging: false,
            menu: None,
            issue: None,
        }
    }

    pub fn text(&self) -> String {
        self.buffer.text(0..self.buffer.units.len())
    }

    pub fn summary(&self) -> &BodySummary {
        self.summary.get_or_init(|| BodySummary {
            document: Rc::new(self.buffer.document()),
            words: self.text().unicode_words().count(),
        })
    }

    pub fn adopt_title(&mut self, title: &str, cx: &mut Context<Self>) {
        if self.text() != title {
            self.adopt(Buffer::from_title(title), cx);
        }
    }

    pub fn adopt_document(&mut self, document: &Document, cx: &mut Context<Self>) {
        if self.summary().document.as_ref() != document {
            let mut document = document.clone();
            let previous = &self.summary().document.blocks;
            for (index, block) in document.blocks.iter_mut().enumerate() {
                if let Some(image) = block.image.as_mut()
                    && let Some(old) = previous
                        .get(index)
                        .and_then(|block| block.image.as_ref())
                        .filter(|old| old.bytes == image.bytes)
                {
                    image.bytes = old.bytes.clone();
                }
            }
            let live_images = document
                .blocks
                .iter()
                .filter_map(|block| {
                    block
                        .image
                        .as_ref()
                        .map(|image| Arc::as_ptr(&image.bytes) as usize)
                })
                .collect::<std::collections::HashSet<_>>();
            self.image_cache
                .get_mut()
                .retain(|key, _| live_images.contains(key));
            self.image_ratios
                .get_mut()
                .retain(|key, _| live_images.contains(key));
            self.adopt(Buffer::from_document(&document), cx);
        }
    }

    fn adopt(&mut self, mut next: Buffer, cx: &mut Context<Self>) {
        let before = self
            .buffer
            .units
            .iter()
            .map(|unit| unit.ch())
            .collect::<Vec<_>>();
        let after = next.units.iter().map(|unit| unit.ch()).collect::<Vec<_>>();
        let map = TextMap::new(&before, &after);
        next.caret = map.map(self.buffer.caret);
        next.anchor = map.map(self.buffer.anchor);
        self.buffer = next;
        // Undo belongs to the previous local revision, not the collaborator's edit.
        self.undo.clear();
        self.redo.clear();
        self.marked = None;
        self.typing = None;
        self.issue = None;
        self.reveal = false;
        self.selected_picture = None;
        self.image_drag = None;
        self.invalidate_document();
        cx.notify();
    }

    pub fn kind(&self) -> Option<BlockKind> {
        self.buffer.selection_kind()
    }

    pub fn block_summary(&self) -> (usize, bool, bool) {
        self.buffer.block_summary()
    }

    pub fn edit_blocks(&mut self, action: BlockEdit, w: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Body
            && self.marked.is_none()
            && let Some(change) = self.buffer.edit_selection_blocks(action)
        {
            self.typing = None;
            self.selected_picture = None;
            self.record(vec![change], false);
            self.changed(w, cx);
        }
    }

    pub fn insert_block(&mut self, block: BlockInsert, w: &mut Window, cx: &mut Context<Self>) {
        if self.mode == Mode::Body && self.marked.is_none() {
            let change = self.buffer.insert_block(block);
            self.typing = None;
            self.selected_picture = None;
            self.record(vec![change], false);
            self.changed(w, cx);
        }
    }

    pub fn set_kind(&mut self, kind: BlockKind, cx: &mut Context<Self>) {
        if self.mode == Mode::Body
            && let Some(change) = self.buffer.set_kind(kind)
        {
            self.record(vec![change], false);
            self.reveal = true;
            cx.notify();
        }
    }

    pub fn indent(&mut self, deeper: bool, cx: &mut Context<Self>) {
        if let Some(change) = self.buffer.indent(deeper) {
            self.record(vec![change], false);
            self.reveal = true;
            cx.notify();
        }
    }

    pub fn paragraph_image(&self) -> Option<&ImageAttachment> {
        self.buffer.paragraph_image()
    }

    pub fn input_busy(&self) -> bool {
        self.image_drag.is_some() || self.marked.is_some() || self.dragging
    }

    pub fn set_image(&mut self, image: Option<ImageAttachment>, cx: &mut Context<Self>) {
        if let Some(change) = self.buffer.set_image(image) {
            self.record(vec![change], false);
            self.reveal = true;
            cx.notify();
        }
    }

    pub fn link_selection(&self) -> (Range<usize>, Option<&str>) {
        let range = self.buffer.link_selection();
        let link = self.buffer.link_at(range.start);
        (range, link)
    }

    pub fn set_link(&mut self, range: Range<usize>, link: Option<&str>, cx: &mut Context<Self>) {
        if range.end <= self.buffer.units.len()
            && let Some(change) = self.buffer.set_link(range, link)
        {
            self.record(vec![change], false);
            cx.notify();
        }
    }

    pub fn caret(&self) -> usize {
        self.buffer.caret
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn set_remote_cursors(&mut self, cursors: Vec<(usize, String)>, cx: &mut Context<Self>) {
        if self.remote_cursors != cursors {
            self.remote_cursors = cursors;
            cx.notify();
        }
    }

    fn resize_handle(picture: Bounds<Pixels>, side: ImageSide) -> Bounds<Pixels> {
        let handle = px(15.).min(picture.size.width).min(picture.size.height);
        let left = if side.horizontal_fraction() > 0.5 {
            picture.left()
        } else {
            picture.right() - handle
        };
        Bounds::new(point(left, picture.bottom() - handle), size(handle, handle))
    }

    fn start_picture_drag(
        &mut self,
        paragraph: usize,
        caret: usize,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.buffer.paragraph(paragraph).1.image else {
            return;
        };
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        let Some(painted) = layout.painted_pictures.get(&paragraph) else {
            return;
        };
        let original = self.buffer.image(id).clone();
        let painted = painted.clone();
        let editor = layout.bounds;
        let resize = self.selected_picture == Some(paragraph)
            && Self::resize_handle(painted.bounds, original.side).contains(&position);
        self.select(caret, false, window, cx);
        // Keep the picked image under the pointer, even when its text ends offscreen.
        self.reveal = false;
        self.selected_picture = Some(paragraph);
        self.dragging = false;
        self.image_drag = Some(ImageDrag {
            paragraph,
            start: position,
            painted,
            editor,
            original,
            resize,
            preview: None,
        });
        cx.notify();
    }

    fn resize_or_move_picture(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.image_drag else {
            return;
        };
        let preview = drag.at(position);
        if drag.preview != preview {
            drag.preview = preview;
            cx.notify();
        }
    }

    fn finish_picture_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.dragging = false;
        if let Some(drag) = self.image_drag.take() {
            if let Some(preview) = drag.at(position)
                && let Some(layout) = &self.layout
                && let Some((line, side)) = if drag.resize {
                    layout
                        .line(drag.paragraph)
                        .map(|line| (line, drag.original.side))
                } else {
                    layout.drop_target(preview.picture)
                }
            {
                let target = line.range.start;
                let caret = line.range.end;
                let pin = line.top - layout.scroll;
                let mut image = drag.original;
                image.side = side;
                image.width_percent = preview.width_percent;
                if let Some(change) = self.buffer.move_image(drag.paragraph, target, image) {
                    self.record(vec![change], false);
                    self.buffer.caret = caret;
                    self.buffer.anchor = caret;
                    self.selected_picture = Some(target);
                    self.scroll_pin = Some((target, pin));
                }
            }
            cx.notify();
        }
    }

    fn cancel_picture_drag(&mut self, cx: &mut Context<Self>) {
        if self.image_drag.take().is_some() {
            cx.notify();
        }
    }

    fn image_asset(&self, id: usize) -> Option<Arc<Image>> {
        let attachment = self.buffer.image(id);
        let key = Arc::as_ptr(&attachment.bytes) as usize;
        let mut cache = self.image_cache.borrow_mut();
        if let Some(image) = cache.get(&key) {
            return Some(image.clone());
        }
        let format = match image_type(&attachment.bytes)? {
            ImageType::Png => ImageFormat::Png,
            ImageType::Jpeg => ImageFormat::Jpeg,
            ImageType::Webp => ImageFormat::Webp,
        };
        let image = Arc::new(Image::from_bytes(format, attachment.bytes.as_ref().clone()));
        cache.insert(key, image.clone());
        Some(image)
    }

    fn typing_marks(&self) -> Marks {
        self.typing
            .unwrap_or_else(|| self.buffer.near_caret_marks())
    }

    pub fn mark_active(&self, mark: Mark) -> bool {
        self.buffer.mark_active(mark, self.typing_marks())
    }

    pub fn toggle(&mut self, mark: Mark, cx: &mut Context<Self>) {
        if self.mode != Mode::Body {
            return;
        }
        let enable = !self.mark_active(mark);
        if self.buffer.selection().is_empty() {
            let mut marks = self.typing_marks();
            mark.set(&mut marks, enable);
            self.typing = Some(marks);
        } else {
            if let Some(change) = self.buffer.set_mark(mark, enable) {
                self.record(vec![change], false);
            }
            self.typing = None;
        }
        cx.notify();
    }

    pub fn clear_formatting(&mut self, cx: &mut Context<Self>) {
        let kind = self.buffer.set_kind(BlockKind::Paragraph);
        let marks = self.buffer.reset_marks();
        self.record(kind.into_iter().chain(marks).collect(), false);
        self.typing = Some(Marks::default());
        self.reveal = true;
        cx.notify();
    }

    pub fn selection_color(&self, target: ColorTarget) -> Option<RgbColor> {
        self.buffer.selection_color(target, self.typing_marks())
    }

    pub fn apply_color(
        &mut self,
        target: ColorTarget,
        color: Option<RgbColor>,
        cx: &mut Context<Self>,
    ) {
        if self.mode != Mode::Body || self.marked.is_some() {
            return;
        }
        if self.buffer.selection().is_empty() {
            let mut marks = self.typing_marks();
            target.set(&mut marks, color);
            self.typing = Some(marks);
        } else {
            if let Some(change) = self.buffer.set_color(target, color) {
                self.record(vec![change], false);
            }
            self.typing = None;
        }
        cx.notify();
    }

    fn record(&mut self, mut changes: HistoryEntry, composing: bool) {
        if changes.is_empty() {
            return;
        }
        if composing && let Some(entry) = self.undo.back_mut() {
            entry.append(&mut changes);
        } else {
            const HISTORY: usize = 128;
            if self.undo.len() == HISTORY {
                self.undo.pop_front();
            }
            self.undo.push_back(changes);
        }
        self.redo.clear();
        self.invalidate_document();
    }

    fn invalidate_document(&mut self) {
        self.flow.get_mut().take();
        self.summary.take();
        self.search_matches.get_mut().take();
        self.image_drag = None;
        self.scroll_pin = None;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn restore(&mut self, redo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (source, target) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(next) = source.pop_back() {
            target.push_back(
                next.into_iter()
                    .rev()
                    .map(|change| change.revert(&mut self.buffer))
                    .collect(),
            );
            self.marked = None;
            self.typing = None;
            self.issue = None;
            self.invalidate_document();
            self.changed(window, cx);
        }
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal = true;
        self.preferred_x = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn select(&mut self, at: usize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !extend {
            self.buffer.anchor = at;
        }
        self.buffer.caret = at;
        self.selected_picture = None;
        self.image_drag = None;
        self.typing = None;
        self.reveal = true;
        self.preferred_x = None;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn neighbor(&self, forward: bool) -> usize {
        let caret = self.buffer.caret;
        let (range, _) = self.buffer.paragraph(caret);
        if forward && caret == range.end {
            return (caret + 1).min(self.buffer.units.len());
        }
        if !forward && caret == range.start {
            return caret.saturating_sub(1);
        }
        let text = self.buffer.text(range.clone());
        let byte: usize = self.buffer.units[range.start..caret]
            .iter()
            .map(|u| u.ch().len_utf8())
            .sum();
        let mut boundaries = text.grapheme_indices(true).map(|(i, _)| i);
        let offset = if forward {
            boundaries.find(|i| *i > byte).unwrap_or(text.len())
        } else {
            boundaries.rev().find(|i| *i < byte).unwrap_or(0)
        };
        range.start + text[..offset].chars().count()
    }

    fn move_word(
        &mut self,
        forward: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = self.text();
        let offset: usize = self.buffer.units[..self.buffer.caret]
            .iter()
            .map(|u| u.ch().len_utf8())
            .sum();
        let mut starts = text.unicode_word_indices().map(|(index, _)| index);
        let at = if forward {
            starts.find(|index| *index > offset).unwrap_or(text.len())
        } else {
            starts
                .take_while(|index| *index < offset)
                .last()
                .unwrap_or(0)
        };
        self.select(text[..at].chars().count(), extend, window, cx);
    }

    pub fn find_ranges(&self, query: &str) -> Rc<[Range<usize>]> {
        if let Some((_, ranges)) = self
            .search_matches
            .borrow()
            .as_ref()
            .filter(|(text, _)| text == query)
        {
            return ranges.clone();
        }
        let matches: Rc<[_]> = self.buffer.find(query).into();
        self.search_matches
            .replace(Some((query.to_owned(), matches.clone())));
        matches
    }

    pub fn selected_range(&self) -> Range<usize> {
        self.buffer.selection()
    }

    pub fn reveal_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.buffer.anchor = range.start;
        self.select(range.end, true, window, cx);
    }

    pub fn replace_found(
        &mut self,
        ranges: &[Range<usize>],
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(change) = self.buffer.replace_matches(ranges, text) {
            self.record(vec![change], false);
            self.marked = None;
            self.typing = None;
            self.issue = None;
            self.changed(window, cx);
        }
    }

    pub fn headings(&self) -> impl Iterator<Item = (Range<usize>, BlockKind, String)> + '_ {
        self.buffer.paragraphs().filter_map(|(range, style)| {
            style
                .kind
                .heading_level()
                .is_some()
                .then(|| (range.clone(), style.kind, self.buffer.text(range)))
        })
    }

    fn move_horizontal(
        &mut self,
        forward: bool,
        extend: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.buffer.selection();
        let at = if extend || range.is_empty() {
            self.neighbor(forward)
        } else if forward {
            range.end
        } else {
            range.start
        };
        self.select(at, extend, w, cx);
    }

    fn move_vertical(&mut self, down: bool, extend: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(layout) = &self.layout else { return };
        let Some(caret) = layout.caret(self.buffer.caret) else {
            return;
        };
        let x = self.preferred_x.unwrap_or(caret.left());
        let y = if down {
            let mut next = caret.bottom() + px(1.);
            if let Some(line) = layout.line(self.buffer.caret) {
                let top = layout.origin(line).y;
                if next >= top + line.text_height() {
                    next = next.max(top + line.height() + px(1.));
                }
            }
            next
        } else {
            caret.top() - px(1.)
        };
        let at = if y < layout.bounds.top() - layout.scroll {
            0
        } else {
            layout.text_hit(point(x, y))
        };
        self.select(at, extend, w, cx);
        self.preferred_x = Some(x);
    }

    fn move_to_edge(&mut self, end: bool, extend: bool, w: &mut Window, cx: &mut Context<Self>) {
        let range = self.buffer.paragraph(self.buffer.caret).0;
        self.select(if end { range.end } else { range.start }, extend, w, cx);
    }

    fn erase(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let mut range = self.buffer.selection();
        if range.is_empty() {
            let other = self.neighbor(forward);
            range = other.min(range.start)..other.max(range.end);
        }
        if !range.is_empty() && self.replace(range, "", BlockKind::Paragraph, false) {
            self.marked = None;
            self.changed(w, cx);
        } else {
            cx.notify();
        }
    }

    fn replace(
        &mut self,
        range: Range<usize>,
        text: &str,
        continuation: impl Into<BlockStyle>,
        composing: bool,
    ) -> bool {
        match self.buffer.replace(
            range,
            text,
            self.typing_marks(),
            self.mode.input_mode(),
            continuation,
        ) {
            Ok(change) => {
                self.record(vec![change], composing);
                self.issue = None;
                true
            }
            Err(issue) => {
                self.issue = Some(issue);
                false
            }
        }
    }

    fn new_paragraph(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.marked.is_some() {
            // Leave Enter to the IME while composition is active.
            cx.propagate();
            return;
        }
        let range = self.buffer.selection();
        let (paragraph, style) = self.buffer.paragraph(range.start);
        if self.buffer.selection().is_empty()
            && paragraph.is_empty()
            && style.kind.continues_on_enter()
            && style.kind != BlockKind::Code
        {
            if style.depth != 0 {
                self.indent(false, cx);
            } else {
                self.set_kind(BlockKind::Paragraph, cx);
            }
            return;
        }
        self.insert_paragraph_break(range, style.continuation(), w, cx);
    }

    fn insert_paragraph_break(
        &mut self,
        range: Range<usize>,
        continuation: BlockStyle,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.replace(range, "\n", continuation, false) {
            self.typing = None;
            self.changed(w, cx);
        } else {
            cx.notify();
        }
    }

    fn hit(&self, position: Point<Pixels>) -> usize {
        self.layout
            .as_ref()
            .map_or(0, |layout| layout.hit(position).caret())
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let hit = self
            .layout
            .as_ref()
            .map_or(Hit::Text(0), |layout| layout.hit(event.position));
        let at = hit.caret();
        if self.mode == Mode::Article
            && (event.modifiers.control || event.modifiers.platform)
            && let Some(url) = self.buffer.link_at(at)
        {
            cx.open_url(url);
            return;
        }
        w.focus(&self.focus, cx);
        if self.mode == Mode::Body
            && let Hit::Picture { paragraph, caret } = hit
        {
            self.start_picture_drag(paragraph, caret, event.position, w, cx);
            return;
        }
        if self.mode != Mode::Article {
            w.request_virtual_keyboard();
        }
        if self.mode == Mode::Body
            && event.click_count == 1
            && !event.modifiers.shift
            && !event.modifiers.control
            && !event.modifiers.platform
            && self.marked.is_none()
            && let Hit::BelowLastPicture(end) = hit
            && end == self.buffer.units.len()
        {
            let continuation = self.buffer.paragraph(end).1.continuation();
            self.dragging = false;
            self.insert_paragraph_break(end..end, continuation, w, cx);
            return;
        }
        self.dragging = event.click_count == 1;
        if event.click_count == 2 {
            let text = self.text();
            let byte: usize = self.buffer.units[..at]
                .iter()
                .map(|u| u.ch().len_utf8())
                .sum();
            if let Some((offset, segment)) = text
                .split_word_bound_indices()
                .find(|(offset, part)| *offset <= byte && byte < *offset + part.len())
            {
                self.buffer.anchor = text[..offset].chars().count();
                self.select(self.buffer.anchor + segment.chars().count(), true, w, cx);
                return;
            }
        }
        self.select(at, event.modifiers.shift, w, cx);
    }

    fn mouse_drag(&mut self, event: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.image_drag.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.resize_or_move_picture(event.position, cx);
            } else {
                self.cancel_picture_drag(cx);
            }
            return;
        }
        if !self.dragging || !self.focus.is_focused(w) {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging = false;
        } else {
            let at = self.hit(event.position);
            if at != self.buffer.caret {
                self.select(at, true, w, cx);
            }
        }
    }

    fn right_click(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.dragging = false;
        let at = self.hit(event.position);
        let selection = self.buffer.selection();
        if at < selection.start || at > selection.end {
            self.select(at, false, w, cx);
        }
        self.menu = Some(event.position);
        cx.stop_propagation();
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    pub fn select_all(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.buffer.anchor = 0;
        self.select(self.buffer.units.len(), true, w, cx);
    }

    fn wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(layout) = &self.layout {
            let next = (self.scroll - event.delta.pixel_delta(px(24.)).y)
                .clamp(px(0.), layout.max_scroll());
            if next != self.scroll {
                self.scroll = next;
                self.reveal = false;
                cx.stop_propagation();
                cx.notify();
            }
        }
    }

    fn clipboard(&mut self, cut: bool, w: &mut Window, cx: &mut Context<Self>) {
        let range = self.buffer.selection();
        if range.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.buffer.text(range.clone())));
        if cut && self.replace(range, "", BlockKind::Paragraph, false) {
            self.marked = None;
            self.changed(w, cx);
        }
    }

    fn paste(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text, w, cx);
            return;
        }
        let clipboard = cx.read_from_clipboard_async();
        let original = (self.generation, self.buffer.anchor, self.buffer.caret);
        cx.spawn_in(w, async move |field, cx| {
            let result = clipboard.await;
            let _ = field.update_in(cx, |field, w, cx| {
                // A browser may prompt for permission. Don't paste over edits or
                // a new selection made while that prompt was open.
                if !field.focus.is_focused(w)
                    || (field.generation, field.buffer.anchor, field.buffer.caret) != original
                {
                    return;
                }
                match result {
                    Ok(Some(item)) => {
                        if let Some(text) = item.text() {
                            field.replace_text_in_range(None, &text, w, cx);
                        }
                    }
                    Err(_) => {
                        field.issue = Some("Could not read the clipboard. Try Ctrl+V or ⌘V.");
                        cx.notify();
                    }
                    Ok(None) => {}
                }
            });
        })
        .detach();
    }

    fn input_range(&self, range: Option<Range<usize>>) -> Range<usize> {
        range
            .map(|r| self.decoded_range(r))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.buffer.selection())
    }

    fn continuation(&self, at: usize, text: &str) -> BlockStyle {
        if self.mode == Mode::Body && text.contains(['\n', '\r', '\t']) {
            return self.buffer.paragraph(at).1.continuation();
        }
        BlockStyle::default()
    }

    fn decoded_range(&self, range: Range<usize>) -> Range<usize> {
        let start = self.buffer.from_utf16(range.start);
        start..self.buffer.from_utf16(range.end).max(start)
    }

    fn flow(
        &self,
        width: Pixels,
        style: &TextStyle,
        base_line_height: Pixels,
        w: &mut Window,
    ) -> Rc<Flow> {
        let key = FlowKey {
            width,
            style: style.clone(),
            rem: w.rem_size(),
            line_height: base_line_height,
            marked: self.marked.clone(),
        };
        if let Some((_, cached)) = self
            .flow
            .borrow()
            .as_ref()
            .filter(|(cached, _)| *cached == key)
        {
            return cached.clone();
        }
        let mut height = px(0.);
        let mut lines = Vec::new();
        let mut numbers = HashMap::<usize, usize>::new();
        // Keep the preceding flow's shaping for untouched paragraphs even
        // when their y position or document offset changes.
        let mut previous = self
            .shapes
            .borrow_mut()
            .take()
            .filter(|cache| cache.style == *style && cache.rem == key.rem)
            .into_iter()
            .flat_map(|cache| cache.paragraphs);
        let mut paragraphs = Vec::new();
        for (range, block) in self.buffer.paragraphs() {
            let kind = block.kind;
            let article_title = self.mode == Mode::Article && range.start == 0;
            let heading_level = kind.heading_level();
            let heading = heading_level.is_some() || article_title;
            if kind.is_list() {
                numbers.retain(|depth, _| *depth <= block.depth);
            } else {
                numbers.clear();
            }
            let number = if kind == BlockKind::Numbered {
                let n = numbers.entry(block.depth).or_default();
                *n += 1;
                *n
            } else {
                numbers.remove(&block.depth);
                0
            };
            let scale = if article_title {
                1.65
            } else if let Some(level) = heading_level {
                [1.48, 1.30, 1.17, 1.07, 0.99, 0.93][level - 1]
            } else if kind == BlockKind::Code {
                0.94
            } else {
                1.0
            };
            let font_size = style.font_size.to_pixels(w.rem_size()) * scale;
            let line_height = base_line_height * scale;
            let mut picture = block.image.map(|id| {
                let image = self.buffer.image(id);
                let key = Arc::as_ptr(&image.bytes) as usize;
                let ratio = self.image_ratios.borrow().get(&key).copied().unwrap_or(1.);
                Picture::place(id, image, width, ratio, line_height)
            });
            let indent = match kind {
                BlockKind::Numbered => px(23. + number.ilog10() as f32 * 8.),
                BlockKind::Bullet | BlockKind::Quote => px(22.),
                BlockKind::Code => px(12.),
                _ => px(0.),
            } + (px(17.) * (block.depth as f32)).min(width * 0.42);
            let placeholder = self.buffer.units.is_empty() && picture.is_none();
            let units = &self.buffer.units[range.clone()];
            let marked = self.marked.as_ref().and_then(|marked| {
                let start = marked.start.max(range.start);
                let end = marked.end.min(range.end);
                (start < end).then(|| (start - range.start)..(end - range.start))
            });
            let paragraph_key = ParagraphKey {
                kind,
                geometry: ParagraphGeometry {
                    width: (!self.mode.single_line()).then_some(width),
                    inset: indent,
                    line_height,
                    picture: picture.as_ref().map(Picture::bounds),
                },
                marked,
                placeholder,
            };
            let shape = previous
                .next()
                .flatten()
                .filter(|old| old.matches(&paragraph_key, units));
            let shaped = shape.or_else(|| {
                let text = if placeholder {
                    match self.mode {
                        Mode::Body => self.body_placeholder,
                        Mode::Title => "Untitled post",
                        Mode::Note => "Click to type a note; Enter to send",
                        Mode::Article => "",
                        Mode::Search(placeholder) => placeholder,
                        Mode::Find => "Find text in this post…",
                    }
                    .into()
                } else {
                    self.buffer.text(range.clone())
                };
                let run = |marks: Marks, linked: bool, composed: bool| {
                    let mut font = style.font();
                    if marks.bold || heading {
                        font.weight = FontWeight::SEMIBOLD;
                    }
                    if marks.italic || kind == BlockKind::Quote {
                        font.style = FontStyle::Italic;
                    }
                    #[cfg(target_os = "windows")]
                    if kind == BlockKind::Code {
                        font.family = "Consolas".into();
                    }
                    TextRun {
                        len: 0,
                        font,
                        color: if placeholder {
                            rgb(self.palette.muted).into()
                        } else if let Some(color) = marks.text_color {
                            rgb(color.rgb()).into()
                        } else if linked {
                            rgb(self.palette.link).into()
                        } else {
                            style.color
                        },
                        background_color: marks
                            .highlight_color
                            .or(marks.highlight.then_some(ColorTarget::LEGACY_HIGHLIGHT))
                            .map(|color| rgb(color.rgb()).into()),
                        underline: (composed || marks.underline || linked).then_some(
                            UnderlineStyle {
                                color: None,
                                thickness: px(1.),
                                wavy: false,
                            },
                        ),
                        strikethrough: marks.strike.then_some(StrikethroughStyle {
                            color: None,
                            thickness: px(1.),
                        }),
                    }
                };
                let mut runs: Vec<TextRun> = Vec::new();
                let mut last = None;
                if placeholder {
                    let mut run = run(Marks::default(), false, false);
                    run.len = text.len();
                    runs.push(run);
                } else {
                    for (local, unit) in units.iter().enumerate() {
                        let Unit::Text(ch, style) = *unit else {
                            continue;
                        };
                        let composition = paragraph_key
                            .marked
                            .as_ref()
                            .is_some_and(|r| r.contains(&local));
                        if last != Some((style, composition)) {
                            runs.push(run(style.marks, style.link.is_some(), composition));
                            last = Some((style, composition));
                        }
                        runs.last_mut().unwrap().len += ch.len_utf8();
                    }
                }
                let (parts, picture_top) = shape_paragraph(
                    &text,
                    runs,
                    font_size,
                    units.len(),
                    &paragraph_key.geometry,
                    w,
                )?;
                Some(ShapedParagraph {
                    key: paragraph_key,
                    units: units.to_vec(),
                    parts,
                    picture_top,
                })
            });
            if let Some(shaped) = &shaped {
                if let Some(picture) = &mut picture {
                    picture.top = shaped.picture_top;
                }
                let line = Line {
                    range,
                    parts: shaped.parts.clone(),
                    kind,
                    top: height,
                    line_height,
                    number: (number != 0).then_some(number),
                    picture,
                };
                height += line.height();
                if article_title {
                    height += px(14.);
                } else if line.picture.is_some()
                    || self.mode == Mode::Article && (kind == BlockKind::Paragraph || heading)
                {
                    height += px(9.);
                }
                lines.push(line);
            }
            paragraphs.push(shaped);
        }
        if self.mode == Mode::Body && lines.last().is_some_and(|line| line.picture.is_some()) {
            // Even when a tall picture fills the viewport, keep space to click
            // after it without adding an empty paragraph to the saved article.
            height += base_line_height;
        }
        let flow = Rc::new(Flow { lines, height });
        self.shapes.replace(Some(ParagraphShapes {
            style: style.clone(),
            rem: key.rem,
            paragraphs,
        }));
        self.flow.replace(Some((key, flow.clone())));
        flow
    }

    fn layout(
        &self,
        bounds: Bounds<Pixels>,
        style: &TextStyle,
        base_line_height: Pixels,
        w: &mut Window,
    ) -> Layout {
        let mut layout = Layout {
            bounds,
            flow: self.flow(bounds.size.width, style, base_line_height, w),
            scroll: self.scroll,
            shift: px(0.),
            painted_pictures: HashMap::new(),
        };
        if let Some((target, y)) = self.scroll_pin
            && let Some(line) = layout.line(target)
        {
            layout.scroll = line.top - y;
        }
        if let Some(caret) = layout.caret(self.buffer.caret) {
            if self.mode == Mode::Body && self.reveal {
                if caret.top() < bounds.top() {
                    layout.scroll -= bounds.top() - caret.top();
                } else if caret.bottom() > bounds.bottom() {
                    layout.scroll += caret.bottom() - bounds.bottom();
                }
            } else if self.mode.single_line() && caret.right() > bounds.right() {
                layout.shift = caret.right() - bounds.right();
            }
        }
        layout.scroll = layout.scroll.clamp(px(0.), layout.max_scroll());
        layout
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.decoded_range(range);
        *actual = Some(self.buffer.to_utf16(range.start)..self.buffer.to_utf16(range.end));
        Some(self.buffer.text(range))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let r = self.buffer.selection();
        Some(UTF16Selection {
            range: self.buffer.to_utf16(r.start)..self.buffer.to_utf16(r.end),
            reversed: self.buffer.caret < self.buffer.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.decoded_range(range);
        self.buffer.anchor = range.start;
        self.select(range.end, true, w, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.to_utf16(self.buffer.units.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked
            .as_ref()
            .map(|r| self.buffer.to_utf16(r.start)..self.buffer.to_utf16(r.end))
    }

    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.changed(w, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.input_range(range);
        if self.mode == Mode::Body
            && self.marked.is_none()
            && range.is_empty()
            && text == " "
            && let Some(change) = self.buffer.apply_markdown_prefix(range.start)
        {
            self.typing = None;
            self.record(vec![change], false);
            self.changed(w, cx);
            return;
        }
        let continuation = self.continuation(range.start, text);
        if self.replace(range, text, continuation, self.marked.is_some()) {
            self.marked = None;
            self.changed(w, cx);
        } else {
            cx.notify();
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.input_range(range);
        let start = range.start;
        let continuation = self.continuation(start, text);
        if self.replace(range, text, continuation, self.marked.is_some()) {
            let end = self.buffer.caret;
            self.marked = (start != end).then_some(start..end);
            if let Some(selected) = selected {
                let origin = self.buffer.to_utf16(start);
                let units = self.buffer.to_utf16(end) - origin;
                self.buffer.anchor = self.buffer.from_utf16(origin + selected.start.min(units));
                self.buffer.caret = self.buffer.from_utf16(origin + selected.end.min(units));
            }
            self.changed(w, cx);
        } else {
            cx.notify();
        }
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = self.decoded_range(range);
        layout
            .fragments(range.clone(), layout.bounds)
            .into_iter()
            .next()
            .or_else(|| layout.caret(range.start))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.buffer.to_utf16(self.hit(position)))
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let editable = self.mode != Mode::Article;
        let menu = self.menu.filter(|_| focused);
        let formatting = if focused
            && self.mode == Mode::Body
            && !self.dragging
            && self.marked.is_none()
            && menu.is_none()
        {
            self.layout.as_ref().and_then(|layout| {
                let selection = self.buffer.selection();
                if selection.is_empty() {
                    return None;
                }
                let spans = layout.fragments(selection, layout.bounds);
                let first = spans.first()?;
                let last = spans.last()?;
                let above = first.origin.y - px(42.);
                let below = last.origin.y + last.size.height + px(5.);
                let y = if above >= px(0.) {
                    above
                } else if below + px(40.) < window.viewport_size().height {
                    below
                } else {
                    return None;
                };
                Some(point(first.origin.x, y))
            })
        } else {
            None
        };
        let label = self
            .label
            .as_deref()
            .unwrap_or(match self.mode {
                Mode::Title => "Title",
                Mode::Body => "Article body",
                Mode::Article => "Article",
                Mode::Note => "Note",
                Mode::Search(hint) => hint,
                Mode::Find => "Find",
            })
            .to_owned();
        div()
            .id("field-input")
            .track_focus(&self.focus)
            .role(if editable {
                gpui::Role::TextInput
            } else {
                gpui::Role::Document
            })
            .aria_label(label)
            .when(window.is_a11y_active(), |el| el.aria_value(self.text()))
            .key_context(match self.mode {
                Mode::Body => "CrabTimeField CrabTimeBody",
                Mode::Note => "CrabTimeField CrabTimeNote",
                Mode::Find => "CrabTimeField CrabTimeFind",
                _ => "CrabTimeField",
            })
            .tab_index(0)
            .cursor_text()
            .w_full()
            .min_w(px(0.))
            .px_3()
            .py_2()
            .border_1()
            .border_color(gpui::transparent_black())
            .when(editable, |el| {
                el.bg(rgb(self.palette.surface))
                    .border_color(rgb(if focused {
                        self.palette.accent
                    } else {
                        self.palette.border
                    }))
                    .rounded_md()
            })
            .on_scroll(cx.listener(Self::wheel))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_click))
            .on_action(cx.listener(|s, _: &Left, w, cx| s.move_horizontal(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &Right, w, cx| s.move_horizontal(true, false, w, cx)))
            .on_action(
                cx.listener(|s, _: &SelectLeft, w, cx| s.move_horizontal(false, true, w, cx)),
            )
            .on_action(
                cx.listener(|s, _: &SelectRight, w, cx| s.move_horizontal(true, true, w, cx)),
            )
            .on_action(cx.listener(|s, _: &WordLeft, w, cx| s.move_word(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &WordRight, w, cx| s.move_word(true, false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectWordLeft, w, cx| s.move_word(false, true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectWordRight, w, cx| s.move_word(true, true, w, cx)))
            .on_action(cx.listener(|s, _: &Up, w, cx| s.move_vertical(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &Down, w, cx| s.move_vertical(true, false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectUp, w, cx| s.move_vertical(false, true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectDown, w, cx| s.move_vertical(true, true, w, cx)))
            .on_action(cx.listener(|s, _: &Home, w, cx| s.move_to_edge(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &End, w, cx| s.move_to_edge(true, false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectHome, w, cx| s.move_to_edge(false, true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectEnd, w, cx| s.move_to_edge(true, true, w, cx)))
            .on_action(cx.listener(|s, _: &StartDocument, w, cx| s.select(0, false, w, cx)))
            .on_action(
                cx.listener(|s, _: &EndDocument, w, cx| {
                    s.select(s.buffer.units.len(), false, w, cx)
                }),
            )
            .on_action(cx.listener(|s, _: &SelectAll, w, cx| s.select_all(w, cx)))
            .on_action(cx.listener(|s, _: &Copy, w, cx| s.clipboard(false, w, cx)))
            .on_action(cx.listener(|s, _: &CloseMenu, _, cx| {
                if s.image_drag.is_some() {
                    s.cancel_picture_drag(cx);
                } else if s.menu.is_some() {
                    s.close_menu(cx);
                } else {
                    cx.propagate();
                }
            }))
            .when(editable, |el| {
                el.on_action(cx.listener(|s, _: &Backspace, w, cx| s.erase(false, w, cx)))
                    .on_action(cx.listener(|s, _: &Delete, w, cx| s.erase(true, w, cx)))
                    .on_action(cx.listener(|s, _: &Newline, w, cx| s.new_paragraph(w, cx)))
                    .on_action(cx.listener(|s, _: &Undo, w, cx| s.restore(false, w, cx)))
                    .on_action(cx.listener(|s, _: &Redo, w, cx| s.restore(true, w, cx)))
                    .on_action(cx.listener(|s, _: &Bold, _, cx| s.toggle(Mark::Bold, cx)))
                    .on_action(cx.listener(|s, _: &Italic, _, cx| s.toggle(Mark::Italic, cx)))
                    .on_action(cx.listener(|s, _: &Underline, _, cx| s.toggle(Mark::Underline, cx)))
                    .on_action(cx.listener(|s, _: &Strike, _, cx| s.toggle(Mark::Strike, cx)))
                    .on_action(cx.listener(|s, _: &Highlight, _, cx| s.toggle(Mark::Highlight, cx)))
                    .on_action(cx.listener(|s, _: &Cut, w, cx| s.clipboard(true, w, cx)))
                    .on_action(cx.listener(|s, _: &Paste, w, cx| s.paste(w, cx)))
            })
            .child(Surface {
                field: cx.entity(),
                mode: self.mode,
            })
            .when_some(menu, |el, position| {
                el.child(self.render_menu(position, cx))
            })
            .when_some(formatting, |el, pos| {
                el.child(deferred(
                    anchored().position(pos).snap_to_window().child(
                        div()
                            .flex()
                            .occlude()
                            .p_1()
                            .gap_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(self.palette.border))
                            .bg(rgb(self.palette.surface))
                            .children(
                                [
                                    (Mark::Bold, "B", "Bold"),
                                    (Mark::Italic, "I", "Italic"),
                                    (Mark::Underline, "U", "Underline"),
                                    (Mark::Strike, "S", "Strike"),
                                ]
                                .into_iter()
                                .map(|(mark, face, name)| {
                                    div()
                                        .id(format!("selection-{name}"))
                                        .aria_label(name)
                                        .role(gpui::Role::Button)
                                        .text_sm()
                                        .px_2()
                                        .py_1()
                                        .cursor_pointer()
                                        .text_color(rgb(if self.mark_active(mark) {
                                            self.palette.accent
                                        } else {
                                            self.palette.muted
                                        }))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |field, _, w, cx| {
                                                w.prevent_default();
                                                cx.stop_propagation();
                                                field.toggle(mark, cx);
                                            }),
                                        )
                                        .child(face)
                                }),
                            ),
                    ),
                ))
            })
    }
}

impl Field {
    fn render_menu(&self, position: Point<Pixels>, cx: &Context<Self>) -> impl IntoElement {
        let selected = !self.buffer.selection().is_empty();
        let item = |label, enabled, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            div()
                .id(label)
                .px_3()
                .py_1()
                .rounded_md()
                .text_color(rgb(if enabled { 0xeaf1f8 } else { 0x8293a5 }))
                .when(enabled, |el| {
                    el.cursor_pointer()
                        .hover(|el| el.bg(rgb(0x2c4054)))
                        .on_click(cx.listener(move |field, _, w, cx| {
                            field.close_menu(cx);
                            run(field, w, cx);
                        }))
                })
                .child(label)
        };
        deferred(
            anchored().position(position).snap_to_window().child(
                div()
                    .occlude()
                    .w(px(144.))
                    .p_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(0x526174))
                    .bg(rgb(0x1b2634))
                    .text_sm()
                    .on_mouse_down_out(cx.listener(|field, _, _, cx| field.close_menu(cx)))
                    .when(self.mode != Mode::Article, |el| {
                        el.child(item("Cut", selected, |f, w, cx| f.clipboard(true, w, cx)))
                    })
                    .child(item("Copy", selected, |f, w, cx| f.clipboard(false, w, cx)))
                    .when(self.mode != Mode::Article, |el| {
                        el.child(item("Paste", true, Self::paste))
                    })
                    .child(item(
                        "Select All",
                        !self.buffer.units.is_empty(),
                        Self::select_all,
                    )),
            ),
        )
    }
}

/// The same shaped text drives painting, hit testing and selection in both the
/// editor and the published article. Only articles grow to their content height.
struct Surface {
    field: Entity<Field>,
    mode: Mode,
}

impl Element for Surface {
    type RequestLayoutState = ();
    type PrepaintState = Option<Layout>;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        w: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let height = match self.mode {
            Mode::Article => None,
            Mode::Body => Some((w.viewport_size().height * 0.72).clamp(px(460.), px(1000.))),
            _ => Some(w.line_height()),
        };
        let style = Style {
            size: size(relative(1.).into(), height.map_or(gpui::auto(), Into::into)),
            ..Style::default()
        };
        let id = if height.is_some() {
            w.request_layout(style, [], cx)
        } else {
            let field = self.field.clone();
            let text_style = w.text_style();
            let line_height = w.line_height();
            w.request_measured_layout(style, move |known, available, w, cx| {
                let width = known.width.unwrap_or_else(|| match available.width {
                    AvailableSpace::Definite(width) => width,
                    _ => w.viewport_size().width,
                });
                let bounds = Bounds::new(point(px(0.), px(0.)), size(width, px(0.)));
                let layout = field.read(cx).layout(bounds, &text_style, line_height, w);
                size(width, layout.flow.height)
            })
        };
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        w: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let field = self.field.read(cx);
        let mut layout = field.layout(bounds, &w.text_style(), w.line_height(), w);
        let mask = bounds.intersect(&w.content_mask().bounds);
        let pictures = layout
            .visible_lines(mask)
            .iter()
            .filter_map(|line| {
                let picture = line.picture.as_ref()?;
                let asset = field.image_asset(picture.id)?;
                let alt = field.buffer.image(picture.id).alt.clone();
                let slot = layout.picture_slot(line, picture);
                let key = Arc::as_ptr(&field.buffer.image(picture.id).bytes) as usize;
                Some((line.range.start, asset, alt, slot, key))
            })
            .collect::<Vec<_>>();
        let mut ratios = Vec::new();
        for (start, asset, alt, slot, key) in pictures {
            let (bounds, content) = match w.use_asset::<AttachedImage>(&asset, cx) {
                Some(Some(decoded)) if decoded.frame_count() > 0 => {
                    let dimensions = decoded.size(0);
                    let ratio =
                        u32::from(dimensions.width) as f32 / u32::from(dimensions.height) as f32;
                    if ratio.is_finite() && ratio > 0. {
                        ratios.push((key, ratio));
                    }
                    (
                        ObjectFit::Contain.get_bounds(slot, dimensions),
                        PictureContent::Image(decoded),
                    )
                }
                Some(_) => (slot, PictureContent::Alt(alt)),
                None => continue,
            };
            layout.painted_pictures.insert(
                start,
                PaintedPicture {
                    slot,
                    bounds,
                    content,
                },
            );
        }
        let field = self.field.read(cx);
        let mut cache = field.image_ratios.borrow_mut();
        let mut reflow = false;
        for (key, ratio) in ratios {
            reflow |= cache.insert(key, ratio) != Some(ratio);
        }
        if reflow {
            field.flow.borrow_mut().take();
            w.request_animation_frame();
        }
        Some(layout)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        layout: &mut Self::PrepaintState,
        w: &mut Window,
        cx: &mut App,
    ) {
        let layout = layout.take().unwrap();
        let field = self.field.read(cx);
        let palette = field.palette;
        let focus = field.focus.clone();
        let selection = field.buffer.selection();
        let caret = field.buffer.caret;
        let remote_cursors = field.remote_cursors.clone();
        let selected_picture = field
            .selected_picture
            .zip(field.paragraph_image().map(|image| image.side));
        let moving_picture = field.image_drag.as_ref().and_then(|drag| {
            Some((
                drag.paragraph,
                drag.resize,
                drag.original.side,
                drag.preview?,
                drag.painted.clone(),
            ))
        });
        let focused = focus.is_focused(w);
        let editable = self.mode != Mode::Article;
        if editable {
            w.handle_input(
                &focus,
                ElementInputHandler::new(bounds, self.field.clone()),
                cx,
            );
        }
        // Capture drag motion even when the pointer passes outside the hitbox.
        let drag = self.field.downgrade();
        w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
            if phase == DispatchPhase::Capture && focus.is_focused(w) {
                let _ = drag.update(cx, |field, cx| field.mouse_drag(e, w, cx));
            }
        });
        let release = self.field.downgrade();
        w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                let _ = release.update(cx, |field, cx| field.finish_picture_drag(e.position, cx));
            }
        });
        let style = w.text_style();
        let mask = bounds.intersect(&w.content_mask().bounds);
        w.with_content_mask(Some(ContentMask { bounds: mask }), |w| {
            let lines = layout.visible_lines(mask);
            for line in lines {
                let origin = layout.origin(line);
                for part in line.parts.iter() {
                    let start = origin + point(part.left, part.top);
                    let bottom = origin.y + part.bottom(line.line_height);
                    if start.y >= mask.bottom() || bottom <= mask.top() {
                        continue;
                    }
                    if line.kind == BlockKind::Code {
                        w.paint_quad(fill(
                            Bounds::new(start, size(part.right - part.left, bottom - start.y)),
                            rgb(palette.code),
                        ));
                    }
                    let _ = part.shape.paint_background(
                        start,
                        line.line_height,
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
            }
            if focused {
                for fragment in layout.fragments(selection.clone(), mask) {
                    w.paint_quad(fill(fragment, rgb(palette.selection)));
                }
            }
            for line in lines {
                let origin = layout.origin(line);
                match line.kind {
                    BlockKind::Bullet | BlockKind::Numbered => {
                        let first = &line.parts[0];
                        let marker = line
                            .number
                            .map_or_else(|| "•".to_owned(), |n| format!("{n}."));
                        let run = TextRun {
                            len: marker.len(),
                            font: style.font(),
                            color: rgb(palette.warning).into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let marker = w.text_system().shape_line(
                            marker.into(),
                            style.font_size.to_pixels(w.rem_size()),
                            &[run],
                            None,
                        );
                        let _ = marker.paint(
                            origin + point(first.left, first.top)
                                - point(
                                    px(18. + line.number.map_or(0., |n| n.ilog10() as f32 * 8.)),
                                    px(0.),
                                ),
                            line.line_height,
                            TextAlign::Left,
                            None,
                            w,
                            cx,
                        );
                    }
                    _ => {}
                }
                for part in line.parts.iter() {
                    let start = origin + point(part.left, part.top);
                    let bottom = origin.y + part.bottom(line.line_height);
                    if start.y >= mask.bottom() || bottom <= mask.top() {
                        continue;
                    }
                    if line.kind == BlockKind::Quote {
                        w.paint_quad(fill(
                            Bounds::new(
                                start - point(px(17.), px(0.)),
                                size(px(2.), bottom - start.y),
                            ),
                            rgb(palette.accent),
                        ));
                    }
                    if line.picture.is_some() {
                        let clip =
                            Bounds::from_corners(start, point(origin.x + part.right, bottom));
                        w.with_content_mask(
                            Some(ContentMask {
                                bounds: mask.intersect(&clip),
                            }),
                            |w| {
                                let _ = part.shape.paint(
                                    start,
                                    line.line_height,
                                    TextAlign::Left,
                                    None,
                                    w,
                                    cx,
                                );
                            },
                        );
                    } else {
                        let _ =
                            part.shape
                                .paint(start, line.line_height, TextAlign::Left, None, w, cx);
                    }
                }
            }
            for line in lines {
                let Some(picture) = layout.painted_pictures.get(&line.range.start) else {
                    continue;
                };
                if moving_picture
                    .as_ref()
                    .is_some_and(|(start, ..)| *start == line.range.start)
                {
                    continue;
                }
                // Use the same rectangle for hit testing and painting.
                picture.paint(picture.slot, picture.bounds, mask, &style, w, cx);
                if let Some((start, side)) = selected_picture
                    && line.range.start == start
                {
                    let accent = rgb(palette.accent);
                    picture_outline(picture.bounds, accent.into(), w);
                    w.paint_quad(fill(Field::resize_handle(picture.bounds, side), accent));
                }
            }
            for (at, label) in &remote_cursors {
                if let Some(caret) = layout.caret(*at)
                    && caret.bottom() > mask.top()
                    && caret.top() < mask.bottom()
                {
                    let mint = rgb(palette.link);
                    w.paint_quad(fill(caret, mint));
                    let run = TextRun {
                        len: label.len(),
                        font: style.font(),
                        color: mint.into(),
                        background_color: Some(rgb(palette.overlay).into()),
                        underline: None,
                        strikethrough: None,
                    };
                    let badge =
                        w.text_system()
                            .shape_line(label.clone().into(), px(10.), &[run], None);
                    let _ = badge.paint(
                        caret.origin + point(px(3.), -px(10.)),
                        px(11.),
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
            }
            if editable
                && focused
                && selection.is_empty()
                && selected_picture.is_none()
                && let Some(caret) = layout.caret(caret)
            {
                w.paint_quad(fill(caret, rgb(palette.accent)));
            }
            if layout.max_scroll() > px(0.) {
                let h = bounds.size.height;
                let thumb = (h * (h / layout.flow.height)).max(px(10.)).min(h);
                let y = bounds.top() + (h - thumb) * (layout.scroll / layout.max_scroll());
                w.paint_quad(fill(
                    Bounds::new(point(bounds.right() - px(3.), y), size(px(3.), thumb)),
                    rgb(0x475d72),
                ));
            }
            if let Some((paragraph, resize, side, preview, picture)) = moving_picture {
                // Paint the preview on top, without rewrapping any text until release.
                picture.paint(preview.picture, preview.picture, mask, &style, w, cx);
                let pink = rgb(palette.accent);
                if resize {
                    picture_outline(preview.picture, pink.into(), w);
                    w.paint_quad(fill(Field::resize_handle(preview.picture, side), pink));
                } else if let Some((target, _)) = layout.drop_target(preview.picture) {
                    let occupied = target.range.start != paragraph && target.picture.is_some();
                    let (color, label) = if occupied {
                        (rgb(palette.warning), "This paragraph already has an image")
                    } else {
                        (rgb(palette.link), "Drop here to wrap text")
                    };
                    picture_outline(preview.picture, color.into(), w);
                    let y = layout
                        .origin(target)
                        .y
                        .clamp(mask.top(), (mask.bottom() - px(20.)).max(mask.top()));
                    w.paint_quad(fill(
                        Bounds::new(point(mask.left(), y), size(mask.size.width, px(1.))),
                        color,
                    ));
                    let text = w.text_system().shape_line(
                        label.into(),
                        px(12.),
                        &[TextRun {
                            len: label.len(),
                            font: style.font(),
                            color: color.into(),
                            background_color: Some(rgb(palette.overlay).into()),
                            underline: None,
                            strikethrough: None,
                        }],
                        None,
                    );
                    let _ = text.paint(
                        point(mask.left() + px(4.), y + px(3.)),
                        px(16.),
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
            }
        });
        self.field.update(cx, |field, _| {
            field.scroll = layout.scroll;
            field.layout = Some(layout);
            field.reveal = false;
            field.scroll_pin = None;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gesture(side: ImageSide, resize: bool) -> ImageDrag {
        let editor = Bounds::new(point(px(10.), px(15.)), size(px(400.), px(460.)));
        let picture = Bounds::new(
            point(
                editor.left() + Picture::aligned_left(side, px(280.)),
                px(35.),
            ),
            size(px(120.), px(60.)),
        );
        ImageDrag {
            paragraph: 0,
            start: picture.origin + point(px(15.), px(10.)),
            painted: PaintedPicture {
                slot: picture,
                bounds: picture,
                content: PictureContent::Alt("fixture".into()),
            },
            editor,
            original: ImageAttachment {
                bytes: Arc::default(),
                alt: String::new(),
                side,
                width_percent: 30,
            },
            resize,
            preview: None,
        }
    }

    #[test]
    fn image_follows_the_grab_in_both_directions_without_snapping() {
        let drag = gesture(ImageSide::Left, false);
        assert!(drag.at(drag.start + point(px(3.), px(0.))).is_none());
        for (x, left) in [(55., 65.), (100., 110.), (240., 250.), (300., 290.)] {
            let preview = drag.at(drag.start + point(px(x), px(42.))).unwrap();
            assert_eq!(preview.picture.left(), px(left));
            assert_eq!(preview.picture.top(), px(77.));
            assert_eq!(preview.width_percent, 30);
        }
    }

    #[test]
    fn resize_keeps_the_alignment_aspect_ratio_and_width_limits() {
        for (side, horizontal) in [
            (ImageSide::Left, 40.),
            (ImageSide::Center, 20.),
            (ImageSide::Right, -40.),
        ] {
            let drag = gesture(side, true);
            let resized = drag.at(drag.start + point(px(horizontal), px(0.))).unwrap();
            assert_eq!(resized.width_percent, 40);
            assert_eq!(resized.picture.size, size(px(160.), px(80.)));
            assert_eq!(
                resized.picture.left(),
                drag.editor.left() + Picture::aligned_left(side, px(240.))
            );
            let diagonal = drag.at(drag.start + point(px(1.), px(20.))).unwrap();
            assert_eq!(diagonal.picture, resized.picture);
            assert_eq!(
                drag.at(drag.start + point(px(0.), px(600.)))
                    .unwrap()
                    .width_percent,
                65
            );
            assert_eq!(
                drag.at(drag.start + point(px(0.), -px(600.)))
                    .unwrap()
                    .width_percent,
                15
            );
        }
    }

    #[test]
    fn shape_cache_checks_text_wrap_width_and_composition() {
        let units = Buffer::from_title("🦀").units;
        let mut key = ParagraphKey {
            kind: BlockKind::Paragraph,
            geometry: ParagraphGeometry {
                width: Some(px(400.)),
                inset: px(0.),
                line_height: px(20.),
                picture: None,
            },
            marked: None,
            placeholder: false,
        };
        let cached = ShapedParagraph {
            key: key.clone(),
            units: units.clone(),
            parts: Rc::default(),
            picture_top: px(0.),
        };
        assert!(cached.matches(&key, &units));
        assert!(!cached.matches(&key, &Buffer::from_title("🦀!").units));
        key.geometry.width = Some(px(300.));
        assert!(!cached.matches(&key, &units));
        key.geometry.width = Some(px(400.));
        key.marked = Some(0..1);
        assert!(!cached.matches(&key, &units));
    }

    fn photo_layout(side: ImageSide, next_paragraph: bool) -> Layout {
        let x = if side == ImageSide::Left { 0. } else { 120. };
        let (row_left, row_right) = if side == ImageSide::Left {
            (90., 200.)
        } else {
            (0., 110.)
        };
        let mut lines = vec![Line {
            range: 0..3,
            parts: vec![TextPart {
                range: 0..3,
                shape: Default::default(),
                left: px(row_left),
                right: px(row_right),
                top: px(0.),
            }]
            .into(),
            kind: BlockKind::Paragraph,
            top: px(0.),
            line_height: px(20.),
            number: None,
            picture: Some(Picture {
                id: 0,
                left: px(x),
                top: px(0.),
                width: px(80.),
                height: px(80.),
            }),
        }];
        if next_paragraph {
            lines.push(Line {
                range: 4..4,
                parts: vec![TextPart {
                    range: 0..0,
                    shape: Default::default(),
                    left: px(0.),
                    right: px(200.),
                    top: px(0.),
                }]
                .into(),
                kind: BlockKind::Paragraph,
                top: px(89.),
                line_height: px(20.),
                number: None,
                picture: None,
            });
        }
        Layout {
            bounds: Bounds::new(point(px(30.), px(50.)), size(px(200.), px(95.))),
            scroll: px(10.),
            flow: Rc::new(Flow {
                lines,
                height: px(110.),
            }),
            shift: px(0.),
            painted_pictures: HashMap::from([(
                0,
                // A wide image is letterboxed inside an 80×80 slot.
                PaintedPicture {
                    slot: Bounds::new(point(px(30. + x), px(40.)), size(px(80.), px(80.))),
                    bounds: Bounds::new(point(px(30. + x), px(70.)), size(px(80.), px(20.))),
                    content: PictureContent::Alt("Test".into()),
                },
            )]),
        }
    }

    #[test]
    fn blank_space_after_text_or_below_the_painted_image_targets_the_next_paragraph() {
        for (side, photo_x, text_x) in [(ImageSide::Left, 60., 170.), (ImageSide::Right, 180., 70.)]
        {
            let layout = photo_layout(side, true);
            assert_eq!(
                layout.hit(point(px(photo_x), px(80.))),
                Hit::Picture {
                    paragraph: 0,
                    caret: 3
                }
            );
            assert_eq!(layout.hit(point(px(photo_x), px(95.))), Hit::Text(4));
            assert_eq!(layout.hit(point(px(text_x), px(65.))), Hit::Text(4));
            assert_eq!(layout.hit(point(px(photo_x), px(125.))), Hit::Text(4));
            assert_eq!(layout.hit(point(px(text_x), px(134.))), Hit::Text(4));
        }
    }

    #[test]
    fn blank_space_below_a_final_image_offers_a_new_paragraph() {
        let layout = photo_layout(ImageSide::Left, false);
        assert_eq!(
            layout.hit(point(px(60.), px(80.))),
            Hit::Picture {
                paragraph: 0,
                caret: 3
            }
        );
        assert_eq!(
            layout.hit(point(px(60.), px(95.))),
            Hit::BelowLastPicture(3)
        );
        assert_eq!(
            layout.hit(point(px(170.), px(140.))),
            Hit::BelowLastPicture(3)
        );
    }

    #[test]
    fn drop_reanchors_to_the_destination_paragraph_with_responsive_coordinates() {
        let layout = photo_layout(ImageSide::Left, true);
        let preview = Bounds::new(point(px(75.), px(139.)), size(px(80.), px(20.)));
        let (paragraph, side) = layout.drop_target(preview).unwrap();
        assert_eq!(paragraph.range.start, 4);
        assert_eq!(
            side,
            ImageSide::Free(ImagePosition {
                horizontal: 3750,
                vertical: 500
            })
        );
        let image = ImageAttachment {
            bytes: Arc::new(Vec::new()),
            alt: "Photo".into(),
            side,
            width_percent: 40,
        };
        let photo = Picture::place(0, &image, px(400.), 4., px(24.));
        assert_eq!(
            photo.bounds(),
            Bounds::new(point(px(90.), px(12.)), size(px(160.), px(40.)))
        );
    }
}
