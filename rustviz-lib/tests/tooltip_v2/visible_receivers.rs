//! A concrete Deref::deref is still a real call. For a compiler-built
//! String or Vec the student knows the receiver by its macro invocation.
use super::*;

fn check(svg: &str, row: usize, origin: &str, target: &str) {
    let key = format!("@L{row}:dot:");
    let doc = Document::parse(svg).unwrap();
    let mut views = doc.descendants().filter(|n| {
        n.attribute("data-rv-id")
            .is_some_and(|id| id.contains(&key))
            && n.attribute(replay::TEXT)
                .is_some_and(|w| w.contains("Rust calls Deref "))
    });
    let n = views.next().unwrap_or_else(|| panic!("{key} {origin}"));
    assert!(views.next().is_none());
    assert_eq!(n.attribute(replay::TEXT).unwrap(),format!(
        "The immutable borrow of {origin}’s result starts here. Rust calls Deref on the result of {origin} and gets an immutable reference to {target}."));
    assert_eq!(n.attribute(replay::BRIEF).unwrap(),format!(
        "{origin}’s result borrowed (immutable). Deref on the result of {origin} returns an immutable reference to {target}."));
}

#[test]
fn deref_converts_the_format_result_to_str() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "format_result",
        r#"pub fn f(n:usize) {
    let w: &str = &format!("{n}!");
    println!("{w}");
}"#,
        true,
    );
    check(&svg, 2, "format!", "str");
}

#[test]
fn deref_converts_a_vector_literal_and_a_repeated_element() {
    let d = tempfile::tempdir().unwrap();
    for item in ["1,2", "1; 4"] {
        let source = format!(
            "pub fn f() {{\n    let w: &[i32] = &vec![{item}];\n    println!(\"{{w:?}}\");\n}}"
        );
        let (svg, _) = render_source(d.path(), "vec_result", &source, true);
        check(&svg, 2, "vec!", "[i32]");
    }
}

#[test]
fn written_method_spelling_survives_beside_the_macro() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "custom",
        r#"pub fn must_use(i: u32) -> String { format!("{i}") }
pub fn f(n: u32) {
    let printed: &str = &must_use(n);
    let actual: &str = &format!("item {n}");
    println!("{actual} {printed}");
}"#,
        true,
    );
    check(&svg, 3, "must_use", "str");
    check(&svg, 4, "format!", "str");
}
