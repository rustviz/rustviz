//! Each test exercises the real plugin driver in a fresh compiler
//! process. No compiler-private values cross the process boundary.
use serde_json::{json, Value};
use std::{path::Path, process::Command, sync::OnceLock};

// Use the same edition for reading a lesson and testing an edit.
const EDITION: &str = "--edition=2024";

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

// Some tests concern one path into a local. Keep the assertion
// about multiplicity separate from assertions about that path.
fn one_definition(entries: &Value) -> &Value {
    let [entry] = entries.as_array().unwrap().as_slice() else {
        panic!("expected one definition")
    };
    entry
}

mod arguments;
mod branches;
mod conditions;
mod delivery;
mod direct;
mod empty;
mod ends;
mod entrances;
mod installations;
mod matching;
mod mentions;
mod page;
mod paired;
mod printing;
mod receipts;
mod results;
mod short_circuit;
mod stored;
mod suppliers;
mod temporaries;
mod temporary_loans;
mod tested;

fn trace_path(mode: &str, example: &str, source: &Path) -> Vec<Value> {
    let Value::Array(rows) = output(mode, example, source) else {
        panic!("expected an array")
    };
    rows
}

fn output(mode: &str, example: &str, source: &Path) -> Value {
    output_with(mode, example, source, &[])
}

fn output_with(mode: &str, example: &str, source: &Path, flags: &[&str]) -> Value {
    output_as(mode, example, source, flags, EDITION)
}

fn output_as(mode: &str, example: &str, source: &Path, flags: &[&str], edition: &str) -> Value {
    let output = driver(mode, source, flags, edition, None);
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{example} {err}");
    let text = String::from_utf8(output.stdout).unwrap();
    if std::env::var_os("SHOW_LESSON").is_some() {
        println!("{text}");
    }
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{example} {e}: {text} {err}"))
}

