//! The receiver of a loan and the expressions in its brackets are
//! read at the issue. Ask what those words mean at the *later* mark.
use super::*;

fn check(example: &str, cases: &[(&str, &str, &str, &str)]) {
    let p = draw(example);
    assert!(
        p["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["decision"] == "Inside"),
        "{example}"
    );
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for &(kind, row, subject, want) in cases {
        let found = marks(&d, kind)
            .filter(|m| at(*m, row, subject))
            .filter_map(|m| m.attribute("data-tooltip-text"))
            .collect::<Vec<_>>();
        assert!(
            found.iter().any(|text| text.contains(want)),
            "{subject} L{row}: {found:?} lacks {want}"
        );
    }
}

#[test]
fn two_dates_in_a_reason_have_different_evidence() {
    check(
        "121/addresses",
        &[
            ("line", "4", "t", "What m points to was reassigned on L4"),
            (
                "line",
                "5",
                "t",
                "What m pointed to on L3 was reassigned on L4, so you can’t use t.",
            ),
            (
                "connector",
                "6",
                "t",
                "What m pointed to on L3 was reassigned on L4.",
            ),
            ("line", "12", "t", "m moved on L12"),
            (
                "line",
                "14",
                "t",
                "using t would keep what m pointed to on L11 borrowed.",
            ),
            (
                "line",
                "26",
                "t",
                "using t would keep b and what m pointed to on L24 borrowed.",
            ),
            (
                "line",
                "35",
                "t",
                "What m pointed to on L32 was borrowed mutably on L33",
            ),
            (
                "line",
                "37",
                "t",
                "What m points to was borrowed mutably on L33",
            ),
            (
                "line",
                "39",
                "t",
                "using t would keep what m pointed to on L32 borrowed.",
            ),
            ("line", "46", "t", "What m points to was reassigned on L46"),
            (
                "line",
                "46",
                "t",
                "What m pointed to on L45 was reassigned on L46",
            ),
        ],
    );
    check(
        "68/changed_base",
        &[
            (
                "connector",
                "4",
                "p",
                "This mutable borrow of what p pointed to on L3 ends on L5.",
            ),
            (
                "line",
                "14",
                "p",
                "What p points to may be borrowed mutably by q.",
            ),
            (
                "line",
                "16",
                "q",
                "What p pointed to on L11 may have been updated on L16",
            ),
        ],
    );
}

#[test]
fn the_value_the_index_selected_does_not_follow_the_index() {
    check(
        "121/subscripts",
        &[
            (
                "line",
                "5",
                "first",
                "first holds the immutable reference from names[i] on L3.",
            ),
            (
                "line",
                "7",
                "first",
                "first holds an immutable reference to names[i].",
            ),
            ("line", "14", "start", "from s[i..i+1] on L13."),
            ("line", "20", "t", "from word[..1] on L19."),
            (
                "line",
                "31",
                "first",
                "the element selected by names[i] on L28 or by names[i] on L30.",
            ),
            (
                "arrow",
                "32",
                "first",
                "the element selected by names[i] on L28 or by names[i] on L30)",
            ),
            ("line", "42", "first", "an immutable reference to names[i]."),
            ("line", "43", "first", "from names[i] on L38."),
            ("line", "54", "first", "an immutable reference to names[i]."),
            ("line", "55", "first", "from names[i] on L53."),
            ("line", "64", "first", "from names[*r] on L63."),
            (
                "line",
                "72",
                "a",
                "Using first from m[i] on L71 keeps a borrowed mutably",
            ),
            (
                "line",
                "79",
                "first",
                "the element selected by names[i] on L79.",
            ),
            ("line", "99", "first", "from names[…] on L99."),
            (
                "line",
                "100",
                "next",
                "an immutable reference to names[s.len()].",
            ),
            ("line", "108", "first", "from names[choose()] on L107."),
        ],
    );
}
