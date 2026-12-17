use super::buffer::{Buffer, Mark, Unit};
use crabtime_domain::blog::{BlockKind, Document, Marks};
use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, ContentMask, Context, DispatchPhase, Element,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, FontStyle, FontWeight,
    GlobalElementId, InspectorElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, Style, TextAlign, TextRun, TextStyle,
    UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, anchored, deferred, div, fill,
    point, prelude::*, px, relative, rgb, size,
};
use std::ops::Range;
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
        KeyBinding::new("ctrl-z", Undo, FIELD),
        KeyBinding::new("ctrl-shift-z", Redo, FIELD),
        KeyBinding::new("ctrl-y", Redo, FIELD),
        KeyBinding::new("ctrl-b", Bold, FIELD),
        KeyBinding::new("ctrl-i", Italic, FIELD),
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
    shape: WrappedLine,
    kind: BlockKind,
    left: Pixels,
    top: Pixels,
    line_height: Pixels,
}

impl Line {
    fn point(&self, index: usize) -> Point<Pixels> {
        let local = index.clamp(self.range.start, self.range.end) - self.range.start;
        let byte = self
            .shape
            .text
            .char_indices()
            .nth(local)
            .map_or(self.shape.text.len(), |(i, _)| i);
        self.shape
            .position_for_index(byte, self.line_height)
            .unwrap_or_default()
    }

    fn height(&self) -> Pixels {
        self.shape.size(self.line_height).height
    }

    fn hit(&self, position: Point<Pixels>) -> usize {
        if self.range.is_empty() {
            return self.range.start;
        }
        let index = self
            .shape
            .closest_index_for_position(
                point(
                    position.x,
                    position.y.clamp(px(0.), self.height() - px(0.1)),
                ),
                self.line_height,
            )
            .unwrap_or_else(|edge| edge);
        self.range.start + self.shape.text[..index].chars().count()
    }
}

struct Layout {
    bounds: Bounds<Pixels>,
    lines: Vec<Line>,
    scroll: Pixels,
    height: Pixels,
    shift: Pixels,
}

impl Layout {
    fn origin(&self, line: &Line) -> Point<Pixels> {
        self.bounds.origin + point(line.left - self.shift, line.top - self.scroll)
    }

    fn line(&self, index: usize) -> Option<&Line> {
        self.lines.iter().find(|line| index <= line.range.end)
    }

    fn caret(&self, index: usize) -> Option<Bounds<Pixels>> {
        let line = self.line(index)?;
        Some(Bounds::new(
            self.origin(line) + line.point(index),
            size(px(2.), line.line_height),
        ))
    }

    fn hit(&self, position: Point<Pixels>) -> usize {
        let y = position.y - self.bounds.top() + self.scroll;
        let Some(line) = self.lines.iter().find(|line| y < line.top + line.height()) else {
            return self.lines.last().map_or(0, |line| line.range.end);
        };
        line.hit(position - self.origin(line))
    }

    fn max_scroll(&self) -> Pixels {
        (self.height - self.bounds.size.height).max(px(0.))
    }

