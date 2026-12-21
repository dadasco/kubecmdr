fn main() {
    println!("cargo:rerun-if-changed=icons.mjs");
    println!("cargo:rerun-if-changed=../../package-lock.json");
    if std::env::var_os("CARGO_FEATURE_LIVE").is_some() {
        for (key, manifest) in [
            ("KUBECMDR_VERSION", "../../package.json"),
            (
                "XTERM_VERSION",
                "../../node_modules/@xterm/xterm/package.json",
            ),
            (
                "FIT_VERSION",
                "../../node_modules/@xterm/addon-fit/package.json",
            ),
        ] {
            println!("cargo:rerun-if-changed={manifest}");
            let json =
                std::fs::read(manifest).expect("Run npm ci in the repository before building");
            let package: serde_json::Value =
                serde_json::from_slice(&json).expect("invalid package manifest");
            let version = package["version"]
                .as_str()
                .expect("missing package version");
            println!("cargo:rustc-env={key}={version}");
        }
    }
    let result = std::process::Command::new("node")
        .arg("icons.mjs")
        .status()
        .expect("Node is required for generating Lucide assets");
    assert!(
        result.success(),
        "Run npm ci in the repository before building"
    );
}