fn driver(
    mode: &str,
    source: &Path,
    flags: &[&str],
    edition: &str,
    page_bytes: Option<usize>,
) -> std::process::Output {
    let name = format!(
        "lesson_{}_{}",
        mode,
        source.file_stem().unwrap().to_str().unwrap()
    );
    // Two tests may ask the same question about the same file in
    // parallel. Give each compiler its own metadata output.
    use std::sync::atomic::{AtomicUsize, Ordering};
    static INVOCATION: AtomicUsize = AtomicUsize::new(0);
    let unique = INVOCATION.fetch_add(1, Ordering::Relaxed);
    Command::new(env!("CARGO_BIN_EXE_rv-plugin-driver"))
        .arg(format!("-Cextra-filename=-{}-{unique}", std::process::id()))
        .args([
            edition,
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
        .args(flags)
        .arg(source)
        .env("RUSTVIZ_STRICT", "1")
        .env("CARGO_PRIMARY_PACKAGE", "1")
        .env("CARGO_CRATE_NAME", &name)
        .env("CARGO_PKG_NAME", &name)
        .env(
            "PLUGIN_ARGS",
            json!({"write_to_cwd":false,"file":null,"lesson":mode,"page_bytes":page_bytes})
                .to_string(),
        )
        .output()
        .unwrap()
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
fn only_the_function_can_receive_a_skip_and_the_impl_stays() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("owners.rs");
    std::fs::write(
        &file,
        r#"
fn s(x: i32) { x; } const D: i32 = { let a = 1; a }; // rustviz: skip
struct T;
impl T { // rustviz: hide
    fn hidden() {}
}
fn shown() {}
"#,
    )
    .unwrap();
    let page = output("page", "owners", &file);
    let rows = page["inventory"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["name"], "s");
    assert_eq!(rows[0]["decision"], "Author");
    assert_eq!(rows[0]["line"], 2);
    assert_eq!(rows[0]["hidden"], false);
    assert_eq!(rows[1]["decision"], "Inside");
    assert_eq!(rows[1]["drawn"], true);
    assert!(page["code_panel"].as_str().unwrap().contains("hidden"));
    let warnings = page["author_warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0][0], 4);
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
fn array(n: [u64; 2]) {}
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
    ];
    assert_eq!(rows.len(), reasons.len() + 2);
    for (r, reason) in rows.iter().zip(reasons) {
        assert_eq!(r["decision"], "Outside", "{r}");
        assert_eq!(r["written"]["Err"]["reason"], reason, "{r}");
    }
    for row in &rows[7..] {
        assert_eq!(row["decision"], "Inside", "{row}");
        assert!(row["written"]["Ok"].is_object());
        assert!(row["lowered"]["Ok"].is_object());
    }
    for (i, reason) in [(4, "Header"), (5, "Header"), (6, "Type")] {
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
        "[package]\nname='two'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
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
            .env("RUSTVIZ_STRICT", "1")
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
    // The library has no priority over a second reading of
    // those same bytes in a binary target.
    let main = root.join("src/main.rs");
    fs::write(&main, "mod shapes; fn main() {}").unwrap();
    let both = run("src/shapes.rs");
    assert!(!both.status.success() && both.stdout.is_empty());
    assert!(String::from_utf8_lossy(&both.stderr).contains("multiple targets"));
    fs::write(&main, "#[path=\"lib.rs\"] mod lib_root; fn main() {}").unwrap();
    let default = run("");
    assert!(!default.status.success() && default.stdout.is_empty());
    assert!(String::from_utf8_lossy(&default.stderr).contains("multiple targets"));
    fs::write(&main, "mod other; fn main() {}").unwrap();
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
            ("reference", "Inside"),
            ("branch", "Inside"),
            ("again", "Inside"),
            ("block", "Inside"),
            ("erased", "Outside"),
            ("forwarded", "Outside"),
            ("named", "Outside"),
            ("fine", "Inside")
        ],
        "{rows:?}"
    );
    assert_eq!(
        rows[2]["written"]["Ok"]["bindings"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        rows[2]["lowered"]["Ok"]["roots"].as_object().unwrap().len(),
        2
    );
    assert!(rows[3]["written"]["Ok"].is_object());
    assert!(rows[3]["lowered"]["Ok"].is_object());
    for (i, why) in [(4, "Attribute"), (5, "Expansion")] {
        assert_eq!(rows[i]["written"]["Err"]["reason"], why);
        assert_eq!(rows[i]["lowered"]["Err"]["reason"], why);
    }
    // The instantiated constructor is readable. TEXT is a named
    // constant, which is neither a literal nor a local input.
    assert_eq!(rows[6]["written"]["Err"]["reason"], "Projection");
    assert_eq!(rows[6]["lowered"]["Err"]["reason"], "UnsupportedOperand");
}

#[test]
fn skip_covers_all_starts_but_hide_refuses_shared_rows_and_nested_items() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/1/authors.rs");
    let page = output("page", "1/authors", &file);
    let rows = page["inventory"].as_array().unwrap();
    assert_eq!(
        ledger(rows),
        [
            ("first", "Author"),
            ("second", "Author"),
            ("private", "Inside"),
            ("intact", "Inside"),
            ("helper", "Inside"),
            ("outer", "Outside"),
            ("outer::nested", "Inside"),
            ("end", "Inside"),
            ("remark", "Inside"),
            ("expression", "Inside"),
            ("one_line", "Author")
        ],
        "{rows:?}"
    );
    for i in [0, 1, 10] {
        assert_eq!(rows[i]["hidden"], false);
    }
    assert_eq!(page["author_warnings"][0][0], 9);
    assert_eq!(page["author_warnings"][1][0], 11);
    let readings = trace("membership", "1/authors");
    for (i, r) in readings.iter().enumerate() {
        assert_eq!(r["decision"], if i == 5 { "Outside" } else { "Inside" });
    }
    assert!(readings[2]["written"]["Ok"].is_object());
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
            ("add", "Inside"),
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

fn histories(example: &str) -> Vec<Value> {
    trace("values", example)
        .into_iter()
        .map(|mut row| {
            assert_eq!(row["decision"], "Inside", "{row}");
            assert!(row["values"]["Ok"].is_object(), "{row}");
            row["values"]["Ok"].take()
        })
        .collect()
}

fn ops(h: &Value) -> Vec<(&str, u64)> {
    h["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["op"].as_str().unwrap(), e["row"].as_u64().unwrap()))
        .collect()
}

fn gap(h: &Value, row: u64) -> &Value {
    let g = h["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| {
            g["inline"].is_null()
                && g["first"].as_u64().unwrap() <= row
                && row <= g["last"].as_u64().unwrap()
        })
        .unwrap();
    &g["slots"]
}

#[test]
fn pending_arguments_keep_their_own_receipt_across_an_assignment() {
    let h = histories("2/pending");
    let p = &h[1];
    assert_eq!(
        ops(p),
        [
            ("Enter", 7),
            ("Enter", 7),
            ("Empty", 8),
            ("Read", 9),
            ("Read", 9),
            ("Write", 9),
            ("Read", 9),
            ("Call", 9),
            ("Write", 9),
            ("Read", 10),
            ("Return", 10),
        ]
    );
    let e = &p["events"];
    assert_eq!(e[3]["receipt"], 0);
    assert_eq!(e[6]["receipt"], 5);
    assert_eq!(e[7]["args"], json!([{"From":3},"Constant",{"From":6}]));
    assert_eq!(e[8]["input"], json!({"From":7}));
    assert_eq!(p["exit"], json!([{"Moved":6},{"Moved":4},{"Moved":9}]));

    // In x=x the old value has just left. In x=y that same value
    // remains in x until the assignment destroys it.
    let r = &h[2];
    assert_eq!(
        ops(r),
        [
            ("Enter", 13),
            ("Enter", 13),
            ("Read", 14),
            ("Write", 14),
            ("Read", 15),
            ("Drop", 15),
            ("Write", 15),
            ("Read", 16),
            ("Drop", 16),
        ]
    );
    assert_eq!(r["events"][5]["cause"], json!({"Replace":0}));
    assert_eq!(r["events"][5]["value"], 3);
    assert_eq!(r["events"][8]["cause"], "Discard");
    assert_eq!(r["events"][8]["value"], 7);
    assert_eq!(gap(r, 14)[0]["take"], false);
    assert_eq!(gap(r, 15)[0]["take"], true);
}

#[test]
fn call_results_flow_to_one_consumer_and_only_live_strings_drop() {
    let h = histories("2/results");
    let p = &h[1];
    assert_eq!(
        ops(p),
        [
            ("Enter", 7),
            ("Enter", 7),
            ("Call", 10),
            ("Call", 10),
            ("Write", 10),
            ("Call", 11),
            ("Write", 11),
            ("Call", 12),
            ("Call", 12),
            ("Drop", 12),
            ("Drop", 13),
            ("Drop", 13),
            ("Drop", 13),
            ("Drop", 13),
        ]
    );
    let e = &p["events"];
    assert_eq!(e[2]["args"], json!(["Constant"]));
    assert_eq!(e[3]["args"], json!([{"From":2}]));
    assert_eq!(e[4]["input"], json!({"From":3}));
    assert_eq!(e[9]["cause"], "Discard");
    assert_eq!(e[9]["value"], 8);
    for (i, (slot, value)) in [(3, 6), (2, 4), (1, 1), (0, 0)].into_iter().enumerate() {
        assert_eq!(e[10 + i]["cause"], json!({"Exit":slot}));
        assert_eq!(e[10 + i]["value"], value);
    }
    // No insertion between the contributing token and the end of
    // the literal. Kept already has a value at the first real gap.
    assert_eq!(p["gaps"][1]["first"], 11);
    assert_eq!(gap(p, 11)[2]["state"], json!({"Full":4}));
    assert_eq!(ops(&h[2]), [("Call", 16), ("Call", 16), ("Return", 16)]);
    assert_eq!(h[2]["events"][2]["input"], json!({"From":1}));
    assert_eq!(h[2]["gaps"].as_array().unwrap().len(), 1);
}

#[test]
fn each_gap_combines_its_current_state_with_the_first_later_use_or_store() {
    let h = histories("2/gaps");
    let p = &h[1];
    let e = &p["events"];
    for i in [6, 7] {
        assert_eq!(e[i]["mode"], "Copy");
        assert_eq!(e[i]["receipt"], 0);
    }
    assert_ne!(e[6]["source"]["token"], e[7]["source"]["token"]);
    assert_eq!(e[8]["args"], json!([{"From":6},{"From":7}]));
    assert_eq!(gap(p, 8).as_array().unwrap().len(), 3);
    let g = gap(p, 11);
    assert_eq!(
        g[0],
        json!({"state":{"Full":0},"read":true,"exclusive":false,"take":null,"assign":false})
    );
    // s is demanded. t is replaced before its next use.
    assert_eq!(
        g[1],
        json!({"state":{"Full":1},"read":true,"exclusive":false,"take":false,"assign":false})
    );
    assert_eq!(
        g[2],
        json!({"state":{"Full":2},"read":true,"exclusive":true,"take":true,"assign":true})
    );
    // fixed has its single assignment ahead of it, spare never
    // receives one. The third empty binding is mutable.
    for (slot, assign, take) in [
        (3, false, None),
        (4, true, Some(false)),
        (5, true, Some(false)),
    ] {
        assert_eq!(
            g[slot],
            json!({"state":"Empty","read":false,"exclusive":false,"take":take,"assign":assign})
        );
    }
    assert_eq!(
        gap(p, 14)[1],
        json!({"state":{"Moved":11},"read":false,"exclusive":false,"take":false,"assign":false})
    );
    assert_eq!(gap(p, 15)[2]["take"], false);
    assert_eq!(
        gap(p, 16)[2],
        json!({"state":{"Moved":16},"read":false,"exclusive":false,"take":false,"assign":true})
    );
    assert_eq!(gap(p, 16)[5]["take"], true);
}

#[test]
fn assignment_results_keep_their_dates_and_literals_return_at_the_token() {
    let h = histories("2/dates");
    let p = &h[0];
    assert_eq!(ops(p), [("Enter", 3), ("Write", 6), ("Write", 6)]);
    assert_eq!(p["events"][1]["target"]["token"]["first"], 6);
    assert_eq!(p["events"][2]["target"]["token"]["first"], 4);
    assert_eq!(p["exit"], json!([{"Full":2}]));
    assert_eq!(ops(&h[1]), [("Return", 10)]);
    assert_eq!(ops(&h[2]), [("Return", 15)]);
    assert_eq!(
        ops(&h[3]),
        [
            ("Enter", 19),
            ("Read", 21),
            ("Write", 21),
            ("Write", 21),
            ("Write", 22),
            ("Write", 22),
        ]
    );
    let g = &h[3]["gaps"];
    assert_eq!(g.as_array().unwrap().len(), 4);
    assert_eq!(g[2]["first"], 22);
    assert_eq!(
        g[2]["inline"],
        include_str!("2/dates.rs").find("; x = 4").unwrap() + 1
    );
    assert_eq!(g[2]["cut"], 5);
    assert_eq!(g[2]["slots"][0]["state"], json!({"Full":4}));
    assert_eq!(
        (g[3]["first"].as_u64(), g[3]["last"].as_u64()),
        (Some(23), Some(24))
    );
    assert_eq!(g[3]["cut"], 6);
    assert_eq!(g[3]["slots"][0]["state"], json!({"Full":5}));
}

#[test]
fn gaps_avoid_nested_comments_and_precede_the_unit_return() {
    let h = histories("2/dates");
    let spans: Vec<_> = h[4]["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| json!([g["first"], g["last"], g["cut"]]))
        .collect();
    assert_eq!(
        spans,
        [
            json!([27, 27, 1]),
            json!([29, 29, 5]),
            json!([33, 33, 5]),
            json!([34, 34, 7])
        ]
    );
    assert_eq!(gap(&h[4], 29), gap(&h[4], 33));
    assert_eq!(ops(&h[5]), [("Enter", 35), ("Read", 36), ("Return", 36)]);
    assert_eq!(h[5]["gaps"][1]["cut"], 2);
    assert_eq!(ops(&h[11]), [("Call", 57), ("Return", 57)]);
    assert_eq!(h[11]["gaps"][1]["cut"], 1);
    assert!(ops(&h[12]).is_empty());
}

#[test]
fn split_calls_declarations_and_discards_have_distinct_token_dates() {
    let h = histories("2/dates");
    assert_eq!(
        ops(&h[7]),
        [
            ("Enter", 39),
            ("Enter", 39),
            ("Read", 41),
            ("Read", 42),
            ("Call", 42)
        ]
    );
    assert_eq!(ops(&h[8]), [("Call", 45), ("Drop", 46)]);
    assert_eq!(ops(&h[9]), [("Empty", 49)]);
    assert_eq!(ops(&h[10]), [("Call", 54), ("Drop", 54)]);
}

#[test]
fn interpretation_keeps_the_ledger_and_only_extends_members() {
    let mut actual = trace("values", "1/room");
    let original = trace("membership", "1/room");
    for r in &mut actual {
        let history = r.as_object_mut().unwrap().remove("values");
        if r["decision"] == "Inside" {
            assert!(history.unwrap()["Ok"].is_object());
        } else {
            assert!(history.is_none());
        }
    }
    assert_eq!(actual, original);
}

fn actual_drop(e: &Value) -> bool {
    e["op"] == "Drop"
        || e["op"] == "DropThrough"
        || (e["op"] == "EndTemporary" && e["dropped"] == true)
}

fn checked(file: &str) -> Vec<Value> {
    let rows = trace("checked", file);
    let mut errors = Vec::new();
    for r in &rows {
        if r["decision"] == "Inside" {
            let proof = &r["proof"]["Ok"];
            if proof.is_array() {
                branches::family(r);
                continue;
            }
            if !proof.is_object() {
                errors.push(format!(
                    "{} {:?} {:?}",
                    r["name"], r["values"]["Err"], r["proof"]
                ));
                continue;
            }
            let h = &r["values"]["Ok"];
            assert_eq!(proof["events"], h["events"].as_array().unwrap().len());
            assert_eq!(proof["gaps"], h["gaps"].as_array().unwrap().len());
            let drops = h["events"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| actual_drop(e))
                .count();
            assert_eq!(proof["drops"].as_array().unwrap().len(), drops);
        } else {
            assert!(r.get("proof").is_none());
        }
    }
    assert!(errors.is_empty(), "{file} {errors:?}");
    rows
}

#[test]
fn check_each_previous_example_against_the_instructions() {
    for file in [
        "1/admit",
        "1/authors",
        "1/boundary",
        "1/room",
        "2/pending",
        "2/gaps",
        "2/results",
        "2/dates",
    ] {
        checked(file);
    }
}

#[test]
fn rustc_judges_one_inserted_statement_at_a_time() {
    let records = checked("2/gaps");
    let body = &records[1];
    let h = &body["values"]["Ok"];
    let src = include_str!("2/gaps.rs");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("edits.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let mut trials = 0;
    for (line, slot, name) in [
        (11, 1, "s"),
        (11, 2, "t"),
        (11, 3, "fixed"),
        (11, 4, "spare"),
        (16, 2, "t"),
        (16, 5, "ready"),
    ] {
        let answer = &gap(h, line)[slot];
        let value = if name == "fixed" {
            "1"
        } else {
            "String::from(\"new\")"
        };
        for (key, edit) in [
            ("read", format!("let _ = &{name};")),
            ("exclusive", format!("let _ = &mut {name};")),
            ("take", format!("drop({name});")),
            ("assign", format!("{name} = {value};")),
        ] {
            if key == "take" && name == "fixed" {
                continue;
            }
            let allowed = answer[key].as_bool().unwrap();
            let mut lines: Vec<_> = src.lines().collect();
            lines.insert(line as usize - 1, &edit);
            std::fs::write(&file, lines.join("\n")).unwrap();
            let output = Command::new(&rustc)
                .args([
                    EDITION,
                    "--crate-type=lib",
                    "--emit=metadata",
                    "--color=never",
                    "--out-dir",
                ])
                .arg(dir.path())
                .arg(&file)
                .output()
                .unwrap();
            let err = String::from_utf8_lossy(&output.stderr);
            if !output.status.success() {
                assert!(
                    ["E0381", "E0382", "E0384", "E0596"]
                        .iter()
                        .any(|code| err.contains(&format!("error[{code}]"))),
                    "L{line} {edit}: {err}"
                );
            }
            assert_eq!(output.status.success(), allowed, "L{line} {edit}: {err}");
            trials += 1;
        }
    }
    assert_eq!(trials, 23);
}

#[test]
fn elaboration_removes_vacant_drops_without_conflating_replacements_and_exit() {
    let p = checked("3/replace");
    assert_eq!(ledger(&p), [("take", "Inside"), ("fresh", "Inside")]);
    let h = &p[1]["values"]["Ok"];
    let drops: Vec<_> = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["op"] == "Drop")
        .map(|e| (&e["row"], &e["cause"]))
        .collect();
    assert_eq!(
        json!(drops),
        json!([[10,{"Replace":0}],[12,"Discard"],[13,{"Exit":1}]])
    );
    assert_eq!(p[1]["proof"]["Ok"]["drops"].as_array().unwrap().len(), 3);
}

#[test]
fn repeated_operands_preserve_evaluation_order_even_on_different_rows() {
    let p = checked("3/copies");
    assert_eq!(ledger(&p), [("together", "Inside"), ("copies", "Inside")]);
    let e = &p[1]["values"]["Ok"]["events"];
    assert_eq!(e[1]["receipt"], 0);
    assert_eq!(e[3]["receipt"], 2);
    assert_eq!(e[4]["args"], json!([{"From":1},"Constant",{"From":3}]));
    assert_eq!(e[1]["row"], 9);
    assert_eq!(e[3]["row"], 13);
    assert_eq!(e[4]["row"], 15);
}

#[test]
fn compiler_spans_recover_raw_names_and_qualified_calls() {
    let p = checked("3/paths");
    assert_eq!(
        ledger(&p),
        [
            ("keep", "Inside"),
            ("paths", "Inside"),
            ("adjusted", "Inside")
        ]
    );
    let adjusted = &p[2]["values"]["Ok"]["events"];
    assert_eq!(adjusted[0]["call"], 1);
    assert_eq!(adjusted[1]["path"]["first"], 18);
    assert_eq!(adjusted[2]["row"], 18);
    let e = &p[1]["values"]["Ok"]["events"];
    assert_eq!(e[1]["row"], 10);
    assert_eq!(e[2]["path"]["first"], 8);
    assert_eq!(e[2]["row"], 11);
    assert_eq!(e[4]["row"], 14);
}

#[test]
fn a_final_return_without_a_semicolon_has_no_cut_before_the_brace() {
    let p = checked("49/last_owner");
    let send = &p[0]["values"]["Ok"];
    assert_eq!(
        ops(send),
        [
            ("Enter", 3),
            ("Enter", 3),
            ("Read", 6),
            ("Return", 6),
            ("Drop", 9)
        ]
    );
    let done = &p[1]["values"]["Ok"];
    assert_eq!(ops(done), [("Enter", 11), ("Read", 12), ("Return", 12)]);
    let finish = &p[2]["values"]["Ok"];
    assert_eq!(ops(finish), [("Call", 17), ("Return", 17)]);
    for (h, line) in [(send, 4), (done, 12), (finish, 17)] {
        let gaps = h["gaps"].as_array().unwrap();
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0]["first"], line);
        assert_eq!(gaps[0]["last"], line);
    }
    let rows = checked("49/earlier_return");
    assert_eq!(
        ledger(&rows),
        [
            ("early", "Outside"),
            ("nested", "Outside"),
            ("bare", "Outside"),
            ("last", "Inside")
        ]
    );
    assert_eq!(
        ops(&rows[3]["values"]["Ok"]),
        [("Enter", 16), ("Read", 17), ("Return", 17)]
    );
}

#[test]
fn only_the_direct_final_return_keeps_a_value_without_a_following_gap() {
    let p = checked("8/end");
    assert_eq!(
        ledger(&p),
        [
            ("finish", "Inside"),
            ("give", "Inside"),
            ("done", "Inside"),
            ("early", "Outside"),
            ("bare", "Outside")
        ]
    );
    let finish = &p[0]["values"]["Ok"];
    assert_eq!(
        ops(finish),
        [
            ("Enter", 3),
            ("Enter", 3),
            ("Read", 5),
            ("Return", 5),
            ("Drop", 6)
        ]
    );
    assert_eq!(finish["gaps"].as_array().unwrap().len(), 1);
    assert_eq!(finish["gaps"][0]["first"], 4);
    assert_eq!(finish["gaps"][0]["last"], 4);
    assert_eq!(ops(&p[1]["values"]["Ok"]), [("Return", 10)]);
    let unit = &p[2]["values"]["Ok"];
    assert_eq!(ops(unit), [("Enter", 13), ("Read", 14), ("Return", 14)]);
    assert_eq!(unit["gaps"].as_array().unwrap().len(), 1);
    assert_eq!(unit["gaps"][0]["first"], 14);
    assert_eq!(unit["gaps"][0]["last"], 14);
}

#[test]
fn an_assignment_contributes_a_date_even_when_the_operand_is_unit() {
    let p = checked("3/unit");
    assert_eq!(ledger(&p), [("last", "Inside"), ("unit", "Inside")]);
    let h = &p[1]["values"]["Ok"];
    assert_eq!(
        ops(h),
        [
            ("Enter", 5),
            ("Enter", 5),
            ("Write", 8),
            ("Write", 8),
            ("Call", 12),
            ("Write", 12),
            ("Read", 14),
            ("Write", 14),
            ("Write", 15),
            ("Read", 16),
            ("Return", 16),
        ]
    );
}

#[test]
fn a_pending_declaration_has_a_number_but_does_not_hide_yet() {
    let p = checked("8/names");
    let h = &p[1]["values"]["Ok"];
    let g = |row| {
        h["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["first"] == row)
            .unwrap()
    };
    assert_eq!(g(18)["active"], json!([0, 2]));
    assert_eq!(g(18)["slots"][0]["hidden_by"], 2);
    assert_eq!(g(18)["slots"][1]["state"], json!({"Full":2}));
    assert_eq!(g(20)["slots"][0]["hidden_by"], 1);
    assert_eq!(g(22)["active"], json!([0, 1, 3]));
    assert_eq!(g(22)["slots"][0]["hidden_by"], 3);
    assert_eq!(g(23)["slots"][1]["read"], true);

    let first = &p[0]["values"]["Ok"];
    let at = gap(first, 10);
    for (slot, winner) in [(0, 7), (1, 5), (3, 6), (4, 7)] {
        assert_eq!(at[slot]["hidden_by"], winner);
        for question in ["read", "take", "exclusive", "assign"] {
            assert_eq!(at[slot][question], false);
        }
    }
    assert_eq!(at[0]["state"], json!({"Full":0}));
    assert_eq!(at[1]["state"], json!({"Moved":4}));
    assert_eq!(at[3]["state"], "Empty");
    assert_eq!(gap(first, 11)[0]["exclusive"], true);
    let events = &first["events"];
    for (i, slot) in [(11, 7), (12, 5), (13, 4)] {
        assert_eq!(events[i]["cause"], json!({"Exit":slot}));
    }
}

#[test]
fn a_receipt_precedes_inner_drops_and_a_consumer_waits_for_them() {
    let p = checked("8/tails");
    assert_eq!(
        ledger(&p),
        [
            ("send", "Inside"),
            ("units", "Inside"),
            ("not_a_store", "Outside"),
            ("not_an_exit", "Outside")
        ]
    );
    let h = &p[0]["values"]["Ok"];
    assert_eq!(
        ops(h)[6..],
        [
            ("Read", 8),
            ("Write", 8),
            ("Drop", 9),
            ("Drop", 10),
            ("Call", 12),
            ("Write", 12),
            ("Read", 13),
            ("Return", 13),
            ("Drop", 14)
        ]
    );
    assert_eq!(h["events"][7]["target"]["slot"], 2);
    let u = &p[1]["values"]["Ok"];
    assert_eq!(
        ops(u)[3..],
        [
            ("Read", 21),
            ("Write", 21),
            ("Write", 25),
            ("Write", 26),
            ("Write", 27),
            ("Write", 29)
        ]
    );
    assert_eq!(u["gaps"][4]["cut"], 4);
    assert_eq!(u["gaps"][5]["cut"], 5);

    let operands = checked("8/operands");
    let h = &operands[1]["values"]["Ok"];
    assert_eq!(
        ops(h)[11..],
        [
            ("Read", 12),
            ("Call", 13),
            ("Drop", 13),
            ("Write", 13),
            ("Call", 15),
            ("Write", 15),
            ("Read", 16),
            ("Drop", 17),
            ("Drop", 17)
        ]
    );
    assert_eq!(h["events"][12]["args"], json!([{"From":5},{"From":11}]));
    assert_eq!(h["events"][13]["value"], 10);
    assert_eq!(h["events"][18]["cause"], json!({"Exit":5}));
    assert_eq!(h["events"][19]["cause"], "Discard");
    assert_eq!(h["events"][19]["value"], 17);
}

#[test]
fn overflow_checks_change_the_instructions_but_preserve_the_value_history() {
    for file in [
        "9/arithmetic",
        "9/comparisons",
        "9/assignments",
        "9/contributions",
    ] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("steps")
            .join(file)
            .with_extension("rs");
        let on = output_with("checked", file, &source, &["-Coverflow-checks=on"]);
        let off = output_with("checked", file, &source, &["-Coverflow-checks=off"]);
        let left = on.as_array().unwrap();
        let right = off.as_array().unwrap();
        assert_eq!(ledger(left), ledger(right));
        for (a, b) in left.iter().zip(right) {
            if a["decision"] == "Inside" {
                for r in [a, b] {
                    if r["proof"]["Ok"].is_array() {
                        branches::family(r);
                    } else {
                        assert!(r["proof"]["Ok"].is_object(), "{file} {r}");
                    }
                }
                assert_eq!(a["values"], b["values"], "{file} {}", a["name"]);
            }
        }
        if file == "9/arithmetic" {
            let blocks = |r: &Value| r["lowered"]["Ok"]["normal"].as_array().unwrap().len();
            assert!(blocks(&left[0]) > blocks(&right[0]));
            // The two signed divisions still test zero and MIN / -1.
            assert_eq!(blocks(&right[0]), 5);
        }
    }
}

#[test]
fn one_operation_consumes_each_materialized_operand_once() {
    let p = checked("9/arithmetic");
    assert!(p.iter().all(|r| r["decision"] == "Inside"));
    let e = &p[0]["values"]["Ok"]["events"];
    let codes = e
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["operator"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(codes, ["Neg", "Add", "Sub", "Mul", "Div", "Rem"]);
    assert_eq!(e[10]["args"], json!([{"Computed":6},{"Computed":9}]));
    assert_eq!(e[11]["row"], 6);
    assert_eq!(e[14]["args"], json!([{"From":12},{"From":13}]));
    assert_eq!(e[16]["args"], json!([{"Computed":14},{"From":15}]));
    assert_eq!(e[17]["input"], json!({"Computed":16}));
    assert_eq!(
        ops(&p[3]["values"]["Ok"]),
        [("Compute", 20), ("Compute", 21), ("Return", 21)]
    );
    let p = checked("9/comparisons");
    assert_eq!(
        ledger(&p),
        [
            ("compare", "Inside"),
            ("observe", "Inside"),
            ("guarded", "Inside"),
            ("inverted", "Inside"),
            ("text", "Inside"),
            ("bits", "Outside"),
            ("converted", "Outside")
        ]
    );
    let e = p[0]["values"]["Ok"]["events"].as_array().unwrap();
    let codes = e
        .iter()
        .filter_map(|v| v["operator"].as_str())
        .collect::<Vec<_>>();
    assert_eq!(codes, ["Eq", "Ne", "Lt", "Ge", "Gt", "Le"]);
    let text = &p[4]["values"]["Ok"]["events"];
    assert_eq!(text[2]["op"], "Borrow");
    assert_eq!(text[3]["op"], "Borrow");
    assert_eq!(text[5]["op"], "Call");
    assert_eq!(text[5]["args"], json!([{"From":2},{"From":3}]));
    assert_eq!(text[5]["result"], "Bool");
    assert!(e
        .iter()
        .filter(|v| v["op"] == "Compute")
        .all(|v| v["result"] == "Bool"));
}

#[test]
fn compound_assignment_reads_after_its_rhs_and_updates_the_very_same_place() {
    let p = checked("9/assignments");
    assert_eq!(
        ledger(&p),
        [
            ("id", "Inside"),
            ("later", "Inside"),
            ("pending", "Inside"),
            ("outside", "Outside")
        ]
    );
    let e = &p[1]["values"]["Ok"]["events"];
    assert_eq!(e[4]["mode"], "Update");
    assert_eq!(e[4]["receipt"], 2);
    assert_eq!(e[5]["args"], json!([{"From":4},{"From":3}]));
    assert_eq!(e[4]["source"], e[6]["target"]);
    assert_eq!(e[6]["row"], 9);
    assert_eq!(e[11]["receipt"], 10);
    assert_eq!(e[12]["receipt"], 10);
    assert_eq!(e[13]["args"], json!([{"From":12},{"From":11}]));
    let u = &p[2]["values"]["Ok"];
    assert_eq!(
        ops(u)[1..5],
        [("Read", 19), ("Compute", 19), ("Write", 19), ("Write", 19)]
    );
}

#[test]
fn an_operation_ending_with_a_block_follows_its_close() {
    let p = checked("9/contributions");
    let h = &p[3]["values"]["Ok"];
    assert_eq!(h["closes"][0]["cut"], 9);
    assert_eq!(h["events"][9]["operator"], "Sub");
    assert_eq!(h["events"][9]["args"], json!([{"From":2},{"From":8}]));
    assert_eq!(h["events"][9]["row"], 17);
    assert_eq!(h["events"][2]["receipt"], 0);
    assert_eq!(h["events"][8]["receipt"], 7);
    assert_eq!(h["events"][12]["receipt"], 7);

    // The divisor still reads the old x. Its block drops b before
    // division writes directly to x. kept survives both checks.
    let store = &p[5]["values"]["Ok"];
    assert_eq!(store["closes"][0]["cut"], 9);
    assert_eq!(
        ops(store)[7..],
        [
            ("Read", 29),
            ("Drop", 30),
            ("Compute", 30),
            ("Write", 30),
            ("Read", 31),
            ("Return", 31),
            ("Drop", 32),
        ]
    );
    let e = &store["events"];
    assert_eq!(e[7]["receipt"], 0);
    assert_eq!(e[8]["value"], 6);
    assert_eq!(e[9]["operator"], "Div");
    assert_eq!(e[9]["args"], json!([{"From":4},{"From":7}]));
    assert_eq!(e[10]["input"], json!({"Computed":9}));
    assert_eq!(e[11]["receipt"], 10);
    assert_eq!(e[13]["value"], 3);
}

#[test]
fn only_an_intervening_write_changes_the_last_value_of_a_silent_input() {
    let rows = checked("9/checks/waiting");
    assert_eq!(
        ledger(&rows),
        [
            ("set", "Inside"),
            ("id", "Inside"),
            ("g", "Inside"),
            ("a", "Outside"),
            ("b", "Inside"),
            ("c", "Outside"),
            ("d", "Outside"),
            ("e", "Outside"),
            ("f", "Outside"),
            ("visible", "Inside"),
            ("local", "Inside"),
            ("direct", "Inside"),
            ("shadow", "Inside"),
            ("expired", "Inside"),
            ("before_close", "Inside"),
            ("inc", "Inside"),
            ("through_close", "Inside")
        ]
    );
    for r in rows.iter().filter(|r| r["decision"] == "Outside") {
        assert_eq!(r["written"]["Err"]["reason"], "ChangedOperand");
        assert!(r["lowered"]["Ok"].is_object());
    }
}

#[test]
fn only_transfers_need_room_on_their_row() {
    let p = checked("9/contributions");
    let changed = &p[6];
    assert_eq!(changed["decision"], "Outside");
    assert_eq!(changed["written"]["Err"]["reason"], "ChangedOperand");
    assert_eq!(changed["written"]["Err"]["site"]["first"], 35);
    let sum = &p[7];
    assert_eq!(sum["decision"], "Inside");
    assert_eq!(sum["written"]["Ok"]["busiest"], json!([42, 1]));
    let events = sum["values"]["Ok"]["events"].as_array().unwrap();
    assert_eq!(events.iter().filter(|e| e["op"] == "Read").count(), 16);
    assert_eq!(events.iter().filter(|e| e["op"] == "Compute").count(), 15);
}

#[test]
fn each_reference_has_one_supplier_and_only_future_reads_keep_it_live() {
    let bodies = checked("10/copies");
    assert_eq!(
        ledger(&bodies),
        [
            ("siblings", "Inside"),
            ("separate", "Inside"),
            ("same_row", "Inside"),
            ("immutable", "Inside"),
            ("layers", "Inside")
        ]
    );
    let h = &bodies[0]["values"]["Ok"];
    let shared = &h["shared"];
    for r in shared["references"].as_object().unwrap().values() {
        assert_eq!(r["origin"], json!({"Issue":1}));
        assert_eq!(r["lost"], json!({"Replace":19}));
    }
    assert_eq!(shared["loans"]["1"], json!({"owner":0,"receipt":0}));
    assert_eq!(
        shared["ends"],
        json!([{"issue":1,"after":16,"by":{"Named":{"slot":5,"receipt":15}}}])
    );
    for (line, slots) in [
        (5, vec![1]),
        (6, vec![1, 2]),
        (7, vec![1, 2, 3]),
        (8, vec![1, 3]),
        (9, vec![3]),
    ] {
        let x = &gap(h, line)[0];
        let list = slots
            .into_iter()
            .map(|s| {
                let id = [0, 2, 5, 8][s];
                json!({"issue":1,"by":{"Named":{"slot":s,"receipt":id}}})
            })
            .collect::<Vec<_>>();
        assert_eq!(x["demands"], json!(list));
        assert_eq!(
            (&x["read"], &x["exclusive"], &x["assign"]),
            (&json!(true), &json!(false), &json!(false))
        );
    }
    assert_eq!(gap(h, 10)[0]["exclusive"], true);
    assert_eq!(gap(h, 10)[1]["read"], true);
    assert_eq!(gap(h, 11)[1]["read"], false);
    let parallel = &bodies[1]["values"]["Ok"];
    assert_eq!(
        gap(parallel, 16)[0]["demands"],
        json!([{"issue":1,"by":{"Named":{"slot":1,"receipt":2}}},{"issue":4,"by":{"Named":{"slot":2,"receipt":5}}}])
    );
    assert_eq!(
        gap(parallel, 17)[0]["demands"],
        json!([{"issue":4,"by":{"Named":{"slot":2,"receipt":5}}}])
    );
    assert_eq!(gap(parallel, 17)[0]["exclusive"], false);
    assert_eq!(gap(parallel, 18)[0]["exclusive"], true);
    for body in &bodies {
        let loans = &body["proof"]["Ok"]["loans"];
        let ends = body["values"]["Ok"]["shared"]["ends"].as_array().unwrap();
        assert_eq!(ends.len(), loans["ends"].as_array().unwrap().len());
        for (i, entry) in ends.iter().enumerate() {
            let issue = entry["issue"].as_u64().unwrap();
            let w = &loans["issues"][issue.to_string()];
            assert!(w["index"].is_number() && w["reserve"].is_array());
            assert!(entry["after"].as_u64().unwrap() > issue);
            let edge = &loans["ends"][i];
            assert_eq!(edge["issue"], issue);
            assert_ne!(edge["after"], edge["before"]);
        }
    }
}

#[test]
fn a_completed_initializer_and_a_first_assignment_have_different_ends() {
    let bodies = checked("10/expiry");
    let after = &bodies[0]["values"]["Ok"];
    assert_eq!(
        ops(after)[4..8],
        [("Borrow", 6), ("Write", 6), ("Drop", 7), ("Inspect", 7)]
    );
    assert_eq!(after["shared"]["ends"][0]["after"], 7);
    let ended = &bodies[2]["values"]["Ok"];
    assert_eq!(ops(ended)[2..4], [("Borrow", 21), ("Write", 21)]);
    assert_eq!(ended["shared"]["ends"][0]["after"], 3);
    assert_eq!(gap(ended, 23)[0]["read"], true);
    assert_eq!(gap(ended, 24)[0]["invalid"], json!({"Close":1}));
    let moved = &bodies[3]["values"]["Ok"];
    assert_eq!(gap(moved, 30)[2]["invalid"], json!({"Move":5}));
    let hidden = checked("10/hidden");
    let h = &hidden[0]["values"]["Ok"];
    let both = gap(h, 8);
    assert_eq!(
        both[0]["demands"],
        json!([{"issue":1,"by":{"Named":{"slot":1,"receipt":2}}}])
    );
    assert_eq!(both[0]["hidden_by"], 2);
    assert_eq!(both[1]["hidden_by"], 3);
    let old = &gap(h, 13)[1];
    assert_eq!(old["invalid"], json!({"Move":12}));
    assert_eq!(old["hidden_by"], 5);
}

#[test]
fn shared_inputs_and_literals_have_no_local_loan() {
    let bodies = checked("10/inputs");
    assert_eq!(
        ledger(&bodies),
        [
            ("incoming", "Inside"),
            ("literals", "Inside"),
            ("later", "Inside"),
            ("second", "Inside"),
            ("twice", "Inside")
        ]
    );
    for body in &bodies[..2] {
        let shared = &body["values"]["Ok"]["shared"];
        assert_eq!(shared["loans"], json!({}));
        assert!(shared["references"]
            .as_object()
            .unwrap()
            .values()
            .all(|r| r["lost"].is_null()));
    }
    assert_eq!(
        bodies[0]["values"]["Ok"]["shared"]["references"]["8"]["origin"],
        json!({"Parameter":1})
    );
    assert_eq!(
        bodies[1]["values"]["Ok"]["shared"]["references"]["3"]["origin"],
        "Literal"
    );
    assert!(bodies[2]["proof"]["Ok"]["loans"]["flows"]
        .as_object()
        .unwrap()
        .values()
        .any(|r| r.as_array().unwrap().len() == 1 && r[0].as_array().unwrap().len() >= 3));
    for body in &bodies[3..] {
        let flows = body["proof"]["Ok"]["loans"]["flows"].as_object().unwrap();
        assert_eq!(
            flows
                .values()
                .filter(|v| v.as_array().unwrap().len() == 2)
                .count(),
            1
        );
        let refs = body["values"]["Ok"]["shared"]["references"]
            .as_object()
            .unwrap();
        assert_eq!(refs.len(), 2);
        let mut values = refs.values();
        assert_eq!(
            values.next().unwrap()["slot"],
            values.next().unwrap()["slot"]
        );
    }
}

#[test]
fn named_signature_lifetimes_but_one_reference_layer_and_inferred_locals() {
    let p = membership(
        "reference_boundary",
        r#"
#![allow(unused)]
type Number=i32;
type Fixed=&'static i32;
fn ground(n:&Number){let s=n;}
fn hidden(r:Fixed){}
fn explicit<'a>(r:&'a i32){}
fn local(n:i32){let r:&'_ i32=&n;}
fn nested(r:&&str){}
fn change(x:&mut String){}
fn read(r:&i32){let n=*r;}
fn reborrow(r:&i32){let n=&*r;}
fn converted(x:String){let r:&str=&x;}
fn promoted(){let r=&3;}
fn temporary(n:i32){let r=&(n+1);}
fn result(x:&String)->&String{x}
fn unused(x:i32){&x;}
"#,
    );
    assert_eq!(
        ledger(&p),
        [
            ("ground", "Inside"),
            ("hidden", "Outside"),
            ("explicit", "Inside"),
            ("local", "Outside"),
            ("nested", "Outside"),
            ("change", "Inside"),
            ("read", "Inside"),
            ("reborrow", "Inside"),
            ("converted", "Inside"),
            ("promoted", "Inside"),
            ("temporary", "Outside"),
            ("result", "Inside"),
            ("unused", "Outside"),
        ]
    );
}

#[test]
fn a_normalized_alias_cannot_hide_written_lifetimes_or_another_body() {
    let rows = membership(
        "alias_arguments",
        r#"
#![allow(unused)]
type Number = i32;
type N<'a> = Number;
type Id<T> = T;
type C<const I: usize> = Number;
type Text<'a> = String;
fn plain(x: &Number) { let y: Id<Number> = 0; }
fn parameter(x: &N<'static>) {}
fn result() -> Id<N<'static>> { 1 }
fn annotated(x: i32) { let r: &N<'_> = &x; }
fn ground(x: N<'static>) {}
fn address(x: &C<{ let mut y = 0; let q = &mut y; 0 }>) {}
fn value(x: C<{ let mut y = 0; let q = &mut y; 0 }>) {}
fn inner(x: i32) { let y: C<{ let q = 3; q }> = x; }
fn path() -> String { Text::<'static>::from("ok") }
fn caller() { ground(1); }
"#,
    );
    assert_eq!(rows.len(), 10);
    assert_eq!(rows[0]["decision"], "Inside");
    for row in &rows[1..9] {
        assert_eq!(row["decision"], "Outside", "{row}");
        assert_eq!(row["written"]["Err"]["reason"], "Type", "{row}");
        assert!(row["written"]["Err"]["site"].is_object(), "{row}");
    }
    assert_eq!(rows[9]["written"]["Err"]["reason"], "Call");
}

#[test]
fn an_unused_lifetime_binder_is_still_written() {
    let code = r#"
trait Out { type O; }
impl<T> Out for T { type O = i32; }
fn written(x: i32) { let r: &<for<'a> fn(i32) as Out>::O = &x; }
fn elided(x: i32) { let r: &<fn(&i32) as Out>::O = &x; }
"#;
    let rows = membership("unused_binder", code);
    assert_eq!(
        ledger(&rows),
        [("written", "Outside"), ("elided", "Inside")]
    );
    let error = &rows[0]["written"]["Err"];
    assert_eq!(error["reason"], "Type");
    let start = error["site"]["start"].as_u64().unwrap() as usize;
    let end = error["site"]["end"].as_u64().unwrap() as usize;
    assert_eq!(&code[start..end], "'a");
}

#[test]
fn take_and_assignment_have_their_own_questions() {
    // In changed an inserted move can fail because of a future issue
    // or a *current* loan. Once q has been inspected, it can succeed.
    let records = checked("10/expiry");
    let src = include_str!("10/expiry.rs");
    for (body, row, slot, edit, denial) in [
        (1usize, 12u64, 0usize, "x;", Some(("E0382", 13, 12))),
        (1, 13, 0, "x;", Some(("E0505", 13, 12))),
        (1, 14, 0, "x;", None),
        (1usize, 12u64, 0usize, "x = String::new();", None),
        (1, 13, 0, "x = String::new();", Some(("E0506", 13, 12))),
        (1, 14, 0, "x = String::new();", None),
        (2, 19, 0, "r = &0;", Some(("E0384", 22, 19))),
        (2, 24, 0, "r = &0;", Some(("E0384", 24, 21))),
        // A stale but mutable reference can receive an independent value.
        (5, 41, 1, "r = &0;", None),
    ] {
        let key = if edit == "x;" { "take" } else { "assign" };
        check_edit(
            src,
            &records[body]["values"]["Ok"],
            row,
            slot,
            key,
            edit,
            denial.as_slice(),
        );
    }
}

fn check_edit(
    src: &str,
    h: &Value,
    row: u64,
    slot: usize,
    key: &str,
    edit: &str,
    denials: &[(&str, u64, u64)],
) {
    let permitted = key
        .split('.')
        .fold(&gap(h, row)[slot], |field, k| &field[k])
        .as_bool()
        .unwrap();
    check_insertion(src, row, edit, permitted, denials)
}

fn check_insertion(src: &str, row: u64, edit: &str, permitted: bool, denials: &[(&str, u64, u64)]) {
    assert_eq!(denials.is_empty(), permitted, "{edit} on {row}");
    let mut lines: Vec<_> = src.lines().collect();
    lines.insert(row as usize - 1, edit);
    check_compiler(&lines.join("\n"), denials);
}

fn compiler_errors(src: &str) -> Vec<Value> {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("edit.rs");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    std::fs::write(&file, src).unwrap();
    let out = Command::new(&rustc)
        .args([
            EDITION,
            "--crate-type=lib",
            "--emit=metadata",
            "--error-format=json",
            "--out-dir",
        ])
        .arg(dir.path())
        .arg(&file)
        .output()
        .unwrap();
    let diagnostics = String::from_utf8(out.stderr).unwrap();
    let errors: Vec<Value> = diagnostics
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .filter(|d| d["level"] == "error" && d["spans"] != json!([]))
        .collect();
    assert_eq!(
        out.status.code(),
        Some(i32::from(!errors.is_empty())),
        "{src}\n{diagnostics}"
    );
    errors
}

fn check_compiler(src: &str, denials: &[(&str, u64, u64)]) {
    let mut required = denials.to_vec();
    let errors = compiler_errors(src);
    for d in &errors {
        let spans = d["spans"].as_array().unwrap();
        let matching = required
            .iter()
            .position(|&(code, primary, other)| {
                d["code"]["code"] == code
                    && spans
                        .iter()
                        .any(|s| s["is_primary"] == true && s["line_start"] == primary)
                    && spans
                        .iter()
                        .any(|s| s["is_primary"] == false && s["line_start"] == other)
            })
            .unwrap_or_else(|| panic!("unexpected diagnostic in {src}\n{d}"));
        required.swap_remove(matching);
    }
    assert!(
        required.is_empty(),
        "missing {required:?} in {src}\n{errors:?}"
    );
}

#[test]
fn a_saved_argument_counts_even_after_its_supplier_leaves_scope() {
    let records = checked("11/arguments");
    assert_eq!(
        ledger(&records),
        [
            ("see", "Inside"),
            ("send", "Inside"),
            ("through", "Inside"),
            ("direct", "Inside")
        ]
    );
    for (pos, at, operand, call) in [(1, 8, 4, 7), (2, 18, 4, 7), (3, 25, 1, 4)] {
        let h = &records[pos]["values"]["Ok"];
        let arg = json!({"Argument":{"operand":operand,"call":call}});
        let before = gap(h, at);
        assert_eq!(before[0]["demands"], json!([{"issue":1,"by":arg}]));
        assert_eq!(before[0]["assign"], false);
        let end = &h["shared"]["ends"][0];
        assert_eq!(end["issue"], 1);
        assert_eq!(end["by"], arg);
        assert_eq!(end["after"], call - 1);
        let witness = &records[pos]["proof"]["Ok"]["loans"];
        let edge = &witness["ends"][0];
        assert_eq!(edge["issue"], 1);
        assert_ne!(edge["after"][0], edge["before"][0]);
        assert_eq!(edge["before"][1], 0);
        assert!(witness["reborrows"].is_object());
        assert_eq!(ops(h)[call - 1], ("Complete", at + 1));
        assert_eq!(gap(h, at + 2)[0]["exclusive"], true);
        assert!(records[pos]["proof"]["Ok"]["loans"]["arguments"][operand.to_string()].is_number());
    }
    assert_eq!(gap(&records[1]["values"]["Ok"], 8)[1]["exclusive"], true);
    let thru = &records[2]["values"]["Ok"];
    assert_eq!(gap(thru, 18).as_array().unwrap().len(), 1);
    assert_eq!(gap(thru, 20)[0]["take"], true);
}

#[test]
fn waiting_for_one_call_can_keep_multiple_copies_or_separate_loans() {
    let records = checked("11/holders");
    let repeated = &records[2]["values"]["Ok"];
    assert_eq!(
        gap(repeated, 9)[0]["demands"],
        json!([
            {"issue":1,"by":{"Argument":{"operand":4,"call":8}}},
            {"issue":1,"by":{"Argument":{"operand":5,"call":8}}}
        ])
    );
    let compiler = &records[2]["proof"]["Ok"]["loans"]["arguments"];
    assert_ne!(compiler["4"], compiler["5"]);
    let nested = &records[3]["values"]["Ok"];
    assert_eq!(
        gap(nested, 19)[0]["demands"],
        json!([
            {"issue":2,"by":{"Named":{"slot":2,"receipt":3}}},
            {"issue":2,"by":{"Argument":{"operand":8,"call":16}}},
            {"issue":9,"by":{"Argument":{"operand":9,"call":16}}}
        ])
    );
    assert_eq!(gap(nested, 21)[1]["exclusive"], true);
    assert_eq!(
        gap(nested, 23)[0]["demands"],
        json!([{"issue":2,"by":{"Named":{"slot":2,"receipt":3}}}])
    );
    let loans = &records[4]["values"]["Ok"]["shared"]["loans"];
    assert_eq!(loans.as_object().unwrap().len(), 2);
    let ends = &records[4]["values"]["Ok"]["shared"]["ends"];
    assert_eq!(ends[0]["issue"], 1);
    assert_eq!(ends[1]["issue"], 2);
    assert_eq!(ends[0]["after"], ends[1]["after"]);
    let proof = &records[4]["proof"]["Ok"]["loans"]["ends"];
    assert_eq!(proof[0]["after"], proof[1]["after"]);
    assert_eq!(proof[0]["before"], proof[1]["before"]);
    assert_eq!(records[6]["values"]["Ok"]["shared"]["loans"], json!({}));
}

#[test]
fn the_return_edge_can_precede_an_installation_or_replacement() {
    let calls = checked("11/returns");
    let tail = &calls[3]["values"]["Ok"];
    assert_eq!(
        ops(tail)[1..5],
        [("Borrow", 9), ("Complete", 9), ("Call", 10), ("Write", 10)]
    );
    assert_eq!(tail["shared"]["ends"][0]["after"], 2);
    assert_eq!(gap(tail, 10)[0]["exclusive"], true);
    let grouped = &calls[8]["values"]["Ok"];
    let dates: Vec<_> = ops(grouped)
        .into_iter()
        .filter(|(op, _)| matches!(*op, "Complete" | "Call"))
        .collect();
    assert_eq!(
        dates,
        [
            ("Complete", 40),
            ("Call", 40),
            ("Complete", 43),
            ("Call", 43),
            ("Complete", 46),
            ("Call", 48),
        ]
    );
    let methods = checked("11/methods");
    assert_eq!(
        ledger(&methods),
        [
            ("count", "Inside"),
            ("duplicate", "Inside"),
            ("take", "Inside"),
            ("replace", "Inside"),
            ("compare", "Inside"),
            ("reference", "Inside"),
            ("number", "Inside")
        ]
    );
    let replace = &methods[3]["values"]["Ok"];
    assert_eq!(
        ops(replace)[5..10],
        [
            ("Borrow", 15),
            ("Complete", 15),
            ("Call", 15),
            ("Drop", 15),
            ("Write", 15)
        ]
    );
    assert_eq!(replace["shared"]["ends"][1]["after"], 6);
    assert_eq!(replace["shared"]["loans"]["10"]["receipt"], 9);
    // The method rule includes Clone on a scalar. Its receiver
    // is borrowed just as for String, even though the result copies.
    let scalar = &methods[6]["values"]["Ok"];
    assert_eq!(scalar["shared"]["loans"].as_object().unwrap().len(), 1);
    assert_eq!(scalar["shared"]["ends"].as_array().unwrap().len(), 1);
    let reader = &methods[5]["values"]["Ok"];
    assert_eq!(reader["events"][1]["mode"], "Share");
    assert_eq!(reader["shared"]["loans"], json!({}));
}

#[test]
fn the_default_checker_is_required_even_for_an_unnamed_literal() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("only.rs");
    std::fs::write(&file, r#"fn g(s:&str){} fn f(){g("x");}"#).unwrap();
    let records = trace_path("checked", "literal", &file);
    assert_eq!(ledger(&records), [("g", "Inside"), ("f", "Inside")]);
    let h = &records[1]["proof"]["Ok"]["loans"];
    assert_eq!(h["issues"], json!({}));
    assert_eq!(h["reborrows"].as_object().unwrap().len(), 1);
    let inputs = h["formals"].as_array().unwrap();
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0]["argument"], 0);
    assert_eq!(inputs[0]["call"], 1);
    let other = output_with("checked", "literal", &file, &["-Zpolonius=next"]);
    for row in other.as_array().unwrap() {
        assert_eq!(
            row["proof"]["Err"]["Loan"]["reason"],
            "requires default NLL"
        );
    }
}

#[test]
fn a_format_argument_is_evaluated_once_per_address_in_compiler_order() {
    let rows = checked("12/templates");
    assert_eq!(
        ledger(&rows),
        [
            ("mix", "Inside"),
            ("sizes", "Inside"),
            ("unicode", "Inside"),
            ("count_ref", "Outside")
        ]
    );
    let mix = &rows[0]["values"]["Ok"]["events"];
    let sizes = &rows[1]["values"]["Ok"]["events"];
    let records = |e: &Value| {
        e["format"]["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| json!([r["argument"], r["constructor"]]))
            .collect::<Vec<_>>()
    };
    // y is explicit and evaluated before the capture x. The four
    // placeholders need just three records and two addresses.
    assert_eq!(mix[2]["source"]["slot"], 1);
    assert_eq!(mix[3]["source"]["slot"], 0);
    assert_eq!(mix[5]["args"], json!([{"From":2},{"From":3}]));
    assert_eq!(
        records(&mix[5]),
        [
            json!([1, "new_display"]),
            json!([0, "new_display"]),
            json!([1, "new_debug"])
        ]
    );
    assert_eq!(
        records(&mix[8]),
        [json!([0, "new_display"]), json!([0, "new_lower_hex"])]
    );
    assert_eq!(records(&mix[11]), [json!([0, "new_display"])]);
    // The precision capture is evaluated before the width. Their
    // constructor order in the record array is the reverse.
    assert_eq!(sizes[4]["source"]["slot"], 2);
    assert_eq!(sizes[5]["source"]["slot"], 1);
    assert_eq!(
        records(&sizes[7]),
        [
            json!([0, "new_display"]),
            json!([2, "from_usize"]),
            json!([1, "from_usize"])
        ]
    );
    assert_eq!(
        records(&sizes[11]),
        [json!([1, "new_display"]), json!([0, "from_usize"])]
    );
    assert_eq!(rows[3]["written"]["Err"]["reason"], "Adjustment");
}

#[test]
fn a_direct_macro_can_have_an_alias_or_no_inputs() {
    let rows = checked("12/printing");
    assert_eq!(
        ledger(&rows),
        [
            ("write", "Inside"),
            ("blank", "Inside"),
            ("qualified", "Inside")
        ]
    );
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(
        ops(h)[5..9],
        [("Borrow", 7), ("Borrow", 7), ("Complete", 7), ("Call", 7)]
    );
    assert_eq!(
        h["events"][5]["source"]["slot"],
        h["events"][6]["source"]["slot"]
    );
    assert_ne!(
        h["events"][5]["source"]["token"],
        h["events"][6]["source"]["token"]
    );
    assert_eq!(
        ops(&rows[1]["values"]["Ok"]),
        [("Call", 14), ("Call", 15), ("Call", 16)]
    );
    let proof = &rows[1]["proof"]["Ok"]["loans"];
    assert_eq!(proof["issues"], json!({}));
    assert_eq!(proof["formatting"].as_array().unwrap().len(), 3);
    let names = &rows[2]["values"]["Ok"]["events"];
    assert_eq!(names[3]["definition"], "std::println");
    assert_eq!(names[6]["definition"], names[3]["definition"]);
}

#[test]
fn formatting_an_owned_result_keeps_the_borrow_before_the_drop() {
    let rows = checked("12/formatting");
    assert_eq!(
        ledger(&rows),
        [
            ("label", "Inside"),
            ("replace", "Inside"),
            ("consume", "Inside"),
            ("together", "Inside"),
            ("indirect", "Outside"),
            ("expression", "Inside")
        ]
    );
    for side in ["written", "lowered"] {
        assert_eq!(rows[4][side]["Err"]["reason"], "Expansion");
    }
    let expr = &rows[5]["values"]["Ok"]["events"];
    assert_eq!(expr[2]["operator"], "Add");
    assert_eq!(expr[4]["args"], json!([{"Computed":2}]));
    let h = &rows[1]["values"]["Ok"];
    assert_eq!(
        ops(h)[1..8],
        [
            ("Borrow", 8),
            ("Complete", 8),
            ("Call", 8),
            ("Drop", 8),
            ("Write", 8),
            ("Call", 9),
            ("Drop", 9)
        ]
    );
    assert_eq!(h["shared"]["ends"][0]["after"], 2);
    assert_eq!(h["events"][5]["input"], json!({"From":3}));
    assert_eq!(
        ops(&rows[3]["values"]["Ok"])[5..9],
        [("Borrow", 15), ("Complete", 15), ("Call", 16), ("Call", 16)]
    );
}

#[test]
fn printing_a_reference_can_keep_two_loans_until_one_return() {
    let rows = checked("12/borrowed");
    let h = &rows[0]["values"]["Ok"];
    assert_eq!(
        h["shared"]["arguments"],
        json!({
            "7":{"call":10,"issues":[7,1]},
            "8":{"call":10,"issues":[8,1]}
        })
    );
    let proof = &rows[0]["proof"]["Ok"]["loans"];
    let issues = proof["issues"].as_object().unwrap();
    let call = &proof["formatting"][0];
    assert_eq!(issues.len(), 3);
    assert!(issues
        .values()
        .all(|i| i["index"] != call["array"]["index"]));
    let ends = proof["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 3);
    assert!(ends.iter().all(|e| e["after"] == call["sink"]));
    assert_eq!(gap(h, 6)[0]["demands"].as_array().unwrap().len(), 2);
    assert_eq!(gap(h, 7)[0]["exclusive"], true);
    let later = &rows[1]["values"]["Ok"];
    assert_eq!(gap(later, 13)[0]["exclusive"], false);
    assert_eq!(gap(later, 14)[0]["exclusive"], true);
    assert_eq!(later["shared"]["ends"][1]["after"], 9);
    let external = &rows[2]["values"]["Ok"]["shared"]["arguments"];
    assert!(external
        .as_object()
        .unwrap()
        .values()
        .all(|a| a["issues"].as_array().unwrap().len() == 1));
}

#[test]
fn group_the_tail_for_edits_and_keep_the_invocation_for_the_call() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("grouped.rs");
    let text = r#"#![allow(unused)]
fn tail(x: i32) {
    (
        println!("{x}")
    )
}
fn string(x: i32) -> String {
    ; /* ( */
    ((  // )
        format!("{x}")
    ))
}
fn nested(x: i32) {
    let unit = {
        ((
            println!("{x}")
        ))
    };
}
fn explicit(x: i32) -> String {
    return (
        format!("{x}")
    );
}
fn statement(x: i32) {
    (
        format!("{x}")
    );
}
"#;
    std::fs::write(&path, text).unwrap();
    let rows = trace_path("checked", "grouped", &path);
    assert_eq!(rows.len(), 5);
    for (r, want) in rows.iter().zip([
        json!([[3, 3], [6, 6]]),
        json!([[8, 9]]),
        json!([[14, 14], [15, 15], [18, 18], [19, 19]]),
        json!([[21, 21]]),
        json!([[26, 26], [29, 29]]),
    ]) {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
        let h = &r["values"]["Ok"];
        let actual: Vec<_> = h["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| json!([g["first"], g["last"]]))
            .collect();
        assert_eq!(json!(actual), want, "{r}");
    }
    let tail = &rows[0]["values"]["Ok"];
    assert!(ops(tail).contains(&("Call", 4)));
    assert!(ops(&rows[4]["values"]["Ok"]).contains(&("Drop", 28)));
    check_edit(text, tail, 3, 0, "read", "&x;", &[]);
    check_edit(
        &text.replacen("    )\n}", "    );\n}", 1),
        tail,
        6,
        0,
        "read",
        "&x;",
        &[],
    );
    let page = output("page", "grouped", &path);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["drawn"] == true));
}

#[test]
fn comments_outside_a_tail_keep_all_their_insertion_points() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("comments.rs");
    let text = r#"#![allow(unused)]
fn bare(x: i32) {
    // before (
    println!("{x}")
    // note )
}
fn grouped(x: i32) {
    ; // before (
    ( /* inner */
        println!("{x}")
        // inside )
    )
    // note )
}
fn mixed(x: i32) {
    ((println!("{x}")))
    /* note
       ) */
    // more
}
"#;
    std::fs::write(&path, text).unwrap();
    let rows = trace_path("checked", "comments", &path);
    assert_eq!(rows.len(), 3);
    for (r, (want, start, after, semicolon)) in rows.iter().zip([
        (json!([[3, 4], [5, 6]]), 3, 5, "    println!(\"{x}\")"),
        (json!([[8, 9], [13, 14]]), 8, 13, "    )"),
        (
            json!([[16, 16], [17, 17], [19, 20]]),
            16,
            17,
            "    ((println!(\"{x}\")))",
        ),
    ]) {
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
        let h = &r["values"]["Ok"];
        let actual: Vec<_> = h["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| json!([g["first"], g["last"]]))
            .collect();
        assert_eq!(json!(actual), want, "{r}");
        check_edit(text, h, start, 0, "read", "&x;", &[]);
        let amended = text.replacen(&format!("\n{semicolon}\n"), &format!("\n{semicolon};\n"), 1);
        check_edit(&amended, h, after, 0, "read", "&x;", &[]);
    }
    let page = output("page", "comments", &path);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|i| i["drawn"] == true));
}

#[test]
fn a_block_supplies_its_entire_tail_regardless_of_the_producer() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("block_tails.rs");
    let text = r#"#![allow(unused)]
fn plain(x:i32) -> i32 { ; ; /* } */ ((x)) /* ) */ }
fn call(x:i32) -> i32 { let y = x; ((plain(y))) }
fn add(x:i32) -> i32 { ((x + 1)) // }
}
fn block(x:i32) -> i32 { (({ x })) /* text } */ }
fn show(x:i32) -> String { ((format!("{x}"))) /* ( */ }
fn unit(x:i32) { ((println!("{x}"))) // )
}
macro_rules! wrap { ($x:expr) => { $x }; }
fn hidden(x:i32) -> i32 { wrap!(x) }
fn after(x:i32) -> i32 { x }
"#;
    std::fs::write(&path, text).unwrap();
    let rows = trace_path("checked", "block_tails", &path);
    assert_eq!(rows.len(), 8);
    for (i, expected) in [
        "((x))",
        "((plain(y)))",
        "((x + 1))",
        "(({ x }))",
        r#"((format!("{x}")))"#,
        r#"((println!("{x}")))"#,
        "",
        "x",
    ]
    .iter()
    .enumerate()
    {
        let r = &rows[i];
        if expected.is_empty() {
            assert_eq!(r["decision"], "Outside");
            continue;
        }
        assert_eq!(r["decision"], "Inside", "{r}");
        assert!(r["proof"]["Ok"].is_object(), "{r}");
        let extent = &r["written"]["Ok"]["tail_statement"];
        let lo = extent["start"].as_u64().unwrap() as usize;
        let hi = extent["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[lo..hi], *expected);
    }
}

mod associated;
mod bounds;
mod chosen;
mod coercions;
mod constraints;
mod construction;
mod dereference;
mod everyday;
mod exclusive;
mod fields;
mod indexing;
mod joined;
mod lists;
mod methods;
mod mutable_results;
mod pointers;
mod reborrows;
mod receivers;
mod shared_results;
mod slices;
mod temporary;
mod trim;
mod vectors;
mod views;
mod wholes;
mod witnesses;

#[test]
fn can_infer_a_type_but_cannot_hide_a_constant_or_bound() {
    let rows = membership(
        "inferred_kinds",
        r#"
trait Get { type T; }
impl Get for [u8;3] { type T=i32; }
struct Size<const N:usize>;
impl Get for Size<3> { type T=i32; }
trait M {}
impl Get for dyn M + Send { type T=i32; }
fn before(){ let p:Option<_>=Some(1); }
fn array(){ let x:<[u8; _] as Get>::T=1; }
fn const_arg(){ let x:<Size<_> as Get>::T=1; }
fn bounds(){ let x:<dyn M + Send as Get>::T=1; }
fn after(){ let t:_=5; }
"#,
    );
    assert_eq!(
        ledger(&rows),
        [
            ("before", "Inside"),
            ("array", "Outside"),
            ("const_arg", "Outside"),
            ("bounds", "Outside"),
            ("after", "Inside")
        ]
    );
    for r in &rows[1..4] {
        assert_eq!(r["written"]["Err"]["reason"], "Type", "{r}");
    }
}

#[test]
fn only_actual_braces_justify_a_block_notice() {
    let rows = membership(
        "assignment_blocks",
        r#"
fn wild(mut u:()){ u=(_=5); }
fn tuple(mut u:(), mut x: i32){ u=((x,_)=(3,4)); }
fn unit(mut u:()){ u={ () }; }
fn compound(mut n:i32){ n+={1}; }
"#,
    );
    for (row, why) in rows.iter().zip([
        "Expression",
        "Expression",
        "BlockAssignment",
        "BlockAssignment",
    ]) {
        assert_eq!(row["written"]["Err"]["reason"], why, "{row}");
    }
    assert_eq!(rows.len(), 4);
}

#[test]
fn no_separate_body_belongs_to_a_derive() {
    let rows = membership(
        "derive",
        r#"
        #[derive(Clone,Copy,Debug,Eq,PartialEq)]
        struct X(u8);
        impl X { fn f(self){} }
        fn actual(x: X) { let y=x; }
    "#,
    );
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0]["decision"], "Outside");
    assert_eq!(rows[1]["name"], "actual");
    assert_eq!(rows[1]["decision"], "Inside");
}

#[test]
fn an_xml_substitution_withholds_every_drawing_in_the_file() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("source.rs");
    std::fs::write(
        &src,
        concat!(
            "fn before() {}\n",
            "fn byte()->(u8,){ (b'\0',) }\n",
            "fn vertical(){ let\u{b}x=1; }\n",
            "fn escaped()->(u8,){ (b'\\0',) }\n",
            "fn symbol()->char{ '␀' }\n",
            "fn after(){}\n",
            "pub\u{c}fn in_heading() {}\n",
            "fn in_comment() { /*\u{ffff}*/ }\n",
        ),
    )
    .unwrap();
    let page = output("page", "substitutions", &src);
    let rows = page["inventory"].as_array().unwrap();
    assert_eq!(rows.len(), 8);
    for r in rows {
        assert_eq!(r["notice"], "Substitution", "{r}");
        assert_eq!(r["drawn"], false);
    }
    assert!(!page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("data-rv-kind"));
}

