use std::{collections::BTreeMap, env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/lucide.json");
    if env::var_os("CARGO_FEATURE_LIVE").is_some() {
        println!("cargo:rerun-if-changed=../../package.json");
        let package: serde_json::Value = serde_json::from_str(include_str!("../../package.json"))
            .expect("invalid package manifest");
        let version = package["version"]
            .as_str()
            .expect("missing package version");
        println!("cargo:rustc-env=KUBECMDR_VERSION={version}");
    }

    // Keep the SVG strings in read-only memory on both targets.
    let icons: BTreeMap<String, String> =
        serde_json::from_str(include_str!("assets/lucide.json")).expect("invalid Lucide artwork");
    let mut source = String::from("fn artwork(name: &str) -> &'static str { match name {\n");
    for (name, svg) in icons {
        writeln!(source, "{name:?} => {svg:?},").unwrap();
    }
    source.push_str("_ => unreachable!(\"unknown icon: {name}\"), } }");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("icons.rs"), source).expect("write static icon table");
}
