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
    for (row, expected) in [("88", 1), ("95", 1), ("105", 2)] {
        assert_eq!(
            marks(&doc, "arrow")
                .filter(|&m| at(m, row, "println!"))
                .count(),
            expected,
        );
    }
    for (row, name, uses) in [
        ("88", "p.name", vec![88, 86, 86, 88]),
        ("95", "p.name", vec![95, 93, 93, 95]),
        ("105", "s", vec![102, 102]),
        ("105", "p.name", vec![102, 100, 100, 102, 105]),
    ] {
        let end = marks(&doc, "arrow")
            .find(|&m| at(m, row, "println!") && m.attribute("data-rv-to-label") == Some(name))
            .unwrap();
        assert_eq!(
            end.attribute("data-tooltip-text").unwrap(),
            format!("println! has returned, so this immutable borrow of {name} ends here.")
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

#[test]
fn replacing_is_distinct_from_repairing() {
    let p = draw("71/mail");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let dot = |row, name| at_mark(&doc, "dot", row, name);
    let full = dot("9", "user.email");
    assert!(full.has_attribute("data-rv-drop"));
    assert_eq!(
        details(full)["items"][0]["text"],
        "The String that user.email owned is dropped here."
    );
    assert_eq!(
        details(full)["items"][1]["text"],
        "a moves into user.email."
    );
    let again = "After the assignment, user has all its fields again.";
    for (row, name) in [
        ("11", "user.email"),
        ("22", "user.email"),
        ("23", "user.name"),
    ] {
        let arrival = dot(row, name);
        assert!(!arrival.has_attribute("data-rv-drop"));
        assert_eq!(
            arrival
                .attribute("data-tooltip-text")
                .unwrap()
                .contains(again),
            row != "22"
        );
    }
    for (row, expected) in [
        ("31", "user goes out of scope. user.email is dropped here."),
        ("36", "The old value of user.email is dropped here."),
    ] {
        let left = dot(row, "user");
        assert!(left.has_attribute("data-rv-drop"));
        assert_eq!(details(left)["items"][0]["text"], expected);
    }
    let self_move = dot("59", "user.name");
    assert!(!self_move.has_attribute("data-rv-drop"));
    let words = details(self_move);
    assert_eq!(words["items"].as_array().unwrap().len(), 2);
    assert_eq!(words["items"][1]["pieces"], json!([1, 2, 3, 4]));
    assert_eq!(words["items"][1]["text"], again);
    assert_eq!(
        words["pieces"],
        json!([[[59, 16, 20]], [[59, 21, 25]], [[59, 4, 8]], [[59, 9, 13]]])
    );

    // The old name need not survive the very transfer it is
    // attached to. Ask about the family after both ends.
    let after = |row, dest| {
        let words = details(dot(row, dest));
        let facts = words["items"].as_array().unwrap();
        let last = facts.last().unwrap();
        assert!(last["fact"]["Remaining"].is_number());
        assert_eq!(last["pieces"], facts[facts.len() - 2]["pieces"]);
        assert_eq!(
            last["text"],
            format!("After the assignment, only {dest} has a value.")
        );
    };
    after("64", "user.name");
    after("87", "user.name");
    after("88", "user.email");
    assert_eq!(
        dot("64", "user.email").attribute("data-tooltip-text"),
        Some("user.email moves into user.name.")
    );
    assert_eq!(
        dot("88", "user.name").attribute("data-tooltip-text"),
        Some("user.name moves into user.email.")
    );

    // The name survives moving out the email. Only after that
    // comes a new User, whose own name in turn gets replaced.
    let (first, second) = (dot("80", "p"), dot("80", "p.name"));
    assert!(y(dot("80", "p.email")) < y(first) && y(first) < y(second));
    assert!(first.has_attribute("data-rv-drop") && second.has_attribute("data-rv-drop"));
    assert_eq!(
        details(first)["items"][0]["text"],
        "The old value of p.name is dropped here."
    );
    assert_eq!(
        details(second)["items"][0]["text"],
        "The String that p.name owned is dropped here."
    );
}

#[test]
fn both_endpoints_of_a_field_copy_can_need_names() {
    let p = draw("71/destinations");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let labels = |row, source| {
        at_mark(&doc, "arrow", row, source)
            .children()
            .filter(|n| n.has_tag_name("text"))
            .map(|n| (n.text().unwrap(), n.attribute("text-anchor").unwrap()))
            .collect::<Vec<_>>()
    };
    assert_eq!(labels("9", "b"), [("b.right", "end"), ("a.left", "start")]);
    assert_eq!(labels("33", "a"), [("a.right", "start"), ("c.left", "end")]);
    assert_eq!(labels("14", "p"), [("p.right to p.left", "end")]);
    assert_eq!(labels("15", "p"), [("p.right", "end")]);
    assert!(labels("20", "p.left").is_empty());
    assert_eq!(
        at_mark(&doc, "dot", "65", "a").attribute("data-tooltip-text"),
        Some("a.text moves into a.text. After the assignment, a has all its fields again.")
    );
    // The operand and the assignment finish on different rows.
    // Both dots link to both complete places.
    let lines = details(at_mark(&doc, "dot", "52", "p"));
    assert_eq!(
        lines["pieces"],
        details(at_mark(&doc, "dot", "53", "p"))["pieces"]
    );
    assert_eq!(
        lines["pieces"],
        json!([[[52, 10, 11]], [[53, 13, 18]], [[50, 4, 5]], [[51, 9, 13]]])
    );
    // Both tuple and record constructions supply a field.
    // Only a full destination can owe a triangle.
    for (row, place, drop) in [
        ("77", "n", true),
        ("81", "n.words", true),
        ("91", "n.words", false),
        ("97", "p", true),
        ("102", "p.name", false),
    ] {
        let product = at_mark(&doc, "arrow", row, "◇1");
        assert_eq!(product.attribute("data-rv-to-label"), Some(place));
        assert_eq!(
            at_mark(&doc, "dot", row, place).has_attribute("data-rv-drop"),
            drop
        );
    }
}

#[test]
fn a_shared_name_does_not_prevent_a_birthday() {
    let p = draw("71/birthday");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (place, state) in [
        ("user", "partial_privilege"),
        ("user.name", "partial_privilege"),
        ("user.age", "full_privilege"),
    ] {
        assert_eq!(
            at_mark(&doc, "line", "10", place).attribute("data-rv-state"),
            Some(state)
        );
    }
    let mut changes = marks(&doc, "dot").filter(|&n| at(n, "10", "user.age"));
    let age = changes.next().unwrap();
    assert!(changes.next().is_none() && !age.has_attribute("data-rv-drop"));
    assert_eq!(details(age)["pieces"], json!([[[10, 4, 8]], [[10, 9, 12]]]));
    assert_eq!(
        age.attribute("data-tooltip-text"),
        Some("user.age is assigned a u32.")
    );
    let later = at_mark(&doc, "arrow", "11", "println!");
    assert_eq!(later.attribute("data-rv-to-label"), Some("user.name"));
}

#[test]
fn the_drop_can_be_certain_without_one_certain_field() {
    let p = draw("100/parts_by_arm");
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"].as_bool() == Some(true)));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();

    let one = at_mark(&doc, "dot", "17", "row");
    assert_eq!(one.attribute("data-rv-drop"), Some("true"));
    assert_eq!(one.attribute("data-rv-drop-ways"), Some("3"));
    assert_eq!(
        one.attribute("data-tooltip-text"),
        Some("row goes out of scope. Either row.left or row.right is dropped here.")
    );
    for (part, row) in [("left", "13"), ("right", "15")] {
        let place = format!("row.{part}");
        let held = at_mark(&doc, "line", "16", &place);
        assert_eq!(
            held.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        let sites = details(held);
        assert_eq!(sites["pieces"].as_array().unwrap().len(), 3);
        assert_eq!(sites["pieces"][2][0][0], row.parse::<u64>().unwrap());
        assert!(details(held)["items"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{place} may have moved on L{row}")));
    }
    let old = at_mark(&doc, "line", "23", "row.left");
    let claim = "row.left moved on L20 and may not have a new value";
    assert!(old
        .attribute("data-tooltip-text")
        .unwrap()
        .starts_with(claim));
    let end = at_mark(&doc, "dot", "25", "row");
    assert_eq!(end.attribute("data-rv-drop"), Some("may"));
    assert_eq!(end.attribute("data-rv-drop-ways"), Some("1"));
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("row goes out of scope. row.left may be dropped here.")
    );
}

#[test]
fn both_the_loan_and_the_new_value_have_a_place_on_their_own_side_of_the_choice() {
    let p = draw("100/parts_by_arm");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let ending = at_mark(&doc, "dot", "30", "row");
    assert!(ending
        .attribute("data-tooltip-text")
        .unwrap()
        .ends_with("but row.left may still be borrowed, and row.right may still be borrowed."));
    let write = at_mark(&doc, "arrow", "35", "if result");
    assert_eq!(write.attribute("data-rv-to-label"), Some("row"));
    assert!(write
        .children()
        .any(|n| n.has_tag_name("text") && n.text() == Some("row.left")));
    for name in ["p.left", "p.right"] {
        let expired = at_mark(&doc, "line", "47", name);
        assert_eq!(
            expired.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        let cause = format!("row.left was borrowed mutably on L47, so you can’t use {name}.");
        assert_eq!(expired.attribute("data-tooltip-text"), Some(cause.as_str()));
    }
}
