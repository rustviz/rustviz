//! Start at the ink. A missing tooltip must fail even if the
//! page has forgotten to label that piece as a mark.
use super::{at, details, draw, ends, json, marks, Document};

pub(super) fn check_targets(timeline: &Document<'_>) {
    for path in timeline
        .descendants()
        .filter(|n| n.has_tag_name("polyline") && !n.has_attribute("class"))
    {
        let part = path.parent_element().unwrap();
        // A leg can have an upper and a lower slope, each with
        // its own shorter target away from the shared ring.
        let mark = if part.has_attribute("data-rv-kind") {
            part
        } else {
            part.parent_element().unwrap()
        };
        assert!(matches!(
            mark.attribute("data-rv-kind"),
            Some(
                "line"
                    | "connector"
                    | "scope"
                    | "rail"
                    | "leg"
                    | "back"
                    | "leave"
                    | "break"
                    | "continue"
            )
        ));
        assert!(mark
            .attribute("class")
            .unwrap()
            .split_whitespace()
            .any(|c| c == "tooltip-trigger"));
        assert!(!mark.has_attribute("pointer-events"));
        assert!(mark.has_attribute("data-rv-id"));
        let hit = part.first_element_child().unwrap();
        assert_eq!(hit.attribute("class"), Some("hit"));
        let width =
            |p: super::Node<'_, '_>| p.attribute("stroke-width").unwrap().parse::<f64>().unwrap();
        let points = |p: super::Node<'_, '_>| {
            p.attribute("points")
                .unwrap()
                .split([' ', ','])
                .map(|x| x.parse::<f64>().unwrap())
                .collect::<Vec<_>>()
        };
        let (ink, target) = (points(path), points(hit));
        if let Some(kind @ ("back" | "continue" | "break" | "leave")) =
            mark.attribute("data-rv-kind")
        {
            let returns = matches!(kind, "back" | "continue");
            assert_eq!(target.len(), 8);
            assert_eq!(width(hit), 11.0);
            assert_eq!(width(path), 2.0);
            assert_eq!(target[1], target[3]);
            assert_eq!(target[2], target[4]);
            assert_eq!(target[1] > target[7], returns);
            assert_eq!(target[2] < target[6], returns);
            if ink.len() == 6 {
                // The arrowhead names the end of the same target.
                assert_eq!(&ink[2..4], &target[6..8]);
                assert_eq!(ink[0], ink[4]);
                assert_eq!(ink[2] - ink[0], if returns { 9.0 } else { -9.0 });
                assert_eq!(ink[1] + 6.0, ink[3]);
                assert_eq!(ink[3] + 6.0, ink[5]);
            } else {
                assert_eq!(target, ink);
            }
            assert!(details(mark)["items"][0]["fact"]["Control"].is_array());
            assert!(mark.has_attribute("data-rv-next"));
            continue;
        }
        assert_eq!(target.len(), 4);
        assert_eq!(width(hit), 13.0);
        if mark.attribute("data-rv-kind") == Some("leg") {
            // A double slant turns through a third point to
            // separate the two tracks at the shoulder.
            assert!(matches!(ink.len(), 4 | 6));
            let tolerance = if ink.len() == 6 { 2.0 } else { 0.0 };
            assert!(
                ink[1] - tolerance <= target[1]
                    && target[1] < target[3]
                    && target[3] <= ink.last().unwrap() + tolerance
            );
            assert!(details(mark)["items"][0]["fact"]["Way"].is_array());
            continue;
        }
        assert_eq!(ink.len(), 4);
        assert_eq!(ink[0], ink[2]);
        assert!(ink[1] < ink[3]);
        for i in [0, 2] {
            assert_eq!(target[i + 1], ink[i + 1]);
            assert!(2.0 * (ink[i] - target[i]).abs() + width(path) <= width(hit));
        }
        let d = details(mark);
        let mut facts = d["items"].as_array().unwrap().as_slice();
        if matches!(mark.attribute("data-rv-kind"), Some("connector" | "rail"))
            && path.attribute("stroke-dasharray") == Some("0 7")
        {
            let (name, value) = facts.split_last().unwrap();
            assert!(name["fact"]["Spelling"].is_u64());
            assert!(name["text"]
                .as_str()
                .unwrap()
                .contains("means another variable"));
            facts = value;
        }
        assert!(facts.iter().all(|w| w["fact"]["Spelling"].is_null()));
        if mark.has_attribute("data-rv-ways")
            && matches!(mark.attribute("data-rv-kind"), Some("connector" | "rail"))
        {
            let first = usize::from(mark.attribute("data-rv-kind") == Some("rail"));
            if first == 1 {
                assert!(facts[0]["fact"]["Way"].is_array());
            }
            assert_eq!(facts.len() == first, mark.has_attribute("data-rv-control"));
            assert!(facts[first..].iter().all(|w| w["fact"]["Along"].is_array()));
            continue;
        }
        if facts.len() == 2 {
            assert!(facts[0]["fact"]["Inline"].is_array() && facts[1]["fact"]["Way"].is_array());
        } else {
            assert_eq!(facts.len(), 1);
        }
        assert_eq!(
            facts[0]["fact"]["Gap"].is_array() || facts[0]["fact"]["Inline"].is_array(),
            mark.attribute("data-rv-kind") == Some("line")
        );
    }
}

