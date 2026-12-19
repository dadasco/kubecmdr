//! The existing page host owns authentication, retry and transport cancellation.
use gpui_pods::live_protocol::Packet;
use serde_json::Value;
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_name=gpuiCall)]
    async fn call_host(request: String) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiSubscribe)]
    fn subscribe(request: String) -> Result<u32, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiNext)]
    async fn next_frame(id: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name=gpuiCancel)]
    fn cancel(id: u32);
}
#[derive(Clone)]
pub struct Host;
pub struct Stream(u32);
impl Drop for Stream {
    fn drop(&mut self) {
        cancel(self.0)
    }
}
impl Stream {
    pub async fn next(&mut self) -> Option<Packet> {
        let data = next_frame(self.0).await.ok()?.as_string()?;
        serde_json::from_str(&data).ok()
    }
}
impl Host {
    pub fn new() -> Result<Self, ()> {
        Ok(Self)
    }
    pub async fn call(&self, command: Value) -> Result<Value, ()> {
        let data = call_host(command.to_string())
            .await
            .map_err(|_| ())?
            .as_string()
            .ok_or(())?;
        serde_json::from_str(&data).map_err(|_| ())
    }
    pub fn stream(&self, request: Value) -> Result<Stream, ()> {
        subscribe(request.to_string()).map(Stream).map_err(|_| ())
    }
}
