//! The inventory identifies one occurrence in its own function.
//! Unsupported neighbours must keep their individual explanations.
use super::draw;

fn examples(path: &str, text: &str, cases: &[(&str, &str, &str)]) {
    let p = draw(path);
    let entries = p["inventory"].as_array().unwrap();
    assert_eq!(entries.len(), cases.len());
    for (e, &(name, reason, snippet)) in entries.iter().zip(cases) {
        assert_eq!(e["name"], name);
        assert_eq!(e["drawn"], reason.is_empty(), "{name}");
        if reason.is_empty() {
            assert!(e.get("notice_site").is_none() && e["notice"].is_null());
            continue;
        }
        assert_eq!(e["notice"], reason, "{name}");
        let at = &e["notice_site"];
        let start = at["start"].as_u64().unwrap() as usize;
        let end = at["end"].as_u64().unwrap() as usize;
        assert_eq!(&text[start..end], snippet, "{name}");
        assert_eq!(at["first"], text[..start].lines().count(), "{name}");
    }
}

#[test]
fn early_exits_and_short_circuiting() {
    examples(
        "48/early",
        include_str!("../48/early.rs"),
        &[
            ("save", "", ""),
            ("before", "", ""),
            ("store", "EarlyReturn", "return"),
            ("twice", "And", "&&"),
            ("either", "Or", "||"),
            ("after", "", ""),
        ],
    );
}

#[test]
fn six_different_obstacles_between_two_ordinary_tests() {
    examples(
        "48/arm",
        include_str!("../48/arm.rs"),
        &[
            ("ordinary", "", ""),
            ("guard", "Guard", "x < 9"),
            ("adjacent", "PatternOr", "0 | 1"),
            ("through", "PatternRange", "2..=9"),
            ("same", "CoveredArm", "0x01"),
            ("all", "CoveredArm", "_"),
            ("name", "PatternConstant", "ONE"),
            ("other", "", ""),
        ],
    );
}
