//! GPUI's browser canvas has no platform accessibility adapter. Export only
//! the current controls and route activation through normal commands.
use super::*;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name = crabtimeControls)]
    fn controls(json: &str, status: &str, activate: &JsValue) -> Result<(), JsValue>;
}

type Activate<T> = Box<dyn Fn(&mut T, &mut Window, &mut Context<T>)>;

pub(crate) struct Frame<T: 'static = Lab> {
    items: RefCell<Vec<(serde_json::Value, Activate<T>)>>,
    pub status: RefCell<String>,
}

impl<T: 'static> Default for Frame<T> {
    fn default() -> Self {
        Self {
            items: Default::default(),
            status: Default::default(),
        }
    }
}
impl<T: 'static> Frame<T> {
    pub fn add(
        &self,
        label: &str,
        value: Option<String>,
        enabled: bool,
        activate: impl Fn(&mut T, &mut Window, &mut Context<T>) + 'static,
    ) {
        self.items.borrow_mut().push((
            serde_json::json!([label, value, enabled]),
            Box::new(activate),
        ));
    }
    pub fn finish(&self, window: &Window, cx: &Context<T>) {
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
