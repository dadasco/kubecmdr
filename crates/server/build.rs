use std::{env, fs, path::PathBuf};
const NOTICES: [&str; 3] = [
    "gpui-Inter-LICENSE.txt",
    "gpui-FiraMono-LICENSE.txt",
    "gpui-Lucide-LICENSE.txt",
];

fn main() {
    let mut out = String::from("&[\n");
    embed("../../dist/gpui", &mut out);
    out.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("assets.rs"),
        out,
    )
    .unwrap();
}
fn embed(dir: &str, out: &mut String) {
    println!("cargo:rerun-if-changed={dir}");
    let root = fs::canonicalize(dir).unwrap_or_else(|_| panic!("Build {dir} first"));
    for binding in ["gpui-pods.js", "gpui-pods_bg.wasm"]
        .into_iter()
        .chain(NOTICES)
    {
        assert!(
            root.join("assets").join(binding).is_file(),
            "Run npm run build:web to generate GPUI bindings and notices"
        );
    }
    let mut files = vec![root.join("index.html")];
    files.extend(
        fs::read_dir(root.join("assets"))
            .unwrap()
            .map(|e| e.unwrap().path()),
    );
    files.sort();
    let mut wasm = 0;
    for file in files {
        let mime = match file.extension().and_then(|v| v.to_str()) {
            Some("html") if file == root.join("index.html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript",
            Some("svg") => "image/svg+xml",
            Some("txt")
                if file
                    .file_name()
                    .and_then(|v| v.to_str())
                    .is_some_and(|name| NOTICES.contains(&name)) =>
            {
                "text/plain; charset=utf-8"
            }
            Some("css") => "text/css",
            Some("wasm") => {
                wasm += 1;
                "application/wasm"
            }
            _ => continue,
        };
        assert!(
            file.is_file() && !file.is_symlink() && file.canonicalize().unwrap().starts_with(&root)
        );
        let path = if file == root.join("index.html") {
            "/assets/gpui.html".to_owned()
        } else {
            format!(
                "/{}",
                file.strip_prefix(&root)
                    .unwrap()
                    .iter()
                    .map(|name| name.to_str().expect("UTF-8 web asset"))
                    .collect::<Vec<_>>()
                    .join("/")
            )
        };
        assert!(
            path.starts_with("/assets/gpui-") || path == "/assets/gpui.html",
            "Invalid asset prefix"
        );
        out.push_str(&format!("({path:?},{mime:?},include_bytes!({file:?})),\n"));
    }
    assert_eq!(wasm, 1, "Expected only the GPUI WASM module");
}