#[test]
fn a_literal_outside_the_function_can_change_a_copy_to_a_move() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("prices.rs");
    let program = r#"
        macro_rules! price { ("␀") => { String }; ($key:literal) => { i32 } }
        type Price = price!("?");
        fn keep() {
            let mut fee: Option<Price> = None;
            let copy = fee;
        }
    "#;
    // The character is outside keep. The reason mustn't blame keep.
    let notice = "Not drawn, because some characters in this file can’t be shown exactly: `keep`.";
    for (control, picture) in [("\0", "␀"), ("\u{1}", "␁"), ("\u{7}", "␇")] {
        let text = program.replace('␀', picture);
        std::fs::write(&src, text.replace('?', control)).unwrap();
        let page = output("page", "literal", &src);
        assert_eq!(page["inventory"][0]["notice"], "Substitution");
        assert_eq!(page["notes"], json!([notice]));
        assert_eq!(page["inventory"][0]["drawn"], false);
        assert!(page["code_panel"].as_str().unwrap().contains(picture));
        for (literal, action) in [(picture, "moves"), ("\\0", "is copied")] {
            std::fs::write(&src, text.replace('?', literal)).unwrap();
            let exact = output("page", "exact", &src);
            let hover = format!("fee {action} into copy.");
            assert!(
                exact["timeline_panel"].as_str().unwrap().contains(&hover),
                "{hover}"
            );
        }
    }
}

