//! End-to-end checks of what a student sees when RustViz can't produce a
//! visualization: the program doesn't compile, or the plugin hits a
//! construct it can't handle yet.
//!
//! Like `corpus.rs`, these run the *installed* plugin through the
//! `RV_RUNNER=local` backend; reinstall it after plugin changes
//! (`cargo install --locked --path rustviz-plugin`).

#[allow(dead_code)]
#[path = "common/plugin.rs"]
mod plugin;

use std::fs;

use rustviz_lib::{error_kind, ErrorKind, Rustviz, DOES_NOT_COMPILE_INTRO, UNSUPPORTED_PREFIX};

// A valid program that once triggered the plugin's panic hook.
// It should now reach the reader as an explained omission.
const GUARD_ASSIGNS_REFERENCE_IN_LOOP: &str = r#"fn main() {
    let s = String::from("a");
    let t = String::from("b");
    let mut r = &t;
    for n in 0..2 {
        match Some(n) {
            Some(_) if { r = &s; r.len() > 3 } => println!("{}", r),
            _ => println!("{}", r),
        }
    }
}
"#;

/// The Rust Book's "two mutable borrows" example (ch04-02).
const BOOK_TWO_MUT_BORROWS: &str = r#"fn main() {
    let mut s = String::from("hello");

    let r1 = &mut s;
    let r2 = &mut s;

    println!("{}, {}", r1, r2);
}
"#;

const TYPE_ERROR: &str = r#"fn main() {
    let x: i32 = "hello";
    println!("{}", x);
}
"#;

fn render(src: &str) -> Result<Rustviz, Box<dyn std::error::Error>> {
    plugin::ensure_installed();
    plugin::render(src)
}

/// Run `cargo rv-plugin` directly on `src` (what `rustviz-lib`'s local
/// backend does) and return (success, stderr).
fn run_plugin_raw(src: &str) -> (bool, String) {
    plugin::ensure_installed();
    let dir = tempfile::tempdir().unwrap();
    let crate_dir = dir.path().join("user-code");
    fs::create_dir_all(crate_dir.join("src")).unwrap();
    fs::write(
        crate_dir.join("Cargo.toml"),
        "[package]\nname = \"user-code\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(crate_dir.join("rust-toolchain.toml"), rustviz_lib::TOOLCHAIN).unwrap();
    fs::write(crate_dir.join("src").join("lib.rs"), src).unwrap();
    let out = plugin::command()
        .current_dir(&crate_dir)
        // The developer escape hatches restore the full panic output.
        .env_remove("RUST_BACKTRACE")
        // CI sets CARGO_TERM_COLOR=always; rustviz-lib forces "never" for
        // user-facing output, so do the same here.
        .env("CARGO_TERM_COLOR", "never")
        .env_remove("RUSTVIZ_DEBUG")
        .output()
        .unwrap();
    (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn a_valid_loop_guard_has_one_notice_and_no_panic() {
    let (ok, stderr) = run_plugin_raw(GUARD_ASSIGNS_REFERENCE_IN_LOOP);
    assert!(ok, "{stderr}");
    for noise in [UNSUPPORTED_PREFIX, "panicked at", "RUST_BACKTRACE", "Caused by", "process didn't exit", "rv-plugin-driver"] {
        assert!(!stderr.contains(noise), "{noise:?} leaked into stderr:\n{stderr}");
    }
    let page = render(GUARD_ASSIGNS_REFERENCE_IN_LOOP).unwrap();
    assert_eq!(page.notes(), &["Not drawn, because this version doesn’t show loops: `main`."]);
    assert_eq!(page.inventory().len(), 1);
    let main = &page.inventory()[0];
    assert_eq!(main.name, "main");
    assert_eq!(main.notice, Some(rustviz_lib::Notice::Loop));
    let at = main.notice_site.as_ref().unwrap();
    assert_eq!((at.first, at.last), (5, 10));
    let source = GUARD_ASSIGNS_REFERENCE_IN_LOOP;
    assert_eq!(at.start, source.find("for n in 0..2").unwrap());
    assert_eq!(at.end, source.rfind("\n}").unwrap());
    assert_eq!(main.decision, rustviz_lib::Decision::Outside);
    assert!(!main.drawn);
    assert!(!page.timeline_panel_string().contains("data-rv-owner="));
}

#[test]
fn book_borrow_error_reads_as_does_not_compile() {
    let err = render(BOOK_TWO_MUT_BORROWS).expect_err("borrow error rendered");
    assert_eq!(error_kind(err.as_ref()), ErrorKind::DoesNotCompile, "{}", err);
    let shown = err.to_string();
    let diagnostics = shown
        .strip_prefix(DOES_NOT_COMPILE_INTRO)
        .and_then(|d| d.strip_prefix("\n\n"))
        .unwrap_or_else(|| panic!("missing intro:\n{}", shown));
    assert!(
        diagnostics.starts_with("error[E0499]: cannot borrow `s` as mutable more than once at a time\n --> your code:5:14"),
        "{}",
        diagnostics
    );
    for noise in ["-Ztrack-diagnostics", "could not compile", "src/lib.rs", "/tmp", "/var/"] {
        assert!(!shown.contains(noise), "{:?} leaked into:\n{}", noise, shown);
    }
}

#[test]
fn type_error_reads_as_does_not_compile() {
    let err = render(TYPE_ERROR).expect_err("type error rendered");
    assert_eq!(error_kind(err.as_ref()), ErrorKind::DoesNotCompile, "{}", err);
    assert!(err.to_string().contains("error[E0308]: mismatched types\n --> your code:2:18"), "{}", err);
}

#[test]
fn snippets_with_a_resolved_entry_are_checked_as_programs() {
    for (src, code) in [
        ("fn main() -> i32 { let n = 5; n }", "E0277"),
        ("fn main(name: String) {}", "E0580"),
        ("fn r#main() -> String { String::new() }", "E0277"),
        ("mod m { pub fn start(x: u8) {} } use m::start as main;", "E0580"),
        ("macro_rules! app { () => { fn main(x: i32) {} } } app!();", "E0580"),
        ("#[cfg(not(any()))] fn main(x: bool) {}", "E0580"),
    ] {
        let err=render(src).expect_err("invalid entry was drawn");
        assert_eq!(error_kind(err.as_ref()),ErrorKind::DoesNotCompile,"{src}: {err}");
        assert!(err.to_string().contains(code),"{src}: {err}");
    }
    for src in [
        "#![deny(warnings)]\nfn main() {}",
        "fn main() -> Result<(), ()> { Ok(()) }",
        "mod nested { pub fn main(x: i32) {} }",
        "#[cfg(any())] fn main(x:i32) {} fn visible() {}",
        "fn example(){ let text = r#\"fn main(x: i32) {}\"#; }",
        "fn f() {} // fn main()",
        "const main: i32 = 3; fn f() {}",
    ] {
        let rv=render(src).unwrap_or_else(|e|panic!("{src}: {e}"));
        assert!(!rv.inventory().is_empty(),"{src}");
    }
    // No target selection when the author chose a real Cargo library.
    let (ok, stderr)=run_plugin_raw("pub fn main(arg:String) {}");
    assert!(ok,"{stderr}");
}
