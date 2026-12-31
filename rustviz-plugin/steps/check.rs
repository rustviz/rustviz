//! Each test exercises the real plugin driver in a fresh compiler
//! process. No compiler-private values cross the process boundary.
use serde_json::{json, Value};
use std::{path::Path, process::Command, sync::OnceLock};

fn sysroot() -> &'static str {
    static ROOT: OnceLock<String> = OnceLock::new();
    ROOT.get_or_init(|| {
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let out = Command::new(rustc)
            .args(["--print", "sysroot"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out);
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    })
}

fn trace(mode: &str, example: &str) -> Vec<Value> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("steps").join(example).with_extension("rs");
    let name = format!(
        "lesson_{}_{}",
        mode,
        source.file_stem().unwrap().to_str().unwrap()
    );
    let output = Command::new(env!("CARGO_BIN_EXE_rv-plugin-driver"))
        .args([
            "--edition=2021",
            "--crate-type=lib",
            "--emit=metadata",
            "--crate-name",
            &name,
        ])
        .args([
            "--sysroot",
            sysroot(),
            "--out-dir",
            env!("CARGO_TARGET_TMPDIR"),
        ])
        .arg(source)
        .env("CARGO_PRIMARY_PACKAGE", "1")
        .env("CARGO_CRATE_NAME", &name)
        .env("CARGO_PKG_NAME", &name)
        .env(
            "PLUGIN_ARGS",
            json!({"write_to_cwd":false,"file":null,"lesson":mode}).to_string(),
        )
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{example} {err}");
    let text = String::from_utf8(output.stdout).unwrap();
    if std::env::var_os("SHOW_LESSON").is_some() {
        println!("{text}");
    }
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{example} {e}: {text} {err}"))
}

fn ledger(records: &[Value]) -> Vec<(&str, &str)> {
    let mut seen = std::collections::BTreeSet::new();
    records
        .iter()
        .map(|r| {
            assert!(seen.insert(r["owner"].as_u64().unwrap()));
            (r["name"].as_str().unwrap(), r["decision"].as_str().unwrap())
        })
        .collect()
}

#[test]
fn both_readers_accept_the_direct_call_and_account_for_cleanup() {
    let rows = trace("membership", "1/admit");
    assert_eq!(
        ledger(&rows),
        [
            ("keep", "Inside"),
            ("refill", "Inside"),
            ("nothing", "Inside")
        ],
        "{rows:?}"
    );
    let f = &rows[1]["written"]["Ok"];
    assert_eq!(f["parameters"], 2);
    assert_eq!(f["bindings"][2]["name"], "answer");
    assert_eq!(f["bindings"][2]["ty"], "String");
    let m = &rows[1]["lowered"]["Ok"];
    assert_eq!(m["roots"]["s"]["local"], 1);
    assert_eq!(m["roots"]["n"]["local"], 2);
    let normal = m["normal"].as_array().unwrap();
    let cleanup = m["cleanup"].as_array().unwrap();
    assert_eq!(normal[0], 0);
    assert!(normal.len() > 1 && !cleanup.is_empty());
    assert!(normal.iter().all(|n| !cleanup.contains(n)));
    assert_eq!(rows[2]["written"]["Ok"]["bindings"], json!([]));
}

#[test]
fn erasure_on_one_side_cannot_authorize_a_function() {
    let rows = trace("membership", "1/boundary");
    assert_eq!(
        ledger(&rows),
        [
            ("reference", "Outside"),
            ("branch", "Outside"),
            ("again", "Outside"),
            ("block", "Outside"),
            ("erased", "Outside"),
            ("forwarded", "Outside"),
            ("named", "Outside"),
            ("fine", "Inside")
        ],
        "{rows:?}"
    );
    assert_eq!(rows[2]["written"]["Err"]["reason"], "Name");
    assert_eq!(rows[2]["lowered"]["Err"]["reason"], "Name");
    assert_eq!(rows[3]["written"]["Err"]["reason"], "Block");
    assert!(rows[3]["lowered"]["Ok"].is_object());
    for (i, why) in [(4, "Attribute"), (5, "Expansion")] {
        assert_eq!(rows[i]["written"]["Err"]["reason"], why);
        assert_eq!(rows[i]["lowered"]["Err"]["reason"], why);
    }
    assert_eq!(rows[6]["written"]["Err"]["reason"], "Call");
}

#[test]
fn an_author_choice_stays_with_its_owner() {
    let rows = trace("membership", "1/authors");
    assert_eq!(
        ledger(&rows),
        [
            ("first", "Inside"),
            ("second", "Author"),
            ("private", "Author"),
            ("intact", "Inside"),
            ("helper", "Author"),
            ("outer", "Author"),
            ("outer::nested", "Author"),
            ("end", "Inside"),
            ("remark", "Author"),
            ("expression", "Author"),
            ("one_line", "Author")
        ],
        "{rows:?}"
    );
    for i in [1, 2, 4] {
        assert_eq!(rows[i]["hidden"], false);
    }
    for i in [5, 6] {
        assert_eq!(rows[i]["hidden"], true);
    }
    assert_eq!(rows[2]["line"], 6);
    assert!(rows[2]["written"]["Ok"].is_object());
}

#[test]
fn the_lexical_limit_charges_each_read_at_its_own_token() {
    let rows = trace("membership", "1/room");
    assert_eq!(
        ledger(&rows),
        [
            ("sixteen", "Inside"),
            ("seventeen", "Crowded"),
            ("split", "Inside"),
            ("add", "Outside"),
            ("sum", "Inside")
        ],
        "{rows:?}"
    );
    assert_eq!(rows[0]["written"]["Ok"]["busiest"], json!([4, 16]));
    assert_eq!(rows[1]["line"], 8);
    assert_eq!(rows[1]["transfers"], 17);
    assert_eq!(rows[1]["limit"], 16);
    assert_eq!(rows[2]["written"]["Ok"]["busiest"], json!([12, 16]));
    assert_eq!(rows[4]["written"]["Ok"]["busiest"], json!([18, 11]));
}
