//! Read the family from what is printed, including the close.
use super::*;

fn at_mark<'a>(doc: &'a Document<'a>, kind: &'a str, line: &str, place: &str) -> Node<'a, 'a> {
    marks(doc, kind).find(|&m| at(m, line, place)).unwrap()
}

fn y(mark: Node<'_, '_>) -> usize {
    mark.first_element_child()
        .unwrap()
        .attribute("cy")
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn a_sibling_can_survive_without_a_heading() {
    let p = draw("61/people");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let headings = marks(&doc, "header")
        .filter(|m| m.attribute("data-rv-line") == Some("20"))
        .map(|m| m.first_element_child().unwrap().text().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(headings, ["user", "user.name", "user.age", "n"]);
    let dot = at_mark(&doc, "dot", "21", "user.name");
    assert_eq!(
        details(dot)["items"][1]["text"],
        "user.age, user.email, and user.id stay in user."
    );
    let end = at_mark(&doc, "dot", "23", "user");
    assert!(end.has_attribute("data-rv-drop"));
    assert!(y(at_mark(&doc, "dot", "23", "n")) < y(end));
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("user goes out of scope. user.email is dropped here.")
    );
    assert!(!at_mark(&doc, "dot", "11", "user").has_attribute("data-rv-drop"));
    let single = at_mark(&doc, "arrow", "50", "user");
    assert_eq!(single.attribute("data-rv-event"), Some("copy"));
    assert!(single
        .children()
        .any(|t| t.has_tag_name("text") && t.text() == Some("user.age")));
}

#[test]
fn equal_strokes_on_the_whole_have_different_explanations() {
    let p = draw("61/letters");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |row| at_mark(&doc, "line", row, "p");
    let text = |row| line(row).attribute("data-tooltip-text").unwrap();
    for at in ["10", "11"] {
        assert_eq!(
            line(at).attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        assert!(text(at).contains("You can still read p.name."));
        assert!(text(at).contains("You can assign to p.note."));
    }
    assert!(text("10").contains("p.name is borrowed immutably by r."));
    assert!(!text("10").contains("move p.name"));
    assert!(!text("10").contains("give p a new value"));
    assert!(text("11").contains("You can also move p.name."));
    assert!(text("11").contains("You can give p a new value."));
    let axis = |row| at_mark(&doc, "line", row, "p.name").attribute("data-rv-state");
    assert_eq!(axis("10"), Some("partial_privilege"));
    assert_eq!(axis("11"), Some("full_privilege"));
    let last = |name| at_mark(&doc, "dot", "17", name);
    assert!(y(last("b")) < y(last("a")) && y(last("a")) < y(last("p")));
    assert!(!last("p").has_attribute("data-rv-drop"));
    let one = at_mark(&doc, "dot", "54", "p.name");
    assert_eq!(details(one)["items"][1]["text"], "p.note stays in p.");
    assert_ne!(
        one.attribute("data-rv-var"),
        at_mark(&doc, "dot", "54", "p").attribute("data-rv-var")
    );
}

#[test]
fn simultaneous_ends_can_occupy_different_heights() {
    let p = draw("61/evaluating");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, owner) in [("24", "p"), ("72", "x"), ("78", "p"), ("82", "x")] {
        let dots = marks(&doc, "dot")
            .filter(|&m| at(m, row, owner))
            .collect::<Vec<_>>();
        assert_eq!(dots.len(), 4);
        assert!(details(dots[0])["items"][0]["fact"]["Event"].is_number());
        assert!(details(dots[2])["items"][0]["fact"]["Direct"].is_array());
        assert!(details(dots[3])["items"][0]["fact"]["Release"].is_number());
        for pair in dots.windows(2) {
            let a = y(pair[0]);
            let b = y(pair[1]);
            assert!(a < b);
            let joining = marks(&doc, "connector")
                .find(|m| {
                    m.attribute("data-rv-var") == dots[0].attribute("data-rv-var")
                        && m.first_element_child()
                            .unwrap()
                            .attribute("points")
                            .unwrap()
                            .contains(&format!(",{a} "))
                })
                .unwrap();
            assert_eq!(
                joining
                    .children()
                    .filter(|p| p.attribute("stroke-width") == Some("1.6")
                        && p.attribute("points").unwrap().ends_with(&format!(",{b}")))
                    .count(),
                2
            );
        }
    }
    for (name, expected) in [
        ("p", "partial_privilege"),
        ("p.age", "partial_privilege"),
        ("p.name", "full_privilege"),
    ] {
        assert_eq!(
            at_mark(&doc, "line", "13", name).attribute("data-rv-state"),
            Some(expected)
        );
    }
}

#[test]
fn the_print_links_to_the_pointer_and_its_older_loan() {
    let p = draw("61/evaluating");
    for name in ["pointer", "both_paths", "through_copy"] {
        assert!(p["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["name"] == name && r["drawn"] == true));
    }
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, uses) in [
        ("88", vec![88, 86, 86, 88]),
        ("95", vec![95, 93, 93, 95]),
        ("105", vec![102, 100, 100, 102, 105]),
    ] {
        let end = at_mark(&doc, "arrow", row, "println!");
        assert_eq!(end.attribute("data-rv-to-label"), Some("p.name"));
        assert_eq!(
            end.attribute("data-tooltip-text"),
            Some("println! has returned, so this immutable borrow of p.name ends here.")
        );
        let lines = details(end)["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p[0][0].as_u64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(lines, uses);
    }
}
