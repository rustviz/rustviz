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

#[test]
fn the_write_comes_before_the_end_it_causes() {
    let src = r#"pub fn last_write(flag: bool) -> (i32, i32) {
    let mut a = 1;
    let mut b = 2;
    let r = &mut a;
    if flag {
        *r = 3;
    }
    let q = &mut b;
    *q = 4;
    (a, b)
}

pub fn read_and_write(mut x: i32, mut y: i32) -> i32 {
    let p = &mut x;
    let s = &y;
    *p = *s;
    y += 1;
    x + y
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "last_write", src, false);
    let says = |id: &str, row: usize, text: &str| {
        let all = dots(&svg, id);
        assert!(all.iter().any(|(l, t)| *l == row && t.contains(text)), "{id}@L{row}: no {text:?} in {all:#?}");
    };
    // The condition belongs to both sentences and stands first.
    says("a", 6, "When flag is true, this writes a new value to a through r. The mutable borrow of a created for r ends here.");
    says("b", 9, "This writes a new value to b through q. The mutable borrow of b created for q ends here.");
    says("x", 16, "This writes a new value to x through p. The mutable borrow of x created for p ends here.");
    // y isn't written there: its borrow ends, and nothing else is told.
    says("y", 16, "The immutable borrow of y created for s ends");
    assert!(dots(&svg, "y").iter().all(|(l, t)| *l != 16 || !t.contains("writes")));
}
