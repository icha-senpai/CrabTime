use crabtime_ui::{PopupLaunch, PopupSource};
use js_sys::{Function, Reflect};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};

const ROUTE: &str = "#/_crabtime_layout_popup";
const READ: &str = "__crabtimeLayoutRead";
const SEND: &str = "__crabtimeLayoutSend";
const LAUNCH: &str = "__crabtimeLayoutLaunch";

pub fn is_popup() -> bool {
    web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .as_deref()
        == Some(ROUTE)
}

pub fn open(source: PopupSource, launch: PopupLaunch) -> Result<(), String> {
    let origin = web_sys::window().ok_or("No browser window.")?;
    let url = origin
        .location()
        .href()
        .map_err(|_| "Could not identify the CrabTime page.")?;
    let address = format!(
        "{}{ROUTE}",
        url.split(['#', '?']).next().unwrap_or_default()
    );
    let popup = origin
        .open_with_url_and_target_and_features(
            "about:blank",
            "_blank",
            "popup,width=720,height=600",
        )
        .map_err(|_| "The browser refused to open a layout popup.")?
        .ok_or("The browser blocked the layout popup. Allow popups for this site and retry.")?;

    if attach(&popup, &address, source, launch).is_err() {
        let _ = popup.close();
        return Err("The browser opened a window but could not mount the CrabTime layout.".into());
    }
    if let Ok(track) = Reflect::get(origin.as_ref(), &"crabtimeTrackPopup".into())
        && let Some(track) = track.dyn_ref::<Function>()
    {
        let _ = track.call1(origin.as_ref(), popup.as_ref());
    }
    Ok(())
}

fn attach(
    popup: &web_sys::Window,
    address: &str,
    source: PopupSource,
    launch: PopupLaunch,
) -> Result<(), JsValue> {
    let doc = popup
        .document()
        .ok_or_else(|| JsValue::from_str("No popup document"))?;
    let body = doc
        .query_selector("body")?
        .ok_or_else(|| JsValue::from_str("No popup body"))?;
    doc.set_title("CrabTime · Layout detail");
    body.set_attribute("style", "margin:0;background:#111926;color:#eaf1f8")?;

    // The about:blank parent stays in the opener's origin. Its iframe runs
    // GPUI in its own document; these callbacks never expose the client/token.
    let reader = source.clone();
    let read = Closure::<dyn Fn() -> JsValue>::new(move || {
        reader
            .read_wire()
            .map_or(JsValue::NULL, |scene| JsValue::from_str(&scene))
    });
    let send = Closure::<dyn Fn(String)>::new(move |intent: String| source.send_wire(&intent));
    for (key, value) in [
        (READ, read.into_js_value()),
        (SEND, send.into_js_value()),
        (LAUNCH, JsValue::from_str(&launch.encode())),
    ] {
        if !Reflect::set(popup.as_ref(), &key.into(), &value)? {
            return Err(JsValue::from_str("Popup bridge could not be attached"));
        }
    }
    let frame = doc.create_element("iframe")?;
    frame.set_attribute("title", "CrabTime layout detail")?;
    frame.set_attribute("style", "display:block;width:100%;height:100dvh;border:0")?;
    frame.set_attribute("src", address)?;
    body.append_child(&frame)?;
    Ok(())
}

pub fn connect() -> Option<(PopupSource, PopupLaunch)> {
    let window = web_sys::window()?;
    let parent = window.parent().ok().flatten()?;
    let read = Reflect::get(parent.as_ref(), &READ.into())
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    let send = Reflect::get(parent.as_ref(), &SEND.into())
        .ok()?
        .dyn_into::<Function>()
        .ok()?;
    let launch = PopupLaunch::decode(
        &Reflect::get(parent.as_ref(), &LAUNCH.into())
            .ok()?
            .as_string()?,
    )?;
    let source = PopupSource::from_wire(
        move || read.call0(&JsValue::UNDEFINED).ok()?.as_string(),
        move |message| {
            let _ = send.call1(&JsValue::UNDEFINED, &JsValue::from_str(&message));
        },
    );
    Some((source, launch))
}
