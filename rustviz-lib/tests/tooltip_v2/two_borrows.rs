//! Two borrows of one place, and a test where one of them ends. "The
//! borrow of s ends" then reads as if s were free. The text names the
//! reference whose borrow ends, and says that s stays borrowed only if
//! another borrow is in force on every way to that point.
use super::*;

const SOURCE: &str = r#"pub struct Pair { a: String, b: String }

pub fn alone(s: String, c: bool) {
    let r = &s;
    if c {
        drop(s);
    } else {
        println!("{r}");
    }
}

pub fn other_branch(s: String, n: usize) -> usize {
    let r = &s;
    let r2 = &s;
    let mut k = 0;
    if n > 3 {
        k = r2.len();
    } else {
        k += 1;
    }
    k + r.len()
}

pub fn holder_written_again(s: String, t: String, c: bool) -> usize {
    let r = &s;
    let mut r2 = &s;
    if c {
        r2 = &t;
    }
    r2.len() + r.len()
}

pub fn perhaps_another(s: String, t: String, c: bool, d: bool) {
    let r = if c { &s } else { &t };
    let r2 = &s;
    if d {
        println!("no");
    } else {
        println!("{r2}");
    }
    println!("{r}");
}

pub fn part_and_whole(p: Pair, c: bool) {
    let r = &p.a;
    let r2 = &p;
    if c {
        println!("no");
    } else {
        println!("{}", r2.b);
    }
    println!("{r}");
}

pub fn other_field(p: Pair, c: bool) {
    let r = &p.a;
    let r2 = &p.b;
    if c {
        println!("no");
    } else {
        println!("{r2}");
    }
    println!("{r}");
}

pub fn passed_on(s: String, c: bool) {
    let r = &s;
    let last = r;
    let r2 = &s;
    if c {
        println!("no");
    } else {
        println!("{r2}");
    }
    println!("{last}");
}
"#;

fn row(after: &str, text: &str) -> usize {
    let start = SOURCE.find(after).unwrap();
    let at = start + SOURCE[start..].find(text).unwrap();
    SOURCE[..at].lines().count() + usize::from(SOURCE[..at].ends_with('\n'))
}

// The place in a mark's id. `p@b10_p0.a@L52:dot:…` is p.a of one function.
pub(super) fn label(id: &str) -> String {
    let mut name = id.split("@L").next().unwrap().to_owned();
    if let Some(at) = name.find("@b") {
        let end = name[at..].find('.').map_or(name.len(), |n| at + n);
        name.replace_range(at..end, "");
    }
    name
}

#[test]
fn the_reference_whose_borrow_ends_is_named_if_another_borrow_can_go_on() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, side) = render_source(dir.path(), "two_borrows", SOURCE, false);
    let doc = Document::parse(&svg).unwrap();
    // Every contrast or named end that the function prints on a dot.
    let ends = |function: &str, place: &str| -> Vec<String> {
        let first = row(function, function);
        let last = first + SOURCE[SOURCE.find(function).unwrap()..].find("\n}\n").map(|n| {
            SOURCE[SOURCE.find(function).unwrap()..][..n].lines().count()
        }).unwrap();
        doc.descendants()
            .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
            .filter(|n| n.attribute("data-rv-id").is_some_and(|s| label(s) == place))
            .filter(|n| n.attribute("data-rv-line").and_then(|s| s.parse::<usize>().ok())
                .is_some_and(|l| (first..=last).contains(&l)))
            .filter_map(|n| n.attribute(replay::TEXT))
            .filter(|t| t.contains("borrow of") && t.contains(" ends"))
            .map(str::to_owned)
            .collect()
    };
    let says = |function: &str, place: &str, expected: &str| {
        let all = ends(function, place);
        assert!(all.iter().any(|t| t.contains(expected)), "{function}: no {expected:?} in {all:#?}");
    };
    // One borrow: nothing is said about another.
    says("fn alone", "s", "When c is true, the immutable borrow of s created for r ends here.");
    assert!(ends("fn alone", "s").iter().all(|t| !t.contains("stays borrowed")));
    // The branch that skips the last use of r2, while r goes on.
    says("fn other_branch", "s",
        "In the branch where (n &gt; 3) is false, the immutable borrow of s through r2 ends. s stays borrowed through r.");
    // r2 gets a second value, so only this borrow, made for r2, ends.
    says("fn holder_written_again", "s",
        "In the branch where c is true, the immutable borrow of s created for r2 ends. s stays borrowed through r.");
    // r can hold a reference to t: s is not surely borrowed.
    says("fn perhaps_another", "s", "In the branch where d is true, the immutable borrow of s through r2 ends.");
    assert!(ends("fn perhaps_another", "s").iter().all(|t| !t.contains("stays borrowed")));
    // The part of p that r borrows stays borrowed, not all of p.
    says("fn part_and_whole", "p",
        "In the branch where c is true, the immutable borrow of p through r2 ends. p.a stays borrowed through r.");
    // Another field is another place.
    says("fn other_field", "p.b", "When c is true, the immutable borrow of p.b created for r2 ends here.");
    assert!(ends("fn other_field", "p.b").iter().all(|t| !t.contains("stays borrowed")));
    // The borrow goes on in last. r isn't used again, and is not named.
    says("fn passed_on", "s", "In the branch where c is true, the immutable borrow of s through r2 ends. s stays borrowed.");
    assert!(side["errors"].as_array().is_none_or(Vec::is_empty), "{}", side["errors"]);
}
