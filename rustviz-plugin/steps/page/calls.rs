//! Read each move or copy between two calls on the published timeline.
use super::{at, details, draw, marks, Document, Node};

pub(super) fn height(arrow: Node<'_, '_>) -> usize {
    arrow
        .first_element_child()
        .unwrap()
        .attribute("points")
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .split_once(',')
        .unwrap()
        .1
        .parse()
        .unwrap()
}

pub(super) fn through(doc: &Document<'_>, row: &str, first: &str, second: &str) {
    let arrow = |text| {
        marks(doc, "arrow")
            .find(|m| {
                m.attribute("data-rv-line") == Some(row)
                    && m.attribute("data-tooltip-text") == Some(text)
            })
            .unwrap()
    };
    let input = arrow(first);
    let result = arrow(second);
    assert_eq!(height(input), height(result));
    assert_eq!(
        input.attribute("data-rv-to"),
        result.attribute("data-rv-var")
    );
    let mut signs = marks(doc, "fn").filter(|s| {
        s.attribute("data-rv-line") == Some(row)
            && s.attribute("data-rv-var") == result.attribute("data-rv-var")
    });
    let joint = signs.next().unwrap();
    assert!(signs.next().is_none());
    assert_eq!(
        joint.attribute("data-tooltip-text"),
        result.attribute("data-rv-label")
    );
    assert_eq!(details(joint)["pieces"][0], details(result)["pieces"][0]);
    assert_eq!(details(input)["pieces"][1], details(result)["pieces"][0]);
}

#[test]
fn two_arrows_can_feed_one_call_and_a_chain_can_keep_going() {
    let p = draw("19/between_calls");
    assert!(p.get("notes").is_none(), "{:?}", p.get("notes"));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = |row| {
        marks(&doc, "arrow")
            .filter(move |m| m.attribute("data-rv-line") == Some(row))
            .collect::<Vec<_>>()
    };
    let signs = |row| {
        marks(&doc, "fn")
            .filter(move |m| m.attribute("data-rv-line") == Some(row))
            .count()
    };
    let single = arrows("10");
    assert_eq!(single.len(), 1);
    assert_eq!(signs("10"), 2);
    assert_eq!(
        details(single[0])["pieces"],
        super::json!([[[10, 9, 21]], [[10, 4, 8]]])
    );
    for (row, target) in [("12", "push"), ("21", "both")] {
        let inputs: Vec<_> = arrows(row)
            .into_iter()
            .filter(|n| n.attribute("data-rv-to-label") == Some(target))
            .collect();
        assert_eq!(inputs.len(), 2);
        assert_eq!(height(inputs[0]), height(inputs[1]));
        assert_eq!(
            inputs[0].attribute("data-rv-to"),
            inputs[1].attribute("data-rv-to")
        );
        let stamps = marks(&doc, "fn")
            .filter(|&n| at(n, row, target))
            .map(|s| {
                s.last_element_child()
                    .unwrap()
                    .attribute("y")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
                    - 6
            })
            .collect::<Vec<_>>();
        let joined = height(inputs[0]);
        if target == "push" {
            let release = arrows(row)
                .into_iter()
                .find(|n| n.attribute("data-rv-event") == Some("end_borrow"))
                .unwrap();
            assert!(height(release) > joined);
            assert_eq!(stamps, [joined, height(release)]);
        } else {
            assert_eq!(stamps, [joined]);
        }
        assert_eq!(
            inputs[0].attribute("data-rv-event"),
            Some(if row == "12" { "borrow" } else { "move" })
        );
        assert_eq!(inputs[1].attribute("data-rv-event"), Some("move"));
    }
    through(
        &doc,
        "16",
        "s moves into keep.",
        "keep moves a String into take.",
    );
    let chain = arrows("17");
    assert_eq!(chain.len(), 3);
    assert_eq!(signs("17"), 4);
    for pair in chain.windows(2) {
        assert_eq!(height(pair[0]), height(pair[1]));
        assert_eq!(
            pair[0].attribute("data-rv-to"),
            pair[1].attribute("data-rv-var")
        );
        assert_ne!(
            pair[0].attribute("data-rv-var"),
            pair[1].attribute("data-rv-var")
        );
    }
    let copies = arrows("22");
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].attribute("data-rv-event"), Some("copy"));
    assert!(at(copies[0], "22", "position"));
    assert_eq!(copies[0].attribute("data-rv-to-label"), Some("send"));
    assert_eq!(signs("37"), 1);
    assert!(arrows("37").is_empty());
    assert_eq!(signs("38"), 2);
    let tmp = marks(&doc, "temporary").next().unwrap();
    assert!(arrows("38")
        .iter()
        .any(|n| n.attribute("data-rv-to") == tmp.attribute("data-rv-var")));
}

#[test]
fn each_end_of_a_multiline_result_uses_its_own_call() {
    let p = draw("19/between_calls");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    // Both results wait for the lower input. The tokens come
    // from different physical rows even though the dates agree.
    let mut transfers = marks(&doc, "arrow").filter(|&n| at(n, "27", "keep"));
    let first = transfers.next().unwrap();
    let next = transfers.next().unwrap();
    assert!(transfers.next().is_none());
    assert_eq!(first.attribute("data-rv-to"), next.attribute("data-rv-var"));
    assert_eq!(details(first)["pieces"][1], details(next)["pieces"][0]);
    assert_eq!(details(first)["pieces"][1], super::json!([[26, 9, 13]]));
    assert_eq!(details(first)["pieces"][0], super::json!([[27, 8, 12]]));
    assert_eq!(height(first), height(next));
}

#[test]
fn two_anonymous_inputs_bracket_the_receiver_in_source_order() {
    let p = draw("19/call_order");
    assert!(p.get("notes").is_none(), "{:?}", p.get("notes"));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let x = |row: &str, name: &str| {
        let sign = marks(&doc, "fn").find(|&n| at(n, row, name)).unwrap();
        sign.last_element_child()
            .unwrap()
            .attribute("x")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    for (row, first, receiver, second, mode) in [
        ("10", "String::from", "label", "corner", "move"),
        ("11", "corner", "pin", "String::from", "copy"),
        ("12", "keep", "label", "corner", "move"),
    ] {
        let mut args = marks(&doc, "arrow").filter(|a| {
            a.attribute("data-rv-line") == Some(row)
                && a.attribute("data-rv-to-label") == Some(receiver)
        });
        let a = args.next().unwrap();
        let b = args.next().unwrap();
        assert!(args.next().is_none());
        assert_eq!(height(a), height(b));
        assert_eq!(a.attribute("data-rv-event"), Some(mode));
        assert_ne!(a.attribute("data-rv-event"), b.attribute("data-rv-event"));
        assert!(x(row, first) < x(row, receiver) && x(row, receiver) < x(row, second));
    }
    assert!(x("12", "String::from") < x("12", "keep"));
    assert!(x("26", "String::from") < x("26", "corner"));
}
