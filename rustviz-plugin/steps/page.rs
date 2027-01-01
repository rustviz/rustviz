//! Check examples in the serialized page, including action identity,
//! placement and links in browser coordinates.
use super::{json, output, Path, Value};
use roxmltree::{Document, Node};
use std::collections::BTreeSet;

fn draw(example: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("steps")
        .join(example)
        .with_extension("rs");
    let page = output("page", example, &path);
    let mut ids = BTreeSet::new();
    for field in ["code_panel", "timeline_panel"] {
        let doc = Document::parse(page[field].as_str().unwrap()).unwrap();
        let height = format!("{}px", page["height"]);
        assert_eq!(
            doc.root_element().attribute("height"),
            Some(height.as_str())
        );
        for el in doc.descendants().filter(|e| e.has_attribute("data-rv-id")) {
            assert!(ids.insert(el.attribute("data-rv-id").unwrap().to_owned()));
            if field == "timeline_panel" {
                let d = details(el);
                let items = d["items"].as_array().unwrap();
                let text = items
                    .iter()
                    .map(|i| i["text"].as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(" ");
                assert_eq!(el.attribute("data-tooltip-text"), Some(text.as_str()));
                assert!(!items.is_empty());
                for item in items {
                    assert!(item["fact"].is_object());
                    for i in item["pieces"].as_array().unwrap() {
                        assert!(!d["pieces"][i.as_u64().unwrap() as usize - 1]
                            .as_array()
                            .unwrap()
                            .is_empty());
                    }
                }
            }
        }
    }
    for record in page["inventory"].as_array().unwrap() {
        assert_eq!(record["drawn"], record["decision"] == "Inside");
        assert_ne!(record["notice"], "Unchecked");
    }
    page
}

fn details(n: Node<'_, '_>) -> Value {
    serde_json::from_str(n.attribute("data-rv-details").unwrap()).unwrap()
}

fn marks<'a>(doc: &'a Document<'a>, kind: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    doc.descendants()
        .filter(move |e| e.attribute("data-rv-kind") == Some(kind))
}

fn at(n: Node<'_, '_>, line: &str, subject: &str) -> bool {
    n.attribute("data-rv-line") == Some(line) && n.attribute("data-rv-label") == Some(subject)
}

#[test]
fn the_arrow_to_the_caller_points_to_the_producer_inside_the_return() {
    for (case, expected) in [
        (
            "last_reference",
            &[
                (5, "s is copied to the caller.", json!([[[5, 8, 9]]])),
                (9, "s is copied to the caller.", json!([[[9, 11, 12]]])),
                (13, "s is copied to the caller.", json!([[[13, 4, 5]]])),
            ][..],
        ),
        (
            "last_field",
            &[
                (
                    8,
                    "The caller receives an immutable reference to self.0.",
                    json!([[[8, 16, 20]], [[8, 21, 22]]]),
                ),
                (
                    15,
                    "The caller receives an immutable reference to self.n.",
                    json!([[[15, 13, 17]], [[15, 18, 19]]]),
                ),
            ][..],
        ),
        (
            "last_owner",
            &[
                (6, "s moves to the caller.", json!([[[6, 12, 13]]])),
                (12, "x is copied to the caller.", json!([[[12, 11, 12]]])),
                (
                    17,
                    "The String from String::new moves to the caller.",
                    json!([[[17, 11, 22]]]),
                ),
            ][..],
        ),
        (
            "earlier_return",
            &[(17, "s moves to the caller.", json!([[[17, 11, 12]]]))][..],
        ),
    ] {
        let page = draw(&format!("49/{case}"));
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let arrows = marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-to") == Some("caller"))
            .collect::<Vec<_>>();
        assert_eq!(arrows.len(), expected.len());
        for (n, (row, text, pieces)) in arrows.into_iter().zip(expected) {
            assert_eq!(
                n.attribute("data-rv-line")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap(),
                *row
            );
            assert_eq!(n.attribute("data-tooltip-text"), Some(*text));
            assert_eq!(&details(n)["pieces"], pieces);
        }
        if case == "last_owner" {
            let end = marks(&doc, "dot").find(|&n| at(n, "9", "waiting")).unwrap();
            assert!(end.has_attribute("data-rv-drop"));
            assert!(!marks(&doc, "line").any(|n| n.attribute("data-rv-line") == Some("12")));
        }
    }
}

#[test]
fn the_dashes_name_the_call_when_the_last_argument_comes_later() {
    for (case, slot, owner, method, receiver, start, col, finish, mutable) in [
        ("ready", "r", "y", "push_str", 7, 7, 6, 10, false),
        ("same_row", "old", "s", "push_str", 5, 5, 6, 5, false),
        ("same_row", "view", "s", "push_str", 10, 11, 9, 11, true),
        (
            "ready_values",
            "before",
            "values",
            "push",
            5,
            5,
            11,
            7,
            false,
        ),
        (
            "ready_values",
            "view",
            "s",
            "push_str()",
            12,
            12,
            6,
            15,
            true,
        ),
    ] {
        let page = draw(&format!("48/{case}"));
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let binding = if mutable {
            format!("{slot}’s old value")
        } else {
            slot.into()
        };
        let what = if start == finish {
            format!("{owner} was borrowed mutably")
        } else {
            format!("{method} borrowed {owner} mutably once its arguments were ready,")
        };
        let prefix = format!("{what} on L{finish}, so you can’t use {binding}.");
        let word = method.strip_suffix("()").unwrap_or(method);
        let token = json!([[start, col, col + word.len()]]);
        let line = finish.to_string();
        let dash = marks(&doc, "line").find(|&n| at(n, &line, slot)).unwrap();
        let cause = dash.attribute("data-tooltip-text").unwrap();
        assert!(cause.starts_with(&prefix), "{cause}");
        assert_eq!(
            details(dash)["pieces"].as_array().unwrap().last(),
            Some(&token)
        );
        if receiver != finish {
            let wait=format!("{method} reserves a mutable borrow of {owner}. The reservation still allows reads.");
            let release=format!("{method} borrows {owner} mutably for the call. That borrow ends when {method} returns.");
            for (row, caption) in [(receiver, wait), (finish, release)] {
                let date = row.to_string();
                assert!(
                    marks(&doc, "arrow")
                        .any(|a| a.attribute("data-rv-line") == Some(date.as_str())
                            && a.attribute("data-tooltip-text") == Some(caption.as_str())),
                    "{case} {caption}"
                );
            }
        }
    }
}

#[test]
fn a_call_has_one_distinct_label_on_all_its_signs_and_arrows() {
    fn check(case: &str, src: &str, names: &[(&str, usize, usize)]) {
        let page = draw(&format!("47/{case}"));
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for &(label, row, from) in names {
            let printed = label.strip_suffix("()").unwrap_or(label);
            let to = from + printed.len();
            assert_eq!(&src.lines().nth(row - 1).unwrap()[from..to], printed);
            let link = json!([[row, from, to]]);
            let sign = marks(&doc, "fn")
                .find(|&n| details(n)["pieces"][0] == link)
                .unwrap_or_else(|| panic!("{case} line {row} col {from}"));
            let id = sign.attribute("data-rv-var").unwrap();
            assert_eq!(sign.attribute("data-rv-label"), Some(label));
            for mark in doc.descendants().filter(|n| n.has_attribute("data-rv-id")) {
                for (end, attr) in [
                    ("data-rv-var", "data-rv-label"),
                    ("data-rv-to", "data-rv-to-label"),
                ] {
                    if mark.attribute(end) == Some(id) {
                        assert_eq!(mark.attribute(attr), Some(label));
                    }
                }
            }
        }
    }
    check(
        "same_number",
        include_str!("47/same_number.rs"),
        &[
            ("number()", 7, 17),
            ("take()", 8, 15),
            ("take()", 8, 20),
            ("crate::take", 12, 4),
            ("println!", 16, 4),
        ],
    );
    check(
        "same_owner",
        include_str!("47/same_owner.rs"),
        &[("make()", 7, 15), ("make()", 11, 20), ("r#type()", 15, 17)],
    );
    check(
        "same_getter",
        include_str!("47/same_getter.rs"),
        &[("name()", 10, 20), ("name()", 16, 9)],
    );
    check(
        "same_slice",
        include_str!("47/same_slice.rs"),
        &[
            ("as_str()", 4, 19),
            ("as_str()", 10, 19),
            ("as_str()", 17, 17),
        ],
    );
}

#[test]
fn sentences_distinguish_the_call_from_the_value_and_keep_the_same_source() {
    for (case,expected) in [
        ("same_number",&[
        ("arrow","number is copied into take()."),
        ("arrow","take is copied into crate::take."),
        ("arrow","println! borrows println immutably until it returns."),
        ][..]),
        ("same_owner",&[
        ("arrow","make() moves a String into make."),
        ("arrow","The result of make() moves into make (field 0 of Some)."),
        ("arrow","r#type() moves a String into r#type."),
        ][..]),
        ("same_getter",&[
        ("arrow","name is assigned the immutable reference that name() returns. By name()’s signature, using name keeps book borrowed."),
        ("line","copy holds the immutable reference returned by name()."),
        ("line","book moved on L12, so you can’t use copy. By name()’s signature, using copy would keep book borrowed."),
        ("fn","The immutable reference that name() returns isn’t used."),
        ][..]),
        ("same_slice",&[
        ("arrow","as_str is assigned an immutable reference into s."),
        ("arrow","as_str is assigned a slice of the String that s refers to."),
        ("arrow","as_str is assigned the immutable reference that as_str() returns."),
        ][..]),
    ] {
        let page=draw(&format!("47/{case}"));
        let doc=Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        for &(kind,sentence) in expected {
            assert!(marks(&doc,kind).any(|n|n.attribute("data-tooltip-text")==Some(sentence)), "{case} {sentence}");
        }
    }
}

#[test]
fn the_dashes_name_the_assignment_target_but_the_dot_dates_delivery() {
    for (example, binding, owner, row, delivered, mutable) in [
        ("split_assignment", "r", "s", 5, 6, true),
        ("split_assignment", "r", "n", 11, 12, false),
        ("split_inputs", "r", "y", 8, 9, false),
        ("split_inputs", "copy", "y", 8, 9, true),
    ] {
        let page = draw(&format!("46/{example}"));
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let at_delivery = delivered.to_string();
        let dot = marks(&doc, "dot")
            .find(|&n| at(n, &at_delivery, owner))
            .unwrap();
        assert_eq!(dot.has_attribute("data-rv-drop"), owner != "n");
        let suffix = if mutable { "’s old value" } else { "" };
        let intro =
            format!("{owner} was reassigned on L{row}, so you can’t use {binding}{suffix}.");
        let mut rows = vec![at_delivery];
        if example == "split_inputs" {
            rows.push("11".into());
        }
        for line_at in rows {
            let line = marks(&doc, "line")
                .find(|&n| at(n, &line_at, binding))
                .unwrap();
            let sentence = line.attribute("data-tooltip-text").unwrap();
            assert!(sentence.starts_with(&intro), "{sentence}");
            let data = details(line);
            assert_eq!(
                data["pieces"].as_array().unwrap().last(),
                Some(&json!([[row, 4, 5]]))
            );
        }
    }
}

#[test]
fn the_dashes_follow_the_first_conflict_of_a_required_input() {
    for (example, label, row, text, site) in [
        ("change_order", "r", "9", "y moved on L9", [9, 8, 9]),
        ("change_order", "r", "14", "y moved on L14", [14, 8, 9]),
        (
            "kept_slice",
            "copy",
            "11",
            "push_str borrowed y mutably once its arguments were ready, on L11",
            [8, 6, 14],
        ),
        (
            "second_view",
            "b",
            "10",
            "s was borrowed mutably on L10",
            [10, 15, 16],
        ),
        (
            "second_view",
            "copy",
            "13",
            "s was borrowed mutably on L13",
            [13, 6, 14],
        ),
        (
            "closed_pair",
            "r",
            "13",
            "y went out of scope on L13",
            [13, 4, 5],
        ),
    ] {
        let page = draw(&format!("45/{example}"));
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let line = marks(&doc, "line").find(|&n| at(n, row, label)).unwrap();
        assert!(line
            .attribute("data-tooltip-text")
            .unwrap()
            .starts_with(&format!("{text}, so you can’t use {label}.")));
        let data = details(line);
        assert_eq!(
            data["pieces"].as_array().unwrap().last(),
            Some(&json!([site]))
        );
    }
}

#[test]
fn a_heading_describes_the_binding_and_the_line_describes_the_reborrow() {
    let page = draw("43/waiting_method");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let heading = marks(&doc, "header").find(|&n| at(n, "9", "p")).unwrap();
    assert_eq!(
        heading.attribute("data-tooltip-text"),
        Some("p: &mut u8, which can be moved. p isn’t mut, so you can’t reassign it.")
    );
    let lines = marks(&doc, "line")
        .filter(|n| n.attribute("data-rv-label") == Some("p"))
        .map(|n| n.attribute("data-tooltip-text").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("You can read or write through p."));
    assert!(lines[1].contains("you can’t write through it or move it here."));
    assert_eq!(lines[0], lines[2]);
}

