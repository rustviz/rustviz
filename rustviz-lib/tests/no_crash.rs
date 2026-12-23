//! Programs that crashed the plugin, made it run without end, or gave a page
//! a browser can't show, and shapes related to them. Whether each figure is
//! right is the corpus tests' business (`corpus.rs`); here every program must
//! render, both panels must be XML, and the page may only say that something
//! is left out where it is.
//!
//! `scripts/no_crash/` looks for more of them in rustc's own tests and books.

mod common;

use common::svg::xml_error;
use rustviz_lib::Rustviz;
use std::{collections::BTreeMap, fs, path::PathBuf, process::Command, sync::Mutex};

const MACRO_NOTE: &str = "RustViz doesn't draw variables that a macro makes.";
const ASYNC_NOTE: &str = "RustViz doesn't draw what happens inside async code.";

/// The fixtures whose page says that something is left out.
const NOTED: &[(&str, &str)] = &[("macro_made_variable", MACRO_NOTE)];

fn fixtures() -> BTreeMap<String, String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests/no_crash");
    fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .map(|p| (p.file_stem().unwrap().to_str().unwrap().to_owned(), fs::read_to_string(&p).unwrap()))
        .collect()
}

fn render(src: &str) -> Result<Rustviz, String> {
    std::env::set_var("RV_RUNNER", "local");
    std::env::remove_var("RV3_TOOLTIP_V2");
    Rustviz::new(src).map_err(|e| e.to_string())
}

#[test]
fn every_program_renders_as_xml() {
    let fixtures = fixtures();
    assert!(fixtures.len() >= 20, "{} programs", fixtures.len());
    let work = Mutex::new(fixtures.iter());
    let problems = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let Some((name, src)) = work.lock().unwrap().next() else { return };
                let rv = match render(src) {
                    Ok(rv) => rv,
                    Err(e) => { problems.lock().unwrap().push(format!("{name}: {e}")); continue }
                };
                for (panel, svg) in [("code", rv.code_panel_string()), ("timeline", rv.timeline_panel_string())] {
                    if let Some(e) = xml_error(&svg) {
                        problems.lock().unwrap().push(format!("{name}: the {panel} panel isn't XML: {e}"));
                    }
                }
                let want: Vec<_> = NOTED.iter().filter(|(n, _)| n == name).map(|(_, note)| note.to_string()).collect();
                if rv.notes() != want {
                    problems.lock().unwrap().push(format!("{name}: notes {:?}, not {want:?}", rv.notes()));
                }
                if !rv.warnings().is_empty() || !rv.timeline_panel_string().contains("data-tooltip-text=") {
                    problems.lock().unwrap().push(format!("{name}: no captions, or warnings {:?}", rv.warnings()));
                }
            });
        }
    });
    let problems = problems.into_inner().unwrap();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The macro note is about the reader's own macros and the variables they
/// make in a function the reader wrote.
#[test]
fn macro_note_only_for_own_macros() {
    for (src, notes) in [
        ("macro_rules! make { ($n:ident) => { let $n = 1; println!(\"{}\", $n); }; }\nfn main() { make!(x); }", &[MACRO_NOTE][..]),
        // the standard library's macros have variables of their own
        ("fn main() { let a = 1; assert_eq!(a, 1); dbg!(a); let v = vec![a]; println!(\"{v:?}\"); }", &[]),
        ("macro_rules! check { ($e:expr) => { assert_eq!($e, 1) }; }\nfn main() { let a = 1; check!(a); }", &[]),
        // `?` has a variable of rustc's, wherever it stands
        ("macro_rules! get { ($e:expr) => { $e? }; }\nfn f(a: Option<i32>) -> Option<i32> { let b = get!(a); Some(b) }\nfn main() { f(None); }", &[]),
        // no variable
        ("macro_rules! twice { ($e:expr) => { $e + $e }; }\nfn main() { let a = 1; let b = twice!(a); println!(\"{b}\"); }", &[]),
        // the whole function is the macro's
        ("macro_rules! f { () => { fn f(x: i32) -> i32 { let y = x; y } }; }\nf!();\nfn main() { let a = f(1); println!(\"{a}\"); }", &[]),
        // both notes, each once
        ("macro_rules! make { () => { let _x = 1; }; }\nasync fn get(s: String) -> usize { s.len() }\nfn main() { make!(); make!(); drop(get(String::new())); }",
         &[ASYNC_NOTE, MACRO_NOTE]),
    ] {
        let rv = render(src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        assert_eq!(rv.notes(), notes, "{src}");
    }
}

/// What the driver itself prints for `src`, with more of its environment set.
fn drive(src: &str, set: &[(&str, &str)]) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("example.rs");
    fs::write(&file, src).unwrap();
    let sysroot = Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
    let sysroot = String::from_utf8(sysroot.stdout).unwrap().trim().to_owned();
    let out = Command::new("rv-plugin-driver")
        .args(["--edition=2024", "--crate-name=example", "--crate-type=lib", "--emit=metadata"])
        .args([format!("--sysroot={sysroot}"), format!("--out-dir={}", dir.path().display())])
        .arg(&file)
        .env("CARGO_PRIMARY_PACKAGE", "1")
        .env("PLUGIN_ARGS", r#"{"write_to_cwd":false,"file":null}"#)
        .env("LD_LIBRARY_PATH", format!("{sysroot}/lib"))
        .env("DYLD_LIBRARY_PATH", format!("{sysroot}/lib"))
        .env_remove("RV3_TOOLTIP_V2")
        .envs(set.iter().copied())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// A function that is too large is left out, and the page says so; the
/// others are drawn. The driver itself, as the bounds are a test's.
#[test]
fn too_large_function_is_left_out() {
    const SRC: &str = "fn big(s: String) -> usize {
    let a = s;
    let b = a;
    let c = || b.len();
    c()
}
fn small(n: u32) -> u32 { n }
";
    let names = |v: &serde_json::Value| ["The caller moves a String into s.", "The caller passes a u32 as n."]
        .map(|said| v["timeline_panel"].as_str().unwrap().contains(said));
    let all = drive(SRC, &[]);
    assert_eq!((names(&all), &all["notes"]), ([true, true], &serde_json::Value::Null));
    // The borrow checker's work, known before anything else, the cells,
    // known with the columns, and the steps, counted on the way.
    for bound in [("RV3_MAX_WORK", "300"), ("RV3_MAX_CELLS", "8"), ("RV3_MAX_STEPS", "30000")] {
        let some = drive(SRC, &[bound]);
        assert_eq!(names(&some), [false, true], "{bound:?}");
        assert_eq!(some["notes"], serde_json::json!(["This function is too large for RustViz to draw (the code its macros make counts too): `big`."]));
    }
}

/// `*i += 50` writes behind the reference `i`, never the iterator `i` came
/// out of (`IterMut` points to the elements, it doesn't own them): what `i`
/// refers to stays known.
#[test]
fn write_through_an_item_leaves_the_iterator_alone() {
    for example in ["c8_05_vec_for_mut", "c13_08_iter_mut"] {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../rustviz-plugin/tests/book/{example}.rs"));
        let out = drive(&fs::read_to_string(file).unwrap(), &[("RV3_CONTRACT", "1")]);
        let census = &out["facts"]["contract"]["identity"][0]["census"];
        let kinds = |of: &str| census[of].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
        assert_eq!((kinds("contents"), kinds("reference_provenance")), (vec!["known".to_owned()], vec!["Definite".to_owned()]), "{example}");
    }
}
