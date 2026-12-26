// The Tauri CLI still packages the externally built native executable.
// Never launch or package the obsolete webview against a stale dist directory.
throw Error(
  "The webview client was removed. Use npm run dev or npm run bundle:gpui -- --full.",
);
