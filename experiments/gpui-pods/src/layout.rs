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
        Self::decode(text.as_deref().unwrap_or(""))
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
