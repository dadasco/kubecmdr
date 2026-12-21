//! The secondary view receives a single-use ticket, then only handle-bound operations.
use crate::adapter::{Host, Stream};
use gpui::*;
use gpui_pods::{live_protocol::Payload, volumes::Info};
use serde_json::{Value, json};

#[derive(Clone)]
pub struct Session {
    host: Host,
    handle: String,
}
impl Session {
    pub async fn claim(host: Host, ticket: String) -> Option<Self> {
        let reply = host
            .call(json!({"type":"claimVolume","ticket":ticket}))
            .await
            .ok()?;
        let handle = reply["handle"].as_str()?.to_owned();
        if reply["type"] != "volumeClaimed" || handle.is_empty() {
            return None;
        }
        #[cfg(not(target_family = "wasm"))]
        host.track_volume(&handle, true);
        Some(Self { host, handle })
    }
    pub fn status(&self) -> Result<Stream, ()> {
        self.host
            .stream(json!({"type":"volumeStatus","handle":self.handle}))
    }
    pub async fn end(self) -> Option<Value> {
        let mut reply = self
            .host
            .call(json!({"type":"endVolume","handle":self.handle}))
            .await
            .ok()?;
        #[cfg(not(target_family = "wasm"))]
        self.host.track_volume(&self.handle, false);
        (reply["type"] == "volumeEnded" && !reply["cleanup"].is_null())
            .then(|| reply["cleanup"].take())
    }
    pub async fn extend(&self) -> Option<u32> {
        let reply = self
            .host
            .call(json!({"type":"extendVolume","handle":self.handle}))
            .await
            .ok()?;
        if reply["type"] != "volumeExtended" {
            return None;
        }
        reply["remaining"].as_u64()?.try_into().ok()
    }
    pub async fn read(
        &self,
        generation: u64,
        path: String,
        directory: bool,
    ) -> Result<Value, String> {
        let action = if directory { "list" } else { "preview" };
        let mut stream = self
            .host
            .stream(json!({"type":"volumeRead","handle":self.handle,"path":path,"action":action}))
            .map_err(|_| String::new())?;
        let first = stream.next_result().await.map_err(|e| e.code)?;
        let Payload::VolumeRead { result } = first.payload else {
            return Err(String::new());
        };
        let end = stream.next_result().await.map_err(|e| e.code)?;
        if first.generation != generation
            || first.sequence != 1
            || end.generation != generation
            || end.sequence != 2
            || !matches!(end.payload, Payload::End)
        {
            return Err(String::new());
        }
        Ok(result)
    }
}

#[cfg(not(target_family = "wasm"))]
mod platform {
    use super::*;
    use crate::volume_window::Browser;
    enum Instruction {
        Focus,
        Close,
        Deliver(String),
    }
    #[derive(Clone)]
    pub struct Launcher {
        tx: async_channel::Sender<Instruction>,
        cleanup: async_channel::Receiver<Option<Value>>,
    }
    impl Launcher {
        pub async fn open(host: Host, info: Info, cx: &mut AsyncApp) -> Option<Self> {
            let (tx, rx) = async_channel::unbounded();
            let (done, cleanup) = async_channel::bounded(1);
            let bounds = cx.update(|cx| Bounds::centered(None, size(px(1050.), px(720.)), cx));
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |w, cx| {
                    cx.new(|cx| {
                        let browser = Browser::new(info, done, w, cx);
                        let mut host = Some(host);
                        cx.spawn_in(w, async move |weak, cx| {
                            while let Ok(message) = rx.recv().await {
                                if cx
                                    .update(|w, cx| match message {
                                        Instruction::Focus => w.activate_window(),
                                        Instruction::Close => w.remove_window(),
                                        Instruction::Deliver(ticket) => {
                                            if let Some(host) = host.take() {
                                                let _ = weak.update(cx, |view, cx| {
                                                    view.claim(Session::claim(host, ticket), cx)
                                                });
                                            }
                                        }
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        })
                        .detach();
                        browser
                    })
                },
            )
            .await
            .ok()?;
            Some(Self { tx, cleanup })
        }
        pub fn focus(&self) {
            let _ = self.tx.try_send(Instruction::Focus);
        }
        pub fn close(&self) {
            let _ = self.tx.try_send(Instruction::Close);
        }
        pub async fn deliver(&self, ticket: String, _: &Info) -> bool {
            !self.cleanup.is_closed()
                && self.cleanup.is_empty()
                && self.tx.try_send(Instruction::Deliver(ticket)).is_ok()
        }
        pub async fn cleanup(&self) -> Option<Value> {
            self.cleanup.recv().await.ok().flatten()
        }
    }
}
#[cfg(target_family = "wasm")]
mod platform {
    use super::*;
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name=gpuiVolumeBootstrap)]
        fn bootstrap() -> String;
        #[wasm_bindgen(js_name=gpuiReserveVolume,catch)]
        async fn reserve() -> Result<JsValue, JsValue>;
        #[wasm_bindgen(js_name=gpuiDeliverVolume,catch)]
        async fn deliver(id: u32, ticket: &str, info: &str) -> Result<(), JsValue>;
        #[wasm_bindgen(js_name=gpuiControlVolume)]
        fn control(id: u32, focus: bool);
        #[wasm_bindgen(js_name=gpuiVolumeCleanup,catch)]
        async fn cleanup(id: u32) -> Result<JsValue, JsValue>;
    }
    #[derive(Clone)]
    pub struct Launcher(u32);
    impl Launcher {
        pub async fn open(_: Host, _: Info, _: &mut AsyncApp) -> Option<Self> {
            Some(Self(reserve().await.ok()?.as_f64()? as u32))
        }
        pub fn focus(&self) {
            control(self.0, true)
        }
        pub fn close(&self) {
            control(self.0, false)
        }
        pub async fn deliver(&self, ticket: String, info: &Info) -> bool {
            deliver(self.0, &ticket, &serde_json::to_string(info).unwrap())
                .await
                .is_ok()
        }
        pub async fn cleanup(&self) -> Option<Value> {
            serde_json::from_str(&cleanup(self.0).await.ok()?.as_string()?).ok()
        }
    }
    pub fn launch_child(cx: &mut App) -> bool {
        let raw = bootstrap();
        if raw.is_empty() {
            return false;
        }
        #[derive(serde::Deserialize)]
        struct Bootstrap {
            ticket: String,
            info: Info,
        }
        if let Ok(data) = serde_json::from_str::<Bootstrap>(&raw) {
            cx.open_window(WindowOptions::default(), move |w, cx| {
                cx.new(|cx| {
                    let mut view = crate::volume_window::Browser::new(
                        data.info,
                        async_channel::bounded(1).0,
                        w,
                        cx,
                    );
                    view.claim(Session::claim(Host, data.ticket), cx);
                    view
                })
            })
            .detach_and_log_err(cx);
            cx.activate(true)
        }
        true
    }
}
pub use platform::*;
