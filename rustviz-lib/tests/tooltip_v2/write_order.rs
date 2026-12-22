//! When a write happens, and what it ends.
use super::*;

fn dots(svg: &str, id: &str) -> Vec<(usize, String)> {
    let doc = Document::parse(svg).unwrap();
    doc.descendants()
        .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
        .filter(|n| n.attribute("data-rv-id").is_some_and(|s| two_borrows::label(s) == id))
        .filter_map(|n| Some((n.attribute("data-rv-line")?.parse().ok()?, n.attribute(replay::TEXT)?.to_owned())))
        .collect()
}

#[test]
fn a_value_chosen_by_an_if_arrives_where_the_assignment_ends() {
    // Until the last row of the assignment, h.0 is still a's reference.
    let src = r#"pub struct Keep<'a>(&'a String);

impl Drop for Keep<'_> {
    fn drop(&mut self) {}
}

pub fn later(a: String, b: String, d: String, c: bool) -> usize {
    let mut h = Keep(&a);
    let n = h.0.len();
    h = if c {
        Keep(&b)
    } else {
        Keep(&d)
    };
    n + h.0.len()
}

pub fn at_once(a: String, b: String) -> usize {
    let mut h = Keep(&a);
    let n = h.0.len();
    h = Keep(&b);
    n + h.0.len()
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "later_write", src, false);
    let told = |rows: std::ops::RangeInclusive<usize>, text: &str| -> Vec<usize> {
        dots(&svg, "h.0").into_iter().filter(|(l, t)| rows.contains(l) && t.contains(text)).map(|(l, _)| l).collect()
    };
    assert_eq!(told(7..=16, "When c is true, h.0 receives an immutable reference to b."), [14]);
    // On one row nothing changes.
    assert_eq!(told(18..=23, "h.0 receives an immutable reference to b."), [21]);
}
