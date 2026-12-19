//! The existing page host owns authentication, retry and transport cancellation.
use gpui_pods::live_protocol::{FeedFailure, Packet};
use serde_json::Value;
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=gpuiTimestamp)]
    fn format_time(ms: f64) -> String;
    #[wasm_bindgen(js_name=gpuiBeginRead)]
    fn begin_read() -> u32;
    #[wasm_bindgen(catch,js_name=gpuiCall)]
    async fn call_host(request: String, id: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiSubscribe)]
    fn subscribe(request: String) -> Result<u32, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiNext)]
    async fn next_frame(id: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name=gpuiCancel)]
    fn cancel(id: u32);
}
pub fn timestamp(ms: i64) -> String {
    format_time(ms as f64)
}
#[derive(Clone)]
pub struct Host;
struct Cancel(u32);
pub struct Stream(Cancel);
impl Drop for Cancel {
    fn drop(&mut self) {
        cancel(self.0)
    }
}
impl Stream {
    pub async fn next(&mut self) -> Option<Packet> {
        self.next_result().await.ok()
    }
    pub async fn next_result(&mut self) -> Result<Packet, FeedFailure> {
        let data = next_frame(self.0.0)
            .await
            .map_err(|e| {
                e.as_string()
                    .and_then(|v| serde_json::from_str(&v).ok())
                    .unwrap_or_else(FeedFailure::interrupted)
            })?
            .as_string()
            .ok_or_else(FeedFailure::interrupted)?;
        serde_json::from_str(&data).map_err(|_| FeedFailure::interrupted())
    }
}
impl Host {
    pub fn new() -> Result<Self, ()> {
        Ok(Self)
    }
    pub async fn call(&self, command: Value) -> Result<Value, ()> {
        let read = matches!(command["type"].as_str(), Some("details" | "events"))
            .then(|| Cancel(begin_read()));
        let data = call_host(command.to_string(), read.as_ref().map_or(0, |c| c.0))
            .await
            .map_err(|_| ())?
            .as_string()
            .ok_or(())?;
        serde_json::from_str(&data).map_err(|_| ())
    }
    pub fn stream(&self, request: Value) -> Result<Stream, ()> {
        subscribe(request.to_string())
            .map(Cancel)
            .map(Stream)
            .map_err(|_| ())
    }
}