#[test]
fn the_page_separates_a_receiver_from_an_impl_and_an_unsupported_call() {
    let book = draw("43/book_methods");
    let card = draw("43/typed_methods");
    for (v, expected) in [
        (
            &book,
            json!([null, "MutableReceiver", "Receiver", "Outside"]),
        ),
        (
            &card,
            json!([null, "MutableReceiver", "MutableReceiver", "Impl"]),
        ),
    ] {
        let reasons: Vec<_> = v["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["notice"].clone())
            .collect();
        assert_eq!(json!(reasons), expected);
    }
    assert_eq!(book["notes"].as_array().unwrap().len(), 3);
    assert!(book["notes"][1]
        .as_str()
        .unwrap()
        .contains("takes `self` by mutable reference"));
    assert!(book["notes"][2]
        .as_str()
        .unwrap()
        .contains("shared receiver like `&self`"));
    assert_eq!(card["notes"].as_array().unwrap().len(), 2);
    assert!(card["notes"][0]
        .as_str()
        .unwrap()
        .contains("belongs to a trait implementation"));
    assert!(card["notes"][1]
        .as_str()
        .unwrap()
        .contains("each takes `self` by mutable reference"));
}

#[test]
fn a_temporary_is_linked_to_its_whole_argument_and_ends_at_the_semicolon() {
    for (case, borrow, drop) in [
        (
            "42/fresh_source",
            json!([[[5, 8, 38], [6, 12, 26]], [[4, 11, 19]]]),
            json!([[[7, 5, 6]]]),
        ),
        (
            "42/scoped_clone",
            json!([[[6, 19, 33]], [[6, 10, 18]]]),
            json!([[[7, 8, 9]]]),
        ),
    ] {
        let page = draw(case);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let name = Some("the temporary String");
        let made = marks(&doc, "arrow")
            .find(|a| a.attribute("data-rv-to-label") == name)
            .unwrap();
        assert_eq!(made.attribute("data-rv-event"), Some("move"));
        assert_eq!(made.attribute("data-rv-label"), Some("clone"));
        let used = marks(&doc, "arrow")
            .find(|a| a.attribute("data-rv-label") == name)
            .unwrap();
        assert_eq!(used.attribute("data-rv-event"), Some("borrow"));
        assert_eq!(used.attribute("data-rv-to-label"), Some("push_str"));
        assert_eq!(used.attribute("data-tooltip-text"),Some("push_str borrows the temporary String immutably as a string slice until it returns."));
        assert_eq!(details(used)["pieces"], borrow);
        let ends = marks(&doc, "dot")
            .filter(|a| {
                a.attribute("data-rv-label") == name && a.attribute("data-rv-drop") == Some("true")
            })
            .collect::<Vec<_>>();
        assert_eq!(ends.len(), 1);
        assert_eq!(details(ends[0])["pieces"], drop);
        assert_eq!(ends[0].attribute("data-rv-line"), Some("7"));
    }
}

#[test]
fn a_dashed_arrow_to_the_caller_names_and_underlines_the_projected_field() {
    for (case, name, spans) in [
        (
            "41/named_fields",
            "left",
            json!([[[9, 29, 33]], [[9, 34, 38]]]),
        ),
        (
            "41/named_fields",
            "right",
            json!([[[10, 30, 34]], [[10, 35, 40]]]),
        ),
        ("41/saved_field", "1", json!([[[7, 9, 13]], [[7, 14, 15]]])),
        (
            "41/spelled_field",
            "r#type",
            json!([[[10, 18, 22]], [[11, 13, 19]]]),
        ),
        ("41/field_bound", "n", json!([[[7, 9, 13]], [[7, 14, 15]]])),
    ] {
        let text = format!("The caller receives an immutable reference to self.{name}.");
        check_field_arrow(case, &text, spans);
    }
}

#[test]
fn the_caller_can_receive_a_slice_or_a_reference_to_the_string_itself() {
    for (case, text, pieces) in [
        (
            "50/book_name",
            "The caller receives a slice of the String in self.name.",
            json!([[[9, 30, 34]], [[9, 35, 39]]]),
        ),
        (
            "50/book_name",
            "The caller receives an immutable reference to self.author.",
            json!([[[10, 35, 39]], [[10, 40, 46]]]),
        ),
        (
            "50/title_slice",
            "The caller receives a slice of the String in self.1.",
            json!([[[8, 13, 17]], [[8, 18, 19]]]),
        ),
        (
            "50/saved_name",
            "The caller receives a slice of the String in self.name.",
            json!([[[9, 13, 17]], [[10, 17, 21]]]),
        ),
        (
            "50/choice_name",
            "The caller receives a slice of the String in self.name.",
            json!([[[7, 16, 20]], [[7, 21, 25]]]),
        ),
    ] {
        check_field_arrow(case, text, pieces);
    }
}

fn check_field_arrow(case: &str, text: &str, spans: Value) {
    let page = draw(case);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut arrows =
        marks(&doc, "arrow").filter(|a| a.attribute("data-tooltip-text") == Some(text));
    let arrow = arrows.next().unwrap();
    assert!(arrows.next().is_none());
    assert_eq!(arrow.attribute("data-rv-label"), Some("self"));
    assert_eq!(arrow.attribute("data-rv-event"), Some("borrow"));
    assert_eq!(arrow.attribute("data-rv-to-label"), Some("caller"));
    assert_eq!(
        arrow
            .attribute("data-rv-line")
            .unwrap()
            .parse::<u64>()
            .unwrap(),
        spans[0][0][0].as_u64().unwrap()
    );
    assert_eq!(details(arrow)["pieces"], spans);
    let path = arrow
        .children()
        .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
        .unwrap();
    assert_eq!(path.attribute("stroke-width"), Some("2"));
    assert_eq!(path.attribute("stroke-dasharray"), Some("5 3"));
    assert!(
        !marks(&doc, "arrow").any(|a| a.attribute("data-rv-event") == Some("end_borrow")
            && a.attribute("data-rv-to-label") == Some("self"))
    );
}

#[test]
fn underline_each_occurrence_of_an_argument_in_its_own_call() {
    let page = draw("40/operand_sites");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let pair = marks(&tl, "arrow")
        .find(|n| {
            n.attribute("data-tooltip-text")
                .unwrap()
                .starts_with("both is assigned")
        })
        .unwrap();
    assert_eq!(
        details(pair)["pieces"],
        json!([[[8, 15, 19]], [[8, 8, 12]], [[8, 20, 21]], [[8, 23, 24]]])
    );
    let links = marks(&tl, "fn")
        .filter(|n| n.attribute("data-rv-line") == Some("14"))
        .map(|n| details(n)["pieces"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        links,
        [
            json!([[[14, 4, 6]], [[14, 7, 10]]]),
            json!([[[14, 13, 15]], [[14, 16, 19]]])
        ]
    );
}

#[test]
fn every_named_holder_and_every_argument_has_its_own_link() {
    for (example, sentence, links) in [
        (
            "44/two_holders",
            "by p (from n) and q (from n).",
            json!([
                [[9, 14, 15]],
                [[10, 8, 9]],
                [[10, 14, 15]],
                [[11, 8, 9]],
                [[13, 8, 9]]
            ]),
        ),
        (
            "44/two_holders",
            "by q (from n).",
            json!([[[9, 14, 15]], [[11, 8, 9]], [[10, 14, 15]], [[13, 8, 9]]]),
        ),
        (
            "44/waiting_pair",
            "by look.",
            json!([[[9, 8, 9]], [[11, 4, 5]], [[11, 6, 10]], [[11, 11, 12]]]),
        ),
        (
            "44/waiting_pair",
            "by p and look.",
            json!([
                [[16, 9, 10]],
                [[17, 8, 9]],
                [[18, 4, 5]],
                [[18, 6, 10]],
                [[18, 11, 12]],
                [[21, 8, 9]]
            ]),
        ),
        (
            "44/two_views",
            "copy holds the immutable reference returned by as_str.",
            json!([[[6, 8, 12]], [[4, 18, 24]]]),
        ),
        (
            "44/holder_result",
            "s is borrowed immutably by pair.",
            json!([
                [[5, 12, 13]],
                [[8, 17, 18]],
                [[8, 12, 16]],
                [[8, 20, 21]],
                [[12, 4, 12]]
            ]),
        ),
    ] {
        let page = draw(example);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let mut lines = marks(&doc, "line")
            .filter(|n| n.attribute("data-tooltip-text").unwrap().contains(sentence))
            .peekable();
        assert!(lines.peek().is_some(), "{sentence}");
        for line in lines {
            assert_eq!(details(line)["pieces"], links, "{sentence}");
        }
    }
}

#[test]
fn the_end_of_a_loan_links_every_saved_argument_that_required_it() {
    let page = draw("40/several_routes");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let ends = marks(&tl, "arrow")
        .filter(|n| {
            n.attribute("data-tooltip-text")
                .unwrap()
                .contains("ends here")
        })
        .map(|n| details(n)["pieces"].clone())
        .collect::<Vec<_>>();
    assert_eq!(
        ends,
        [
            json!([[[10, 4, 8]], [[7, 13, 14]], [[10, 9, 10]]]),
            json!([[[10, 4, 8]], [[8, 13, 14]], [[10, 9, 10]], [[10, 12, 13]]])
        ]
    );
}

#[test]
fn an_unkept_result_has_a_column_and_an_onward_move_has_a_sign() {
    let page = draw("4/book");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&timeline, "temporary").count(), 1);
    assert!(
        marks(&timeline, "fn").any(|n| n.attribute("data-tooltip-text")
            == Some("s moves into keep. keep moves a String into take."))
    );
    let replacement = marks(&timeline, "dot").find(|&n| at(n, "14", "x")).unwrap();
    assert_eq!(replacement.attribute("data-rv-drop"), Some("true"));
    let items = details(replacement);
    assert_eq!(
        items["items"][0]["text"],
        "The String that x owned is dropped here."
    );
    assert_eq!(
        items["items"][1]["text"],
        "String::from moves a String into x."
    );
    assert!(marks(&timeline, "dot")
        .find(|&n| at(n, "13", "x"))
        .unwrap()
        .attribute("data-rv-drop")
        .is_none());
    let long = marks(&timeline, "connector")
        .find(|e| e.attribute("data-rv-label") == Some("x"))
        .unwrap();
    assert_eq!(long.attribute("data-rv-state"), Some("full_privilege"));
    assert!(!long.has_attribute("data-rv-details"));
}

#[test]
fn self_loops_get_distinct_heights_and_neighbors_get_separate_columns() {
    let page = draw("4/tracks");
    assert!(page.get("notes").is_none());
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let loops = marks(&timeline, "arrow")
        .filter(|n| n.attribute("data-rv-var") == n.attribute("data-rv-to"))
        .map(|n| {
            let shaft = n
                .children()
                .find(|c| c.attribute("class") == Some("shaft arrow-shaft"))
                .unwrap();
            let p = shaft
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>();
            assert_eq!(p.len(), 8);
            assert_eq!(p.iter().collect::<BTreeSet<_>>().len(), 8);
            p
        })
        .collect::<Vec<_>>();
    assert_eq!(loops.len(), 2);
    assert_ne!(loops[0], loops[1]);
    let headers = marks(&timeline, "header")
        .filter(|n| n.attribute("data-rv-line") == Some("9"))
        .map(|n| n.first_element_child().unwrap().attribute("x").unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(headers.len(), 2);
    assert_eq!(
        marks(&timeline, "arrow")
            .filter(|n| n.attribute("data-rv-line") == Some("6"))
            .count(),
        9
    );
}

#[test]
fn two_unit_writes_have_distinct_evidence_and_utf16_ranges_ignore_the_gutter() {
    let page = draw("4/tokens");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let items = marks(&timeline, "dot")
        .filter(|&n| at(n, "6", "u"))
        .map(|n| {
            let detail = details(n);
            assert_eq!(detail["items"].as_array().unwrap().len(), 1);
            detail["items"][0].clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["text"], items[1]["text"]);
    assert_ne!(items[0]["fact"], items[1]["fact"]);
    let neg = marks(&timeline, "arrow")
        .find(|&n| at(n, "11", "literal"))
        .unwrap();
    assert_eq!(details(neg)["pieces"], json!([[[11, 8, 11]]]));
    let transfer = marks(&timeline, "arrow")
        .find(|&n| at(n, "18", "r#type"))
        .unwrap();
    assert_eq!(
        details(transfer)["pieces"],
        json!([[[18, 26, 32]], [[18, 17, 23]]])
    );
    assert!(marks(&timeline, "header").any(|n| at(n, "15", "ordinary")));
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    assert!(code
        .descendants()
        .any(|n| n.is_text() && n.text() == Some("\"< & >\"")));
}

#[test]
fn omitted_rows_shift_dates_and_one_notice_groups_just_the_affected_names() {
    let page = draw("4/neighbors");
    assert_eq!(
        page["notes"],
        json!(["Not drawn, because too much happens on one line: `busy`."])
    );
    let code = page["code_panel"].as_str().unwrap();
    assert!(!code.contains("hidden"));
    assert!(code.contains("quiet") && code.contains("flow"));
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&timeline, "header").any(|n| n.attribute("data-rv-label") == Some("v")));
    assert!(marks(&timeline, "line").all(|n| n.attribute("data-rv-line-end") != Some("11")));
    assert!(marks(&timeline, "line")
        .any(|n| n.attribute("data-tooltip-text") == Some("s moved on L10, so you can’t use s.")));
}

#[test]
fn nested_results_stand_by_the_call_they_feed() {
    let page = draw("2/results");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["8", "12", "16"] {
        let sign = |name| {
            let mark = marks(&timeline, "fn").find(|&n| at(n, row, name)).unwrap();
            let text = mark.last_element_child().unwrap();
            let coord = |key: &str| text.attribute(key).unwrap().parse::<usize>().unwrap();
            (coord("x"), coord("y"))
        };
        let (x, y) = sign("id");
        assert_eq!(sign("String::from"), (x + 24, y));
    }
}

