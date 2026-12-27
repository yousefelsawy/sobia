//! Regenerate the browser demo snapshot from a synthetic, temporary LMB install.
//!
//! Usage: `cargo run -q -p sobia-lmb --example export_demo_snapshot -- > src/demo/snapshot.json`

use std::fs;

const DEMO_CONFIG: &str = include_str!("../../../fixtures/demo-lmb.toml");

fn main() {
    let directory = tempfile::tempdir().expect("temporary demo directory");
    fs::write(
        directory.path().join("release-manifest.json"),
        r#"{"schema_version":1,"version":"0.9.1"}"#,
    )
    .expect("write manifest");
    fs::write(
        directory.path().join("larp-launcher.exe"),
        b"demo placeholder",
    )
    .expect("write stub");
    fs::write(directory.path().join("lmb.toml"), DEMO_CONFIG).expect("write config");

    let mut snapshot = sobia_lmb::load_snapshot(directory.path()).expect("demo snapshot");
    snapshot.install.root = r"C:\Games\LarpMoreBetter".into();
    let json = serde_json::to_string_pretty(&snapshot).expect("serialize snapshot");
    if let Some(path) = std::env::args().nth(1) {
        fs::write(path, format!("{json}\n")).expect("write snapshot");
    } else {
        println!("{json}");
    }
}