#[test]
fn compatibility_hints_only_stop_the_body_that_needs_them() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let src = dir.path().join("editions.rs");
    for lint in ["tail_expr_drop_order", "rust_2024_compatibility"] {
        std::fs::write(
            &src,
            format!(
                "#![warn({lint})]\n{}",
                r#"
            fn see(x: &i32) {}
            fn tail(x: i32) { see(&x) }
            fn semi(x: i32) { see(&x); }
            fn temporary() -> usize { String::new().len() }
            fn after() -> i32 { 1 }
            fn nested() { let _f = || { let x = 5; see(&x) }; }
        "#
            ),
        )
        .unwrap();
        for edition in ["--edition=2021", EDITION] {
            let p = output_as("page", "editions", &src, &[], edition);
            let rows = p["inventory"].as_array().unwrap();
            assert_eq!(rows.len(), 6);
            for &k in &[0, 2, 4] {
                assert_eq!(rows[k]["drawn"], true, "{edition}: {rows:?}");
            }
            if edition == EDITION {
                assert_eq!(rows[1]["drawn"], true);
                assert_eq!(rows[3]["drawn"], true, "{rows:?}");
            } else {
                assert_eq!(rows[1]["notice"], "DropHint", "{rows:?}");
                assert_eq!(rows[3]["notice"], "DropHint", "{rows:?}");
                assert_eq!(rows[5]["notice"], "DropHint", "{rows:?}");
            }
        }
    }
}
