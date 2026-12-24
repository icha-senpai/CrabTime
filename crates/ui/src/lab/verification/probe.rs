//! Delegate layout to the original element; an extra flex container would
//! change the very measurements we are trying to observe.
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, Window,
};
use serde::Serialize;
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

#[derive(Default, Clone)]
pub(crate) struct Frame(Rc<RefCell<Capture>>);

#[derive(Default, Clone, Serialize)]
pub(super) struct Capture {
    pub mounted: BTreeSet<u16>,
    pub painted: Vec<Observation>,
}

#[derive(Clone, Serialize)]
pub(super) struct Observation {
    pub screen: u16,
    pub section: u16,
    pub node: u16,
    pub state: RenderState,
    pub contains_focus: bool,
    pub bounds: [f32; 4],
    pub clipped_bounds: [f32; 4],
}

/// Values chosen by the renderer, never record identifiers or user text.
#[derive(Default, Clone, Copy, Serialize)]
pub(in crate::lab) struct RenderState {
    pub enabled: Option<bool>,
    pub filter: Option<&'static str>,
    pub rows_shown: Option<usize>,
    pub fallback: bool,
}

impl Frame {
    pub(super) fn capture(&self) -> Capture {
        self.0.borrow().clone()
    }

    pub(in crate::lab) fn mount(&self, screen: u16) {
        self.0.borrow_mut().mounted.insert(screen);
    }

    pub(in crate::lab) fn probe(
        &self,
        screen: u16,
        section: u16,
        node: u16,
        state: RenderState,
        child: AnyElement,
    ) -> AnyElement {
        Probe {
            frame: self.clone(),
            screen,
            section,
            node,
            state,
            child,
        }
        .into_any()
    }
}

struct Probe {
    frame: Frame,
    screen: u16,
    section: u16,
    node: u16,
    state: RenderState,
    child: AnyElement,
}

fn rect(b: Bounds<Pixels>) -> [f32; 4] {
    [
        b.origin.x.into(),
        b.origin.y.into(),
        f32::from(b.size.width).max(0.),
        f32::from(b.size.height).max(0.),
    ]
}

impl Element for Probe {
    type RequestLayoutState = ();
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.child.prepaint(window, cx).is_some()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        focused: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let clipped = bounds.intersect(&window.content_mask().bounds);
        self.child.paint(window, cx);
        self.frame.0.borrow_mut().painted.push(Observation {
            screen: self.screen,
            section: self.section,
            node: self.node,
            state: self.state,
            contains_focus: *focused,
            bounds: rect(bounds),
            clipped_bounds: rect(clipped),
        });
    }
}
