#![cfg(target_arch = "wasm32")]

use crabtime_stdb_client::{Client, DATABASE, HOST};
use std::borrow::Cow;
use wasm_bindgen::prelude::*;

fn session_key() -> String {
    format!("crabtime:v1:{HOST}/{DATABASE}")
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn save_token(token: &str) -> bool {
    storage().is_some_and(|storage| storage.set_item(&session_key(), token).is_ok())
}

fn trace(message: &str) {
    web_sys::console::log_1(&format!("crabtime {message}").into());
}

#[wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(&format!("CrabTime · {DATABASE}"));
    }
    let token = storage().and_then(|storage| storage.get_item(&session_key()).ok().flatten());
    let tracing = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| query == "?trace=1");
    gpui_platform::single_threaded_web().run(move |cx| {
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(
                    include_bytes!("../../../assets/fonts/IBMPlexSans-Regular.ttf").as_slice(),
                ),
                Cow::Borrowed(
                    include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
                ),
                Cow::Borrowed(
                    include_bytes!("../../../assets/fonts/IBMPlexSans-Italic.ttf").as_slice(),
                ),
                Cow::Borrowed(
                    include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBoldItalic.ttf")
                        .as_slice(),
                ),
            ])
            .expect("embedded IBM Plex fonts");
        crabtime_ui::open(
            cx,
            Client::connect(token),
            crabtime_ui::Options {
                session_name: "Browser session",
                save_token: Some(save_token),
                admin_ready: None,
                trace: tracing.then_some(trace),
            },
        );
    });
}
