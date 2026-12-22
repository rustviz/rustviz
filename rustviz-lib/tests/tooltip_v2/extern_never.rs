//! A declaration outside this crate has no local body from which to
//! infer an unconditional unwind. These inputs are compiled, never run.
use super::{render_panels, replay, Document};

fn check(src: &str, name: &str, value: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (out, log) = render_panels(dir.path(), name, src, false);
    assert!(out.get("warnings").is_none(), "{:?}", out["warnings"]);
    let svg = out["timeline_panel"].as_str().unwrap();
    let doc = Document::parse(svg).unwrap();
    let rows = log["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, svg, rows, rows), Ok(()));
    // The continuing arm reaches L9 with the original String. There
    // is no body to inspect at L7, and ! alone does not prove a drop.
    assert!(
        doc.descendants().any(|n| {
            n.attribute("data-rv-var") == Some(value)
                && n.attribute("data-rv-line") == Some("9")
                && [replay::TEXT, replay::BRIEF]
                    .iter()
                    .all(|&k| n.attribute(k).is_some_and(|s| s.contains(value)))
        }),
        "{value} has no checked use on L9"
    );
    for n in doc.descendants().filter(|n| {
        n.attribute("data-rv-line") == Some("7") && n.attribute("data-rv-var") == Some(value)
    }) {
        assert!(!n.descendants().any(|child| child
            .attribute("style")
            .is_some_and(|s| s.contains("--rv-drop-notch"))));
        for k in [replay::TEXT, replay::BRIEF] {
            assert!(!n.attribute(k).is_some_and(|s| s.contains("dropped")));
        }
    }
}

#[test]
fn extern_c_without_a_body() {
    check(
        r#"unsafe extern "C" {
    fn _exit(code: i32) -> !;
}
pub fn example(flag: bool) {
    let word = String::from("stored");
    if flag {
        unsafe { _exit(1) }
    }
    println!("{word}");
}
"#,
        "extern_c",
        "word",
    );
}

#[test]
fn an_extern_unwind_abi_does_not_prove_unwinding() {
    check(
        r#"unsafe extern "C-unwind" {
    fn leave() -> !;
}
pub fn example(ok: bool) {
    let value = String::new();
    if ok {
        unsafe { leave() }
    }
    drop(value);
}
"#,
        "foreign_may_unwind",
        "value",
    );
}
