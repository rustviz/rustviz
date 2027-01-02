use super::*;

#[test]
fn one_leg_links_the_whole_pattern() {
    let page = draw("142/signals");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, mask, no, pat) in [
        (11, "7", 1, "-2 | 6 | -1"),
        (108, "1", 1, "1"),
        (109, "e", 2, "2..=5 | 6 | 7"),
        (110, "30", 3, "8 | 9"),
        (111, "c0", 4, "_"),
    ] {
        let line = row.to_string();
        let mut copies = 0;
        for leg in marks(&d, "leg").filter(|m| m.attribute("data-rv-line") == Some(&line)) {
            assert_eq!(leg.attribute("data-rv-ways"), Some(mask));
            let tip = details(leg);
            assert_eq!(tip["items"][0]["text"], format!("Arm {no}."));
            assert_eq!(tip["pieces"][0], json!([[row, 8, 8 + pat.len()]]));
            copies += 1;
        }
        assert!(copies > 0);
    }
}

#[test]
fn a_complete_selection_can_still_leave_a_drop_optional() {
    let page = draw("142/outstanding");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let support = |kind: &str, line: usize, name: &str| {
        let values = marks(&d, kind)
            .filter(|m| m.attribute("data-rv-line") == Some(&line.to_string()))
            .filter_map(|m| m.attribute(name))
            .collect::<BTreeSet<_>>();
        assert_eq!(values.len(), 1);
        u64::from_str_radix(values.first().unwrap(), 16).unwrap()
    };
    let outer = support("leg", 11, "data-rv-ways");
    let inner = support("leg", 13, "data-rv-ways");
    assert_eq!((outer, inner), (28, 12));
    let end = support("dot", 17, "data-rv-drop-ways");
    assert_eq!(end, 4);
    assert_eq!(outer & inner & end, 4);
    assert_eq!(outer & inner & !end, 8);
    assert_eq!(support("dot", 28, "data-rv-drop-ways"), 4);
    assert_eq!(support("dot", 38, "data-rv-drop-ways"), 5);
    let dot = marks(&d, "dot")
        .find(|m| {
            m.attribute("data-rv-line") == Some("17") && m.attribute("data-rv-label") == Some("c")
        })
        .unwrap();
    assert_eq!(dot.attribute("data-rv-drop"), Some("may"));
    assert_eq!(
        dot.attribute("data-tooltip-text"),
        Some("c goes out of scope. c (Title) may be dropped here.")
    );
}

#[test]
fn a_single_name_and_a_single_option_can_both_be_parenthesized() {
    let page = draw("142/surround");
    assert_eq!(page["inventory"].as_array().unwrap().len(), 23);
    assert!(page["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true));
}
