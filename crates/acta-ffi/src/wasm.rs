use acta::abi;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
#[derive(Debug)]
pub struct Logger {
    inner: Option<abi::Logger>,
}

#[wasm_bindgen]
impl Logger {
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str, capacity: u32) -> Result<Self, JsValue> {
        abi::Logger::from_config_json(config_json, capacity as usize)
            .map(|logger| Self {
                inner: Some(logger),
            })
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn log(&self, level: u32, message: &str) -> Result<(), JsValue> {
        self.with(|logger| logger.log(level, message))
    }

    pub fn drain(&self, max_bytes: u32) -> Result<Vec<u8>, JsValue> {
        self.with(|logger| Ok(logger.drain(max_bytes as usize)))
    }

    pub fn event(&self, event_json: &str) -> Result<(), JsValue> {
        self.with(|logger| logger.event_json(event_json))
    }

    #[wasm_bindgen(js_name = createSpan)]
    pub fn create_span(&self, event_json: &str) -> Result<u32, JsValue> {
        self.with(|logger| logger.create_span_json(event_json))
    }

    #[wasm_bindgen(js_name = recordSpan)]
    pub fn record_span(&self, id: u32, fields_json: &str) -> Result<(), JsValue> {
        self.with(|logger| logger.record_span_json(id, fields_json))
    }

    #[wasm_bindgen(js_name = closeSpan)]
    pub fn close_span(&self, id: u32) -> Result<(), JsValue> {
        self.with(|logger| logger.close_span(id))
    }

    pub fn dropped(&self) -> Result<u64, JsValue> {
        self.with(|logger| Ok(logger.dropped()))
    }

    #[wasm_bindgen(js_name = setFilter)]
    pub fn set_filter(&self, filter: &str) -> Result<(), JsValue> {
        self.with(|logger| logger.set_filter(filter))
    }

    pub fn close(&mut self) {
        self.inner.take();
    }

    fn with<T>(
        &self,
        operation: impl FnOnce(&abi::Logger) -> abi::Result<T>,
    ) -> Result<T, JsValue> {
        let logger = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("Logger is closed"))?;
        operation(logger).map_err(|error| JsValue::from_str(&error.to_string()))
    }
}

#[wasm_bindgen(js_name = abiVersion)]
#[allow(clippy::missing_const_for_fn)]
pub fn abi_version() -> u32 {
    abi::ABI_VERSION
}

#[wasm_bindgen]
pub fn version() -> String {
    abi::VERSION.to_owned()
}
