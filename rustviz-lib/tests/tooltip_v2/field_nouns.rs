//! A move can leave one field to drop on an early return. Its type
//! can be concrete even if the containing type has a type parameter.
use super::*;

fn field(svg: &str, id: &str, name: &str, guard: &str, noun: &str) {
    let doc = Document::parse(svg).unwrap();
    let mut dots = doc.descendants().filter(|m| {
        m.attribute("data-rv-id")
            .is_some_and(|s| s.starts_with(id) && s.contains("exit_path_drop"))
    });
    let m = dots.next().unwrap_or_else(|| panic!("Missing {id}"));
    assert!(dots.next().is_none(), "{id}");
    let full = m.attribute(replay::TEXT).unwrap();
    let brief = m.attribute(replay::BRIEF).unwrap();
    assert!(
        full.contains(&format!(
            "{guard}, {name}’s {noun} is dropped when the function returns."
        )),
        "{id} {full}"
    );
    let other = if noun == "resource" {
        "value"
    } else {
        "resource"
    };
    assert!(
        !full.contains(&format!("{name}’s {other} is dropped")),
        "{full}"
    );
    assert!(
        brief.contains(&format!("{guard}, {name} dropped on return.")),
        "{id} {brief}"
    );
}

#[test]
fn opposite_return_operands_leave_opposite_strings() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "early_return_field_1141");
    field(
        &svg,
        "e.name@L43:dot:",
        "e.name",
        "When c is true and d is false",
        "resource",
    );
    field(
        &svg,
        "e.bio@L43:dot:",
        "e.bio",
        "When c is true and d is true",
        "resource",
    );
}

#[test]
fn a_question_mark_after_the_first_field_move_keeps_the_second_string() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), "try_partial_move_1184");
    field(
        &svg,
        "p.b@L21:dot:",
        "p.b",
        "When ? takes the early exit",
        "resource",
    );
}

#[test]
fn the_type_of_the_remaining_field_decides_the_noun() {
    // Each pair of ? operators shares a return path. At the first ?
    // in certain the remaining field is String. In open it can be ().
    let src = r#"struct P<T> { a: T, b: String }
fn certain<T>(a: T, b: String, test: fn() -> Option<()>) -> Option<()> {
    let p = P { a, b };
    drop(p.a);
    test()?;
    drop(p.b);
    test()?;
    Some(())
}
fn open<T>(a: T, b: String, test: fn() -> Option<()>) -> Option<()> {
    let q = P { a, b };
    drop(q.b);
    test()?;
    drop(q.a);
    test()?;
    Some(())
}
fn main() {}"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "generic_fields", src, false);
    field(
        &svg,
        "p.b@L5:dot:",
        "p.b",
        "When ? takes the early exit",
        "resource",
    );
    field(
        &svg,
        "q.a@L13:dot:",
        "q.a",
        "When ? takes the early exit",
        "value",
    );
}
