#[derive(Default)]
pub struct Layout {
    pub closed: bool,
    pub width: Option<f32>,
    pub overlay: Option<f32>,
    pub height: Option<f32>,
    pub unwrapped_logs: bool,
}
#[cfg(target_family = "wasm")]
const STORAGE_KEY: &str = if cfg!(feature = "live") {
    "kubecmdr-gpui-layout"
} else {
    "gpui-pods-fixture-layout"
};
#[cfg(all(feature = "live", target_family = "wasm"))]
mod local_web {
    use super::Layout;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = gpuiPanelLayout)]
        fn snapshot() -> Option<String>;
        #[wasm_bindgen(js_name = gpuiSavePanel)]
        fn save_panel(name: &str, value: Option<u16>);
    }

    #[derive(serde::Deserialize)]
    pub(super) struct Panels {
        open: Option<bool>,
        sidebar: Option<u16>,
        overlay: Option<u16>,
        details: Option<u16>,
    }

    impl Panels {
        pub(super) fn current() -> Option<Self> {
            serde_json::from_str(&snapshot()?).ok()
        }

        pub(super) fn restore(&self, unwrapped_logs: bool) -> Layout {
            let width = |value: Option<u16>| value.filter(|v| (1..=520).contains(v)).map(f32::from);
            Layout {
                closed: self.open == Some(false),
                width: width(self.sidebar),
                overlay: width(self.overlay),
                height: self.details.filter(|v| *v > 0).map(f32::from),
                unwrapped_logs,
            }
        }

        pub(super) fn save_changes(&self, layout: &Layout) {
            // Compare with this tab's snapshot so other tabs' unrelated
            // preferences survive. A double-click resets only one dimension.
            let open = !layout.closed;
            if self.open.unwrap_or(true) != open {
                save_panel("open", Some(u16::from(open)));
            }
            let previous = self.restore(layout.unwrapped_logs);
            for (name, old, size) in [
                ("sidebar", previous.width, layout.width),
                ("overlay", previous.overlay, layout.overlay),
                ("details", previous.height, layout.height),
            ] {
                let value = size.map(|n| n.round() as u16);
                if old != value.map(f32::from) {
                    save_panel(name, value);
                }
            }
        }
    }
}

impl Layout {
    pub fn sidebar(&self, w: f32) -> f32 {
        let (pref, max) = if w <= 910. {
            (self.overlay, w * 0.85)
        } else {
            (self.width, w - 660.)
        };
        let max = max.clamp(0., 520.);
        pref.unwrap_or(220.).clamp(160f32.min(max), max).round()
    }
    pub fn details(&self, h: f32) -> f32 {
        let max = (h - 160.).max(0.);
        self.height
            .unwrap_or(h * 0.43)
            .clamp(160f32.min(max), max)
            .round()
    }
    pub fn decode(text: &str) -> Self {
        let mut fields = text.split(',');
        let closed = fields.next() == Some("1");
        let mut take = || {
            fields
                .next()?
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
        };
        Self {
            closed,
            width: take(),
            overlay: take(),
            height: take(),
            unwrapped_logs: fields.next() == Some("1"),
        }
    }
    #[cfg(not(target_family = "wasm"))]
    fn path() -> Option<std::path::PathBuf> {
        let home = std::env::var_os(if cfg!(windows) {
            "LOCALAPPDATA"
        } else {
            "HOME"
        })?;
        Some(
            std::path::PathBuf::from(home).join(if cfg!(feature = "live") {
                ".kubecmdr-gpui-layout"
            } else {
                ".kubecmdr-gpui-fixture-layout"
            }),
        )
    }
    #[cfg(target_family = "wasm")]
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }
    pub fn load() -> Self {
        #[cfg(target_family = "wasm")]
        let text = Self::storage().and_then(|store| store.get_item(STORAGE_KEY).ok().flatten());
        #[cfg(not(target_family = "wasm"))]
        let text = Self::path().and_then(|path| std::fs::read_to_string(path).ok());
        let layout = Self::decode(text.as_deref().unwrap_or(""));
        #[cfg(all(feature = "live", target_family = "wasm"))]
        if let Some(panels) = local_web::Panels::current() {
            return panels.restore(layout.unwrapped_logs);
        }
        layout
    }
    pub fn encode(&self) -> String {
        format!(
            "{},{},{},{},{}",
            self.closed as u8,
            self.width.unwrap_or_default(),
            self.overlay.unwrap_or_default(),
            self.height.unwrap_or_default(),
            self.unwrapped_logs as u8
        )
    }
    pub fn save(&self) {
        #[cfg(all(feature = "live", target_family = "wasm"))]
        if let Some(panels) = local_web::Panels::current() {
            panels.save_changes(self);
        }
        let text = self.encode();
        #[cfg(target_family = "wasm")]
        if let Some(store) = Self::storage() {
            let _ = store.set_item(STORAGE_KEY, &text);
        }
        #[cfg(not(target_family = "wasm"))]
        if let Some(path) = Self::path() {
            let _ = std::fs::write(path, text);
        }
    }
}
