//! Both matched bindings can share a column. Moving the payload makes
//! the Box unreadable through the normal arm end as well as on continue.
use super::*;

fn empty_at(doc: &Document<'_>, start: &str, end: &str, declared: &str) {
    let mut paths = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("line")
            && n.attribute("data-rv-var") == Some("rest")
            && n.attribute("data-rv-line") == Some(start)
            && n.attribute("data-rv-line-end") == Some(end)
    });
    let segment = paths.next().unwrap();
    assert!(paths.next().is_none());
    assert_eq!(
        segment.attribute("data-rv-state"),
        Some("full_privilege_uninit"),
        "empty Box at L{start}"
    );
    assert!(segment.descendants().any(|e| e
        .attribute("style")
        .is_some_and(|t| t.contains("stroke-dasharray: 4 4;"))));
    for key in ["data-tooltip-text", "data-tooltip-brief"] {
        let words = segment.attribute(key).unwrap();
        assert!(
            words.contains("moved out") && words.contains(declared),
            "{words}"
        );
    }
}

#[test]
fn empty_box_on_the_last_arm() {
    inspect_turn(
        "empty_box_on_the_last_arm",
        r#"// combo: recursive_enum + continue_kw + reinit_field: moving an enum inside a loop before continue is valid only if re-initialized on every continuing path
enum Chain {
    Link(String, Box<Chain>),
    End,
}

fn count_nonempty(mut cur: Chain) -> usize {
    let mut n = 0;
    loop {
        match cur {
            Chain::Link(s, rest) if s.is_empty() => {
                cur = *rest;
                continue;
            }
            Chain::Link(_s, rest) => {
                n += 1;
                cur = *rest;
            }
            Chain::End => break,
        }
    }
    n
}

fn main() {
    let c = Chain::Link(String::new(), Box::new(Chain::End));
    let _ = count_nonempty(c);
}
"#,
        |d| {
            empty_at(d, "17", "18", "L15");
            empty_at(d, "12", "13", "L11");
        },
    );
}