    fn fragments(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut result = Vec::new();
        for line in &self.lines {
            if range.start > line.range.end || range.end <= line.range.start {
                continue;
            }
            let origin = self.origin(line);
            let from = line.point(range.start);
            let to = line.point(range.end);
            let crosses_break = range.end > line.range.end;
            let mut y = from.y;
            while y <= to.y {
                let left = if y == from.y { from.x } else { px(0.) };
                let right = if y == to.y {
                    to.x + if crosses_break { px(6.) } else { px(0.) }
                } else {
                    self.bounds.right() - origin.x - px(8.)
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
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Title,
    Body,
    Article,
    Note,
}

impl Mode {
    fn single_line_limit(self) -> Option<(usize, &'static str)> {
        match self {
            Self::Title => Some((
                crabtime_domain::blog::MAX_TITLE_CHARS,
                "The title can have at most 100 characters.",
            )),
            Self::Note => Some((
                crabtime_domain::MAX_NOTE_CHARS,
                "The note can have at most 160 characters.",
            )),
            _ => None,
        }
    }
}

pub(crate) struct Field {
    pub focus: FocusHandle,
    buffer: Buffer,
    mode: Mode,
    typing: Option<Marks>,
    marked: Option<Range<usize>>,
    layout: Option<Layout>,
    scroll: Pixels,
    reveal: bool,
    preferred_x: Option<Pixels>,
    undo: Vec<Buffer>,
    redo: Vec<Buffer>,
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
        let mut buffer = Buffer::from_title(title);
        let body = Buffer::from_document(document);
        let (_, first_kind) = body.paragraph(0);
        buffer.units.push(Unit::Break(first_kind));
        buffer.units.extend(body.units);
        Self::new(buffer, Mode::Article, cx)
    }

    pub fn note(cx: &mut Context<Self>) -> Self {
        Self::new(Buffer::default(), Mode::Note, cx)
    }

    pub fn clear_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.buffer = Buffer::default();
        self.undo.clear();
        self.redo.clear();
        self.marked = None;
        self.issue = None;
        self.changed(window, cx);
    }

    fn new(buffer: Buffer, mode: Mode, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            buffer,
            mode,
            typing: None,
            marked: None,
            layout: None,
            scroll: px(0.),
            reveal: false,
            preferred_x: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dragging: false,
            menu: None,
            issue: None,
        }
    }

    pub fn text(&self) -> String {
        self.buffer.text(0..self.buffer.units.len())
    }

    pub fn document(&self) -> Document {
        self.buffer.document()
    }

    pub fn kind(&self) -> Option<BlockKind> {
        self.buffer.selection_kind()
    }

    pub fn set_kind(&mut self, kind: BlockKind, cx: &mut Context<Self>) {
        if self.mode == Mode::Body && self.kind() != Some(kind) {
            self.checkpoint();
            self.buffer.set_kind(kind);
            self.reveal = true;
            cx.notify();
        }
    }

    fn typing_marks(&self) -> Marks {
        self.typing
            .unwrap_or_else(|| self.buffer.near_caret_marks())
    }

    pub(super) fn mark_active(&self, mark: Mark) -> bool {
        self.buffer.mark_active(mark, self.typing_marks())
    }

    pub(super) fn toggle(&mut self, mark: Mark, cx: &mut Context<Self>) {
        if self.mode != Mode::Body {
            return;
        }
        let enable = !self.mark_active(mark);
        if self.buffer.selection().is_empty() {
            let mut marks = self.typing_marks();
            *mark.get_mut(&mut marks) = enable;
            self.typing = Some(marks);
        } else {
            self.checkpoint();
            self.buffer.set_mark(mark, enable);
            self.typing = None;
        }
        cx.notify();
    }

    pub fn clear_formatting(&mut self, cx: &mut Context<Self>) {
        self.checkpoint();
        self.buffer.set_kind(BlockKind::Paragraph);
        self.buffer.reset_marks();
        self.typing = Some(Marks::default());
        self.reveal = true;
        cx.notify();
    }

    fn checkpoint(&mut self) {
        const HISTORY: usize = 48;
        if self.undo.len() == HISTORY {
            self.undo.remove(0);
        }
        self.undo.push(self.buffer.clone());
        self.redo.clear();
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
        if let Some(next) = source.pop() {
            target.push(std::mem::replace(&mut self.buffer, next));
            self.marked = None;
            self.typing = None;
            self.issue = None;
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
        self.typing = None;
        self.reveal = true;
        self.preferred_x = None;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn neighbor(&self, forward: bool) -> usize {
        let text = self.text();
        let byte: usize = self.buffer.units[..self.buffer.caret]
            .iter()
            .map(|u| u.ch().len_utf8())
            .sum();
        let mut boundaries = text.grapheme_indices(true).map(|(i, _)| i);
        let offset = if forward {
            boundaries.find(|i| *i > byte).unwrap_or(text.len())
        } else {
            boundaries.rev().find(|i| *i < byte).unwrap_or(0)
        };
        text[..offset].chars().count()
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
            caret.bottom() + px(1.)
        } else {
            caret.top() - px(1.)
        };
        let at = if y < layout.bounds.top() - layout.scroll {
            0
        } else {
            layout.hit(point(x, y))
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
        if !range.is_empty() && self.replace(range, "", BlockKind::Paragraph, true) {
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
        continuation: BlockKind,
        checkpoint: bool,
    ) -> bool {
        match self.buffer.replace(
            range,
            text,
            self.typing_marks(),
            self.mode.single_line_limit(),
            continuation,
        ) {
            Ok(next) => {
                if checkpoint {
                    self.checkpoint();
                }
                self.buffer = next;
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
        let (paragraph, kind) = self.buffer.paragraph(self.buffer.selection().start);
        if self.buffer.selection().is_empty()
            && paragraph.is_empty()
            && matches!(kind, BlockKind::Bullet | BlockKind::Quote)
        {
            self.set_kind(BlockKind::Paragraph, cx);
            return;
        }
        let continuation = match kind {
            BlockKind::Bullet | BlockKind::Quote => kind,
            _ => BlockKind::Paragraph,
        };
        if self.replace(self.buffer.selection(), "\n", continuation, true) {
            self.typing = None;
            self.changed(w, cx);
        } else {
            cx.notify();
        }
    }

    fn hit(&self, position: Point<Pixels>) -> usize {
        self.layout
            .as_ref()
            .map_or(0, |layout| layout.hit(position))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        if self.mode != Mode::Article {
            w.request_virtual_keyboard();
        }
        self.dragging = event.click_count == 1;
        let at = self.hit(event.position);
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

    fn select_all(&mut self, w: &mut Window, cx: &mut Context<Self>) {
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
        if cut && self.replace(range, "", BlockKind::Paragraph, true) {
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
        let original = self.buffer.clone();
        cx.spawn_in(w, async move |field, cx| {
            let result = clipboard.await;
            let _ = field.update_in(cx, |field, w, cx| {
                // A browser may prompt for permission. Don't paste over edits or
                // a new selection made while that prompt was open.
                if !field.focus.is_focused(w) || field.buffer != original {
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

    fn decoded_range(&self, range: Range<usize>) -> Range<usize> {
        let start = self.buffer.from_utf16(range.start);
        start..self.buffer.from_utf16(range.end).max(start)
    }

    fn layout(
        &self,
        bounds: Bounds<Pixels>,
        style: &TextStyle,
        base_line_height: Pixels,
        w: &mut Window,
    ) -> Layout {
        let mut height = px(0.);
        let mut lines = Vec::new();
        for (range, kind) in self.buffer.paragraphs() {
            let article_title = self.mode == Mode::Article && range.start == 0;
            let heading = kind == BlockKind::Heading || article_title;
            let indent = if matches!(kind, BlockKind::Bullet | BlockKind::Quote) {
                px(22.)
            } else {
                px(0.)
            };
            let placeholder = self.buffer.units.is_empty();
            let text = if placeholder {
                match self.mode {
                    Mode::Body => "Start writing your post…",
                    Mode::Title => "Untitled post",
                    Mode::Note => "Click to type a note; Enter to send",
                    Mode::Article => "",
                }
                .into()
            } else {
                self.buffer.text(range.clone())
            };
            let scale = if article_title {
                1.5
            } else if heading {
                1.33
            } else {
                1.0
            };
            let font_size = style.font_size.to_pixels(w.rem_size()) * scale;
            let line_height = base_line_height * scale;
            let run = |marks: Marks, composed: bool| {
                let mut font = style.font();
                if marks.bold || heading {
                    font.weight = FontWeight::SEMIBOLD;
                }
                if marks.italic || kind == BlockKind::Quote {
                    font.style = FontStyle::Italic;
                }
                TextRun {
                    len: 0,
                    font,
                    color: if placeholder {
                        rgb(0x8d9dac).into()
                    } else {
                        style.color
                    },
                    background_color: None,
                    underline: composed.then_some(UnderlineStyle {
                        color: None,
                        thickness: px(1.),
                        wavy: false,
                    }),
                    strikethrough: None,
                }
            };
            let mut runs: Vec<TextRun> = Vec::new();
            let mut last = None;
            if placeholder {
                let mut run = run(Marks::default(), false);
                run.len = text.len();
                runs.push(run);
            } else {
                for (local, unit) in self.buffer.units[range.clone()].iter().enumerate() {
                    let Unit::Text(ch, marks) = *unit else {
                        continue;
                    };
                    let composition = self
                        .marked
                        .as_ref()
                        .is_some_and(|r| r.contains(&(local + range.start)));
                    if last != Some((marks, composition)) {
                        runs.push(run(marks, composition));
                        last = Some((marks, composition));
                    }
                    runs.last_mut().unwrap().len += ch.len_utf8();
                }
            }
            let wrap_width = self
                .mode
                .single_line_limit()
                .is_none()
                .then(|| (bounds.size.width - indent - px(10.)).max(px(1.)));
            let Ok(shaped) =
                w.text_system()
                    .shape_text(text.into(), font_size, &runs, wrap_width, None)
            else {
                continue;
            };
            if let Some(shape) = shaped.into_iter().next() {
                let line = Line {
                    range,
                    shape,
                    kind,
                    left: indent,
                    top: height,
                    line_height,
                };
                height += line.height();
                if article_title {
                    height += px(8.);
                }
                lines.push(line);
            }
        }
        let mut layout = Layout {
            bounds,
            lines,
            scroll: self.scroll,
            height,
            shift: px(0.),
        };
        if let Some(caret) = layout.caret(self.buffer.caret) {
            if self.mode == Mode::Body && self.reveal {
                if caret.top() < bounds.top() {
                    layout.scroll -= bounds.top() - caret.top();
                } else if caret.bottom() > bounds.bottom() {
                    layout.scroll += caret.bottom() - bounds.bottom();
                }
            } else if self.mode.single_line_limit().is_some() && caret.right() > bounds.right() {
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
        if self.replace(
            self.input_range(range),
            text,
            BlockKind::Paragraph,
            self.marked.is_none(),
        ) {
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
        if self.replace(range, text, BlockKind::Paragraph, self.marked.is_none()) {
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
            .fragments(range.clone())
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
        div()
            .track_focus(&self.focus)
            .key_context(match self.mode {
                Mode::Body => "CrabTimeField CrabTimeBody",
                Mode::Note => "CrabTimeField CrabTimeNote",
                _ => "CrabTimeField",
            })
            .tab_index(0)
            .cursor_text()
            .w_full()
            .min_w(px(0.))
            .when(editable, |el| {
                el.px_3()
                    .py_2()
                    .bg(rgb(0x151f2c))
                    .border_1()
                    .border_color(rgb(if focused { 0x54c3ad } else { 0x3b4b5f }))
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
                if s.menu.is_some() {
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
            Mode::Body => Some(px(310.)),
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
                size(width, layout.height)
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
        Some(
            self.field
                .read(cx)
                .layout(bounds, &w.text_style(), w.line_height(), w),
        )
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
        let focus = field.focus.clone();
        let selection = field.buffer.selection();
        let caret = field.buffer.caret;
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
                let _ = release.update(cx, |field, _| field.dragging = false);
            }
        });
        let style = w.text_style();
        let bullet = w.text_system().shape_line(
            "•".into(),
            style.font_size.to_pixels(w.rem_size()),
            &[TextRun {
                len: "•".len(),
                font: style.font(),
                color: style.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        );
        let mask = bounds.intersect(&w.content_mask().bounds);
        w.with_content_mask(Some(ContentMask { bounds: mask }), |w| {
            if focused {
                for fragment in layout.fragments(selection.clone()) {
                    w.paint_quad(fill(fragment, rgb(0x32655e)));
                }
            }
            for line in &layout.lines {
                let origin = layout.origin(line);
                if origin.y >= mask.bottom() || origin.y + line.height() <= mask.top() {
                    continue;
                }
                match line.kind {
                    BlockKind::Bullet => {
                        let _ = bullet.paint(
                            origin - point(px(17.), px(0.)),
                            line.line_height,
                            TextAlign::Left,
                            None,
                            w,
                            cx,
                        );
                    }
                    BlockKind::Quote => {
                        w.paint_quad(fill(
                            Bounds::new(
                                origin - point(px(17.), px(0.)),
                                size(px(2.), line.height()),
                            ),
                            rgb(0x54c3ad),
                        ));
                    }
                    _ => {}
                }
                let _ = line
                    .shape
                    .paint(origin, line.line_height, TextAlign::Left, None, w, cx);
            }
            if editable
                && focused
                && selection.is_empty()
                && let Some(caret) = layout.caret(caret)
            {
                w.paint_quad(fill(caret, rgb(0x62dbc2)));
            }
            if layout.max_scroll() > px(0.) {
                let h = bounds.size.height;
                let thumb = h * (h / layout.height);
                let y = bounds.top() + (h - thumb) * (layout.scroll / layout.max_scroll());
                w.paint_quad(fill(
                    Bounds::new(point(bounds.right() - px(3.), y), size(px(3.), thumb)),
                    rgb(0x475d72),
                ));
            }
        });
        self.field.update(cx, |field, _| {
            field.scroll = layout.scroll;
            field.layout = Some(layout);
            field.reveal = false;
        });
    }
}
