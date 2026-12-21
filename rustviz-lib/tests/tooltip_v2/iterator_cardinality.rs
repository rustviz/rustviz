//! A for-loop over a library iterator with at most one item still
//! has a real Some/None decision. Only the Some edge enters the body.
use super::*;

fn receipts(fixture: &str, expected: &[(&str, &str, &str)]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), fixture);
    let doc = Document::parse(&svg).unwrap();
    for (mark, explain, brief) in expected {
        let node = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|id| id.starts_with(mark))
            })
            .unwrap_or_else(|| panic!("{fixture} missing {mark}"));
        for (key, clause) in [(replay::TEXT, explain), (replay::BRIEF, brief)] {
            let text = node.attribute(key).unwrap();
            assert!(
                text.starts_with(&format!("If the loop gets an item, {clause}")),
                "{fixture} {mark} {text}"
            );
            assert!(!text.contains("each pass"), "{fixture} {mark} {text}");
        }
    }
}

#[test]
fn result_owner_only_enters_with_ok() {
    receipts(
        "p4_iterator_review",
        &[
            (
                "value@L88:dot:acquire",
                "value now owns the String moved from the iterator’s next item.",
                "value gets the String moved from the iterator’s next item.",
            ),
            (
                "value@L89:call:",
                "println! borrows value immutably for formatting.",
                "println! borrows value immutably.",
            ),
            (
                "value@L90:dot:",
                "value goes out of scope. Its resource is dropped.",
                "value goes out of scope. Resource dropped.",
            ),
        ],
    );
}

#[test]
fn borrowed_result_has_at_most_one_reference() {
    receipts("rv3_iterator_item_1972", &[
        ("r>shared_item@L78:arrow:", "shared_item receives the immutable reference yielded by the iterator over &amp;*r.",
         "shared_item gets the immutable reference from iterating over &amp;*r."),
        ("shared_item@L79:call:", "println! borrows shared_item immutably for formatting.", "println! borrows shared_item immutably."),
        ("shared_item@L80:dot:", "shared_item goes out of scope.", "shared_item leaves scope."),
    ]);
}

#[test]
fn user_collection_returns_library_option_iterator() {
    // Ticket::into_iter constructs Some(String::from("new")).into_iter().
    receipts(
        "p4_iterator_storage",
        &[
            (
                "fresh@L14:dot:",
                "fresh now owns the String moved from the iterator’s next item.",
                "fresh gets the String moved from the iterator’s next item.",
            ),
            (
                "fresh@L15:dot:",
                "fresh’s resource has moved into drop. You can’t use fresh.",
                "fresh moved into drop. Unusable.",
            ),
            (
                "fresh@L16:dot:",
                "fresh goes out of scope.",
                "fresh leaves scope.",
            ),
        ],
    );
}

#[test]
fn borrowed_option_yields_one_mutable_reference_at_most() {
    receipts(
        "edition2024/progen_1906_review_iterator_break",
        &[
            (
                "o>e@L3:arrow:",
                "e receives the mutable reference yielded by the iterator over &amp;mut o.",
                "e gets the mutable reference from iterating over &amp;mut o.",
            ),
            (
                "stop@L4:dot:",
                "this copies the value in stop.",
                "copy from stop.",
            ),
        ],
    );
}

fn iterator_source(source: &str, name: &str, cue: &str) {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), "iterator_source", source, false);
    let doc = Document::parse(&svg).unwrap();
    let node = doc
        .descendants()
        .find(|n| {
            n.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with(name) && id.contains(":dot:acquire"))
        })
        .unwrap_or_else(|| panic!("missing item {name}"));
    for key in [replay::TEXT, replay::BRIEF] {
        let text = node.attribute(key).unwrap();
        assert!(
            text.starts_with(cue) && text.contains("iterator’s next item"),
            "{text}"
        );
    }
}

#[test]
fn once_yields_one_item() {
    iterator_source(
        "fn run(s: String) {\n    for part in std::iter::once(s) {\n        drop(part);\n    }\n}",
        "part@",
        "If the loop gets an item, ",
    );
}

#[test]
fn user_iterator_can_yield_many_despite_the_name() {
    iterator_source(
        r#"struct IntoIter(Vec<String>);
impl Iterator for IntoIter {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        self.0.pop()
    }
}
fn run(values: IntoIter) {
    for part in values {
        drop(part);
    }
}
"#,
        "part@",
        "On each pass, ",
    );
}
