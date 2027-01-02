use super::*;

#[test]
fn all_failures_share_the_leg_but_keep_their_incidence() {
    let page = draw("141/ranges");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, mask, text, width) in [
        (7, "1", "Arm 1. Rust checks both bounds, lower first.", 5),
        (8, "6", "Arm 2.", 1),
        (84, "1", "Arm 1. Rust tests arms 1 and 3 together.", 2),
        (85, "2", "Arm 2. Rust checks both bounds, lower first.", 5),
        (86, "4", "Arm 3. Rust tests arms 1 and 3 together.", 1),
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
