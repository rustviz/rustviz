//! Once the payload has moved, leaving this arm drops the allocation.
//! The source jump and the closing brace share one compiler operation.
use super::*;

fn single_box_end(d: &Document<'_>, exit: &str, normal: &str, name: &str, line: &str) {
    for key in [exit, normal] {
        let dot = port_id(d, key);
        assert_eq!(
            dot.descendants()
                .filter(|n| n.has_tag_name("circle"))
                .count(),
            1
        );
        assert_eq!(
            dot.descendants()
                .filter(|n| n.has_tag_name("polygon")
                    && n.attribute("style")
                        .is_some_and(|s| s.contains("--rv-drop-notch")))
                .count(),
            1,
            "missing allocation drop at {key}"
        );
        let words = dot.attribute("data-tooltip-text").unwrap();
        assert!(
            words.contains("Box destructor") && words.contains("without dropping its contents"),
            "{words}"
        );
        assert!(dot
            .attribute("data-tooltip-brief")
            .unwrap()
            .contains("only the Box allocation"));
    }
    assert!(
        !d.descendants()
            .any(|n| n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-var") == Some(name)
                && n.attribute("data-rv-line") == Some(line)),
        "there must not be a second cleanup at the brace"
    );
    let second = decision_point(d, normal);
    assert!(second.1 > decision_point(d, exit).1);
}

#[test]
fn emptied_box_released_once_at_continue() {
    inspect_turn(
        "emptied_box_released_once_at_continue",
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
            single_box_end(
                d,
                "rest@L13:dot:exit_path_drop",
                "rest@L18:dot:owner_go_out_of_scope",
                "rest",
                "14",
            );
            let from = decision_point(d, "rest@L12:dot:move");
            let end = decision_point(d, "rest@L13:dot:exit_path_drop");
            assert_eq!(from.0, end.0);
            assert!(from.1 < end.1);
        },
    );
}
