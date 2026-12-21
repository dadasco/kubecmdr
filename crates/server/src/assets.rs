use axum::{
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/assets.rs"));
pub async fn asset(uri: Uri) -> Response {
    let path = match uri.path() {
        "/" | "/index.html" if cfg!(feature = "gpui-only") => "/assets/gpui.html",
        "/" => "/index.html",
        path => path,
    };
    match FILES.iter().find(|f| f.0 == path) {
        Some((_, mime, data)) => ([("content-type", *mime)], *data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[test]
fn browser_build_embeds_only_the_selected_clients() {
    let has = |path: &str| FILES.iter().any(|(name, _, _)| *name == path);
    assert_eq!(has("/index.html"), !cfg!(feature = "gpui-only"));
    if cfg!(feature = "gpui-only") {
        assert!(FILES
            .iter()
            .all(|(name, _, _)| name.starts_with("/assets/gpui")));
        assert_eq!(
            FILES
                .iter()
                .filter(|(_, mime, _)| *mime == "application/wasm")
                .count(),
            1
        );
    }
    for path in [
        "/assets/gpui.html",
        "/assets/gpui-pods.js",
        "/assets/gpui-pods_bg.wasm",
        "/assets/gpui-Lucide-LICENSE.txt",
        "/assets/gpui-Inter-LICENSE.txt",
        "/assets/gpui-FiraMono-LICENSE.txt",
    ] {
        assert_eq!(has(path), cfg!(feature = "gpui-ui"));
    }
}
