#![cfg(target_arch = "wasm32")]

mod popups;

use crabtime_stdb_client::{Client, DATABASE, HOST};
use crabtime_ui::{
    Navigation, Route, RouteListener,
    updates::{ApplyUpdate, CURRENT_REVISION, Release, UpdateBackend},
};
use std::borrow::Cow;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    // The HTML bootstrap uses this same, same-origin feed reader to select the
    // immutable asset path on a fresh page load.
    #[wasm_bindgen(catch, js_name = crabtimeReleaseManifest)]
    async fn release_manifest() -> Result<JsValue, JsValue>;

    #[wasm_bindgen(catch, js_name = crabtimePickPicture)]
    fn pick_picture(limit: u32) -> Result<js_sys::Promise, JsValue>;
}

fn choose_picture(
    limit: u32,
    cx: &mut gpui::App,
) -> gpui::Task<Result<Option<Vec<u8>>, &'static str>> {
    // Open the picker during the click, while the browser's user activation is live.
    let picker = pick_picture(limit);
    cx.spawn(async move |_| {
        let result = wasm_bindgen_futures::JsFuture::from(
            picker.map_err(|_| "Could not open the browser file picker.")?,
        )
        .await
        .map_err(|error| {
            if error.as_string().as_deref() == Some("too-large") {
                "Choose an image no larger than 2 MiB."
            } else {
                "Could not open or read the selected image."
            }
        })?;
        Ok((!result.is_null()).then(|| js_sys::Uint8Array::new(&result).to_vec()))
    })
}

fn check_release(cx: &mut gpui::App) -> gpui::Task<Result<Option<Release>, String>> {
    cx.spawn(async |_| {
        let value = release_manifest()
            .await
            .map_err(|_| "Release feed unavailable.")?;
        if value.is_null() {
            Ok(None)
        } else {
            Release::parse(&value.as_string().ok_or("Invalid release feed.")?).map(Some)
        }
    })
}

fn update_web(_: Release, _: &mut gpui::App) -> gpui::Task<Result<ApplyUpdate, String>> {
    gpui::Task::ready(Ok(Box::new(|_| {
        gpui::Task::ready(
            web_sys::window()
                .ok_or_else(|| "No browser window to reload.".to_owned())
                .and_then(|window| {
                    window.location().reload().map_err(|_| {
                        "The browser did not reload. Try refreshing the page.".to_owned()
                    })
                }),
        )
    })))
}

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

fn browser_route() -> Route {
    let fragment = web_sys::window()
        .and_then(|window| window.location().hash().ok())
        .unwrap_or_default();
    Route::from_fragment(&fragment)
}

fn push_route(route: Route) {
    if let Some(window) = web_sys::window() {
        let location = window.location();
        let fragment = route.fragment();
        if location.hash().as_deref() != Ok(&fragment[..]) {
            let _ = location.set_hash(&fragment);
        }
    }
}

fn listen_for_routes(listener: RouteListener) {
    if let Some(window) = web_sys::window() {
        let handler = Closure::<dyn FnMut()>::new(move || listener(browser_route()));
        if window
            .add_event_listener_with_callback("hashchange", handler.as_ref().unchecked_ref())
            .is_ok()
        {
            // This listener has the lifetime of the single GPUI canvas.
            handler.forget();
        }
    }
}

fn article_link(route: Route) -> Option<String> {
    let location = web_sys::window()?.location();
    Some(format!(
        "{}{}{}",
        location.origin().ok()?,
        location.pathname().ok()?,
        route.fragment()
    ))
}

fn open_schema_editor() {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target_and_features("/schema/", "_blank", "noopener");
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    if popups::is_popup() {
        // Never restore credentials or start a transport inside a popup.
        if let Some((source, launch)) = popups::connect() {
            application().run(move |cx| {
                load_fonts(cx);
                crabtime_ui::open_popup_view(cx, source, launch, popups::open);
            });
        } else if let Some(doc) = web_sys::window().and_then(|window| window.document()) {
            if let Ok(Some(boot)) = doc.query_selector("#boot") {
                boot.set_text_content(Some("This layout popup has no parent workspace."));
                let _ = boot.set_attribute("id", "popup-error");
            }
        }
        return;
    }
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(&format!("CrabTime · {DATABASE}"));
    }
    let token = storage().and_then(|storage| storage.get_item(&session_key()).ok().flatten());
    let tracing = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .is_some_and(|query| query == "?trace=1");
    let schema_editor = web_sys::window()
        .and_then(|window| window.document())
        .is_some_and(|doc| {
            doc.query_selector("meta[name=crabtime-schema-editor][content=enabled]")
                .ok()
                .flatten()
                .is_some()
        });
    application().run(move |cx| {
        load_fonts(cx);
        crabtime_ui::open(
            cx,
            Client::on_demand(token),
            crabtime_ui::Options {
                preferences: crabtime_ui::PreferenceStore {
                    read: |key| {
                        storage()?
                            .get_item(&format!("crabtime:workspace:{HOST}/{DATABASE}:{key}"))
                            .ok()
                            .flatten()
                    },
                    write: |key, value| {
                        storage().is_some_and(|s| {
                            s.set_item(
                                &format!("crabtime:workspace:{HOST}/{DATABASE}:{key}"),
                                value,
                            )
                            .is_ok()
                        })
                    },
                },
                session_name: "Browser session",
                save_token: Some(save_token),
                admin_ready: None,
                trace: tracing.then_some(trace),
                navigation: Some(Navigation {
                    initial: browser_route(),
                    push: push_route,
                    listen: listen_for_routes,
                    link: article_link,
                }),
                updates: Some(UpdateBackend {
                    current: CURRENT_REVISION
                        .and_then(|revision| revision.parse().ok())
                        .unwrap_or(0),
                    check: check_release,
                    stage: update_web,
                    windows: false,
                }),
                diagnostics_folder: None,
                picture_picker: Some(choose_picture),
                schema_editor: schema_editor.then_some(open_schema_editor),
                popup: Some(popups::open),
            },
        );
    });
}

fn application() -> gpui::Application {
    use gpui_platform_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    gpui::Application::with_platform(std::rc::Rc::new(
        WebPlatform::new_with_backend_and_font_fallback(
            false,
            WebBackendPreference::Auto,
            CanvasFontFallback::EmojiAndCjk,
        ),
    ))
}

fn load_fonts(cx: &mut gpui::App) {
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
                include_bytes!("../../../assets/fonts/IBMPlexSans-SemiBoldItalic.ttf").as_slice(),
            ),
        ])
        .expect("embedded IBM Plex fonts");
}
