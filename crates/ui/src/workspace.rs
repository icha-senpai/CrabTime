//! Host-local storage and panel geometry. Profiles contain preferences only;
//! explicitly saved projects and briefs use separate keys, never login tokens.
use gpui::{App, Global};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Copy)]
pub struct Store {
    pub read: fn(&str) -> Option<String>,
    pub write: fn(&str, &str) -> bool,
}
impl Global for Store {}

pub fn read<T: DeserializeOwned>(cx: &App, key: &str) -> Option<T> {
    let json = (cx.global::<Store>().read)(key)?;
    if json.len() > 65536 {
        return None;
    }
    serde_json::from_str(&json).ok()
}

pub fn save(cx: &App, key: &str, value: &impl Serialize) -> bool {
    serde_json::to_string(value)
        .is_ok_and(|text| text.len() <= 65536 && (cx.global::<Store>().write)(key, &text))
}

#[derive(Default, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Writing {
    pub narrow: bool,
    pub large: bool,
    pub properties: bool,
    #[serde(skip)]
    pub quiet: bool,
}

impl Writing {
    pub fn load(cx: &App) -> Self {
        read(cx, "writing-v1").unwrap_or_default()
    }
}

pub use crabtime_domain::lab::dock::{Dock, Pane, Place, Tree};
