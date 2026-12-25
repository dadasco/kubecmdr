use axum::{
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/assets.rs"));
pub async fn asset(uri: Uri) -> Response {
    let path = if uri.path() == "/" {
        "/index.html"
    } else {
        uri.path()
    };
    match FILES.iter().find(|f| f.0 == path) {
        Some((_, mime, data)) => ([("content-type", *mime)], *data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[test]
fn preview_assets_are_opt_in_and_leave_react_at_root() {
    let has = |path: &str| FILES.iter().any(|(name, _, _)| *name == path);
    assert!(has("/index.html"));
    for path in [
        "/assets/gpui.html",
        "/assets/gpui-pods.js",
        "/assets/gpui-pods_bg.wasm",
    ] {
        assert_eq!(has(path), cfg!(feature = "gpui-ui"));
    }
}
