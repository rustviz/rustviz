//! What the plugin and the library hand over with nothing set, and what they
//! add on request. (The other front ends have the same test:
//! `rustviz-cli/tests`, mdbook-rustviz's preprocessor and the playground's
//! `/submit-code`.)
use rustviz_lib::Rustviz;
use std::{fs, path::Path, process::Command};

const SRC: &str = "fn main() {\n    let s = String::from(\"a\");\n    let t = s;\n    println!(\"{t}\");\n}\n";
/// The text of the arrow from `s` to `t`.
const MOVED: &str = "s moves into t.";

/// The plugin's output for `SRC` in a file of this name, with one more
/// variable in its environment.
fn plugin(file: &str, set: Option<&str>) -> serde_json::Value {
    let out = run(SRC, file, set);
    assert!(out.status.success(), "{file} {set:?} {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn run(src: &str, file: &str, set: Option<&str>) -> std::process::Output {
    let temp = tempfile::tempdir().unwrap();
    let dir: &Path = temp.path();
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(dir.join("src").join(file), src).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname='user-code'\nversion='0.1.0'\nedition='2024'\n").unwrap();
    fs::write(dir.join("rust-toolchain.toml"), rustviz_lib::TOOLCHAIN).unwrap();
    let mut cmd = Command::new("cargo");
    cmd.arg("rv-plugin").current_dir(dir).env_remove("CARGO_TARGET_DIR").env_remove("RV_CLAIMS").env_remove("RV3_FACTS");
    if let Some(name) = set { cmd.env(name, "1"); }
    cmd.output().expect("run cargo rv-plugin")
}

fn arrow_text(timeline: &str) -> String {
    let doc = roxmltree::Document::parse(timeline).unwrap();
    let arrow = doc.descendants().find(|n| n.attribute("data-rv-id").is_some_and(|id| id.starts_with("s>t@L3:arrow"))).expect("the arrow from s to t");
    arrow.attribute("data-tooltip-text").unwrap_or("").to_owned()
}

#[test]
fn a_page_is_the_same_from_a_library_and_a_binary_and_whatever_is_added() {
    let page = plugin("lib.rs", None);
    assert_eq!(arrow_text(page["timeline_panel"].as_str().unwrap()), MOVED);
    assert!(page["claims"].is_null() && page["facts"].is_null(), "only on request");
    for (file, set) in [("main.rs", None), ("lib.rs", Some("RV_CLAIMS")), ("lib.rs", Some("RV3_FACTS"))] {
        let other = plugin(file, set);
        assert!(other["timeline_panel"] == page["timeline_panel"] && other["code_panel"] == page["code_panel"], "{file} {set:?}: another page");
        assert_eq!(other["claims"].is_object(), set == Some("RV_CLAIMS"));
        assert_eq!(other["facts"].is_object(), set == Some("RV3_FACTS"));
    }
}

#[test]
fn the_library_hands_over_the_same_page() {
    std::env::remove_var("RV_CLAIMS");
    std::env::set_var("RV_RUNNER", "local");
    let rv = Rustviz::new(SRC).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(arrow_text(&rv.timeline_panel_string()), MOVED);
    assert!(rv.claims().is_none() && rv.notes().is_empty());
}

/// The plugin learns from rustc's lint `unused_mut` which `mut` nothing needs.
/// It must learn that whatever the program says about the lint, and the
/// program's author must hear of the lint what they would without the plugin.
#[test]
fn an_unused_mut_is_known_and_told_only_where_the_program_asks() {
    const BODY: &str = "fn main() {\n    let mut a = 1;\n    let mut b = 2;\n    b += a;\n    println!(\"{b}\");\n}\n";
    const LINT: &str = "does not need to be mutable";
    let name = |page: &str, var: &str| {
        let doc = roxmltree::Document::parse(page).unwrap();
        let head = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(&format!("hdr:{var}"))).expect("the variable's name");
        head.attribute("data-tooltip-text").unwrap_or("").to_owned()
    };
    for level in ["", "#[allow(unused_mut)]", "#[expect(unused_mut)]", "#![allow(warnings)]", "#![allow(unused_mut)]"] {
        let out = run(&format!("{level}{BODY}"), "main.rs", None);
        let told = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && !told.contains(LINT), "{level}: {told}");
        let page: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let (a, b) = (name(page["timeline_panel"].as_str().unwrap(), "a"), name(page["timeline_panel"].as_str().unwrap(), "b"));
        // wordings.md §16: a missing `mut` is told, a needed or unused `mut` is not.
        assert_eq!(b, "i32 is Copy, so assigning or passing b copies it.", "{level}: {b}");
        assert_eq!(a, "i32 is Copy, so assigning or passing a copies it.", "{level}: {a}");
    }
    let denied = run(&format!("#![deny(unused_mut)]{BODY}"), "main.rs", None);
    let told = String::from_utf8_lossy(&denied.stderr);
    assert!(!denied.status.success() && told.matches(LINT).count() == 1, "{told}");
}

/// A mark that says nothing is no trigger: the page would open an empty box over it.
#[test]
fn a_mark_without_a_text_is_no_trigger() {
    std::env::set_var("RV_RUNNER", "local");
    let page = Rustviz::new(include_str!("../../rustviz-plugin/tests/alias_d_repeat.rs")).unwrap_or_else(|e| panic!("{e}")).timeline_panel_string();
    let doc = roxmltree::Document::parse(&page).unwrap();
    let silent: Vec<_> = doc.descendants().filter(|n| n.attribute("data-tooltip-text").is_none_or(str::is_empty)).collect();
    let bad: Vec<_> = silent.iter().filter(|n| n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == "tooltip-trigger"))).map(|n| n.attribute("data-rv-id")).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// A screen reader is told what the figure shows, in one sentence.
#[test]
fn a_figure_has_a_name() {
    std::env::set_var("RV_RUNNER", "local");
    for (src, name) in [
        ("fn main() {\n    let s = String::from(\"a\");\n    let t = s;\n    drop(t);\n}\n",
         "Timeline of ownership and borrowing for the variables s and t, beside 5 lines of Rust code."),
        ("fn main() {}\n", "Timeline of ownership and borrowing, beside 1 line of Rust code."),
        // Names as the page shows them; one that two functions have, once.
        ("fn main() {\n    let v = vec![1];\n    let v = v.len();\n    drop(v);\n}\n",
         "Timeline of ownership and borrowing for the variables v and v₂, beside 5 lines of Rust code."),
        ("fn a(v: String) {\n    drop(v);\n}\nfn b(v: String) {\n    drop(v);\n}\n",
         "Timeline of ownership and borrowing for the variable v, beside 6 lines of Rust code."),
    ] {
        let rv = Rustviz::new(src).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(rv.description(), name);
        let page = rv.timeline_panel_string();
        let root = roxmltree::Document::parse(&page).unwrap();
        assert_eq!((root.root_element().attribute("role"), root.root_element().attribute("aria-label")), (Some("img"), Some(name)));
    }
}
