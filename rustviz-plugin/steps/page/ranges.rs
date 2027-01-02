use super::*;

#[test]
fn all_failures_share_the_leg_but_keep_their_incidence() {
    let page = draw("141/ranges");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, mask, text, width) in [
        (7, "1", "Arm 1.", 5),
        (8, "6", "Arm 2.", 1),
        (84, "1", "Arm 1.", 2),
        (85, "2", "Arm 2.", 5),
        (86, "4", "Arm 3.", 1),
        (87, "18", "Arm 4.", 3),
        (88, "60", "Arm 5.", 1),
    ] {
        let line = row.to_string();
        let legs = marks(&d, "leg")
            .filter(|e| e.attribute("data-rv-line") == Some(&line))
            .collect::<Vec<_>>();
        assert!(!legs.is_empty(), "{row}");
        for e in legs {
            assert_eq!(e.attribute("data-rv-ways"), Some(mask));
            let w = details(e);
            assert_eq!(w["items"][0]["text"], text);
            assert_eq!(w["pieces"][0], json!([[row, 8, 8 + width]]));
        }
    }
}

#[test]
fn a_covered_arm_has_its_own_site_and_a_limit_has_its_own_owner() {
    let page = draw("141/edges");
    let rows = page["inventory"].as_array().unwrap();
    let get = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
    for (name, kind, src) in [
        ("meet", "CoveredArm", "97"),
        ("gap", "CoveredArm", "_"),
        ("first", "PatternRange", "START..=STOP"),
        ("last", "PatternRange", "..STOP"),
        ("repeated_bits", "CoveredArm", "1"),
    ] {
        let r = get(name);
        assert_eq!(r["notice"], kind);
        let at = &r["notice_site"];
        let text = include_str!("../141/edges.rs");
        assert_eq!(
            &text[at["start"].as_u64().unwrap() as usize..at["end"].as_u64().unwrap() as usize],
            src
        );
    }
    for n in ["narrowed", "six"] {
        assert_eq!(get(n)["notice"], "TooManyBranches");
    }
    assert_eq!(get("width")["decision"], "TooLarge");
    for name in ["predicate", "prepared", "repeat", "under", "after"] {
        assert_eq!(get(name)["drawn"], true, "{name}");
    }
}

// Pinning a complete list of written arms leaves a class
// of trials selected. Every mark must treat this whole
// class alike. A private tag test may still distinguish
// the charges owed at that mark.
#[test]
fn complete_selections_are_exact_classes_of_arrivals() {
    use std::collections::BTreeMap;
    let mut with_trials = 0;
    let mut different_lengths = 0;
    // For these six sites a payment depends on the selected
    // member. The fields are active precisely for the indicated
    // outcomes of the last inspection.
    let mut partial = BTreeMap::from([
        (17, 0x4),
        (28, 0x4),
        (38, 0x5),
        (49, 0x8),
        (60, 0x1),
        (72, 0x49),
    ]);
    for input in [
        "141/intervals",
        "141/ranges",
        "141/indexed",
        "141/edges",
        "142/options",
        "142/postage",
        "142/thresholds",
        "142/signals",
        "142/angles",
        "142/folds",
        "142/surround",
        "142/outstanding",
    ] {
        let page = draw(input);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for f in super::super::checked(input) {
            let Some(proofs) = f["proof"]["Ok"].as_array() else {
                continue;
            };
            if f["decision"] != "Inside" || proofs.len() < 2 {
                continue;
            }
            let id = f["owner"].to_string();
            let sheet = doc
                .descendants()
                .find(|g| g.attribute("data-rv-owner") == Some(&id))
                .unwrap();
            let mut selections = BTreeMap::new();
            let mut legs = BTreeMap::<(u64, u64), u64>::new();
            let histories = f["values"]["Ok"].as_array().unwrap();
            let normal = f["lowered"]["Ok"]["normal"].as_array().unwrap();
            assert_eq!(normal.len(), proofs.len());
            assert_eq!(histories.len(), proofs.len());
            for (i, history) in histories.iter().enumerate() {
                assert_eq!(history["via"], normal[i]["via"]);
                assert_eq!(history["via"], proofs[i]["via"]);
                let turns = history["value"]["turns"].as_array().unwrap();
                let mut trace = vec![];
                for t in turns {
                    let key = (
                        t["fork"]["test"]["start"].as_u64().unwrap(),
                        t["arm"].as_u64().unwrap(),
                    );
                    trace.push(key);
                    *legs.entry(key).or_default() |= 1u64 << i;
                }
                *selections.entry(trace).or_insert(0u64) |= 1u64 << i;
            }
            if selections.len() < proofs.len() {
                with_trials += 1
            }
            if selections
                .keys()
                .map(Vec::len)
                .collect::<BTreeSet<_>>()
                .len()
                > 1
            {
                different_lengths += 1;
            }
            let mut found = BTreeSet::new();
            for m in sheet
                .descendants()
                .filter(|m| m.has_attribute("data-rv-ways"))
            {
                let mask = |text| u64::from_str_radix(text, 16).unwrap();
                for name in ["data-rv-ways", "data-rv-drop-ways", "data-rv-drop-mixed"] {
                    if let Some(text) = m.attribute(name) {
                        let set = mask(text);
                        if input == "142/outstanding"
                            && name == "data-rv-drop-ways"
                            && m.attribute("data-rv-label") == Some("c")
                            && m.attribute("data-rv-drop") == Some("may")
                        {
                            let row = m
                                .attribute("data-rv-line")
                                .unwrap()
                                .parse::<usize>()
                                .unwrap();
                            assert_eq!(partial.remove(&row), Some(set));
                            assert!(selections.values().any(|&g| set & g != 0 && set & g != g));
                            continue;
                        }
                        for &group in selections.values() {
                            assert!(
                                set & group == 0 || set & group == group,
                                "{} {text} {group:x}",
                                f["name"]
                            );
                        }
                    }
                }
                if m.attribute("data-rv-kind") == Some("leg") {
                    let tip = details(m);
                    let way = &tip["items"][0]["fact"]["Way"];
                    let key = (way[0].as_u64().unwrap(), way[1].as_u64().unwrap());
                    assert_eq!(mask(m.attribute("data-rv-ways").unwrap()), legs[&key]);
                    found.insert(key);
                }
            }
            assert!(legs.keys().copied().eq(found));
            for (trace, group) in selections {
                let selected = trace.iter().fold(u64::MAX, |set, k| set & legs[k]);
                assert_eq!(selected, group);
            }
        }
    }
    assert!(partial.is_empty());
    assert!(with_trials >= 120 && different_lengths >= 2);
}
