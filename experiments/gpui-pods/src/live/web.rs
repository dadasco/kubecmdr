//! The existing page host owns authentication, retry and transport cancellation.
use gpui_pods::inventory::related::Projection;
use gpui_pods::{
    inventory::Incoming,
    live_protocol::{FeedFailure, Packet, Pages, Payload},
    resources::Kind,
};
use serde_json::Value;
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=gpuiOnConceal)]
    fn on_conceal(callback: JsValue);
    #[wasm_bindgen(js_name=gpuiSecretVisible)]
    pub fn secret_visible() -> bool;
    #[wasm_bindgen(js_name=gpuiCopyText)]
    fn write_text(text: &str) -> web_sys::js_sys::Promise;
    #[wasm_bindgen(js_name=gpuiOnCopy)]
    fn on_copy(callback: JsValue);
    #[wasm_bindgen(js_name=gpuiProtectDraft)]
    fn protect(active: bool);
    #[wasm_bindgen(js_name=gpuiTimestamp)]
    fn format_time(ms: f64) -> String;
    #[wasm_bindgen(js_name=gpuiBeginRead)]
    fn begin_read() -> u32;
    #[wasm_bindgen(catch,js_name=gpuiCall)]
    async fn call_host(request: String, id: u32, presence_only: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiSubscribe)]
    fn subscribe(request: String, pages: bool) -> Result<u32, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiNext)]
    async fn next_frame(id: u32, paging: bool) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=gpuiReadPage)]
    async fn read_page(id: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name=gpuiCancel)]
    fn cancel(id: u32);
}
pub fn copy_text(text: &str) -> wasm_bindgen_futures::JsFuture {
    write_text(text).into()
}
pub fn observe_copy(callback: impl FnMut() -> Option<String> + 'static) {
    on_copy(
        Closure::wrap(Box::new(callback) as Box<dyn FnMut() -> Option<String>>).into_js_value(),
    );
}
pub fn observe_conceal(callback: impl FnMut() + 'static) {
    on_conceal(Closure::wrap(Box::new(callback) as Box<dyn FnMut()>).into_js_value());
}
pub fn timestamp(ms: i64) -> String {
    format_time(ms as f64)
}
#[derive(Clone)]
pub struct Host;
struct Cancel(u32);
pub struct Stream {
    cancel: Cancel,
    mode: Projection,
    view: Option<(Kind, Vec<String>)>,
}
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
        let mut pages = Pages::new(self.mode);
        loop {
            let frame = self.read_frame().await?;
            if let Some(packet) = pages.accept(frame, self.view.as_ref())? {
                return Ok(packet);
            }
        }
    }
    async fn read_frame(&self) -> Result<Packet, FeedFailure> {
        let data = next_frame(self.cancel.0, self.view.is_some())
            .await
            .map_err(|e| {
                e.as_string()
                    .and_then(|v| serde_json::from_str(&v).ok())
                    .unwrap_or_else(FeedFailure::interrupted)
            })?
            .as_string()
            .ok_or_else(FeedFailure::interrupted)?;
        let fail = FeedFailure::interrupted;
        let Some((kind, scope)) = &self.view else {
            return serde_json::from_str(&data).map_err(|_| fail());
        };
        let (count, mut packet): (usize, Packet) =
            serde_json::from_str(&data).map_err(|_| fail())?;
        if count == 0 {
            return Ok(packet);
        }
        let Payload::Change {
            change:
                kubecmdr_model::Change::Snapshot {
                    generation,
                    objects,
                    ..
                },
        } = packet.payload
        else {
            return Err(fail());
        };
        if !objects.is_empty() {
            return Err(fail());
        }
        let mut rows =
            Incoming::projected(generation, kind.clone(), scope.clone(), count, self.mode);
        let mut remaining = count;
        while remaining > 0 {
            let page = read_page(self.cancel.0)
                .await
                .map_err(|_| fail())?
                .as_string()
                .ok_or_else(fail)?;
            let chunk: Vec<Value> = serde_json::from_str(&page).map_err(|_| fail())?;
            if chunk.is_empty() || chunk.len() > remaining.min(256) {
                return Err(fail());
            }
            remaining -= chunk.len();
            if !rows.extend(chunk) {
                return Err(fail());
            }
        }
        packet.payload = Payload::Projected(Box::new(rows));
        Ok(packet)
    }
}
impl Host {
    pub fn new() -> Result<Self, ()> {
        Ok(Self)
    }
    pub async fn call(&self, command: Value) -> Result<Value, ()> {
        let read = matches!(
            command["type"].as_str(),
            Some("details" | "events" | "revealSecret" | "projects" | "clusters")
        )
        .then(|| Cancel(begin_read()));
        let data = call_host(command.to_string(), read.as_ref().map_or(0, |c| c.0), false)
            .await
            .map_err(|_| ())?
            .as_string()
            .ok_or(())?;
        serde_json::from_str(&data).map_err(|_| ())
    }
    pub fn protect_draft(active: bool) {
        protect(active)
    }
    pub async fn operation(&self, command: Value) -> Result<Value, String> {
        let data = call_host(command.to_string(), 0, false)
            .await
            .map_err(|e| e.as_string().unwrap_or_default())?
            .as_string()
            .ok_or_else(String::new)?;
        serde_json::from_str(&data).map_err(|_| String::new())
    }
    pub async fn details_missing(&self, command: Value) -> bool {
        if command["type"] != "details" {
            return false;
        }
        let cancel = Cancel(begin_read());
        call_host(command.to_string(), cancel.0, true)
            .await
            .ok()
            .and_then(|v| v.as_string())
            .as_deref()
            == Some("notFound")
    }
    pub fn view(&self, request: Value, kind: Kind, scope: Vec<String>) -> Result<Stream, ()> {
        self.project(request, kind, scope, Projection::Table)
    }
    pub fn project(
        &self,
        request: Value,
        kind: Kind,
        scope: Vec<String>,
        mode: Projection,
    ) -> Result<Stream, ()> {
        self.subscribe(request, Some((kind, scope)), mode)
    }
    pub fn stream(&self, request: Value) -> Result<Stream, ()> {
        self.subscribe(request, None, Projection::Table)
    }
    fn subscribe(
        &self,
        request: Value,
        view: Option<(Kind, Vec<String>)>,
        mode: Projection,
    ) -> Result<Stream, ()> {
        subscribe(request.to_string(), view.is_some())
            .map(Cancel)
            .map(|id| Stream {
                cancel: id,
                view,
                mode,
            })
            .map_err(|_| ())
    }
}
#[cfg(feature = "pod-shells")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=gpuiShells)]
    fn can_shell() -> bool;
}
#[cfg(feature = "pod-shells")]
pub struct ShellStream(Cancel);
#[cfg(feature = "pod-shells")]
impl ShellStream {
    pub async fn read(&mut self) -> Result<Value, String> {
        let data = next_frame(self.0.0, false)
            .await
            .map_err(|e| {
                e.as_string()
                    .and_then(|v| serde_json::from_str::<FeedFailure>(&v).ok())
                    .map(|e| e.code)
                    .unwrap_or_default()
            })?
            .as_string()
            .ok_or_else(String::new)?;
        serde_json::from_str(&data).map_err(|_| String::new())
    }
}
#[cfg(feature = "pod-shells")]
impl Host {
    pub fn shells(&self) -> bool {
        can_shell()
    }
    pub async fn open_shell(&self, cmd: Value) -> Result<ShellStream, String> {
        if !self.shells() || cmd["type"] != "podShell" {
            return Err(String::new());
        }
        subscribe(cmd.to_string(), false)
            .map(|id| ShellStream(Cancel(id)))
            .map_err(|_| String::new())
    }
}
#[cfg(feature = "port-forwards")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_name=gpuiOpenForward)]
    pub async fn open_forward(owner: &str, id: &str) -> Result<JsValue, JsValue>;
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_name=gpuiStartLogin)]
    async fn start_login() -> Result<JsValue, JsValue>;
}
impl Host {
    pub async fn start_login(
        &self,
        _cx: &mut gpui::AsyncApp,
        active: impl Fn() -> bool,
    ) -> Result<String, ()> {
        if !active() {
            return Err(());
        }
        start_login().await.map_err(|_| ())?.as_string().ok_or(())
    }
}
