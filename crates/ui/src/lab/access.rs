//! GPUI's browser canvas has no platform accessibility adapter. Export only
//! the current Workbench controls and route activation through normal commands.
use super::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = crabtimeControls)]
    fn controls(json: &str, status: &str, activate: &JsValue) -> Result<(), JsValue>;
}

type Activate = Box<dyn Fn(&mut Lab, &mut Window, &mut Context<Lab>)>;

#[derive(Default)]
pub(super) struct Frame {
    items: RefCell<Vec<(serde_json::Value, Activate)>>,
    pub status: RefCell<String>,
}

impl Frame {
    pub fn add(
        &self,
        label: &str,
        value: Option<String>,
        enabled: bool,
        activate: impl Fn(&mut Lab, &mut Window, &mut Context<Lab>) + 'static,
    ) {
        self.items.borrow_mut().push((
            serde_json::json!([label, value, enabled]),
            Box::new(activate),
        ));
    }
    pub fn finish(&self, window: &Window, cx: &Context<Lab>) {
        let (items, actions): (Vec<_>, Vec<_>) = self.items.take().into_iter().unzip();
        let lab = cx.entity().downgrade();
        let mut app = window.to_async(cx);
        let activate = Closure::<dyn FnMut(usize)>::new(move |index: usize| {
            if let Some(action) = actions.get(index) {
                let _ = app.update(|w, cx| lab.update(cx, |lab, cx| action(lab, w, cx)));
            }
        });
        let _ = controls(
            &serde_json::to_string(&items).unwrap(),
            &self.status.take(),
            &activate.into_js_value(),
        );
    }
}

pub(crate) fn clear() {
    let _ = controls("[]", "", &JsValue::NULL);
}