#[test]
fn swap_has_two_edits_per_column_and_the_inside_of_keep_has_none() {
    let page = draw("4/order");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut common = None;
    for (label, words) in [
        (
            "a",
            [
                "a moved on L4, so you can’t use a until you assign it a new value.",
                "a owns a String.",
            ],
        ),
        (
            "b",
            [
                "b owns a String.",
                "b moved on L4, so you can’t use b until you assign it a new value.",
            ],
        ),
        ("t", ["t owns a String.", "t owns a String."]),
    ] {
        let seams: Vec<_> = marks(&doc, "line")
            .filter(|&n| at(n, "4", label) && n.attribute("data-rv-line-end") == Some("4"))
            .collect();
        assert_eq!(seams.len(), 2);
        let heights = [ends(seams[0]), ends(seams[1])];
        assert_eq!(heights[0].1, heights[1].0);
        assert_eq!(common.get_or_insert(heights), &heights);
        for (i, start) in [13, 20].into_iter().enumerate() {
            assert_eq!(seams[i].attribute("data-tooltip-text"), Some(words[i]));
            assert_eq!(
                details(seams[i])["pieces"][1],
                json!([[4, start, start + 1]])
            );
        }
    }
    let x = marks(&doc, "connector")
        .find(|&n| at(n, "26", "x"))
        .unwrap();
    assert_eq!(
        x.attribute("data-tooltip-text"),
        Some("x moved into keep on L26. It has no value here.")
    );
    assert!(details(x)["items"][0]["fact"]["Between"].is_array());
    assert!(!marks(&doc, "line")
        .any(|n| at(n, "26", "x") && n.attribute("data-rv-line-end") == Some("26")));
}

#[test]
fn a_fact_can_be_about_a_demand_a_pending_assignment_or_a_departure() {
    let page = draw("15/joins");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (a, b, text) in [
        ("20", "25", "This immutable borrow of book ends on L25."),
        ("25", "25", "book owns a String."),
        ("33", "36", "fresh has no value yet."),
        ("37", "40", "r holds an immutable reference to an i32."),
        (
            "64",
            "65",
            "name goes out of scope as the function returns.",
        ),
        (
            "78",
            "79",
            "The value in the temporary String is dropped on L79.",
        ),
        ("90", "92", "day is a parameter of type i32."),
    ] {
        assert!(
            marks(&doc, "connector").any(|m| m.attribute("data-rv-line") == Some(a)
                && m.attribute("data-rv-line-end") == Some(b)
                && m.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
}

#[test]
fn a_reservation_spans_the_older_readers_last_use() {
    let page = draw("19/activation");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let facts: Vec<_> = marks(&doc, "connector")
        .filter(|&n| at(n, "5", "v"))
        .collect();
    assert_eq!(facts.len(), 2);
    assert_eq!(ends(facts[0]).1, ends(facts[1]).0);
    assert_eq!(details(facts[0]), details(facts[1]));
    assert_eq!(
        facts[0].attribute("data-tooltip-text"),
        Some("push reserves a mutable borrow of v. That borrow ends when push returns.")
    );
}

#[test]
fn consecutive_events_can_be_on_opposite_sides_of_an_edit() {
    let page = draw("19/strokes");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, source, count) in [("41", "pass", 2), ("42", "String::new", 1)] {
        let mut gaps: Vec<_> = marks(&doc, "line")
            .filter(|&n| at(n, row, "x") && n.attribute("data-rv-line-end") == Some(row))
            .map(ends)
            .collect();
        gaps.sort_unstable();
        assert_eq!(gaps.len(), count);
        let sign = |n: super::Node<'_, '_>| {
            n.first_element_child()
                .unwrap()
                .attribute("y")
                .unwrap()
                .parse::<usize>()
                .unwrap()
                + 13
        };
        let mut inputs = marks(&doc, "fn").filter(|&n| at(n, row, source));
        let first = inputs.next().unwrap();
        assert!(sign(first) <= gaps[0].0);
        let result =
            marks(&doc, "fn").find(|&n| at(n, row, "pass") && sign(n) >= gaps[count - 1].1);
        assert!(
            result.is_some(),
            "the result of pass must follow all of its arguments"
        );
    }
}
