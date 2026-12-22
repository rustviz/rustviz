//! What a user gets with nothing set: V2 text, from the plugin run by
//! itself and through `Rustviz::new`. `RV3_TOOLTIP_V2=0` is the only
//! opt-out. The other front ends have the same test: `rustviz-cli/tests`,
//! mdbook-rustviz's preprocessor and the playground's `/submit-code`.
use rustviz_lib::Rustviz;
use std::{fs, path::Path, process::Command};

const SRC: &str = "fn main() {\n    let s = String::from(\"a\");\n    let t = s;\n    println!(\"{t}\");\n}\n";

/// The plugin's stdout for `SRC`, with the switch set to `value` or unset.
fn plugin(dir: &Path, value: Option<&str>) -> Vec<u8> {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), SRC).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname='user-code'\nversion='0.1.0'\nedition='2024'\n").unwrap();
    fs::write(dir.join("rust-toolchain.toml"), rustviz_lib::TOOLCHAIN).unwrap();
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin").current_dir(dir).env_remove("CARGO_TARGET_DIR").env_remove("RV3_TOOLTIP_V2");
    if let Some(value) = value {
        cmd.env("RV3_TOOLTIP_V2", value);
    }
    // A fresh target dir: cargo doesn't rerun the driver on a crate it thinks is built.
    cmd.env("CARGO_TARGET_DIR", dir.join(format!("target-{}", value.unwrap_or("unset"))));
    let out = cmd.output().expect("run cargo rv-plugin");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

fn timeline(stdout: &[u8]) -> String {
    let v: serde_json::Value = serde_json::from_slice(stdout).unwrap();
    v["timeline_panel"].as_str().unwrap().to_owned()
}

/// The V2 attributes and sentence for `let t = s;`.
fn is_v2(timeline: &str) -> bool {
    timeline.contains("data-rv-proofs=") && timeline.contains("data-tooltip-brief=")
}

#[test]
fn the_plugin_writes_v2_text_unless_it_is_turned_off() {
    let dir = tempfile::tempdir().unwrap();
    let unset = plugin(dir.path(), None);
    assert!(is_v2(&timeline(&unset)), "V2 is not the default");
    for value in ["", "1", "2"] {
        assert!(plugin(dir.path(), Some(value)) == unset, "RV3_TOOLTIP_V2={value:?} differs from the default");
    }
    let off = timeline(&plugin(dir.path(), Some("0")));
    assert!(!is_v2(&off) && off.contains("tooltip-trigger"), "RV3_TOOLTIP_V2=0 must give V1 text");
}

#[test]
fn the_library_writes_v2_text() {
    std::env::remove_var("RV3_TOOLTIP_V2");
    std::env::set_var("RV_RUNNER", "local");
    let rv = Rustviz::new(SRC).unwrap_or_else(|e| panic!("{e}"));
    assert!(is_v2(&rv.timeline_panel_string()));
}
