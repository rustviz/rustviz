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

fn requested_output(file: &str, flag: &str) -> serde_json::Value {
    output_for_source(file, flag, SRC)
}

fn output_for_source(file: &str, flag: &str, source: &str) -> serde_json::Value {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(dir.join("src").join(file), source).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='user-code'\nversion='0.1.0'\nedition='2024'\n",
    ).unwrap();
    fs::write(dir.join("rust-toolchain.toml"), rustviz_lib::TOOLCHAIN).unwrap();
    let log = dir.join("proofs.json");
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin").current_dir(dir).env_remove("CARGO_TARGET_DIR")
        .env_remove("RV3_TOOLTIP_V2").env_remove("RV3_FACTS")
        .env_remove("RV3_ORACLE").env_remove("RV3_CONTRACT")
        .env_remove("RV3_CLAIMS_COMPUTED").env_remove("RV3_TOOLTIP_LOG");
    match flag {
        "RV3_TOOLTIP_LOG" => { cmd.env(flag, &log); }
        "" => {}
        _ => { cmd.env(flag, "1"); }
    }
    let out = cmd.output().expect("run cargo rv-plugin");
    assert!(out.status.success(), "{file} {flag} {}", String::from_utf8_lossy(&out.stderr));
    assert!(is_v2(&timeline(&out.stdout)));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    if flag == "RV3_TOOLTIP_LOG" {
        let detail: serde_json::Value = serde_json::from_slice(&fs::read(&log).unwrap()).unwrap();
        assert!(detail["records"].as_array().unwrap().iter().any(|r| r["fact"]["kind"] == "CopyBehavior"));
    }
    json
}

#[test]
fn only_the_contract_embeds_the_proof_report() {
    for flag in ["", "RV3_ORACLE", "RV3_FACTS", "RV3_TOOLTIP_LOG"] {
        let data = requested_output("lib.rs", flag);
        let facts = &data["facts"];
        assert_eq!(facts.is_object(), matches!(flag, "RV3_ORACLE" | "RV3_FACTS"), "{flag}");
        assert!(facts.get("tooltip_v2").is_none(), "{flag}");
    }
}

#[test]
fn copy_evidence_names_the_same_owner_in_binaries_and_libraries() {
    let library = requested_output("lib.rs", "RV3_CONTRACT");
    let binary = requested_output("main.rs", "RV3_CONTRACT");
    let proof = |figure: &serde_json::Value| {
        let rows = figure["facts"]["tooltip_v2"]["records"].as_array().unwrap();
        let item = rows.iter().find(|r| r["fact"]["kind"] == "CopyBehavior"
            && r["mark"].as_str().is_some_and(|m| m.starts_with("s@L3:dot:"))).unwrap();
        let evidence = item["evidence"].as_str().unwrap();
        assert!(evidence.contains("type_is_copy_modulo_regions = false"), "{evidence}");
        assert!(evidence.ends_with("main") && !evidence.contains("DefId("), "{evidence}");
        evidence.to_owned()
    };
    assert_eq!(proof(&library), proof(&binary));
}

#[test]
fn signature_and_closure_evidence_identify_owners_in_both_crate_types() {
    let cases = [
        (
            include_str!("../../rustviz-plugin/tests/book/c10_06_longest.rs"),
            "Signature",
            "result@L8:dot:",
            "longest",
            2,
        ),
        (
            include_str!("../../rustviz-plugin/tests/book/c13_02_fnonce_move_return.rs"),
            "Consumed",
            "f@L4:dot:",
            "main::{closure#0}",
            1,
        ),
    ];
    for (source, kind, mark, name, count) in cases {
        let evidence = |file| {
            let figure = output_for_source(file, "RV3_CONTRACT", source);
            let records = figure["facts"]["tooltip_v2"]["records"].as_array().unwrap();
            let notes = records.iter()
                .filter(|r| r["fact"]["kind"] == kind
                    && r["mark"].as_str().is_some_and(|id| id.starts_with(mark)))
                .map(|r| r["evidence"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>();
            assert_eq!(notes.len(), count, "{notes:?}");
            notes
        };
        let lib = evidence("lib.rs");
        assert_eq!(lib, evidence("main.rs"));
        for note in lib {
            assert!(note.contains(name) && !note.contains("DefId("), "{note}");
        }
    }
}
