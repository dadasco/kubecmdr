fn main() {
    println!("cargo:rerun-if-changed=icons.mjs");
    println!("cargo:rerun-if-changed=../../package-lock.json");
    let result = std::process::Command::new("node")
        .arg("icons.mjs")
        .status()
        .expect("Node is required for generating Lucide assets");
    assert!(
        result.success(),
        "Run npm ci in the repository before building"
    );
}
