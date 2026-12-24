#![cfg(target_family = "wasm")]

mod api;
mod core;
mod storage;

use std::rc::Rc;

use wasm_bindgen::prelude::*;

pub(crate) type Answer = Result<JsValue, JsValue>;

pub(crate) fn fail(e: impl std::fmt::Display) -> JsValue {
    js_sys::Error::new(&e.to_string()).into()
}

pub(crate) fn json(value: &impl serde::Serialize) -> Answer {
    serde_json::to_string(value)
        .map(|text| JsValue::from_str(&text))
        .map_err(fail)
}

pub(crate) fn args<T: serde::de::DeserializeOwned>(text: &str) -> Result<T, JsValue> {
    serde_json::from_str(text).map_err(fail)
}

#[wasm_bindgen(start)]
pub fn set_up() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub async fn request(origin: String, method: String, body: String) -> Answer {
    api::request(&origin, &method, &body).await
}

#[wasm_bindgen]
pub struct Core(Rc<core::Inner>);

#[wasm_bindgen]
impl Core {
    pub async fn start(
        origin: String,
        folder: Option<String>,
        me: Option<String>,
        on_event: js_sys::Function,
    ) -> Result<Core, JsValue> {
        let me = me.as_deref().map(args).transpose()?;
        core::Inner::start(&origin, folder.as_deref(), me, on_event)
            .await
            .map(Core)
    }

    pub fn call(&self, method: &str, body: &str, bytes: Option<Vec<u8>>) -> Answer {
        self.0.call(method, body, bytes)
    }

    pub fn stop(&self) {
        self.0.stop();
    }
}
