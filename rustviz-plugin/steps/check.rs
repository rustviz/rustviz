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
    trace_path(mode, example, &source)
}

fn trace_path(mode: &str, example: &str, source: &Path) -> Vec<Value> {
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

fn membership(name: &str, code: &str) -> Vec<Value> {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join(format!("{name}.rs"));
    std::fs::write(&file, code).unwrap();
    trace_path("membership", name, &file)
}

#[test]
fn a_definition_has_an_origin_even_if_its_tokens_keep_their_spans() {
    let rows = membership(
        "expansion",
        r#"
macro_rules! pick { ($f:tt $n:tt $p:tt $a:tt $b:tt) => { $f $n $p $b } }
pick! { fn second (x: String) { x; } { take(x); } }
macro_rules! same { ($($t:tt)*) => { $($t)* } }
same! { fn harmless(x: i32) { x; } }
macro_rules! reorder { ($b:tt $f:tt $n:tt $p:tt) => { $f $n $p $b } }
reorder! { { x; } fn back (x: i32) }
fn take(x: String) {}
#[cfg(any())] fn absent() {}
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("second", "Outside"),
            ("harmless", "Outside"),
            ("back", "Outside"),
            ("take", "Inside")
        ]
    );
    for r in &rows[..3] {
        assert_eq!(r["written"]["Err"]["reason"], "Expansion");
        assert_eq!(r["lowered"]["Err"]["reason"], "Expansion");
    }
}

#[test]
fn only_a_function_can_receive_a_skip_and_an_impl_can_hide_its_methods() {
    let rows = membership(
        "owners",
        r#"
fn s(x: i32) { x; } const D: i32 = { let a = 1; a }; // rustviz: skip
struct T;
impl T { // rustviz: hide
    fn hidden() {}
}
fn shown() {}
"#,
    );
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["name"], "s");
    for (i, line, hidden) in [(0, 2, false), (1, 4, true)] {
        assert_eq!(rows[i]["decision"], "Author");
        assert_eq!(rows[i]["line"], line);
        assert_eq!(rows[i]["hidden"], hidden);
    }
    assert_eq!(rows[2]["decision"], "Inside");
}

#[test]
fn signature_and_implicit_conversions_are_checked_before_the_agreement_test() {
    let rows = membership(
        "interfaces",
        r#"
fn late<'a>(x: i32) {}
fn bound(x: i32) where String: Clone {}
#[track_caller] fn tracked() {}
fn caller() { tracked(); }
const fn constant() {}
extern "C" fn foreign() {}
fn wide(n: u64) {}
fn adjustment() -> String { <String as From<&str>>::from("x") }
fn character() -> String { String::from('a') }
"#,
    );
    let reasons = [
        "Generic",
        "Generic",
        "Attribute",
        "Call",
        "Header",
        "Header",
        "Type",
        "Adjustment",
        "Call",
    ];
    assert_eq!(rows.len(), reasons.len());
    for (r, reason) in rows.iter().zip(reasons) {
        assert_eq!(r["decision"], "Outside", "{r}");
        assert_eq!(r["written"]["Err"]["reason"], reason, "{r}");
    }
    for (i, reason) in [(4, "Header"), (5, "Header"), (6, "Type"), (8, "Call")] {
        assert_eq!(rows[i]["lowered"]["Err"]["reason"], reason, "{}", rows[i]);
    }
}

#[test]
fn the_driver_measures_real_locals_locations_and_uses() {
    let mut code = String::new();
    for (i, uses, locals) in [(0, 1094, 547), (1, 1095, 548)] {
        code.push_str(&format!(
            "fn hot{i}(mut x:i32) {{\n{} }}\n",
            "x=1;\n".repeat(uses)
        ));
        code.push_str(&format!("fn grid{i}(n0:i32) {{\n"));
        for n in 1..locals {
            code.push_str(&format!("let n{n}=n{};\n", n - 1));
        }
        code.push_str("}\n");
    }
    let rows = membership("limits", &code);
    assert_eq!(
        ledger(&rows),
        [
            ("hot0", "Inside"),
            ("grid0", "Inside"),
            ("hot1", "TooLarge"),
            ("grid1", "TooLarge")
        ]
    );
    for (i, dimension, count, locations) in [(2, "uses", 1095, 1097), (3, "grid", 548, 2190)] {
        let row = &rows[i];
        assert_eq!(row["dimension"], dimension);
        assert_eq!(row["limit"], 1_200_000);
        assert_eq!(row["measured"], count * locations);
        assert_eq!(row["lowered"]["Ok"]["size"]["locations"], locations);
    }
}

#[test]
fn cargo_answers_once_for_the_selected_file_even_on_a_repeat() {
    use std::fs;
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("build.rs"), "fn main() {}").unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='two'\nversion='0.1.0'\nedition='2021'\n[workspace]\n",
    )
    .unwrap();
    for (name, code) in [
        ("lib", "mod shapes; pub fn library() {}"),
        ("main", "mod other; fn main() {}"),
        ("shapes", "pub fn square() {}"),
        ("other", "pub fn bin_only() {}"),
        ("orphan", "pub fn never_compiled() {}"),
    ] {
        fs::write(root.join(format!("src/{name}.rs")), code).unwrap();
    }
    let run = |file: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cargo-rv-plugin"));
        cmd.current_dir(root)
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env("CARGO_NET_OFFLINE", "true")
            .args(["rv-plugin", "--lesson", "membership"]);
        if !file.is_empty() {
            cmd.args(["--file", file]);
        }
        cmd.output().unwrap()
    };
    for (file, name) in [
        ("", "library"),
        ("src/lib.rs", "library"),
        ("src/shapes.rs", "shapes::square"),
        ("src/shapes.rs", "shapes::square"),
        ("src/other.rs", "other::bin_only"),
        ("src/main.rs", "main"),
    ] {
        let out = run(file);
        assert!(
            out.status.success(),
            "{file}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let rows: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(ledger(&rows), [(name, "Inside")], "{file}");
    }
    let none = run("src/orphan.rs");
    assert!(!none.status.success() && none.stdout.is_empty());
    assert!(String::from_utf8_lossy(&none.stderr).contains("unavailable"));
    // Both binaries own this module. Never pick the one that happens
    // to finish first. A binary with errors must also block all output.
    fs::create_dir(root.join("src/bin")).unwrap();
    let bin = root.join("src/bin/second.rs");
    fs::write(&bin, "#[path=\"../other.rs\"] mod other; fn main() {}").unwrap();
    let ambiguous = run("src/other.rs");
    assert!(!ambiguous.status.success() && ambiguous.stdout.is_empty());
    assert!(String::from_utf8_lossy(&ambiguous.stderr).contains("multiple targets"));
    fs::write(&bin, "fn main() { missing(); }").unwrap();
    let bad = run("src/lib.rs");
    assert!(!bad.status.success() && bad.stdout.is_empty());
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