#[test]
fn a_qualified_path_is_visible_in_both_hovers() {
    let page = draw("3/paths");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (kind, caption) in [
        ("fn", "<Text>::from"),
        ("arrow", "The String from <Text>::from moves to the caller."),
    ] {
        let mark = marks(&timeline, kind)
            .find(|&n| at(n, "12", "<Text>::from"))
            .unwrap();
        assert_eq!(mark.attribute("data-tooltip-text"), Some(caption));
        assert_eq!(details(mark)["pieces"], json!([[[12, 4, 16]]]));
    }
}

#[test]
fn two_readings_of_one_module_have_separate_columns_and_shared_source_tokens() {
    use std::{fs, process::Command};
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='twice'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(root.join("src/lib.rs"), include_str!("5/modules.rs")).unwrap();
    fs::write(root.join("src/shared.rs"), include_str!("5/shared.rs")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-rv-plugin"))
        .current_dir(root)
        .env("CARGO_NET_OFFLINE", "true")
        .env("CARGO_TARGET_DIR", root.join("target"))
        .args(["rv-plugin", "--lesson", "page", "--file", "src/shared.rs"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let page: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(page.get("notes").is_none());
    assert_eq!(
        page["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["decision"] == "Author")
            .count(),
        4
    );
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let source = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    assert_eq!(
        timeline
            .descendants()
            .filter(|e| e.attribute("class") == Some("instance"))
            .map(|e| e.text().unwrap())
            .collect::<Vec<_>>(),
        ["a::m::relay", "b::m::relay"]
    );
    let xs = marks(&timeline, "header")
        .map(|h| {
            h.first_element_child()
                .unwrap()
                .attribute("x")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(xs.len(), 6);
    assert!(xs.windows(2).all(|p| p[0] < p[1]));
    let mut calls = BTreeSet::new();
    for el in marks(&timeline, "fn") {
        calls.insert(el.attribute("data-hash").unwrap());
    }
    assert_eq!(calls.len(), 2);
    let mut seen = 0;
    for el in source.descendants() {
        match el.attribute("class") {
            Some("fn") => {
                assert_eq!(
                    el.attribute("hash")
                        .unwrap()
                        .split_whitespace()
                        .collect::<BTreeSet<_>>(),
                    calls
                );
                seen += 1;
            }
            Some("var") => assert_eq!(
                el.attribute("data-hash")
                    .unwrap()
                    .split_whitespace()
                    .count(),
                2
            ),
            _ => {}
        }
    }
    assert_eq!(seen, 2);
    assert_eq!(
        marks(&timeline, "dot")
            .filter(|n| n.has_attribute("data-rv-destruction"))
            .count(),
        1
    );
    assert!(!page["code_panel"].as_str().unwrap().contains("hidden"));
}

#[test]
fn functions_in_const_arguments_are_checked_separately_from_their_owners() {
    let page = draw("5/nested");
    let entries = page["inventory"].as_array().unwrap();
    assert_eq!(
        entries
            .iter()
            .map(|r| r["decision"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["Outside", "Inside", "Outside", "Inside"]
    );
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let xs = marks(&timeline, "header")
        .map(|n| {
            n.first_element_child()
                .unwrap()
                .attribute("x")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(xs.len(), 2);
    assert_eq!(xs[0], xs[1]);
    assert!(marks(&timeline, "header").any(|n| at(n, "6", "x")));
    assert!(marks(&timeline, "header").any(|n| at(n, "16", "y")));
}

#[test]
fn all_review_files_have_both_panels_and_a_complete_inventory() {
    for file in [
        "1/admit",
        "1/room",
        "1/authors",
        "1/boundary",
        "2/gaps",
        "2/pending",
        "2/results",
        "2/dates",
        "3/replace",
        "3/unit",
        "3/paths",
        "3/copies",
    ] {
        let page = draw(file);
        let entries = page["inventory"].as_array().unwrap();
        let rows = super::trace("membership", file);
        assert_eq!(entries.len(), rows.len());
        for (e, r) in entries.iter().zip(rows) {
            for key in ["name", "owner", "heading", "decision"] {
                assert_eq!(e[key], r[key]);
            }
        }
    }
}

#[test]
fn following_an_arrow_chain_follows_one_value() {
    let page = draw("4/order");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let heights = |line: &str, name: &str| {
        marks(&tl, "dot")
            .filter(|&n| at(n, line, name))
            .map(|n| {
                n.first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
                    .parse::<i32>()
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    for (line, name) in [
        ("4", "b"),
        ("8", "b"),
        ("14", "b"),
        ("15", "b"),
        ("26", "x"),
    ] {
        let ys = heights(line, name);
        assert_eq!(ys.len(), 2, "{name} on {line}");
        assert!(ys[0] < ys[1]);
    }
    // Old b reaches c before a takes its place. New b is a's
    // value, so there is a single readable path a -> b -> c.
    assert_eq!(heights("8", "c"), [heights("8", "b")[0]]);
    assert_eq!(heights("8", "a"), [heights("8", "b")[1]]);
    let chain = heights("11", "b");
    assert_eq!(chain.len(), 1);
    assert_eq!(chain, heights("11", "a"));
    assert_eq!(chain, heights("11", "c"));
    assert_eq!(heights("15", "d"), [heights("15", "b")[1]]);
    for (line, name) in [("4", "b"), ("26", "x")] {
        let key = marks(&tl, "dot")
            .find(|&n| at(n, line, name))
            .unwrap()
            .attribute("data-rv-var");
        let ys = heights(line, name);
        assert!(
            marks(&tl, "connector").any(|n| {
                let segment = n.first_element_child().unwrap();
                let path = segment.attribute("points").unwrap();
                let ends: Vec<i32> = path
                    .split_whitespace()
                    .map(|p| p.split_once(',').unwrap().1.parse().unwrap())
                    .collect();
                n.attribute("data-rv-var") == key
                    && n.attribute("data-rv-state") == Some("full_privilege_uninit")
                    && ends == ys
            }),
            "missing moved interval for {name} on {line}"
        );
    }
}

#[test]
fn a_tail_call_returning_unit_shows_only_the_argument_transfer() {
    let page = draw("4/order");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let on_tail = |n: &Node<'_, '_>| n.attribute("data-rv-line") == Some("21");
    let arrows: Vec<_> = marks(&tl, "arrow").filter(on_tail).collect();
    assert_eq!(arrows.len(), 1);
    assert_eq!(
        arrows[0].attribute("data-tooltip-text"),
        Some("s moves into take.")
    );
    assert_eq!(marks(&tl, "fn").filter(on_tail).count(), 1);
    let unused = marks(&tl, "dot").find(|&n| at(n, "20", "n")).unwrap();
    assert_eq!(
        unused.attribute("data-tooltip-text"),
        Some("n is copied, but the copy isn’t used.")
    );
}

#[test]
fn forwarding_does_not_step_over_an_assignment() {
    let page = draw("5/forward");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let result = |row, text| {
        let n = marks(&tl, "fn")
            .find(|n| {
                n.attribute("data-rv-line") == Some(row)
                    && n.attribute("data-tooltip-text") == Some(text)
            })
            .unwrap();
        n.last_element_child()
            .unwrap()
            .attribute("y")
            .unwrap()
            .parse::<i32>()
            .unwrap()
            - 6
    };
    let dot = |row, text| {
        marks(&tl, "dot")
            .find(|&n| at(n, row, "s") && n.attribute("data-tooltip-text").unwrap().contains(text))
            .unwrap()
            .first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<i32>()
            .unwrap()
    };
    let after = result("7", "keep moves a String into keep.");
    let receipt = dot("7", "String::from moves a String into s.");
    assert!(dot("7", "s moves into keep.") < receipt && receipt <= after);
    let before = result("12", "String::from moves a String into keep.");
    let read = dot("12", "s moves into s.");
    assert!(before <= read && read < dot("12", "keep moves a String into s."));
}

#[test]
fn names_are_isolated_and_negative_returns_include_the_number() {
    let page = draw("5/names");
    assert!(page.get("notes").is_none());
    let code = page["code_panel"].as_str().unwrap();
    assert!(code.contains("text.code > tspan { unicode-bidi:isolate; }"));
    let src = Document::parse(code).unwrap();
    let vars: Vec<_> = src
        .descendants()
        .filter(|n| n.attribute("class") == Some("var"))
        .filter_map(|n| n.text())
        .take(6)
        .collect();
    assert_eq!(vars, ["א", "ב", "א", "גד", "הו", "גד"]);
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let x: Vec<_> = marks(&tl, "header")
        .filter(|n| n.attribute("data-rv-line") == Some("5"))
        .map(|n| {
            n.first_element_child()
                .unwrap()
                .attribute("x")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        })
        .collect();
    assert_eq!(x.len(), 2);
    assert!(x[1] - x[0] >= 8 * 16 + 8);
    let literal = |row| {
        details(
            marks(&tl, "arrow")
                .find(|&n| at(n, row, "literal"))
                .unwrap(),
        )
    };
    assert_eq!(literal("7")["pieces"], json!([[[7, 22, 24]]]));
    let parts = literal("9");
    let span = parts["pieces"][0].as_array().unwrap();
    assert_eq!(span[0][1], 4);
    assert_eq!(span.last().unwrap()[0], 10);
    assert_eq!(span.last().unwrap()[1], 4);
    assert!(span.last().unwrap()[2].as_u64().unwrap() >= 7);
    let raw = marks(&tl, "arrow").find(|&n| at(n, "13", "אב")).unwrap();
    assert_eq!(
        details(raw)["pieces"],
        json!([[[13, 31, 35]], [[13, 24, 28]]])
    );
}

#[test]
fn a_literal_dot_stays_clear_and_two_drops_stay_distinct() {
    let page = draw("5/space");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let dots = |row, name| {
        marks(&tl, "dot")
            .filter(|&n| at(n, row, name))
            .map(|n| {
                let y = n
                    .first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                (
                    y,
                    n.attribute("data-rv-destruction"),
                    n.attribute("data-tooltip-text").unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let a = dots("4", "a");
    let b = dots("4", "b");
    let c = dots("4", "c");
    assert_eq!((a.len(), b.len(), c.len()), (1, 1, 1));
    assert_eq!(a[0].0, c[0].0);
    assert_eq!(b[0].2, "b is assigned an i32.");
    assert!(b[0].0 < a[0].0, "b would be on the shaft from a to c");

    let x = dots("8", "x");
    assert_eq!(x.len(), 2);
    assert!(x[0].0 < x[1].0);
    assert!(x.iter().all(|(_, d, _)| d.is_some()) && x[0].1 != x[1].1);
    assert_eq!(
        x[0].2,
        "The String that x owned is dropped here. String::from moves a String into x."
    );
    assert_eq!(
        x[1].2,
        "x goes out of scope. The String it owns is dropped here."
    );
}

#[test]
fn a_silent_call_still_separates_an_input_from_the_forwarded_result() {
    let page = draw("5/forward");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    // take(with(s, num(1))) reads s (1), calls num (2), then with (3).
    let signs: Vec<_> = marks(&tl, "fn").filter(|&n| at(n, "21", "with")).collect();
    assert_eq!(signs.len(), 2);
    assert_ne!(
        signs[0].attribute("data-rv-id"),
        signs[1].attribute("data-rv-id")
    );
    let arrow = marks(&tl, "arrow").find(|&n| at(n, "21", "s")).unwrap();
    for (mark, text, fact) in [
        (arrow, "s moves into with.", json!({"Event":1})),
        (signs[0], "with", json!({"Function":3})),
        (
            signs[1],
            "with moves a String into take.",
            json!({"Event":3}),
        ),
    ] {
        assert_eq!(mark.attribute("data-tooltip-text"), Some(text));
        assert_eq!(details(mark)["items"][0]["fact"], fact);
    }
}

#[test]
fn heads_shafts_and_drop_notches_have_visible_paint_in_every_theme() {
    let page = draw("5/receipts");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let css = tl
        .descendants()
        .find(|n| n.has_tag_name("style"))
        .unwrap()
        .text()
        .unwrap();

    // Follow the classes in the delivered drawing to their paint rules.
    for (tag, class, rule) in [
        (
            "polyline",
            "shaft arrow-shaft",
            ".shaft { stroke:var(--rv-arrow); fill:none; stroke-linejoin:round; }",
        ),
        (
            "polygon",
            "arrow-head",
            ".arrow-head { fill:var(--rv-arrow); }",
        ),
        ("polygon", "notch", ".notch { fill:var(--rv-drop-notch); }"),
    ] {
        assert!(tl
            .descendants()
            .any(|n| n.has_tag_name(tag) && n.attribute("class") == Some(class)));
        assert!(css.contains(&format!("[data-rv-panel] {rule}")), "{rule}");
    }
    for dot in marks(&tl, "dot").filter(|n| n.has_attribute("data-rv-drop")) {
        let circle = dot.first_element_child().unwrap();
        assert_eq!(circle.attribute("fill"), Some("var(--ink)"));
        assert_eq!(
            circle.next_sibling_element().unwrap().attribute("class"),
            Some("notch")
        );
    }

    for (theme, background, arrow, notch) in [
        ("light", "#f1f1f1", "#808080", "#ffffff"),
        ("rust", "#f6f7f6", "#767676", "#ffffff"),
        ("coal", "#1d1f21", "#8e9399", "#1d1f21"),
        ("navy", "#191f26", "#8e9399", "#191f26"),
        ("ayu", "#191f26", "#8e959e", "#191f26"),
    ] {
        let selector = format!("[data-rv-theme=\"{theme}\"] {{");
        let block = css
            .split_once(&selector)
            .unwrap()
            .1
            .split_once('}')
            .unwrap()
            .0;
        let paint = |name: &str| {
            let key = format!("--rv-{name}: ");
            block.split_once(&key).unwrap().1.split_once(';').unwrap().0
        };
        assert_eq!(paint("bg"), background, "{theme}");
        assert_eq!(paint("arrow"), arrow, "{theme}");
        assert_eq!(paint("drop-notch"), notch, "{theme}");
        assert_ne!(arrow, background);
        for i in 1..=12 {
            assert_ne!(paint(&format!("c{i}")), notch, "{theme} column {i}");
        }
    }
}

#[test]
fn every_scalar_keeps_its_resolved_type_and_copy_mode() {
    let page = draw("7/numbers");
    assert!(page.get("notes").is_none());
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (name, noun) in [
        ("a", "an i8"),
        ("b", "an i16"),
        ("c", "an i32"),
        ("d", "an i64"),
        ("e", "an i128"),
        ("f", "an isize"),
        ("g", "a u8"),
        ("h", "a u16"),
        ("i", "a u32"),
        ("j", "a u64"),
        ("k", "a u128"),
        ("l", "a usize"),
        ("x", "an f32"),
    ] {
        let expected = format!("The caller copies {noun} into {name}.");
        assert!(
            marks(&tl, "arrow").any(|n| n.attribute("data-tooltip-text") == Some(&expected)),
            "{expected}"
        );
    }
    for text in [
        "e is copied into saved.",
        "j is copied into saved.",
        "x is copied into y.",
        "An i8 is returned to the caller.",
        "l is copied to the caller.",
        "An f64 is returned to the caller.",
    ] {
        assert!(
            marks(&tl, "arrow").any(|n| n.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
    assert!(!marks(&tl, "dot").any(|n| n.has_attribute("data-rv-drop")));
}

#[test]
fn an_inferred_integer_a_byte_and_a_character_have_distinct_evidence() {
    let page = draw("7/inference");
    assert!(page.get("notes").is_none());
    let code = page["timeline_panel"].as_str().unwrap();
    for text in [
        "The caller copies a u64 into n.",
        "start is assigned a u8.",
        "start is copied into target.",
        "target is copied to the caller.",
        "The caller copies a char into c.",
        "byte is assigned a u8.",
        "mark is assigned a char.",
        "c is copied into mark.",
    ] {
        assert!(code.contains(text), "{text}");
    }
    let checked = super::trace("checked", "7/inference");
    assert_eq!(checked[1]["written"]["Ok"]["bindings"][0]["ty"], "U8");
    assert_eq!(checked[1]["lowered"]["Ok"]["roots"]["start"]["ty"], "U8");
    assert!(checked.iter().all(|r| r["proof"]["Ok"].is_object()));
}

#[test]
fn hidden_lines_link_both_declarations_and_the_outer_permission_returns() {
    let p = draw("8/names");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |row, name| marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
    for (row, label, text, link, state) in [
        (
            "6",
            "x₁",
            "x₁ still has its value, but here x means x₂.",
            6,
            "hidden",
        ),
        (
            "9",
            "x₁",
            "x₁ still has its value, but here x means x₃.",
            9,
            "hidden",
        ),
        (
            "8",
            "missing₁",
            "missing₁ has no value, and here missing means missing₂.",
            8,
            "full_privilege_uninit",
        ),
        (
            "7",
            "y₁",
            "y₁ moved on L6, and here y means y₂.",
            7,
            "full_privilege_uninit",
        ),
        (
            "17",
            "x₁",
            "x₁ moved on L17, and here x means x₃.",
            17,
            "full_privilege_uninit",
        ),
        (
            "29",
            "r#type₁",
            "r#type₁ moved on L27, and here r#type means r#type₂.",
            29,
            "full_privilege_uninit",
        ),
    ] {
        let mark = line(row, label);
        assert_eq!(mark.attribute("data-tooltip-text"), Some(text));
        assert_eq!(mark.attribute("data-rv-state"), Some(state));
        assert_eq!(details(mark)["items"][0]["pieces"], json!([1, 2]));
        assert_eq!(details(mark)["pieces"][1][0][0], link);
    }
    assert_eq!(
        line("10", "x₁").attribute("data-rv-state"),
        Some("full_privilege")
    );
    assert_eq!(
        line("30", "r#type₁").attribute("data-tooltip-text"),
        Some("r#type₁ moved on L27, so you can’t use r#type₁ until you assign it a new value.")
    );
    assert_eq!(
        line("6", "x₁")
            .last_element_child()
            .unwrap()
            .attribute("stroke-linecap"),
        Some("round")
    );
}

#[test]
fn a_close_without_a_drop_still_separates_two_signs() {
    let p = draw("8/operands");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, count) in [("35", 3), ("39", 2)] {
        let signs = marks(&doc, "fn")
            .filter(|&n| at(n, line, "pass"))
            .collect::<Vec<_>>();
        assert_eq!(signs.len(), count);
        assert!(signs
            .iter()
            .all(|&n| details(n)["items"].as_array().unwrap().len() == 1));
    }
}

#[test]
fn every_scope_closes_at_its_own_brace() {
    let p = draw("8/tails");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (label, row, start) in [
        ("c", 9, 8),
        ("b", 10, 4),
        ("d", 14, 4),
        ("c", 22, 8),
        ("b", 31, 0),
    ] {
        let dot = marks(&doc, "dot")
            .find(|&n| at(n, &row.to_string(), label))
            .unwrap();
        assert_eq!(details(dot)["pieces"], json!([[[row, start, start + 1]]]));
        assert_eq!(dot.has_attribute("data-rv-drop"), row < 15);
    }
}

#[test]
fn a_calculation_omits_just_the_reads_that_feed_it() {
    let p = draw("9/contributions");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let has = |kind, row, name, text| {
        marks(&doc, kind)
            .any(|n| at(n, row, name) && n.attribute("data-tooltip-text") == Some(text))
    };
    assert!(has("arrow", "7", "s", "s moves into size."));
    assert!(has("dot", "8", "y", "y is assigned an i32."));
    assert!(has("arrow", "9", "y", "y is copied into choose."));
    assert!(!marks(&doc, "dot")
        .any(|n| at(n, "8", "x") || at(n, "9", "x") || n.attribute("data-rv-line") == Some("22")));
    assert!(has("dot", "17", "z", "z is assigned an i32."));
    assert!(has("dot", "30", "x", "x is assigned an i32."));
    assert!(!marks(&doc, "dot").any(|n| at(n, "29", "x")));
    assert!(has(
        "dot",
        "23",
        "a",
        "a is copied, but the copy isn’t used."
    ));
    let q = draw("9/assignments");
    let doc = Document::parse(q["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["7", "9", "10", "11", "12", "13"] {
        let ds = marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .collect::<Vec<_>>();
        assert_eq!(ds.len(), 1);
        assert_eq!(
            ds[0].attribute("data-tooltip-text"),
            Some("x is assigned an i16.")
        );
        assert_eq!(details(ds[0])["pieces"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn a_calculated_return_links_its_expression_and_keeps_its_result_type() {
    let p = draw("9/arithmetic");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let arrow = marks(&doc, "arrow")
        .find(|n| n.attribute("data-rv-line") == Some("21"))
        .unwrap();
    assert_eq!(
        arrow.attribute("data-tooltip-text"),
        Some("An i32 is returned to the caller.")
    );
    let d = details(arrow);
    assert_eq!(d["pieces"], json!([[[20, 11, 21], [21, 8, 10]]]));
    let q = draw("9/comparisons");
    let doc = Document::parse(q["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "arrow")
        .any(|n| n.attribute("data-tooltip-text") == Some("A bool is returned to the caller.")));
    assert!(!marks(&doc, "dot").any(|n| at(n, "13", "x") || at(n, "14", "y")));
}

#[test]
fn release_follows_the_copy_or_inner_destruction_and_never_transfers_a_value() {
    let page = draw("10/expiry");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let issue = marks(&doc, "arrow").find(|&n| at(n, "6", "x")).unwrap();
    assert_eq!(issue.attribute("data-rv-event"), Some("borrow"));
    assert_eq!(
        issue.attribute("data-tooltip-text"),
        Some("r borrows x immutably.")
    );
    let end = marks(&doc, "arrow").find(|&n| at(n, "7", "r")).unwrap();
    assert_eq!(end.attribute("data-rv-event"), Some("end_borrow"));
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("r isn’t used after L7, so this immutable borrow of x ends here.")
    );
    assert_eq!(end.attribute("data-rv-to"), issue.attribute("data-rv-var"));
    assert_eq!(end.attribute("data-rv-var"), issue.attribute("data-rv-to"));
    assert_eq!(details(end)["items"][0]["fact"], json!({"Release":0}));
    let height = |n: Node<'_, '_>| {
        n.first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let drop = marks(&doc, "dot").find(|&n| at(n, "7", "y")).unwrap();
    let released = marks(&doc, "dot").find(|&n| at(n, "7", "r")).unwrap();
    assert!(height(drop) < height(released));
    assert!(drop.has_attribute("data-rv-drop") && !released.has_attribute("data-rv-drop"));
    for (row, what) in [
        ("8", "x moved on L8"),
        ("14", "x was reassigned on L14"),
        ("23", "n went out of scope on L23"),
        ("29", "x moved on L28"),
    ] {
        let stale = marks(&doc, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            stale.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        assert_eq!(
            details(stale)["items"][0]["text"],
            format!("{what}, so you can’t use r.")
        );
        assert_eq!(details(stale)["pieces"].as_array().unwrap().len(), 4);
    }
}

#[test]
fn hidden_values_keep_their_own_loan_and_cause_of_loss() {
    let p = draw("10/hidden");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name, state, sentence) in [
        (
            "7",
            "x₁",
            "hidden",
            "x₁ still has its value, but here x means x₂. x₁ is borrowed immutably by r₁.",
        ),
        (
            "12",
            "r₁",
            "full_privilege_uninit",
            "x₁ moved on L12, so you can’t use r₁, and here r means r₃.",
        ),
        (
            "13",
            "r₁",
            "full_privilege_uninit",
            "x₁ moved on L12, so you can’t use r₁.",
        ),
    ] {
        let line = marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
        assert_eq!(line.attribute("data-rv-state"), Some(state));
        assert_eq!(line.attribute("data-tooltip-text"), Some(sentence));
    }
}

#[test]
fn a_copy_kept_by_a_call_gets_an_arrow_back_but_an_address_has_one_arrow() {
    let page = draw("11/arguments");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let end = "see has returned, so this immutable borrow of x ends here.";
    for row in ["9", "19"] {
        let ret = marks(&doc, "arrow").find(|&n| at(n, row, "see")).unwrap();
        assert_eq!(ret.attribute("data-tooltip-text"), Some(end));
        assert_eq!(ret.attribute("data-rv-to-label"), Some("x"));
        assert_eq!(ret.attribute("data-rv-event"), Some("end_borrow"));
        assert_eq!(details(ret)["pieces"].as_array().unwrap().len(), 3);
    }
    let start = marks(&doc, "arrow").find(|&n| at(n, "24", "x")).unwrap();
    assert_eq!(
        start.attribute("data-tooltip-text"),
        Some("see borrows x immutably until it returns.")
    );
    assert_eq!(start.attribute("data-rv-event"), Some("borrow"));
    assert!(!marks(&doc, "arrow").any(|n| at(n, "26", "see")));
    assert!(marks(&doc, "dot")
        .any(|n| at(n, "26", "x") && n.attribute("data-tooltip-text") == Some(end)));
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let shared = marks(&doc, "line").find(|&n| at(n, "8", "x")).unwrap();
    assert_eq!(shared.attribute("data-tooltip-text"),Some("x is borrowed immutably by pair. This borrow ends on L10. While it’s borrowed, you can only read x or borrow it immutably."));
    // Both occurrences of r and the path of the one waiting call.
    assert_eq!(
        details(shared)["pieces"],
        json!([[[6, 16, 17]], [[8, 9, 10]], [[8, 4, 8]], [[8, 12, 13]]])
    );
    let both = marks(&doc, "line").find(|&n| at(n, "18", "x")).unwrap();
    assert_eq!(both.attribute("data-tooltip-text"),Some("x is borrowed immutably by r and pair. The last of these borrows ends on L23. While it’s borrowed, you can only read x or borrow it immutably."));
}

#[test]
fn cloning_for_replacement_ends_the_borrow_before_the_old_string_drops() {
    let page = draw("11/methods");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "15", "s"))
        .map(|n| {
            let y = n
                .first_element_child()
                .unwrap()
                .attribute("cy")
                .unwrap()
                .parse::<usize>()
                .unwrap();
            (
                y,
                n.attribute("data-tooltip-text").unwrap(),
                n.has_attribute("data-rv-drop"),
            )
        })
        .collect::<Vec<_>>();
    dots.sort_unstable();
    assert_eq!(dots.len(), 2);
    assert!(dots[0].0 < dots[1].0);
    assert_eq!(dots[0].1, "clone borrows s immutably until it returns.");
    assert!(!dots[0].2 && dots[1].2);
    assert!(dots[1].1.ends_with("clone moves a String into s."));
    let borrow = marks(&doc, "arrow").find(|&n| at(n, "15", "s")).unwrap();
    assert_eq!(details(borrow)["items"][0]["fact"], json!({"Direct":[5,1]}));
}

#[test]
fn a_joint_mark_never_crosses_a_move() {
    let page = draw("11/returns");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let short = marks(&doc, "dot")
        .filter(|&n| at(n, "9", "x"))
        .collect::<Vec<_>>();
    assert_eq!(short.len(), 1);
    assert_eq!(
        details(short[0])["items"][0]["fact"],
        json!({"Direct":[1,0]})
    );

    let y = |who, text| {
        marks(&doc, "dot")
            .find(|&n| at(n, "32", who) && n.attribute("data-tooltip-text") == Some(text))
            .unwrap()
            .first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let start = y("x", "pass borrows x immutably until it returns.");
    let moved = y("y", "y moves into pass.");
    let end = y(
        "x",
        "pass has returned, so this immutable borrow of x ends here.",
    );
    let result = marks(&doc, "fn")
        .find(|n| {
            n.attribute("data-tooltip-text") == Some("pass moves a String into take.")
                && n.attribute("data-rv-line") == Some("32")
        })
        .unwrap()
        .last_element_child()
        .unwrap()
        .attribute("y")
        .unwrap()
        .parse::<usize>()
        .unwrap()
        - 6;
    assert!(start <= moved && moved < end && end < result);
}

fn center(dot: Node<'_, '_>) -> usize {
    dot.first_element_child()
        .unwrap()
        .attribute("cy")
        .unwrap()
        .parse()
        .unwrap()
}

fn read_only_between(doc: &Document<'_>, name: &str, from: usize, to: usize) {
    assert!(from < to);
    assert!(marks(doc, "connector").any(|c| {
        c.attribute("data-rv-label") == Some(name)
            && c.attribute("data-rv-state") == Some("partial_privilege")
            && c.first_element_child()
                .unwrap()
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .map(|p| p.split_once(',').unwrap().1.parse::<usize>().unwrap())
                .eq([from, to])
    }));
}

#[test]
fn two_addresses_share_a_return_but_keep_both_issues() {
    let pair = draw("11/holders");
    let doc = Document::parse(pair["timeline_panel"].as_str().unwrap()).unwrap();
    let dots = marks(&doc, "dot")
        .filter(|&n| at(n, "29", "x"))
        .collect::<Vec<_>>();
    assert_eq!(dots.len(), 2);
    assert_eq!(
        details(dots[0])["items"][0]["fact"],
        json!({"Direct":[1,0]})
    );
    assert_eq!(
        details(dots[1])["items"][0]["fact"],
        json!({"Direct":[2,1]})
    );
    read_only_between(&doc, "x", center(dots[0]), center(dots[1]));
    let next = marks(&doc, "line").find(|&n| at(n, "29", "x")).unwrap();
    assert_eq!(next.attribute("data-rv-state"), Some("full_privilege"));
}

#[test]
fn a_copy_can_date_the_return_but_a_silent_result_cannot() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("siblings.rs");
    std::fs::write(
        &file,
        r#"fn choose(a: &i32, b: i32, c: i32) -> i32 { c }
fn id(b: i32) -> i32 { b }
fn copies(mut x: i32, y: i32) {
    x = choose(&x, y, y);
    x = choose(&x, x, y);
    x = choose(&x, y, id(2));
    x = choose(&x, y, 1 + 2);
}"#,
    )
    .unwrap();
    let page = output("page", "siblings", &file);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["4", "5"] {
        let x = marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .collect::<Vec<_>>();
        let y = marks(&doc, "dot")
            .filter(|&n| at(n, row, "y"))
            .collect::<Vec<_>>();
        assert_eq!(x.len() + y.len(), 4);
        assert!(details(x[0])["items"][0]["fact"]["Direct"].is_array());
        let last_input = center(*y.last().unwrap());
        read_only_between(&doc, "x", center(x[0]), last_input);
        assert!(last_input < center(*x.last().unwrap()));
    }
    for row in ["6", "7"] {
        let x = marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .collect::<Vec<_>>();
        assert_eq!(x.len(), 3);
        assert!(details(x[0])["items"][0]["fact"]["Event"].is_number());
        assert!(details(x[1])["items"][0]["fact"]["Release"].is_number());
        assert!(center(x[1]) < center(x[2]));
    }
}

#[test]
fn an_end_does_not_promise_access_after_its_row() {
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, holder, last) in [("40", "r", 41), ("41", "q", 42)] {
        let line = marks(&doc, "line").find(|&n| at(n, row, "x")).unwrap();
        assert_eq!(line.attribute("data-rv-state"), Some("partial_privilege"));
        assert_eq!(details(line)["items"][0]["text"], format!("x is borrowed immutably by {holder}. This borrow ends on L{last}. While it’s borrowed, you can only read x or borrow it immutably."));
    }
    let line = marks(&doc, "line").find(|&n| at(n, "42", "x")).unwrap();
    assert_eq!(line.attribute("data-rv-state"), Some("full_privilege"));
}

#[test]
fn an_end_names_just_its_own_borrow_and_never_hides_a_block() {
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let on = |row: &str| {
        marks(&doc, "dot")
            .filter(|&n| at(n, row, "x"))
            .map(|n| {
                let y = n
                    .first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                (
                    y,
                    n.attribute("data-tooltip-text").unwrap(),
                    details(n)["items"][0]["fact"].clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut empty = on("49");
    empty.sort_by_key(|d| d.0);
    assert_eq!(empty.len(), 2);
    assert!(empty[0].0 < empty[1].0);
    assert!(empty[0].2["Event"].is_number());
    assert!(empty[1].2["Release"].is_number());
    assert_eq!(
        empty[1].1,
        "h has returned, so this immutable borrow of x ends here."
    );
    assert!(on("47")
        .iter()
        .any(|(_, text, record)| record["Direct"].is_array()
            && *text
                == "h borrows x immutably until it returns. After that, x is still borrowed."));
    assert_eq!(
        on("52")[0].1,
        "r isn’t used after L52, so this immutable borrow of x ends here, but x is still borrowed."
    );
    assert!(on("53").iter().any(|(_, text, _)| *text
        == "h has returned, so this immutable borrow of x ends here, but x is still borrowed."));
    assert!(on("29")
        .iter()
        .all(|(_, text, _)| !text.contains("still borrowed")));
}

#[test]
fn captures_are_ranges_in_literals_and_explicit_arguments_are_names() {
    let page = draw("12/templates");
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrow = |line, word| {
        details(
            marks(&doc, "arrow")
                .find(|n| {
                    n.attribute("data-rv-line") == Some(line)
                        && n.attribute("data-tooltip-text") == Some(word)
                })
                .unwrap(),
        )
    };
    let x = arrow("4", "println! borrows x immutably until it returns.");
    let y = arrow("4", "println! borrows y immutably until it returns.");
    assert_eq!(x["pieces"], json!([[[4, 15, 16]], [[4, 4, 12]]]));
    assert_eq!(y["pieces"], json!([[[4, 33, 34]], [[4, 4, 12]]]));
    assert_eq!(y["items"][0]["fact"], json!({"Direct":[2,0]}));
    assert_eq!(x["items"][0]["fact"], json!({"Direct":[3,1]}));
    let dots = marks(&doc, "dot")
        .filter(|n| n.attribute("data-rv-line") == Some("4"))
        .map(center)
        .collect::<Vec<_>>();
    assert_eq!(dots.len(), 2);
    assert_eq!(dots[0], dots[1]);
    let cafe = arrow("15", "println! borrows café immutably until it returns.");
    assert_eq!(cafe["pieces"], json!([[[15, 19, 23]], [[15, 4, 12]]]));
    let template = code
        .descendants()
        .find(|el| {
            el.attribute("class") == Some("string")
                && el.text().is_some_and(|t| t.contains("{café:?}"))
        })
        .unwrap();
    assert!(template.attribute("data-hash").is_none());
    assert!(template.children().all(|child| child.is_text()));
}

#[test]
fn one_release_arrow_links_both_captures_and_the_original_borrow() {
    let page = draw("12/borrowed");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let word = "println! has returned, so this immutable borrow of x ends here.";
    let end = marks(&doc, "arrow")
        .find(|n| n.attribute("data-tooltip-text") == Some(word))
        .unwrap();
    assert_eq!(
        details(end)["pieces"],
        json!([[[6, 4, 12]], [[4, 13, 14]], [[6, 15, 16]], [[6, 19, 20]]])
    );
    assert_eq!(
        marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-line") == Some("6"))
            .count(),
        3
    );
    assert!(
        marks(&doc, "arrow").all(|n| n.attribute("data-rv-line") != Some("12")
            || n.attribute("data-tooltip-text") != Some(word))
    );
    // On line 23 both direct arguments include their own ends.
    // Only the earlier loan behind r gets an arrow back to x.
    for kind in ["dot", "arrow"] {
        let facts = marks(&doc, kind)
            .filter(|n| n.attribute("data-rv-line") == Some("23"))
            .map(|n| details(n)["items"][0]["fact"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            facts,
            [
                json!({"Direct":[4,1]}),
                json!({"Direct":[5,2]}),
                json!({"Release":0})
            ]
        );
    }
    let page = draw("12/printing");
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("report! borrows x immutably until it returns."));
    let page = draw("12/formatting");
    assert!(page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("The String that x owned is dropped here. format! moves a String into x."));
}

#[test]
fn whole_values_keep_all_moves_and_only_the_retained_drops() {
    let page = draw("13/tickets");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(!marks(&doc, "dot").any(|n| n.has_attribute("data-rv-drop")));
    assert!(marks(&doc, "dot").any(
        |n| n.attribute("data-tooltip-text") == Some("first moves here. Its value isn’t kept.")
    ));
    assert!(marks(&doc, "fn")
        .any(|n| n.attribute("data-tooltip-text") == Some("The Ticket from pass isn’t kept.")));
    for text in [
        "a moved on L12, so you can’t use a until you assign it a new value.",
        "a moved on L15, so you can’t use a until you assign it a new value.",
        "b moved on L13, so you can’t use b.",
        "a holds a Ticket.",
    ] {
        assert!(
            marks(&doc, "line").any(|n| n.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
    assert!(marks(&doc, "arrow")
        .any(|n| at(n, "19", "p") && n.attribute("data-rv-event") == Some("copy")));
    let page = draw("13/parcels");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(
        marks(&doc, "dot")
            .filter(|n| n.has_attribute("data-rv-drop"))
            .count(),
        8
    );
    assert_eq!(marks(&doc, "temporary").count(), 2);
    for text in [
        "bag owns a Vec<Parcel>.",
        "next owns an Option<List>.",
        "p owns a (String, Parcel).",
    ] {
        assert!(
            marks(&doc, "line").any(|n| n.attribute("data-tooltip-text") == Some(text)),
            "{text}"
        );
    }
    assert!(marks(&doc, "dot").any(|n| n
        .attribute("data-tooltip-text")
        .is_some_and(|s| s.starts_with("The old value of x is dropped here."))));
    draw("13/whole_limits");
    draw("13/shelves");
}

#[test]
fn a_fresh_pair_has_two_direct_arrows_and_one_final_receipt() {
    let page = draw("14/fields");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let here = |n: &Node<'_, '_>| n.attribute("data-rv-line") == Some("11");
    assert!(!marks(&doc, "build").any(|n| here(&n)));
    let arrows: Vec<_> = marks(&doc, "arrow").filter(here).collect();
    assert_eq!(arrows.len(), 2);
    for (i, arrow) in arrows.iter().enumerate() {
        assert_eq!(arrow.attribute("data-rv-to-label"), Some("p"));
        assert_eq!(arrow.attribute("data-rv-label"), Some(["a", "b"][i]));
        assert_eq!(arrow.attribute("data-rv-event"), Some("move"));
        let who = ["a", "b"][i];
        assert_eq!(
            arrow.attribute("data-tooltip-text").unwrap(),
            format!("{who} moves into p (field {i}).")
        );
    }
    let receipts: Vec<_> = marks(&doc, "dot")
        .filter(here)
        .filter(|n| n.attribute("data-rv-label") == Some("p"))
        .collect();
    assert_eq!(receipts.len(), 2);
    assert_eq!(details(receipts[0])["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        details(receipts[1])["items"][1]["text"],
        "p now owns a Pair."
    );
    for (line, position) in [("21", "second"), ("24", "first")] {
        let transfer = marks(&doc, "arrow").find(|&n| at(n, line, "a")).unwrap();
        assert_eq!(transfer.attribute("data-rv-to-label"), Some("◇1"));
        assert!(transfer
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(position));
    }
}

#[test]
fn diamonds_link_the_actual_variant_and_the_assembly_order() {
    let page = draw("14/variants");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "dot").any(|n| at(n, "12", "tag")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("Message (Label)")));
    assert!(marks(&doc, "arrow").any(|n| at(n, "12", "text")
        && n.attribute("data-tooltip-text") == Some("text moves into tag (field 0 of Label).")));
    assert!(marks(&doc, "arrow").any(|n| at(n, "17", "name")
        && n.attribute("data-tooltip-text")
            == Some("name moves into ◇2, a new Message (field name).")));
    assert!(marks(&doc, "arrow").any(|n| at(n, "17", "◇2")
        && n.attribute("data-rv-to-label") == Some("◇1")
        && n.attribute("data-tooltip-text")
            == Some("◇2 is complete. It moves into ◇1, a new Option<Message> (field 0).")));
    // Only the named field and the completed result touch ◇2.
    let signs: Vec<_> = marks(&doc, "build")
        .filter(|&n| at(n, "17", "◇2"))
        .collect();
    assert_eq!(signs.len(), 2);
    assert!(signs.iter().any(|n| n
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("Message (Order)")));

    let page = draw("14/replace_whole");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let text = "◇1 moves into p. The old value of p is dropped first.";
    for line in ["7", "12"] {
        let receipt = marks(&doc, "dot").find(|&n| at(n, line, "p")).unwrap();
        assert_eq!(receipt.attribute("data-rv-drop"), Some("true"));
        let arrow = marks(&doc, "arrow").find(|&n| at(n, line, "◇1")).unwrap();
        for mark in [receipt, arrow] {
            assert_eq!(mark.attribute("data-tooltip-text"), Some(text));
        }
        // The arrow names the exact assembly that reaches this
        // receipt. Its private order with the drop still differs.
        assert_eq!(details(arrow), details(receipt));
        let items = details(receipt);
        assert_eq!(items["items"].as_array().unwrap().len(), 1);
        let build = items["items"][0]["fact"]["Event"].as_i64().unwrap();
        let drop = receipt
            .attribute("data-rv-destruction")
            .unwrap()
            .parse::<i64>()
            .unwrap();
        assert_eq!(build - drop, if line == "7" { 1 } else { -1 });
    }
    let page = draw("14/ingredients");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(!marks(&doc, "build").any(|n| at(n, "4", "◇1")));
    assert!(marks(&doc, "build").any(|n| at(n, "5", "◇1")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("calculation")));
    assert!(marks(&doc, "build").any(|n| at(n, "23", "◇1")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("unit value")));
    draw("14/waiting");
}

#[test]
fn a_qualified_call_links_the_whole_path_and_labels_its_result() {
    for (example,label,caption,pieces) in [
        ("factory","P::new","P::new moves a P into first.",json!([[[13,16,22]],[[13,8,13]]])),
        ("factory","Self::new","Self::new moves a P to the caller.",json!([[[7,30,39]]])),
        ("picker","Choice::pick","r is assigned the immutable reference that Choice::pick returns. By Choice::pick’s signature, using r keeps a and b borrowed.",json!([[[9,12,24]],[[9,8,9]],[[9,25,27]],[[9,29,31]]])),
    ]{
        let p=draw(&format!("33/{example}"));
        let doc=Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let mut edges=marks(&doc,"arrow").filter(|a|a.attribute("data-rv-label")==Some(label) && a.attribute("data-tooltip-text")==Some(caption));
        assert_eq!(details(edges.next().unwrap())["pieces"],pieces);
        assert!(edges.next().is_none());
    }
}

#[test]
fn a_slice_through_a_reference_is_neither_an_owner_copy_nor_a_new_loan() {
    let p = draw("34/after_call");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut slices = marks(&doc, "arrow").filter(|n| n.attribute("data-rv-event") == Some("slice"));
    let from_call = slices.next().unwrap();
    assert_eq!(from_call.attribute("data-tooltip-text"),Some("id returns an immutable reference to a String. z is assigned a slice of that String. By id’s signature, using z keeps s borrowed."));
    assert_eq!(
        details(from_call)["pieces"],
        json!([[[6, 18, 20]], [[6, 8, 9]], [[6, 21, 23]]])
    );
    let later = slices.next().unwrap();
    assert_eq!(
        later.attribute("data-tooltip-text"),
        Some("A slice of the String that p refers to goes into z.")
    );
    assert_eq!(
        details(later)["pieces"],
        json!([[[13, 18, 19]], [[13, 8, 9]]])
    );
    assert!(slices.next().is_none());
    assert_eq!(
        marks(&doc, "arrow")
            .filter(|a| a.attribute("data-rv-event") == Some("borrow")
                && a.attribute("data-rv-label") == Some("s"))
            .count(),
        2
    );
    let text = p["timeline_panel"].as_str().unwrap();
    assert!(text.contains("q holds a slice of the String that id’s result refers to."));
    assert!(!text.contains("z holds the immutable reference returned by id."));
    assert!(text.contains("By id’s signature, using z would keep s borrowed."));
}

#[test]
fn a_converted_argument_highlights_both_calls_and_the_original_borrow() {
    let p = draw("34/str_return");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut signs = marks(&doc, "fn").filter(|&n| at(n, "9", "id"));
    let name = signs.next().unwrap();
    let sign = signs.next().unwrap();
    assert!(signs.next().is_none());
    assert_eq!(name.attribute("data-rv-var"), sign.attribute("data-rv-var"));
    assert_eq!(details(name)["items"][0]["fact"], json!({"Function":3}));
    assert_eq!(details(sign)["items"][0]["fact"], json!({"Event":3}));
    assert_eq!(sign.attribute("data-tooltip-text"),Some("id returns an immutable reference to a String. A slice of that String is passed to first. Using it keeps s borrowed."));
    assert_eq!(
        details(sign)["pieces"],
        json!([[[9, 18, 20]], [[9, 12, 17]], [[9, 21, 23]]])
    );
    let returned = marks(&doc, "arrow").find(|&n| at(n, "4", "s")).unwrap();
    assert_eq!(returned.attribute("data-rv-event"), Some("slice"));
    assert_eq!(
        returned.attribute("data-tooltip-text"),
        Some("A slice of the String that s refers to goes to the caller.")
    );

    let p = draw("34/coerced_inputs");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for name in ["x", "y"] {
        let borrow = marks(&doc, "arrow").find(|&n| at(n, "8", name)).unwrap();
        assert_eq!(borrow.attribute("data-rv-event"), Some("borrow"));
        let expected=format!("{name} is borrowed immutably as a string slice by longest. Its result goes to r, so this borrow ends on L10.");
        assert!(borrow
            .attribute("data-tooltip-text")
            .unwrap()
            .starts_with(&expected));
    }
    let result = marks(&doc, "arrow")
        .find(|&n| at(n, "8", "longest"))
        .unwrap();
    assert_eq!(result.attribute("data-rv-event"), Some("copy"));
    assert_eq!(
        details(result)["pieces"],
        json!([[[8, 12, 19]], [[8, 8, 9]], [[8, 20, 22]], [[8, 24, 26]]])
    );
}

#[test]
fn the_receiver_is_the_name_at_the_input_even_if_two_owners_are_required() {
    let p = draw("38/slice_origins");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut results =
        marks(&doc, "arrow").filter(|a| a.attribute("data-rv-label") == Some("as_str"));
    let method = results.next().unwrap();
    assert_eq!(method.attribute("data-tooltip-text"), Some("a is assigned a slice of the String that p refers to. By as_str’s signature, using a keeps x and y borrowed."));
    assert_eq!(
        details(method)["pieces"],
        json!([[[8, 14, 20]], [[8, 8, 9]], [[8, 12, 13]]])
    );
    let function = results.next().unwrap();
    assert_eq!(function.attribute("data-tooltip-text"), Some("b is assigned the immutable reference that as_str returns. By as_str’s signature, using b keeps x and y borrowed."));
    assert_eq!(
        details(function)["pieces"],
        json!([[[9, 12, 18]], [[9, 8, 9]], [[9, 19, 20]]])
    );
    assert!(results.next().is_none());
}

#[test]
fn both_spellings_link_the_result_to_the_original_argument() {
    let p = draw("38/saved_string");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (binding, call, pieces) in [
        (
            "v",
            "as_str",
            json!([[[7, 14, 20]], [[7, 8, 9]], [[7, 12, 13]]]),
        ),
        (
            "same",
            "String::as_str",
            json!([[[8, 15, 29]], [[8, 8, 12]], [[8, 30, 31]]]),
        ),
    ] {
        let incoming = marks(&doc, "arrow")
            .find(|a| a.attribute("data-rv-to-label") == Some(binding))
            .unwrap();
        assert_eq!(incoming.attribute("data-rv-label"), Some(call));
        assert_eq!(incoming.attribute("data-tooltip-text").unwrap(),format!("{binding} is assigned a slice of the String that p refers to. By {call}’s signature, using {binding} keeps text borrowed."));
        assert_eq!(details(incoming)["pieces"], pieces);
        let arg = marks(&doc, "arrow")
            .find(|a| a.attribute("data-rv-to") == incoming.attribute("data-rv-var"))
            .unwrap();
        assert_eq!(arg.attribute("data-rv-event"), Some("copy"));
        assert_eq!(arg.attribute("data-rv-label"), Some("p"));
        assert_eq!(details(arg)["pieces"][1], pieces[0]);
    }
}

#[test]
fn the_elided_result_underlines_the_input_selected_by_the_declaration() {
    let p = draw("39/elided_receiver");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut args = marks(&doc, "arrow").filter(|a| a.attribute("data-rv-to-label") == Some("z"));
    for (name, needed, pieces) in [
        (
            "ordinary",
            "s",
            json!([[[12, 14, 22]], [[12, 8, 9]], [[12, 12, 13]]]),
        ),
        (
            "aliased",
            "y",
            json!([[[19, 14, 21]], [[19, 8, 9]], [[19, 22, 24]]]),
        ),
    ] {
        let mark = args.next().unwrap();
        assert_eq!(mark.attribute("data-rv-label"), Some(name));
        assert_eq!(mark.attribute("data-tooltip-text").unwrap(),format!("z is assigned the immutable reference that {name} returns. By {name}’s signature, using z keeps {needed} borrowed."));
        assert_eq!(details(mark)["pieces"], pieces);
    }
    assert!(args.next().is_none());
}

#[test]
fn the_receiver_token_and_its_two_different_arguments_have_separate_ranges() {
    let p = draw("39/receiver_bounds");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let own = marks(&doc, "header")
        .find(|a| a.attribute("data-rv-label") == Some("self"))
        .unwrap();
    // Exclude the ampersand and lifetime from the name of the binding.
    assert_eq!(details(own)["pieces"], json!([[[6, 25, 29]]]));
    for (target, pieces) in [
        (
            "via",
            json!([
                [[13, 16, 20]],
                [[13, 8, 11]],
                [[13, 14, 15]],
                [[13, 21, 23]]
            ]),
        ),
        (
            "direct",
            json!([
                [[14, 17, 29]],
                [[14, 8, 14]],
                [[14, 30, 32]],
                [[14, 34, 36]]
            ]),
        ),
    ] {
        let a = marks(&doc, "arrow")
            .find(|a| a.attribute("data-rv-to-label") == Some(target))
            .unwrap();
        assert!(a
            .attribute("data-tooltip-text")
            .unwrap()
            .ends_with("keeps b and s borrowed."));
        assert_eq!(details(a)["pieces"], pieces);
    }
}

#[test]
fn a_method_called_as_str_can_return_a_literal() {
    let p = draw("39/receiver_paths");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let at = |name| {
        marks(&doc, "arrow")
            .find(|a| a.attribute("data-rv-to-label") == Some(name))
            .unwrap()
    };
    assert_eq!(at("other").attribute("data-tooltip-text"),Some("other is assigned the immutable reference that as_str returns. By as_str’s signature, using other keeps d borrowed."));
    let input = at("select");
    assert_eq!(input.attribute("data-rv-event"), Some("copy"));
    assert_eq!(
        input.attribute("data-tooltip-text"),
        Some("v is copied into select.")
    );
    let result = at("z");
    assert_eq!(result.attribute("data-rv-event"), Some("slice"));
    assert_eq!(result.attribute("data-tooltip-text"),Some("select returns an immutable reference to a String. z is assigned a slice of that String. By select’s signature, using z keeps t borrowed."));
    assert_eq!(
        details(result)["pieces"],
        json!([[[13, 20, 26]], [[13, 8, 9]], [[13, 27, 29]]])
    );
}

#[test]
fn only_the_method_arrow_names_the_storage() {
    let p = draw("32/namesake");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut edges = marks(&doc, "arrow").filter(|a| a.attribute("data-rv-label") == Some("as_str"));
    let slice = edges.next().unwrap();
    assert_eq!(
        slice.attribute("data-tooltip-text"),
        Some("a is assigned an immutable reference into s.")
    );
    assert_eq!(
        details(slice)["pieces"],
        json!([[[6, 14, 20]], [[6, 8, 9]], [[6, 12, 13]]])
    );
    let other = edges.next().unwrap();
    assert_eq!(other.attribute("data-tooltip-text"),Some("b is assigned the immutable reference that as_str returns. By as_str’s signature, using b keeps s borrowed."));
    assert_eq!(
        details(other)["pieces"],
        json!([[[7, 12, 18]], [[7, 8, 9]], [[7, 19, 21]]])
    );
    assert!(edges.next().is_none());
}

#[test]
fn a_literal_backed_reference_has_an_underline_without_a_local_issue() {
    let p = draw("32/two_inputs");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut arrows =
        marks(&doc, "arrow").filter(|a| a.attribute("data-rv-label") == Some("longest"));
    let edge = arrows.next().unwrap();
    assert_eq!(edge.attribute("data-tooltip-text"),Some("result is assigned the immutable reference that longest returns. By longest’s signature, using result keeps string1 borrowed."));
    assert_eq!(
        details(edge)["pieces"],
        json!([[[9, 17, 24]], [[9, 8, 14]], [[9, 25, 41]], [[9, 43, 50]]])
    );
    assert!(arrows.next().is_none());
}

#[test]
fn a_reference_result_has_one_arrow_and_a_range_for_each_requirement() {
    let page = draw("30/longest");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = marks(&doc, "arrow");
    let mut input = 0;
    let mut output = 0;
    let mut released = 0;
    for a in arrows.filter(|m| {
        m.attribute("data-rv-line")
            .unwrap()
            .parse::<usize>()
            .unwrap()
            <= 13
    }) {
        let text = a.attribute("data-tooltip-text").unwrap();
        let d = details(a);
        let role = a.attribute("data-rv-event").unwrap();
        if text.contains("by longest.") {
            assert_eq!(role, "borrow");
            assert!(text.contains("Its result goes to r, so this borrow ends on L10."));
            assert!(!text.contains("until it returns"));
            assert_eq!(d["pieces"][3], json!([[10, 4, 12]]));
            input += 1;
        } else if text.contains("that longest returns.") {
            assert_eq!(role, "copy");
            assert_eq!(text,"r is assigned the immutable reference that longest returns. By longest’s signature, using r keeps x and y borrowed.");
            assert_eq!(
                d["pieces"],
                json!([[[8, 12, 19]], [[8, 8, 9]], [[8, 20, 22]], [[8, 24, 26]]])
            );
            output += 1;
        } else if role == "end_borrow" {
            assert!(text.starts_with("println! has returned"));
            assert_eq!(d["pieces"][0], json!([[10, 4, 12]]));
            released += 1;
        }
    }
    assert_eq!((input, output, released), (2, 1, 2));
    assert!(!page["timeline_panel"]
        .as_str()
        .unwrap()
        .contains("points to"));
}

#[test]
fn the_expired_result_names_the_move_and_links_both_issues() {
    let page = draw("30/longest");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let marks: Vec<_> = marks(&doc, "line")
        .filter(|m| {
            m.attribute("data-rv-label") == Some("z") && m.attribute("data-rv-line") == Some("17")
        })
        .collect();
    let [z] = marks[..] else {
        panic!("expected the break after x = y")
    };
    assert_eq!(z.attribute("data-tooltip-text"), Some("y moved on L17, so you can’t use z. By longest’s signature, using z would keep x and y borrowed."));
    assert_eq!(
        details(z)["pieces"],
        json!([
            [[16, 8, 9]],
            [[16, 12, 19]],
            [[16, 21, 22]],
            [[15, 26, 27]],
            [[16, 25, 26]],
            [[17, 8, 9]]
        ])
    );
}

#[test]
fn literal_fields_have_no_track_of_their_own() {
    let page = draw("14/constants");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let count = |kind, line| {
        marks(&doc, kind)
            .filter(|n| n.attribute("data-rv-line") == Some(line))
            .count()
    };
    for line in ["9", "13"] {
        assert_eq!(count("dot", line), 1);
        assert_eq!(count("arrow", line), 0);
        assert_eq!(count("build", line), 0);
    }
    for line in ["17", "18", "19"] {
        assert_eq!(count("dot", line), 2);
        assert_eq!(count("arrow", line), 1);
        assert_eq!(count("build", line), 0);
    }
    let arrow = marks(&doc, "arrow").find(|&n| at(n, "18", "n")).unwrap();
    assert_eq!(
        arrow.attribute("data-tooltip-text"),
        Some("n is copied into other (element 1).")
    );
    assert!(marks(&doc, "arrow").any(|n| at(n, "23", "◇2")
        && n.attribute("data-tooltip-text")
            == Some("◇2 is complete. It goes into ◇1, a new Option<((), i32)> (field 0).")));
    assert!(marks(&doc, "build").any(|n| at(n, "30", "◇1")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("◇1 is a Reply (No).")));
}

#[test]
fn an_empty_list_can_use_its_fresh_binding_directly() {
    let page = draw("15/empty_vectors");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |n: &Node<'_, '_>, k: &str| n.attribute("data-rv-line") == Some(k);
    for kind in ["build", "fn", "arrow"] {
        assert!(!marks(&doc, kind).any(|n| line(&n, "6")));
    }
    let mut fresh = marks(&doc, "dot").filter(|n| line(n, "6"));
    assert_eq!(
        fresh.next().unwrap().attribute("data-tooltip-text"),
        Some("bag now owns an empty Vec<Ticket>.")
    );
    assert!(fresh.next().is_none());
    assert!(marks(&doc, "fn").any(|n| line(&n, "11")));
    assert!(marks(&doc, "dot").filter(|n| line(n, "17")).any(|n| {
        let text = n.attribute("data-tooltip-text").unwrap();
        text == "◇1 moves into bag. The old value of bag is dropped first."
    }));
    assert!(marks(&doc, "build").any(|n| line(&n, "17")
        && n.attribute("data-tooltip-text")
            .unwrap()
            .contains("◇1 is an empty Vec<String>.")));
    draw("15/which_vec");
    draw("15/empty_arguments");
}

#[test]
fn reading_during_a_reservation_has_its_own_mark_and_access() {
    let page = draw("16/reservations");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut pair = marks(&doc, "arrow")
        .filter(|&n| at(n, "4", "values"))
        .collect::<Vec<_>>();
    pair.sort_by_key(|n| {
        n.first_element_child()
            .unwrap()
            .attribute("points")
            .unwrap()
            .split(' ')
            .next()
            .unwrap()
            .split_once(',')
            .unwrap()
            .1
            .parse::<usize>()
            .unwrap()
    });
    assert_eq!(pair.len(), 2);
    for (arrow, width) in pair.iter().zip(["4", "2"]) {
        let path = arrow
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        assert_eq!(path.attribute("stroke-width"), Some(width));
        assert_eq!(path.attribute("stroke-dasharray"), Some("5 3"));
        let xs = path
            .attribute("points")
            .unwrap()
            .split(' ')
            .map(|xy| xy.split_once(',').unwrap().0.parse::<usize>().unwrap())
            .collect::<Vec<_>>();
        assert!(xs[0].abs_diff(xs[1]) >= 30);
    }
    assert_eq!(details(pair[0])["items"][0]["fact"], json!({"Event":1}));
    assert_eq!(
        details(pair[1])["items"][0]["fact"],
        json!({"Direct":[2,0]})
    );
    for (row, call, owner) in [
        ("4", "push", "values"),
        ("33", "suffix", "s"),
        ("40", "suffix", "r"),
    ] {
        let mut ends = marks(&doc, "arrow")
            .filter(|&n| at(n, row, call) && n.attribute("data-rv-event") == Some("end_borrow"));
        let end = ends.next().unwrap();
        assert!(ends.next().is_none());
        assert_eq!(end.attribute("data-rv-to-label"), Some(owner));
        let shaft = end
            .children()
            .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
            .unwrap();
        assert_eq!(shaft.attribute("stroke-width"), Some("4"));
        assert_eq!(shaft.attribute("stroke-dasharray"), Some("5 3"));
        let release = &details(end)["items"][0];
        assert!(release["fact"]["Release"].is_number());
        assert!(marks(&doc, "dot").any(|n| at(n, row, owner) && &details(n)["items"][0] == release));
    }
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "4", "values"))
        .map(|n| (center(n), details(n)))
        .collect::<Vec<_>>();
    dots.sort_by_key(|(y, _)| *y);
    assert_eq!(dots.len(), 3);
    read_only_between(&doc, "values", dots[0].0, dots[1].0);
    read_only_between(&doc, "values", dots[1].0, dots[2].0);
    assert_eq!(dots[2].1["items"][0]["fact"], json!({"Release":1}));
    assert_eq!(
        dots[2].1["items"][0]["text"],
        "push borrows values mutably for the call. That borrow ends when push returns."
    );
    let line = |row, name| marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
    assert_eq!(
        line("18", "s").attribute("data-rv-state"),
        Some("partial_privilege")
    );
    assert_eq!(
        line("30", "s").attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    let held = details(line("18", "s"));
    let text = held["items"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("s is borrowed immutably by old.")
            && text.contains("push_str has reserved a mutable borrow of s.")
    );
    assert_eq!(
        details(line("21", "old"))["items"][0]["text"],
        "push_str borrowed s mutably once its arguments were ready, on L21, so you can’t use old."
    );
    assert_eq!(
        details(line("25", "s"))["items"][0]["text"],
        "s is a mutable reference to a String. You can read or write through s."
    );
}

#[test]
fn whole_values_keep_their_borrows_and_raw_names() {
    let page = draw("15/print_whole");
    let timeline = page["timeline_panel"].as_str().unwrap();
    let doc = Document::parse(timeline).unwrap();
    let direct = marks(&doc, "arrow")
        .find(|n| n.attribute("data-rv-line") == Some("4"))
        .unwrap();
    assert_eq!(details(direct)["items"][0]["fact"], json!({"Direct":[1,0]}));
    for word in [
        "println! borrows p immutably until it returns.",
        "println! has returned, so this immutable borrow of bag ends here.",
        "format! borrows bag immutably until it returns.",
        "format! borrows pair immutably until it returns.",
        "format! borrows name immutably until it returns.",
    ] {
        assert!(timeline.contains(word), "{word}");
    }
    let page = draw("15/raw_names");
    let timeline = page["timeline_panel"].as_str().unwrap();
    for word in [
        "r#mod::r#type",
        "r#mod::r#enum",
        "(r#match)",
        "(field r#in of r#match)",
        "(field r#where of r#match)",
        "r#Shade",
        "(r#Blue)",
        "(field r#value)",
    ] {
        assert!(timeline.contains(word), "{word}");
    }
}

#[test]
fn only_the_construct_that_stopped_the_reader_supplies_a_reason() {
    let page = draw("15/notices");
    let inventory = page["inventory"].as_array().unwrap();
    assert_eq!(
        inventory
            .iter()
            .filter(|e| e["drawn"] == true)
            .map(|e| e["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["before", "another", "after"]
    );
    assert_eq!(
        page["notes"],
        json!([
            "Not drawn, because this version only shows simple moves, copies and borrows: `pattern`, `repeat`.",
            "Not drawn, because it has an `if`: `choose`.",
            "Not drawn, because it has a `match`: `inspect`.",
            "Not drawn, because an assignment has a block on the right: `replace`, `update`."
        ])
    );
}

#[test]
fn the_first_loss_names_the_conflicting_owner_and_keeps_both_links() {
    let p = draw("36/two_changes");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let stroke = |row, name| marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
    for name in ["r", "q"] {
        let lost = stroke("13", name);
        assert_eq!(lost.attribute("data-tooltip-text").unwrap(),
            format!("b was borrowed mutably on L13, so you can’t use {name}. By either’s signature, using {name} would keep a and b borrowed."));
        let link = details(lost);
        assert_eq!(link["pieces"][2][0][0], 10);
        assert_eq!(link["pieces"][4][0][0], 10);
        assert_eq!(link["pieces"][5][0][0], 13);
    }
    let shared = stroke("18", "s").attribute("data-tooltip-text").unwrap();
    assert!(shared.contains("by r (from either). The last of these borrows ends on L19."));
}

#[test]
fn a_forwarded_result_keeps_its_own_sign() {
    let page = draw("30/forward");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let phrase = "The immutable reference that keep returns is passed to see. Using it keeps x and y borrowed.";
    assert_eq!(
        marks(&doc, "fn")
            .filter(|m| m.attribute("data-tooltip-text").unwrap().contains(phrase))
            .count(),
        1
    );
}

#[test]
fn the_existing_sign_links_the_unused_call_and_its_selected_positions() {
    let mut pages = std::collections::BTreeMap::new();
    for (file, row, name, count, expected) in [
        (
            "30/last_use",
            "6",
            "id",
            1,
            json!([[[6, 4, 6]], [[6, 7, 9]]]),
        ),
        (
            "37/unused_copies",
            "8",
            "id",
            1,
            json!([[[8, 4, 6]], [[8, 7, 8]]]),
        ),
        (
            "37/unused_ends",
            "7",
            "both",
            2,
            json!([[[7, 4, 8]], [[7, 9, 11]], [[7, 13, 15]]]),
        ),
        (
            "37/unused_ends",
            "10",
            "both",
            1,
            json!([[[8, 4, 8]], [[9, 8, 10]], [[10, 8, 10]]]),
        ),
        (
            "37/unused_ends",
            "14",
            "both",
            3,
            json!([[[14, 4, 8]], [[14, 9, 14]], [[14, 16, 21]]]),
        ),
        (
            "37/unused_signs",
            "11",
            "as_str",
            1,
            json!([[[11, 6, 12]], [[11, 4, 5]]]),
        ),
        (
            "37/unused_signs",
            "12",
            "pass",
            1,
            json!([[[12, 4, 8]], [[12, 9, 19]]]),
        ),
        ("37/unused_inputs", "10", "fixed", 1, json!([[[10, 4, 9]]])),
        (
            "37/unused_inputs",
            "12",
            "consume",
            1,
            json!([[[12, 4, 11]]]),
        ),
        (
            "37/unused_inputs",
            "13",
            "choose",
            2,
            json!([[[13, 4, 10]], [[13, 11, 12]]]),
        ),
    ] {
        let page = pages.entry(file).or_insert_with(|| draw(file));
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let mut signs: Vec<_> = marks(&doc, "fn").filter(|&m| at(m, row, name)).collect();
        assert_eq!(signs.len(), count, "{file} line {row}");
        let phrase = format!("The immutable reference that {name} returns isn’t used.");
        signs.retain(|m| m.attribute("data-tooltip-text") == Some(&phrase));
        assert_eq!(signs.len(), 1);
        let d = details(signs[0]);
        assert!(d["items"][0]["fact"]["Function"].is_number());
        assert_eq!(d["pieces"], expected);
    }
}

#[test]
fn each_copy_points_to_its_own_call_even_with_two_on_one_line() {
    let page = draw("37/unused_copies");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for shape in ["arrow", "dot"] {
        let copies: Vec<_> = marks(&doc, shape).filter(|&m| at(m, "15", "p")).collect();
        assert_eq!(copies.len(), 2);
        for (m, start) in copies.into_iter().zip([4, 11]) {
            assert_eq!(
                m.attribute("data-tooltip-text"),
                Some("p is copied into id. The reference it returns isn’t used.")
            );
            assert_eq!(
                details(m)["pieces"],
                json!([[[15, start + 3, start + 4]], [[15, start, start + 2]]])
            );
        }
    }
    let kept = marks(&doc, "arrow").find(|&m| at(m, "9", "p")).unwrap();
    assert_eq!(
        kept.attribute("data-tooltip-text"),
        Some("p is copied into id.")
    );
    let end = marks(&doc, "arrow").find(|&m| at(m, "10", "id")).unwrap();
    assert_eq!(end.attribute("data-rv-event"), Some("end_borrow"));
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("The result of id isn’t used, so this immutable borrow of x ends here.")
    );
}

#[test]
fn a_literal_or_a_nested_call_alone_still_needs_the_outer_sign() {
    let page = draw("37/unused_signs");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name) in [("8", "keep"), ("9", "text"), ("10", "keep")] {
        let mut signs = marks(&doc, "fn").filter(|&m| at(m, row, name));
        let d = details(signs.next().unwrap());
        assert!(signs.next().is_none());
        assert!(d["items"][0]["fact"]["Event"].is_number());
        assert_eq!(
            d["items"][0]["text"],
            format!("The immutable reference that {name} returns isn’t used.")
        );
    }
    let inner = marks(&doc, "fn").find(|&m| at(m, "10", "text")).unwrap();
    assert_eq!(
        inner.attribute("data-tooltip-text"),
        Some("The immutable reference that text returns is passed to keep.")
    );
    let slice = marks(&doc, "arrow").find(|&m| at(m, "14", "p")).unwrap();
    assert_eq!(slice.attribute("data-rv-event"), Some("slice"));
    assert_eq!(slice.attribute("data-tooltip-text"), Some("A slice of the String that p refers to goes into pass. The reference it returns isn’t used."));
}

#[test]
fn link_each_input_but_name_only_the_distinct_owners() {
    let page = draw("30/positions");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let copies: Vec<_> = marks(&doc, "arrow")
        .filter(|m| {
            m.attribute("data-rv-to-label") == Some("c")
                && m.attribute("data-rv-event") == Some("copy")
        })
        .collect();
    let [to_c] = copies[..] else {
        panic!("missing call to both")
    };
    assert_eq!(to_c.attribute("data-tooltip-text"), Some("c is assigned the immutable reference that both returns. By both’s signature, using c keeps x borrowed."));
    assert_eq!(
        details(to_c)["pieces"],
        json!([[[24, 12, 16]], [[24, 8, 9]], [[24, 17, 18]], [[24, 20, 21]]])
    );

    let page = draw("31/through");
    let panel = page["timeline_panel"].as_str().unwrap();
    assert!(panel.contains("By join’s signature, using q keeps x, y, and z borrowed."));
    assert!(panel.contains("x was reassigned on L18, so you can’t use copy. By join’s signature, using copy would keep x, y, and z borrowed."));
}

#[test]
fn a_static_result_does_not_credit_the_result_with_extending_a_borrow() {
    let page = draw("31/permanent");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (label, call) in [("a", "fixed"), ("b", "keep"), ("c", "keep")] {
        let mut received =
            marks(&doc, "arrow").filter(|m| m.attribute("data-rv-to-label") == Some(label));
        let arrow = received.next().unwrap();
        assert_eq!(
            arrow.attribute("data-tooltip-text").unwrap(),
            format!("{label} is assigned the immutable reference that {call} returns.")
        );
        assert_eq!(details(arrow)["pieces"].as_array().unwrap().len(), 2);
        assert!(received.next().is_none());
    }
}

#[test]
fn a_lowered_block_is_no_evidence_of_a_written_one() {
    let p = draw("16/reasons");
    assert_eq!(p["notes"],json!([
        "Not drawn, because this version only shows simple moves, copies and borrows: `pair`, `ignore`.",
        "Not drawn, because an assignment has a block on the right: `braced`.",
    ]));
    let reasons: Vec<_> = p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["notice"].clone())
        .collect();
    assert_eq!(
        json!(reasons),
        json!([
            null,
            null,
            null,
            "Outside",
            "Outside",
            "BlockAssignment",
            null
        ])
    );
}

#[test]
fn three_tests_share_a_verdict_but_keep_distinct_drop_supports() {
    let page = draw("21/successive");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&tl, "fork").count(), 5);
    assert_eq!(marks(&tl, "leg").count(), 10);
    let find = |kind, row: &str, name: &str| marks(&tl, kind).find(|&n| at(n, row, name)).unwrap();
    let dot = |row, name| find("dot", row, name);
    let tip = |n: Node<'_, '_>| n.attribute("data-tooltip-text").unwrap().to_string();
    for row in ["5", "6", "7"] {
        assert_eq!(tip(dot(row, "c")), "c is read here.");
    }
    assert_eq!(tip(dot("5", "s")), "s moves into take.");
    assert_eq!(
        tip(dot("6", "s")),
        "t moves into s. If s still owns a String, that String is dropped first."
    );
    assert_eq!(
        tip(dot("9", "s")),
        "s goes out of scope. If it still owns a String, that String is dropped here."
    );
    for (row, name, mask) in [
        ("6", "s", "30"),
        ("7", "s", "51"),
        ("9", "s", "f7"),
        ("9", "t", "cc"),
        ("9", "u", "aa"),
    ] {
        let d = dot(row, name);
        assert_eq!(d.attribute("data-rv-drop"), Some("may"));
        assert_eq!(d.attribute("data-rv-drop-ways"), Some(mask));
        let tri = d.last_element_child().unwrap();
        assert_eq!(tri.attribute("class"), Some("possible"));
        assert_eq!(tri.attribute("fill"), Some("none"));
    }
    let exits = ["u", "t", "s"].map(|name| {
        dot("9", name)
            .first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<u32>()
            .unwrap()
    });
    assert!(exits[0] < exits[1] && exits[1] < exits[2]);
    let after: Vec<_> = marks(&tl, "line").filter(|&n| at(n, "7", "s")).collect();
    assert_eq!(after.len(), 1);
    let verdict = after[0];
    assert_eq!(
        verdict.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    assert_eq!(verdict.attribute("data-rv-ways"), Some("ff"));
    assert_eq!(
        tip(verdict),
        "s may have moved on L5, so you can’t use s until you assign it a new value."
    );
    assert_eq!(details(verdict)["pieces"][1], json!([[5, 16, 17]]));
}

#[test]
fn nested_ways_and_moves_from_distinct_arms_survive_the_join() {
    let page = draw("21/inside");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let left = marks(&tl, "arrow").find(|&n| at(n, "7", "x")).unwrap();
    let right = marks(&tl, "arrow").find(|&n| at(n, "9", "y")).unwrap();
    assert_eq!(left.attribute("data-rv-ways"), Some("1"));
    assert_eq!(right.attribute("data-rv-ways"), Some("2"));
    for (s, mask) in [("x", "6"), ("y", "5")] {
        let end = marks(&tl, "dot").find(|&n| at(n, "13", s)).unwrap();
        assert_eq!(end.attribute("data-rv-drop-ways"), Some(mask));
    }
    let after = marks(&tl, "line").find(|&n| at(n, "20", "s")).unwrap();
    assert_eq!(
        after.attribute("data-tooltip-text"),
        Some("s may have moved on L17 or L19, so you can’t use s.")
    );
    assert_eq!(details(after)["pieces"].as_array().unwrap().len(), 3);
    let page = draw("21/refill");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let dot = |row| marks(&tl, "dot").find(|&n| at(n, row, "s")).unwrap();
    assert_eq!(
        dot("10").attribute("data-tooltip-text"),
        Some("s goes out of scope. If it owns a String, that String is dropped here.")
    );
    assert_eq!(
        dot("26").attribute("data-tooltip-text"),
        Some("x moves into s. If s still owns a String, that String is dropped first.")
    );
    let line = |row| marks(&tl, "line").find(|&n| at(n, row, "s")).unwrap();
    assert_eq!(
        line("8").attribute("data-tooltip-text"),
        Some("s may be uninitialized, so you can’t use s.")
    );
    assert_eq!(
        line("18").attribute("data-tooltip-text"),
        Some("s owns a String.")
    );
    assert_eq!(
        line("26").attribute("data-rv-state"),
        Some("full_privilege")
    );
}

#[test]
fn distinguish_a_first_assignment_from_refilling_a_moved_slot() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = dir.path().join("first.rs");
    std::fs::write(
        &file,
        r#"fn fill(c:bool,d:bool,x:String,y:String,z:String) {
    let mut s: String;
    if c { s=x; }
    if d { s=y; }
    s=z;
}"#,
    )
    .unwrap();
    let page = output("page", "first", &file);
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, value) in [("4", "y"), ("5", "z")] {
        let dot = marks(&tl, "dot").find(|&n| at(n, row, "s")).unwrap();
        assert_eq!(dot.attribute("data-rv-drop"), Some("may"));
        assert_eq!(
            dot.attribute("data-tooltip-text").unwrap(),
            format!("{value} moves into s. If s owns a String, that String is dropped first.")
        );
    }
}

#[test]
fn certainty_and_dates_are_for_the_receipts_still_missing_here() {
    let page = draw("21/causes");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let at_s = |row| marks(&tl, "line").find(|&n| at(n, row, "s")).unwrap();
    let several = at_s("11");
    assert_eq!(
        several.attribute("data-tooltip-text"),
        Some("s may have moved on L10 or earlier, so you can’t use s.")
    );
    let sources = details(several);
    let all = sources["pieces"].as_array().unwrap();
    assert_eq!(all.len(), 4);
    for (piece, line) in all[1..].iter().zip([6, 8, 10]) {
        assert_eq!(piece[0][0], line);
    }
    assert_eq!(
        at_s("20").attribute("data-tooltip-text"),
        Some("s may be uninitialized or may have moved on L19, so you can’t use s.")
    );
    assert_eq!(
        at_s("29").attribute("data-tooltip-text"),
        Some("s moved on L26 or L28, so you can’t use s.")
    );
    for row in ["22", "31"] {
        let end = marks(&tl, "dot").find(|&n| at(n, row, "s")).unwrap();
        assert!(!end.has_attribute("data-rv-drop"));
    }
}

#[test]
fn match_legs_follow_written_patterns_and_share_the_choice_across_columns() {
    let page = draw("22/order_of_arms");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&tl, "fork").count(), 2);
    assert_eq!(marks(&tl, "leg").count(), 6);
    for (name, drops) in [("x", "3"), ("y", "6")] {
        let legs = marks(&tl, "leg")
            .filter(|n| n.attribute("data-rv-label") == Some(name))
            .collect::<Vec<_>>();
        assert_eq!(legs.len(), 3);
        let mut last = 0;
        for (i, n) in legs.into_iter().enumerate() {
            assert_eq!(n.attribute("data-rv-ways").unwrap(), ["1", "2", "4"][i]);
            assert_eq!(
                n.attribute("data-tooltip-text").unwrap(),
                format!("Arm {}.", i + 1)
            );
            assert_eq!(
                details(n)["pieces"][0][0],
                json!([8 + i, 8, ([21, 23, 20][i])])
            );
            let hit = n
                .first_element_child()
                .unwrap()
                .first_element_child()
                .unwrap();
            let (end, _) = hit
                .attribute("points")
                .unwrap()
                .split_once(' ')
                .unwrap()
                .1
                .split_once(',')
                .unwrap();
            let x = end.parse::<usize>().unwrap();
            assert!(x > last);
            last = x;
        }
        let end = marks(&tl, "dot").find(|&n| at(n, "13", name)).unwrap();
        assert_eq!(end.attribute("data-rv-drop-ways"), Some(drops));
        assert_eq!(end.attribute("data-rv-drop"), Some("may"));
    }
    let tag = marks(&tl, "dot").find(|&n| at(n, "7", "a")).unwrap();
    assert_eq!(tag.attribute("data-tooltip-text"), Some("a is read here."));
    assert_eq!(tag.attribute("data-rv-ways"), Some("7"));
    let leg = marks(&tl, "line").find(|&n| at(n, "11", "a")).unwrap();
    assert_eq!(leg.attribute("data-rv-state"), Some("partial_privilege"));
}

#[test]
fn the_eight_legs_owe_one_join_and_four_actual_destructions() {
    let page = draw("22/eight");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&tl, "leg").count(), 8);
    let ring = marks(&tl, "fork").next().unwrap();
    assert_eq!(ring.attribute("data-rv-ways"), Some("ff"));
    let loss = marks(&tl, "line").find(|&n| at(n, "14", "s")).unwrap();
    assert_eq!(details(loss)["pieces"].as_array().unwrap().len(), 5);
    let exit = marks(&tl, "dot").find(|&n| at(n, "16", "s")).unwrap();
    assert_eq!(exit.attribute("data-rv-drop-ways"), Some("aa"));
}
