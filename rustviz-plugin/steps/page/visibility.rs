//! Read the ink on the sibling even where the whole rail is pale.
use super::*;

fn dashed(mark: Node<'_, '_>, pattern: &str) -> bool {
    mark.descendants()
        .any(|n| n.attribute("stroke-dasharray") == Some(pattern))
}

#[test]
fn another_arm_cannot_change_what_a_name_means() {
    for example in ["104/other_arm", "104/inner_name"] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for body in page["inventory"].as_array().unwrap() {
            assert_eq!(body["drawn"], true);
            let owner = body["owner"].to_string();
            let inside = if body["name"] == "second_arm" {
                "2"
            } else {
                "1"
            };
            let mut dotted = false;
            let mut sibling = false;
            for mark in doc.descendants().filter(|e| {
                e.attribute("data-rv-body") == Some(&owner)
                    && e.attribute("data-rv-label") == Some("x₁")
            }) {
                let kind = mark.attribute("data-rv-kind").unwrap();
                let ways = mark.attribute("data-rv-ways").unwrap_or_default();
                let text = mark.attribute("data-tooltip-text").unwrap();
                if dashed(mark, "0 7") {
                    assert_eq!(ways, inside, "{text}");
                    if kind != "leg" {
                        assert!(text.contains("here x means") || text.contains("Here x means"));
                        dotted = true;
                    }
                }
                if kind == "rail" && ways != inside {
                    let width = if body["name"] == "already_borrowed" {
                        assert!(text.contains("immutable borrow of x₁ ends on"));
                        "1.6"
                    } else {
                        assert!(text.contains("x₁ owns a String."));
                        "5"
                    };
                    assert_eq!(mark.attribute("opacity"), Some("0.32"));
                    assert!(mark
                        .descendants()
                        .any(|n| n.attribute("stroke-width") == Some(width)));
                    sibling = true;
                }
            }
            assert!(dotted && sibling, "{example}: {body}");
        }
    }
}

#[test]
fn the_returned_reborrow_explains_the_dashes() {
    for (file, subject, what) in [
        (
            "62/write_through",
            "x",
            "What x points to is borrowed mutably for the caller.",
        ),
        (
            "88/higher_score",
            "a",
            "On some paths, what a points to is borrowed mutably for the caller.",
        ),
    ] {
        let page = draw(file);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let mut found = false;
        for n in marks(&doc, "connector").filter(|e| e.attribute("data-rv-label") == Some(subject))
        {
            if dashed(n, "4 3") {
                assert_eq!(n.attribute("data-tooltip-text"), Some(what));
                found = true;
            }
        }
        assert!(found);
    }
}

#[test]
fn fields_follow_the_pattern_name_on_its_own_visits() {
    let p = draw("130/beside");
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|b| b["drawn"] == true));
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for name in ["p₁", "p₁.left", "p₁.right"] {
        // The second p belongs to the pattern, the third to a let
        // in the block. The untouched field can use a shared track.
        for (row, winner) in [("13", "p₂"), ("15", "p₃")] {
            let m = marks(&d, "line").find(|&m| at(m, row, name)).unwrap();
            assert_eq!(m.attribute("data-rv-ways"), Some("1"));
            assert!(dashed(m, "0 7"));
            assert!(m
                .attribute("data-tooltip-text")
                .unwrap()
                .contains(&format!("here p means {winner}.")));
        }
        let m = marks(&d, "line").find(|&m| at(m, "18", name)).unwrap();
        assert_eq!(m.attribute("data-rv-ways"), Some("2"));
        assert_eq!(m.attribute("data-rv-state"), Some("full_privilege"));
        assert!(m
            .descendants()
            .any(|n| n.attribute("stroke-width") == Some("5")));
        assert!(!dashed(m, "0 7"));
    }
    for (label, width, message) in [
        ("p₁", "1.6", "This immutable borrow of p₁.left ends on L32."),
        ("p₁.right", "5", "p₁.right owns a String."),
    ] {
        let other = marks(&d, "rail").find(|&m| at(m, "29", label)).unwrap();
        assert_eq!(other.attribute("data-rv-ways"), Some("2"));
        assert_eq!(other.attribute("opacity"), Some("0.32"));
        assert!(other
            .descendants()
            .any(|n| n.attribute("stroke-width") == Some(width)));
        assert_eq!(
            other.attribute("data-tooltip-text").unwrap(),
            format!("The else branch. {message}")
        );
    }
}
