//! Check examples in the serialized page, including action identity,
//! placement and links in browser coordinates.
use super::{json, output, Path, Value};
use roxmltree::{Document, Node};
use std::collections::BTreeSet;

mod answers;
mod both;
mod calls;
mod choices;
mod field_prints;
mod grouping;
mod hide;
mod inside;
mod key;
mod lines;
mod notices;
mod parts;
mod paths;
mod pointer_losses;
mod receipts;
mod releases;
mod result_copies;
mod results_at_choices;
mod stops;
mod stores;
mod strokes;
mod visibility;

pub(super) fn draw(example: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("steps")
        .join(example)
        .with_extension("rs");
    let page = output("page", example, &path);
    let mut ids = BTreeSet::new();
    for field in ["code_panel", "timeline_panel"] {
        let doc = Document::parse(page[field].as_str().unwrap()).unwrap();
        if field == "timeline_panel" {
            key::check_coverage(&doc);
            strokes::check_targets(&doc);
        }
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
fn a_single_bound_has_its_own_token_and_its_own_role() {
    use super::check_insertion;
    let page = draw("64/two_halves");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, side, links) in [
        ("4", "end", json!([[[4, 23, 29]], [[4, 20, 30]]])),
        ("5", "start", json!([[[5, 22, 28]], [[5, 21, 31]]])),
    ] {
        let range = if side == "start" {
            "middle.."
        } else {
            "..middle"
        };
        let expected = format!("Rust copies middle as the {side} of the range in line[{range}].");
        for kind in ["arrow", "dot"] {
            let sign = marks(&doc, kind).find(|n| at(*n, row, "middle")).unwrap();
            assert_eq!(sign.attribute("data-tooltip-text"), Some(expected.as_str()));
            assert_eq!(details(sign)["pieces"], links);
        }
    }
    let src = include_str!("64/two_halves.rs");
    check_insertion(src, 7, "let line = line;", false, &[("E0505", 7, 5)]);
    check_insertion(src, 8, "let line = line;", true, &[]);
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
            let wait = if case == "ready" {
                format!("{method} reserves a mutable borrow of {owner}. That’s allowed while {slot} borrows {owner}, because this immutable borrow ends before {method} uses its mutable borrow.")
            } else {
                format!("{method} reserves a mutable borrow of {owner}. The reservation still allows reads.")
            };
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
            format!("{owner} was reassigned on L{delivered}, so you can’t use {binding}{suffix}.");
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
        Some("p: &mut u8, which can be moved. *p is a u8, so reading it makes a copy. p isn’t mut, so you can’t reassign it. The mut in &mut is for writing through p.")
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
        (&book, json!([null, "Outside", null, "Outside"])),
        (&card, json!([null, null, null, "Impl"])),
    ] {
        let reasons: Vec<_> = v["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["notice"].clone())
            .collect();
        assert_eq!(json!(reasons), expected);
    }
    assert_eq!(book["notes"].as_array().unwrap().len(), 1);
    assert_eq!(card["notes"].as_array().unwrap().len(), 1);
    assert!(card["notes"][0]
        .as_str()
        .unwrap()
        .contains("belongs to a trait implementation"));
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
        check_field_arrow(case, "self", &text, spans);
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
        check_field_arrow(case, "self", text, pieces);
    }
}

#[test]
fn the_visible_field_starts_with_the_parameter_that_supplies_the_address() {
    for (case, root, text, links) in [
        (
            "57/second_title",
            "second",
            "The caller receives a slice of the String in second.name.",
            json!([[[8, 5, 11]], [[8, 12, 16]]]),
        ),
        (
            "57/other_title",
            "other",
            "The caller receives a slice of the String in other.name.",
            json!([[[9, 9, 14]], [[9, 15, 19]]]),
        ),
        (
            "57/pair_number",
            "pair₁",
            "The caller receives an immutable reference to pair₁.1.",
            json!([[[10, 16, 20]], [[10, 21, 22]]]),
        ),
        (
            "57/last_flag",
            "r#final",
            "The caller receives an immutable reference to r#final.r#type.",
            json!([[[9, 7, 14]], [[10, 9, 15]]]),
        ),
    ] {
        check_field_arrow(case, root, text, links);
    }
}

fn check_field_arrow(case: &str, root: &str, text: &str, spans: Value) {
    let page = draw(case);
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut arrows =
        marks(&doc, "arrow").filter(|a| a.attribute("data-tooltip-text") == Some(text));
    let arrow = arrows.next().unwrap();
    assert!(arrows.next().is_none());
    assert_eq!(arrow.attribute("data-rv-label"), Some(root));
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
    let mut labels = arrow.children().filter(|n| n.has_tag_name("text"));
    let place = text.strip_suffix('.').unwrap().rsplit_once(' ').unwrap().1;
    assert_eq!(labels.next().unwrap().text(), Some(place));
    assert!(labels.next().is_none());
    let path = arrow
        .children()
        .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
        .unwrap();
    assert_eq!(path.attribute("stroke-width"), Some("2"));
    assert_eq!(path.attribute("stroke-dasharray"), Some("5 3"));
    // The caller may have a distinct loan of a binding with the same spelling.
    let parameter = arrow.attribute("data-rv-var").unwrap();
    assert!(
        !marks(&doc, "arrow").any(|a| a.attribute("data-rv-event") == Some("end_borrow")
            && a.attribute("data-rv-to") == Some(parameter))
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
                [[13, 8, 9]],
                [[11, 12, 13]]
            ]),
        ),
        (
            "44/two_holders",
            "by q (from n).",
            json!([
                [[9, 14, 15]],
                [[11, 8, 9]],
                [[10, 14, 15]],
                [[13, 8, 9]],
                [[10, 8, 9]],
                [[11, 12, 13]]
            ]),
        ),
        (
            "44/waiting_pair",
            "by look.",
            json!([
                [[9, 8, 9]],
                [[11, 4, 5]],
                [[11, 6, 10]],
                [[11, 11, 12]],
                [[10, 13, 14]],
                [[10, 8, 9]]
            ]),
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
                [[21, 8, 9]],
                [[17, 13, 14]]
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
                [[12, 4, 12]],
                [[6, 13, 14]],
                [[6, 8, 9]],
                [[7, 12, 13]],
                [[7, 8, 9]]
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
fn an_unkept_result_has_a_column_and_an_onward_move_has_an_arrow() {
    let page = draw("4/book");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&timeline, "temporary").count(), 1);
    calls::from_column(
        &timeline,
        "19",
        "s moves into keep.",
        "keep moves a String into take.",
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
    // No value on L10. The result arrives as the initializer ends.
    assert!(!marks(&timeline, "scope").any(|e| e.attribute("data-rv-label") == Some("x")));
    let x = marks(&timeline, "dot").find(|&e| at(e, "12", "x")).unwrap();
    assert_eq!(
        x.attribute("data-tooltip-text"),
        Some("keep moves a String into x.")
    );
    assert_eq!(details(x)["pieces"][0], json!([[10, 16, 20]]));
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
fn a_hidden_helper_keeps_all_original_dates() {
    let page = draw("4/neighbors");
    assert_eq!(
        page["notes"],
        json!(["Not drawn, because too much happens on one line: `busy`."])
    );
    let code = page["code_panel"].as_str().unwrap();
    assert!(code.contains("Lines 3 to 5 not shown: `hidden`."));
    assert!(!code.contains("&lt;&amp;&gt;"));
    assert!(code.contains("quiet"));
    assert_eq!(page["inventory"][0]["hidden"], true);
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&timeline, "header").any(|n| n.attribute("data-rv-label") == Some("v")));
    assert!(marks(&timeline, "line").all(|n| n.attribute("data-rv-line-end") != Some("14")));
    assert!(marks(&timeline, "line")
        .any(|n| n.attribute("data-tooltip-text") == Some("s moved on L13, so you can’t use s.")));
}

#[test]
fn a_mutable_result_points_back_to_the_call_and_forward_to_its_last_use() {
    let page = draw("54/update_count");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let returned = marks(&doc, "arrow").find(|&n| at(n, "4", "n")).unwrap();
    assert_eq!(returned.attribute("data-rv-to"), Some("caller"));
    assert_eq!(returned.attribute("data-rv-event"), Some("borrow"));
    assert_eq!(details(returned)["pieces"], json!([[[4, 4, 5]]]));
    let held = marks(&doc, "line").find(|&n| at(n, "9", "count")).unwrap();
    assert_eq!(
        details(held)["pieces"],
        json!([[[8, 12, 17]], [[9, 8, 9]], [[9, 12, 16]], [[10, 5, 6]]])
    );
    let q = marks(&doc, "line").find(|&n| at(n, "16", "q")).unwrap();
    assert_eq!(details(q)["pieces"], json!([[[16, 8, 9]], [[15, 14, 18]]]));
    let view = marks(&doc, "line").find(|&n| at(n, "23", "view")).unwrap();
    assert_eq!(
        view.attribute("data-tooltip-text"),
        Some("view holds an immutable reborrow of the reference returned by slot.")
    );

    let page = draw("54/unused_id");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut signs = marks(&doc, "fn").filter(|&n| at(n, "9", "id"));
    let sign = signs.next().unwrap();
    assert!(signs.next().is_none());
    assert_eq!(details(sign)["pieces"], json!([[[9, 4, 6]], [[9, 7, 13]]]));
    assert_eq!(
        sign.attribute("data-tooltip-text"),
        Some("The mutable reference that id returns isn’t used.")
    );
}

#[test]
fn the_test_uses_both_numbers_and_each_arm_returns_only_its_own_address() {
    let page = draw("53/larger_number");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (name, via, point, address) in [("a", "1", 8, 17), ("b", "2", 13, 28)] {
        let dot = marks(&doc, "dot")
            .find(|&n| at(n, "4", name) && n.attribute("data-rv-ways") == Some("3"))
            .unwrap();
        assert!(dot.children().any(|n| n.has_tag_name("path")));
        assert_eq!(details(dot)["pieces"], json!([[[4, point, point + 1]]]));
        let returned = marks(&doc, "arrow").find(|&n| at(n, "4", name)).unwrap();
        assert_eq!(returned.attribute("data-rv-ways"), Some(via));
        assert_eq!(returned.attribute("data-rv-to"), Some("caller"));
        assert_eq!(
            details(returned)["pieces"],
            json!([[[4, address, address + 1]]])
        );
    }
    for (line, name) in [("15", "first"), ("19", "n")] {
        let dot = marks(&doc, "dot").find(|&n| at(n, line, name)).unwrap();
        assert_eq!(dot.attribute("data-rv-ways"), Some("3"));
        assert!(dot.children().any(|n| n.has_tag_name("path")));
        assert_eq!(
            dot.attribute("data-tooltip-text").unwrap(),
            format!("What {name} points to is copied for this test.")
        );
    }
}

#[test]
fn trim_names_the_owner_and_the_call_that_finishes_using_it() {
    let page = draw("52/length");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let select = |kind, words: &str| {
        let mut found = marks(&timeline, kind)
            .filter(|n| n.attribute("data-tooltip-text").unwrap().contains(words));
        let mark = found.next().unwrap();
        assert!(found.next().is_none());
        details(mark)["pieces"].clone()
    };
    assert_eq!(
        select(
            "arrow",
            "Its result is passed to len, so this borrow ends on L9."
        ),
        json!([[[9, 12, 13]], [[9, 14, 18]], [[9, 21, 24]]])
    );
    assert_eq!(
        select(
            "arrow",
            "The immutable reference that trim returns is passed to len."
        ),
        json!([[[9, 14, 18]], [[9, 21, 24]], [[9, 12, 13]]])
    );
    assert_eq!(
        select(
            "arrow",
            "len has returned, so this immutable borrow of s ends here."
        ),
        json!([[[9, 21, 24]], [[9, 12, 13]], [[9, 14, 18]]])
    );
}

#[test]
fn nested_results_stand_by_the_call_they_feed() {
    let page = draw("2/results");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["10", "12", "16"] {
        let signs = |name| {
            marks(&timeline, "fn")
                .filter(move |&n| at(n, row, name))
                .map(|mark| {
                    let text = mark.last_element_child().unwrap();
                    let coord = |key: &str| text.attribute(key).unwrap().parse::<usize>().unwrap();
                    (coord("x"), coord("y"))
                })
                .collect::<Vec<_>>()
        };
        let from = signs("String::from");
        assert_eq!(from.len(), 1);
        let (x, y) = from[0];
        let ends = signs("id");
        assert_eq!(ends.len(), 2);
        assert!(ends.contains(&(x + 44, y)));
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
            .find(|&n| at(n, "14", "<Text>::from"))
            .unwrap();
        assert_eq!(mark.attribute("data-tooltip-text"), Some(caption));
        assert_eq!(details(mark)["pieces"], json!([[[12, 4, 16]]]));
    }
}

#[test]
fn every_use_of_the_selected_file_counts_against_a_single_edit() {
    use std::{fs, process::Command};
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src/other")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='twice'\nversion='0.1.0'\nedition='2024'\n[workspace]\n",
    )
    .unwrap();
    fs::write(root.join("src/shared.rs"), include_str!("5/shared.rs")).unwrap();
    fs::hard_link(root.join("src/shared.rs"), root.join("src/linked.rs")).unwrap();
    let first = r#"#[path="shared.rs"] pub mod m;"#;
    let a = "a::m::relay";
    let b = "b::m::relay";
    for (spelling, expected) in [
        (first, &[a, b][..]),
        (r#"#[path="other/../shared.rs"] pub mod m;"#, &[a, b]),
        (r#"#[path="linked.rs"] pub mod m;"#, &[a, b]),
        // At a shared byte the tie-breaker is definition index.
        // Here expansion creates a's functions after b's.
        (r#"pub mod m { include!("./shared.rs"); }"#, &[b, a]),
        (
            r#"const BYTES:&[u8] = include_bytes!("./shared.rs");"#,
            &[b],
        ),
    ] {
        let src = include_str!("5/modules.rs").replacen(first, spelling, 1);
        fs::write(root.join("src/lib.rs"), src).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-rv-plugin"))
            .current_dir(root)
            .env("RUSTVIZ_STRICT", "1")
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", root.join("target"))
            .args(["rv-plugin", "--lesson", "page", "--file", "src/shared.rs"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{spelling}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let page: Value = serde_json::from_slice(&out.stdout).unwrap();
        let inventory = page["inventory"].as_array().unwrap();
        assert_eq!(inventory.len(), expected.len() * 3);
        let order = |r: &Value| {
            (
                r["heading"]["start"].as_u64().unwrap(),
                r["owner"].as_u64().unwrap(),
            )
        };
        assert!(inventory.windows(2).all(|w| order(&w[0]) < order(&w[1])));
        assert!(
            inventory.iter().all(|r| r["drawn"] == false),
            "{spelling}: {inventory:?}"
        );
        let relays = inventory
            .iter()
            .filter(|r| r["name"].as_str().unwrap().ends_with("::relay"))
            .map(|r| {
                assert_eq!(r["notice"], "Repeated");
                r["name"].as_str().unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(relays, expected, "{spelling}");
        assert!(page["code_panel"].as_str().unwrap().contains("hidden"));
        assert_eq!(page["author_warnings"][1][0], 11);
        assert!(page["notes"][0]
            .as_str()
            .unwrap()
            .contains("this file is used more than once"));
        let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let source = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
        assert!(marks(&timeline, "header").next().is_none());
        assert!(!source
            .descendants()
            .any(|e| matches!(e.attribute("class"), Some("fn" | "var"))));
    }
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
            for key in ["name", "owner", "heading"] {
                assert_eq!(e[key], r[key]);
            }
            // Membership is always measured on the whole file.
            let expected = match (file, r["name"].as_str().unwrap()) {
                ("1/authors", "first" | "second") => Some((3, false)),
                ("1/authors", "one_line") => Some((24, false)),
                _ => None,
            };
            if let Some((line, hide)) = expected {
                assert_eq!(e["decision"], "Author");
                assert_eq!(e["line"], line);
                assert_eq!(e["hidden"], hide);
                assert_eq!(r["decision"], "Inside");
            } else {
                assert_eq!(e["decision"], r["decision"]);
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
    for (line, name) in [("4", "b"), ("8", "b"), ("14", "b"), ("26", "x")] {
        let ys = heights(line, name);
        assert_eq!(ys.len(), 2, "{name} on {line}");
        assert!(ys[0] < ys[1]);
    }
    // b has two different moments on either side of each
    // semicolon, including an immediate copy of its new value.
    assert_eq!(heights("15", "b").len(), 3);
    assert_eq!(heights("8", "c"), [heights("8", "b")[0]]);
    assert_eq!(heights("8", "a"), [heights("8", "b")[1]]);
    let chain = heights("11", "b");
    assert_eq!(chain.len(), 2);
    assert_eq!([chain[0]], heights("11", "a").as_slice());
    assert_eq!([chain[1]], heights("11", "c").as_slice());
    assert_eq!(heights("15", "d"), [heights("15", "b")[2]]);
    for (line, name, kind) in [("4", "b", "line"), ("26", "x", "connector")] {
        let key = marks(&tl, "dot")
            .find(|&n| at(n, line, name))
            .unwrap()
            .attribute("data-rv-var");
        let ys = heights(line, name);
        assert!(
            marks(&tl, kind).any(|n| {
                let segment = n.first_element_child().unwrap();
                let path = segment.attribute("points").unwrap();
                let ends: Vec<i32> = path
                    .split_whitespace()
                    .map(|p| p.split_once(',').unwrap().1.parse().unwrap())
                    .collect();
                n.attribute("data-rv-var") == key
                    && ends == ys
                    && if kind == "line" {
                        n.attribute("data-rv-state") == Some("full_privilege_uninit")
                            && n.attribute("data-rv-line-end") == Some(line)
                    } else {
                        n.attribute("opacity") == Some("0.32")
                    }
                    && strokes(n) == ["1.6", "1.6"]
                    && n.children()
                        .filter(|p| p.attribute("class") != Some("hit"))
                        .all(|path| path.attribute("stroke-dasharray") == Some("4 3"))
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
        calls::height(
            marks(&tl, "arrow")
                .find(|n| {
                    n.attribute("data-rv-line") == Some(row)
                        && n.attribute("data-tooltip-text") == Some(text)
                })
                .unwrap(),
        )
    };
    let dot = |row, text| {
        center(
            marks(&tl, "dot")
                .find(|&n| {
                    at(n, row, "s") && n.attribute("data-tooltip-text").unwrap().contains(text)
                })
                .unwrap(),
        )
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
        (signs[1], "with", json!({"Function":3})),
        (
            marks(&tl, "arrow").find(|&n| at(n, "21", "with")).unwrap(),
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
            "x₁ has a value, but here x means x₂.",
            6,
            "hidden",
        ),
        (
            "9",
            "x₁",
            "x₁ has a value, but here x means x₃.",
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
fn the_column_and_caller_each_have_their_own_sign() {
    let p = draw("8/operands");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    // L35 has a column, one pair and the return. On L39
    // the two pairs continue through the inner call before
    // the block closes. The outer sign still occurs twice.
    for (line, expected) in [("35", &[4, 4, 9, 9][..]), ("39", &[4, 4, 22][..])] {
        let mut starts = marks(&doc, "fn")
            .filter(|&n| at(n, line, "pass"))
            .map(|n| {
                let info = details(n);
                assert_eq!(info["items"].as_array().unwrap().len(), 1);
                info["pieces"][0][0][1].as_u64().unwrap()
            })
            .collect::<Vec<_>>();
        starts.sort_unstable();
        assert_eq!(starts, expected);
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
            "x₁ has a value, but here x means x₂. x₁ is borrowed immutably by r₁. This borrow ends on L9.",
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
fn a_waiting_call_returns_a_borrow_for_both_an_address_and_a_copy() {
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
    let ret = marks(&doc, "arrow").find(|&n| at(n, "26", "see")).unwrap();
    assert_eq!(ret.attribute("data-rv-var"), start.attribute("data-rv-to"));
    assert_eq!(ret.attribute("data-rv-to"), start.attribute("data-rv-var"));
    assert_eq!(ret.attribute("data-rv-event"), Some("end_borrow"));
    assert_eq!(ret.attribute("data-tooltip-text"), Some(end));
    assert_eq!(details(ret)["pieces"], json!([[[24, 4, 7]], [[24, 9, 10]]]));
    assert!(marks(&doc, "dot").any(|n| at(n, "26", "x") && details(n) == details(ret)));
    let page = draw("11/holders");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let shared = marks(&doc, "line").find(|&n| at(n, "8", "x")).unwrap();
    assert_eq!(shared.attribute("data-tooltip-text"),Some("x is borrowed immutably by pair. This borrow ends on L10. While it’s borrowed, you can only read x or borrow it immutably."));
    // The waiting call links both occurrences of r and the
    // write that supplied the reference being copied.
    assert_eq!(
        details(shared)["pieces"],
        json!([
            [[6, 16, 17]],
            [[8, 9, 10]],
            [[8, 4, 8]],
            [[8, 12, 13]],
            [[7, 13, 14]],
            [[7, 8, 9]]
        ])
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
    let result = calls::height(
        marks(&doc, "arrow")
            .find(|n| {
                n.attribute("data-tooltip-text") == Some("pass moves a String into take.")
                    && n.attribute("data-rv-line") == Some("32")
            })
            .unwrap(),
    );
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

fn faded(mark: Node<'_, '_>) -> Vec<String> {
    assert_eq!(mark.attribute("opacity"), Some("0.32"));
    assert!(!mark.has_attribute("data-rv-state"));
    strokes(mark)
}

fn strokes(mark: Node<'_, '_>) -> Vec<String> {
    mark.children()
        .filter(|p| p.attribute("class") != Some("hit"))
        .map(|p| p.attribute("stroke-width").unwrap().to_owned())
        .collect()
}

fn double_join_between(doc: &Document<'_>, name: &str, from: usize, to: usize) {
    assert!(from < to);
    assert!(marks(doc, "connector").any(|c| {
        c.attribute("data-rv-label") == Some(name)
            && c.has_attribute("opacity")
            && faded(c) == ["1.6", "1.6"]
            && c.children().all(|p| !p.has_attribute("stroke-dasharray"))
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
    double_join_between(&doc, "x", center(dots[0]), center(dots[1]));
    let next = marks(&doc, "line").find(|&n| at(n, "29", "x")).unwrap();
    assert_eq!(next.attribute("data-rv-state"), Some("full_privilege"));
}

#[test]
fn a_copy_through_a_reference_can_be_the_last_input_unless_another_loan_ends() {
    let page = draw("18/compare");
    let bodies = page["inventory"].as_array().unwrap();
    assert_eq!(bodies.len(), 7);
    assert!(bodies.iter().all(|b| b["drawn"] == true));
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let score = |row| {
        let mut dots = marks(&doc, "dot")
            .filter(|&n| at(n, row, "score"))
            .collect::<Vec<_>>();
        dots.sort_by_key(|n| center(*n));
        dots
    };
    let facts = |row| {
        score(row)
            .into_iter()
            .map(|d| details(d)["items"][0]["fact"].clone())
            .collect::<Vec<_>>()
    };

    // Both the adjusted and the written address end with the call.
    for (row, issue) in [("9", 4), ("13", 1)] {
        assert_eq!(
            facts(row),
            [json!({"Direct":[issue,0]}), json!({"Event":issue+1})]
        );
        let dots = score(row);
        double_join_between(&doc, "score", center(dots[0]), center(dots[1]));
        let address = marks(&doc, "arrow")
            .find(|&a| at(a, row, "score") && a.attribute("data-rv-event") == Some("borrow"))
            .unwrap();
        assert_eq!(details(address)["items"][0], details(dots[0])["items"][0]);
    }

    // In last, consuming *q ends its loan before compare returns.
    // The same tokens in later leave the older loan outstanding.
    assert_eq!(
        facts("18"),
        [
            json!({"Event":4}),
            json!({"Release":0}),
            json!({"Release":1})
        ]
    );
    assert_eq!(facts("23"), [json!({"Direct":[4,0]})]);
    assert!(details(score("23")[0])["items"][0]["text"]
        .as_str()
        .unwrap()
        .ends_with("After that, what score points to is still borrowed."));
    assert_eq!(facts("28"), [json!({"Event":1})]);
    assert_eq!(facts("29"), [json!({"Event":2}), json!({"Release":0})]);
    assert_eq!(
        facts("33"),
        [json!({"Event":1}), json!({"Event":2}), json!({"Release":0})]
    );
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
        double_join_between(&doc, "x", center(x[0]), last_input);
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
    let between = marks(&doc, "line")
        .find(|&n| at(n, "41", "x") && n.attribute("data-rv-line-end") == Some("41"))
        .unwrap();
    assert_eq!(between.attribute("data-rv-state"), Some("full_privilege"));
    for (row, holder, last) in [("40", "r", 41), ("41", "q", 42)] {
        let line = marks(&doc, "line")
            .find(|&n| at(n, row, "x") && n.attribute("data-rv-line-end") != Some(row))
            .unwrap();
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
    let text = "The old value of p is dropped. Then ◇1 moves into p.";
    for (line, ty) in [("7", "(String, String)"), ("12", "Pair")] {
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
        let combined = format!("{text} ◇1 is a {ty}.");
        let diamond = marks(&doc, "build")
            .find(|&n| at(n, line, "◇1") && n.attribute("data-tooltip-text") == Some(&combined))
            .unwrap();
        let claims = details(diamond);
        assert_eq!(claims["items"][0]["fact"], items["items"][0]["fact"]);
        assert_eq!(claims["items"][1]["fact"]["ResultType"], build);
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
    assert_eq!(details(sign)["items"][0]["fact"], json!({"Function":3}));
    let result = marks(&doc, "arrow").find(|&n| at(n, "9", "id")).unwrap();
    assert_eq!(result.attribute("data-rv-to-label"), Some("first"));
    assert_eq!(result.attribute("data-rv-event"), Some("slice"));
    assert_eq!(details(result)["items"][0]["fact"], json!({"Event":3}));
    assert_eq!(result.attribute("data-tooltip-text"),Some("id returns an immutable reference to a String. A slice of that String is passed to first. Using it keeps s borrowed."));
    assert_eq!(
        details(result)["pieces"],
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
        text == "The old value of bag is dropped. Then ◇1 moves into bag."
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
    double_join_between(&doc, "values", dots[0].0, dots[1].0);
    double_join_between(&doc, "values", dots[1].0, dots[2].0);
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
    assert_eq!(
        details(line("18", "s"))["items"][0]["text"],
        "s is borrowed immutably by old. push_str has reserved a mutable borrow of s. The last of these borrows ends on L21. Until push_str begins, you can only read s or borrow it immutably."
    );
    assert!(details(line("37", "r"))["items"][0]["text"]
        .as_str()
        .unwrap()
        .ends_with("You can read through r, but you can’t write through it or move it here."));
    assert!(marks(&doc, "arrow").any(|m| m.attribute("data-tooltip-text") == Some("suffix borrows what r points to mutably for the call. That borrow ends when suffix returns.")));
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
fn a_reservation_through_a_fixed_pointer_limits_the_referent() {
    let page = draw("17/keepers");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = |row, name| marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
    assert_eq!(
        details(line("40", "r"))["items"][0]["text"],
        "push has reserved a mutable borrow of what r points to. This borrow ends on L43. You can read through r, but you can’t write through it or move it here."
    );
    assert_eq!(
        details(line("8", "view"))["items"][0]["text"],
        "What pen points to was borrowed mutably on L8, so you can’t use view."
    );
    assert_eq!(
        details(line("44", "r"))["items"][0]["text"],
        "v moved on L44, so you can’t use r."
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
fn a_specific_reason_needs_a_source_obstruction() {
    let page = draw("15/notices");
    let inventory = page["inventory"].as_array().unwrap();
    assert_eq!(
        inventory
            .iter()
            .filter(|e| e["drawn"] == true)
            .map(|e| e["name"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["before", "choose", "another", "inspect", "pattern", "after"]
    );
    assert_eq!(
        page["notes"],
        json!([
            "Not drawn, because RustViz doesn't cover everything used here yet: `repeat`.",
            "Not drawn, because a `let` statement uses a destructuring pattern: `array`.",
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
fn a_forwarded_result_links_the_two_calls_and_both_inputs() {
    let page = draw("30/forward");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let phrase = "The immutable reference that keep returns is passed to see. Using it keeps x and y borrowed.";
    let mut transfers =
        marks(&doc, "arrow").filter(|m| m.attribute("data-tooltip-text") == Some(phrase));
    let result = transfers.next().unwrap();
    assert!(transfers.next().is_none());
    assert!(at(result, "8", "keep"));
    assert_eq!(result.attribute("data-rv-to-label"), Some("see"));
    assert_eq!(
        details(result)["pieces"],
        json!([[[8, 8, 12]], [[8, 4, 7]], [[8, 13, 14]], [[8, 16, 18]]])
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
            2,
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
    for (row, name, key) in [
        ("8", "keep", "Event"),
        ("9", "text", "Event"),
        ("10", "keep", "Function"),
    ] {
        let mut signs = marks(&doc, "fn").filter(|&m| at(m, row, name));
        let d = details(signs.next().unwrap());
        assert!(signs.next().is_none());
        assert!(d["items"][0]["fact"][key].is_number());
        assert_eq!(
            d["items"][0]["text"],
            format!("The immutable reference that {name} returns isn’t used.")
        );
    }
    let inner = marks(&doc, "arrow").find(|&m| at(m, "10", "text")).unwrap();
    assert_eq!(inner.attribute("data-rv-to-label"), Some("keep"));
    assert_eq!(
        details(inner)["pieces"],
        json!([[[10, 9, 13]], [[10, 4, 8]]])
    );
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
    assert_eq!(
        p["notes"],
        json!([
            "Not drawn, because RustViz doesn't cover everything used here yet: `pair`, `ignore`.",
            "Not drawn, because an assignment has a block on the right: `braced`.",
        ])
    );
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
        "If s still owns a String, that String is dropped first. t moves into s."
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
        Some("If s still owns a String, that String is dropped first. x moves into s.")
    );
    let line = |row| marks(&tl, "line").find(|&n| at(n, row, "s")).unwrap();
    assert_eq!(
        line("8").attribute("data-tooltip-text"),
        Some("s may have no value yet, so you can’t use s.")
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
            format!("If s owns a String, that String is dropped first. {value} moves into s.")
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
        Some("s may have no value yet or may have moved on L19, so you can’t use s.")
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

#[test]
fn follow_an_arm_from_the_old_binding_to_the_new_one() {
    let page = draw("23/choose_one");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let rings = |slot| {
        marks(&tl, "fork")
            .find(|n| n.attribute("data-rv-label") == Some(slot))
            .unwrap()
            .children()
            .map(|n| n.attribute("cy").unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(rings("x").len(), 2);
    assert_eq!(rings("x"), rings("y"));
    assert_eq!(rings("z"), &rings("x")[1..]);
    for (row, slot, ways, other) in [("6", "x", "1", "y"), ("8", "y", "2", "x")] {
        let transfer = marks(&tl, "arrow").find(|&n| at(n, row, slot)).unwrap();
        assert_eq!(transfer.attribute("data-rv-to-label"), Some("z"));
        assert_eq!(transfer.attribute("data-rv-ways"), Some(ways));
        for name in [slot, "z"] {
            let dot = marks(&tl, "dot").find(|&n| at(n, row, name)).unwrap();
            assert_eq!(dot.attribute("data-rv-ways"), Some(ways));
        }
        let survivor = marks(&tl, "dot").find(|&n| at(n, "11", other)).unwrap();
        assert_eq!(survivor.attribute("data-rv-drop-ways"), Some(ways));
    }
    let ends = marks(&tl, "leg")
        .filter(|n| n.attribute("data-rv-label") == Some("z"))
        .collect::<Vec<_>>();
    assert_eq!(ends.len(), 2);
    assert!(ends.iter().all(|n| n.children().count() == 1));
}

#[test]
fn the_first_leg_of_if_let_points_to_the_pattern() {
    let page = draw("24/is_none");
    let tl = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let legs = marks(&tl, "leg")
        .filter(|n| n.attribute("data-rv-label") == Some("s"))
        .collect::<Vec<_>>();
    assert_eq!(legs.len(), 2);
    assert_eq!(
        legs[0].attribute("data-tooltip-text"),
        Some("The if block.")
    );
    assert_eq!(legs[0].attribute("data-rv-ways"), Some("1"));
    assert_eq!(details(legs[0])["pieces"], json!([[[5, 11, 15]]]));
    assert_eq!(legs[1].attribute("data-rv-ways"), Some("2"));
    assert_eq!(details(legs[1])["pieces"], json!([[[5, 4, 6]]]));
    let dot = marks(&tl, "dot").find(|&n| at(n, "5", "p")).unwrap();
    assert_eq!(dot.attribute("data-tooltip-text"), Some("p is read here."));
    assert_eq!(dot.attribute("data-rv-ways"), Some("3"));
    let end = marks(&tl, "dot").find(|&n| at(n, "9", "s")).unwrap();
    assert_eq!(end.attribute("data-rv-drop-ways"), Some("2"));
}

#[test]
fn the_inner_read_leaves_the_reservation_live_on_the_same_leg() {
    let page = draw("25/reserved_in_arm");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "5", "v"))
        .collect::<Vec<_>>();
    dots.sort_by_key(|&n| center(n));
    assert_eq!(dots.len(), 3);
    assert!(dots
        .iter()
        .all(|n| n.attribute("data-rv-ways") == Some("1")));
    let axis = |n: Node<'_, '_>| {
        n.first_element_child()
            .unwrap()
            .attribute("cx")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let x = axis(dots[0]);
    assert!(dots.iter().all(|&d| axis(d) == x));
    let owner = dots[0].attribute("data-rv-var").unwrap();
    assert!(dots
        .iter()
        .all(|d| d.attribute("data-rv-var") == Some(owner)));
    let mut rails = marks(&doc, "rail").filter(|n| {
        n.attribute("data-rv-label") == Some("v")
            && n.attribute("data-rv-var") == Some(owner)
            && n.attribute("data-rv-ways") == Some("1")
            && n.children().count() == 3
    });
    for pair in dots.windows(2) {
        let (a, b) = (center(pair[0]), center(pair[1]));
        let rail = rails.next().unwrap();
        assert_eq!(rail.attribute("opacity"), Some("0.32"));
        assert!(!rail.has_attribute("data-rv-state"));
        assert_eq!(rail.attribute("data-tooltip-text"), Some("The if block. push reserves a mutable borrow of v. That borrow ends when push returns."));
        let points = |x: usize| format!("{x},{a} {x},{b}");
        assert!(rail.children().map(|n| n.attribute("points").unwrap()).eq([
            points(x),
            points(x - 2),
            points(x + 2)
        ]));
    }
    assert!(rails.next().is_none());
    assert!(details(dots[1])["items"][0]["fact"]["DirectAt"].is_number());
    let end = marks(&doc, "arrow").find(|&n| at(n, "5", "push")).unwrap();
    assert_eq!(end.attribute("data-rv-event"), Some("end_borrow"));
    assert_eq!(end.attribute("data-rv-ways"), Some("1"));
    let fact = &details(end)["items"][0]["fact"];
    let release = fact["ReleaseAt"].as_array().unwrap();
    assert_eq!(release.len(), 2);
    let issue = &details(dots[0])["items"][0]["fact"]["At"];
    assert_eq!(issue[0], release[0]);
    assert_eq!(issue[2], "Borrow");
    let src = include_str!("25/reserved_in_arm.rs");
    assert_eq!(
        src.find("v.push").unwrap(),
        release[0].as_u64().unwrap() as usize
    );
    assert_eq!(
        src.find("push").unwrap(),
        release[1].as_u64().unwrap() as usize
    );
    assert_eq!(details(dots[2])["items"][0]["fact"], *fact);
}

#[test]
fn two_borrows_of_one_owner_after_the_join_still_have_two_sites() {
    let page = draw("25/shared_again");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let arrows = marks(&doc, "arrow")
        .filter(|&n| at(n, "9", "x"))
        .collect::<Vec<_>>();
    assert_eq!(arrows.len(), 2);
    assert!(arrows
        .iter()
        .all(|n| n.attribute("data-rv-ways") == Some("3")));
    let distinct = arrows
        .iter()
        .map(|&n| details(n)["items"][0]["fact"]["DirectAt"].as_u64().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(distinct.len(), 2);
    let mut dots = marks(&doc, "dot")
        .filter(|&n| at(n, "9", "x"))
        .map(center)
        .collect::<Vec<_>>();
    dots.sort_unstable();
    assert_eq!(dots.len(), 2);
    double_join_between(&doc, "x", dots[0], dots[1]);
}

#[test]
fn two_ends_share_one_issue_and_link_the_actual_use() {
    let page = draw("26/on_skip");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let before = marks(&doc, "line").find(|&n| at(n, "4", "x")).unwrap();
    assert_eq!(before.attribute("data-tooltip-text"),Some("x is borrowed immutably by r. This borrow ends on L5 or L6. While it’s borrowed, you can only read x or borrow it immutably."));
    let mut ids = BTreeSet::new();
    let mut ends = BTreeSet::new();
    for n in marks(&doc, "arrow").filter(|n| n.attribute("data-rv-event") == Some("end_borrow")) {
        let d = details(n);
        let pair = d["items"][0]["fact"]["ReleaseAt"].as_array().unwrap();
        assert_eq!(pair.len(), 2);
        ids.insert(pair[0].as_u64().unwrap());
        assert!(ends.insert(pair[1].as_u64().unwrap()));
        assert_eq!(n.attribute("data-rv-to-label"), Some("x"));
        if n.attribute("data-rv-ways") == Some("2") {
            assert!(at(n, "5", "r"));
            assert_eq!(
                n.attribute("data-tooltip-text"),
                Some("In this branch, r isn’t used any more, so this immutable borrow of x ends here.")
            );
            assert_eq!(
                d["pieces"],
                json!([[[5, 4, 6]], [[4, 13, 14]], [[4, 8, 9]], [[6, 13, 14]]])
            );
        } else {
            assert!(at(n, "6", "show"));
            assert_eq!(n.attribute("data-rv-ways"), Some("1"));
        }
    }
    assert_eq!((ids.len(), ends.len()), (1, 2));
}

#[test]
fn the_actual_cause_of_loss_survives_the_join() {
    for (file, row, why) in [
        ("26/left_first", "9", "x may have moved on L6"),
        (
            "26/another_borrow",
            "9",
            "x may have been borrowed mutably on L8",
        ),
        ("26/changed", "8", "x may have been borrowed mutably on L6"),
        (
            "26/two_reasons",
            "9",
            "x moved on L6 or was borrowed mutably on L8",
        ),
    ] {
        let page = draw(file);
        let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let after = marks(&doc, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            after.attribute("data-tooltip-text").unwrap(),
            format!("{why}, so you can’t use r.")
        );
        assert_eq!(
            after.attribute("data-rv-state"),
            Some("full_privilege_uninit")
        );
        assert_eq!(after.attribute("data-rv-ways"), Some("3"));
        let name = after.attribute("data-rv-var").unwrap();
        let legs = marks(&doc, "leg")
            .filter(|n| n.attribute("data-rv-var") == Some(name))
            .collect::<Vec<_>>();
        assert_eq!(legs.len(), 2);
        assert!(at(legs[0], "5", "r") && at(legs[1], "7", "r"));
        assert_eq!(legs[0].attribute("data-rv-ways"), Some("1"));
        assert_eq!(legs[1].attribute("data-rv-ways"), Some("2"));
        assert_eq!(
            details(after)["pieces"].as_array().unwrap().len(),
            if file == "26/two_reasons" { 5 } else { 4 }
        );
    }
}

#[test]
fn a_skip_returns_each_issue_once_even_with_two_names() {
    let page = draw("27/pair_of_names");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let skip = marks(&doc, "arrow")
        .filter(|n| {
            n.attribute("data-rv-event") == Some("end_borrow")
                && n.attribute("data-rv-ways") == Some("2")
        })
        .collect::<Vec<_>>();
    assert_eq!(skip.len(), 3);
    let mut issues = BTreeSet::new();
    let mut starts = BTreeSet::new();
    for (i, &end) in skip.iter().enumerate() {
        let d = details(end);
        let names = if i == 2 { "q" } else { "r" };
        assert!(at(end, if i == 0 { "6" } else { "15" }, names));
        assert_eq!(end.attribute("data-rv-to-label"), Some("x"));
        let release = d["items"][0]["fact"]["ReleaseAt"].as_array().unwrap();
        assert!(issues.insert(release[0].as_u64().unwrap()));
        assert_eq!(starts.insert(release[1].as_u64().unwrap()), i < 2);
        assert_eq!(
            d["pieces"].as_array().unwrap().len(),
            if i == 0 { 6 } else { 4 }
        );
    }
    assert_eq!(
        skip[0].attribute("data-tooltip-text"),
        Some("In this branch, r and q aren’t used any more, so this immutable borrow of x ends here.")
    );
    let page = draw("27/read_again");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let mut skip = marks(&doc, "arrow").filter(|n| n.attribute("data-rv-ways") == Some("2"));
    let end = skip.next().unwrap();
    assert!(at(end, "6", "r") && skip.next().is_none());
    assert_eq!(end.attribute("data-tooltip-text"),Some("In this branch, r isn’t used any more, so this immutable borrow of x ends here, but x is still borrowed."));
}

#[test]
fn three_ends_need_three_distinct_links_even_with_a_single_date_shown() {
    let page = draw("27/one_of_three");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let before = marks(&doc, "line").find(|&n| at(n, "6", "x")).unwrap();
    assert!(before
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("This borrow ends on L10 or earlier."));
    let mut links = details(before)["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p[0][0].as_u64().unwrap())
        .collect::<Vec<_>>();
    links.sort_unstable();
    assert_eq!(links, [5, 6, 6, 8, 9, 10]);
    let incoming = marks(&doc, "arrow").filter(|n| {
        n.attribute("data-rv-event") == Some("end_borrow")
            && n.attribute("data-rv-label") == Some("r")
    });
    let mut legs = vec![];
    for n in incoming {
        let d = details(n);
        let first = d["pieces"][0][0][0].as_u64().unwrap();
        legs.push((first, n.attribute("data-rv-ways").unwrap()));
        assert_eq!(d["pieces"][3][0][0], 10);
    }
    assert_eq!(legs, [(8, "1"), (9, "2")]);
}

#[test]
fn two_entrance_arrows_on_the_middle_leg_are_distinct() {
    let page = draw("27/middle_way");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let ends = marks(&doc, "arrow")
        .filter(|n| {
            n.attribute("data-rv-ways") == Some("2")
                && n.attribute("data-rv-event") == Some("end_borrow")
        })
        .collect::<Vec<_>>();
    assert_eq!(ends.len(), 2);
    for (i, (label, row)) in [("r", 11), ("q", 7)].into_iter().enumerate() {
        assert!(at(ends[i], "8", label));
        assert_eq!(details(ends[i])["pieces"][3][0][0], row);
        assert!(!ends[i]
            .attribute("data-tooltip-text")
            .unwrap()
            .contains("still"));
    }
}

#[test]
fn two_alternative_ends_share_one_stem_and_keep_their_own_issues() {
    let page = draw("28/either_owner");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let rows = |n| {
        details(n)["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p[0][0].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    let mut stems = marks(&doc, "stem");
    let stem = stems.next().unwrap();
    assert!(stems.next().is_none());
    assert_eq!(stem.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        stem.attribute("data-tooltip-text"),
        Some("show has returned. One immutable borrow ends here.")
    );
    assert_eq!(rows(stem), [10, 10, 6, 8]);
    let tips = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
        .collect::<Vec<_>>();
    assert_eq!(tips.len(), 2);
    for (tip, (mask, row, x)) in tips.into_iter().zip([("1", 6, "a"), ("2", 8, "b")]) {
        assert_eq!(tip.attribute("data-rv-ways"), Some(mask));
        assert_eq!(
            tip.attribute("data-tooltip-text").unwrap(),
            format!("This immutable borrow of {x} ends here.")
        );
        assert_eq!(rows(tip), [10, row, 10]);
    }
    let answer = |row, x| marks(&doc, "line").find(|&n| at(n, row, x)).unwrap();
    for (name, issue) in [("a", 6), ("b", 8)] {
        let first = answer("9", name);
        assert_eq!(
            first.attribute("data-tooltip-text").unwrap(),
            format!("{name} may be borrowed immutably by r. This borrow ends on L10. While it’s borrowed, you can only read {name} or borrow it immutably.")
        );
        assert_eq!(rows(first), [3, 4, 10, issue]);
        assert!(!answer("10", name)
            .attribute("data-tooltip-text")
            .unwrap()
            .contains("may be"));
    }
    for row in ["9", "10"] {
        let both = answer(row, "r");
        assert_eq!(
            both.attribute("data-tooltip-text"),
            Some("r is an immutable reference to a or b.")
        );
        assert_eq!(rows(both), [4, 3, 3, 6, 8]);
    }
}

#[test]
fn two_issuing_places_do_not_imply_two_different_owners() {
    let page = draw("28/same_address");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "stem").count(), 0);
    for (line, name, call, left, right) in [
        ("9", "a", "10", [6, 13, 14], [8, 13, 14]),
        ("14", "b", "15", [14, 20, 21], [14, 32, 33]),
    ] {
        let mut tips = marks(&doc, "arrow")
            .filter(|&n| at(n, call, "show") && n.attribute("data-rv-event") == Some("end_borrow"));
        let tip = tips.next().unwrap();
        assert!(tips.next().is_none());
        assert_eq!(tip.attribute("data-rv-to-label"), Some(name));
        let mut dots = marks(&doc, "dot").filter(|&n| at(n, call, name));
        let dot = dots.next().unwrap();
        assert!(dots.next().is_none());
        assert_eq!(details(dot), details(tip));
        for m in [dot, tip] {
            assert_eq!(m.attribute("data-rv-ways"), Some("3"));
            let d = details(m);
            assert_eq!(d["items"][0]["pieces"], json!([1, 2, 3, 1, 4, 3]));
            assert_eq!(d["pieces"][1], json!([left]));
            assert_eq!(d["pieces"][3], json!([right]));
            assert_eq!(d["items"][0]["fact"]["ReleaseOn"][2], 1);
            assert_eq!(
                d["items"][0]["text"],
                format!("show has returned, so this immutable borrow of {name} ends here.")
            );
        }
        let read = marks(&doc, "line").find(|&n| at(n, line, name)).unwrap();
        let word = read.attribute("data-tooltip-text").unwrap();
        assert!(!word.contains("may") && word.contains("borrowed"));
        assert_eq!(details(read)["pieces"].as_array().unwrap().len(), 5);
        let addr = marks(&doc, "line").find(|&n| at(n, line, "r")).unwrap();
        assert!(!addr
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(" or "));
        assert_eq!(details(addr)["pieces"].as_array().unwrap().len(), 4);
    }
    let page = draw("27/read_again");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "stem").count(), 0);
}

#[test]
fn partly_missing_and_partly_borrowed_has_both_reasons() {
    let page = draw("28/other_owner");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (name, moved, borrow) in [("a", 9, 6), ("b", 7, 10)] {
        let possible = marks(&doc, "line").find(|&n| at(n, "11", name)).unwrap();
        assert_eq!(possible.attribute("data-tooltip-text").unwrap(),format!("{name} may have moved on L{moved}, so you can’t use {name}. Otherwise, {name} is borrowed immutably by r, so you can’t assign to {name} either. This borrow ends on L12."));
        let d = details(possible);
        assert_eq!(d["pieces"][3][0][0], borrow);
        assert_eq!(d["pieces"][4][0][0], moved);
        let after = marks(&doc, "line").find(|&n| at(n, "12", name)).unwrap();
        let t = after.attribute("data-tooltip-text").unwrap();
        assert!(t.contains("may have moved") && !t.contains("borrowed"));
    }
}

#[test]
fn a_result_column_gets_one_supply_per_arm_and_one_common_use() {
    for (file, row, mask) in [("replace_a_value", "7", "2"), ("close_a_local", "8", "1")] {
        let page = draw(&format!("29/{file}"));
        let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
        let name = "if result";
        let header = marks(&d, "header")
            .find(|n| n.attribute("data-rv-label") == Some(name))
            .unwrap();
        assert_eq!(
            header.attribute("data-tooltip-text"),
            Some(
                "s can still have a value here, so the result of the if expression has a column of its own."
            )
        );
        assert_eq!(
            details(header)["pieces"],
            json!([[[3, 4, 5]], [[3, 8, 10]]])
        );
        assert_eq!(header.attribute("data-rv-label"), Some(name));
        let result = header.attribute("data-rv-var");
        let dots = marks(&d, "dot")
            .filter(|n| n.attribute("data-rv-var") == result)
            .collect::<Vec<_>>();
        assert_eq!(dots.len(), 3);
        assert_eq!(
            dots.iter()
                .map(|n| n.attribute("data-rv-ways").unwrap())
                .collect::<Vec<_>>(),
            ["1", "2", "3"]
        );
        let keyword = [3, 8, 10];
        for dot in &dots {
            assert_eq!(details(*dot)["pieces"][1], json!([keyword]));
            assert!(!dot.has_attribute("data-rv-drop"));
        }
        let join = marks(&d, "fork")
            .find(|n| n.attribute("data-rv-var") == result)
            .unwrap();
        let [base]: [_; 1] = join
            .children()
            .filter(|n| n.has_tag_name("circle"))
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let y = |n: Node<'_, '_>| n.attribute("cy").unwrap().parse::<usize>().unwrap();
        for (i, dot) in dots.iter().enumerate() {
            assert_eq!(y(dot.first_element_child().unwrap()) < y(base), i < 2);
        }
        let write = marks(&d, "dot").find(|&n| at(n, row, "s")).unwrap();
        assert_eq!(write.attribute("data-rv-drop"), Some("may"));
        assert_eq!(write.attribute("data-rv-drop-ways"), Some(mask));
        assert_eq!(write.attribute("data-tooltip-text"),Some("If s still owns a String, that String is dropped first. Then the result moves into s."));
        assert_eq!(
            marks(&d, "arrow")
                .filter(|n| n.attribute("data-rv-to") == result)
                .count(),
            2
        );
        assert_eq!(
            marks(&d, "arrow")
                .filter(|n| n.attribute("data-rv-var") == result)
                .count(),
            1
        );
        assert!(marks(&d, "line").all(|n| n.attribute("data-rv-var") != result));
    }
}

#[test]
fn the_assignment_line_remembers_whether_the_place_ever_held_a_value() {
    let page = draw("29/may_have_one");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let line = marks(&d, "line").find(|&n| at(n, "8", "s")).unwrap();
    assert_eq!(
        line.attribute("data-tooltip-text"),
        Some("s may have no value yet, so you can’t use s until you assign it a new value.")
    );
    let write = marks(&d, "dot").find(|&n| at(n, "9", "s")).unwrap();
    assert_eq!(write.attribute("data-rv-ways"), Some("f"));
    assert_eq!(write.attribute("data-rv-drop-ways"), Some("3"));
    assert_eq!(
        write.attribute("data-tooltip-text"),
        Some("If s owns a String, that String is dropped first. Then the result moves into s.")
    );
}

#[test]
fn a_computed_result_does_not_claim_a_move_from_an_integer() {
    let page = draw("29/replace_number");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&d, "dot").any(|n| at(n, "4", "if result")
        && n.attribute("data-tooltip-text") == Some("The if block supplies an i32.")));
    assert!(marks(&d, "dot").any(|n| at(n, "7", "i")
        && n.attribute("data-tooltip-text")
            == Some("The value of the if expression is assigned to i.")));
    assert!(marks(&d, "dot").any(|n| at(n, "13", "x")
        && n.attribute("data-tooltip-text")
            == Some("The value of the match expression is assigned to x.")));
    assert!(marks(&d, "dot").all(|n| !n.has_attribute("data-rv-drop")));
}

#[test]
fn an_empty_name_can_share_a_column_with_the_waiting_result() {
    let page = draw("29/first_receipt");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&d, "temporary").count(), 0);
    assert!(
        marks(&d, "header").all(|n| details(n)["items"][0]["fact"].get("ResultColumn").is_none())
    );
    let dot = |row, s| marks(&d, "dot").find(|&n| at(n, row, s)).unwrap();
    let label = |n: Node<'_, '_>| n.attribute("data-tooltip-text").unwrap().to_owned();
    let y = |n: Node<'_, '_>| {
        n.first_element_child()
            .unwrap()
            .attribute("cy")
            .unwrap()
            .parse::<usize>()
            .unwrap()
    };
    let direct = dot("5", "s");
    assert_eq!(label(direct), "t moves into s.");
    assert!(y(direct) < y(dot("6", "b")));
    let pending = dot("15", "s");
    assert_eq!(
        label(pending),
        "t moves into the result of the if expression."
    );
    assert_eq!(
        pending.first_element_child().unwrap().attribute("fill"),
        Some("var(--rv-arrow)")
    );
    let write = dot("18", "s");
    assert_eq!(label(write), "The value of the if expression moves into s.");
    assert!(y(pending) < y(dot("16", "b")) && y(dot("16", "b")) < y(write));
    assert_eq!(write.attribute("data-rv-ways"), Some("3"));
    assert!(marks(&d, "arrow").all(|n| !at(n, "18", "s")));
    assert!(
        marks(&d, "leg").any(|n| n.attribute("data-rv-label") == Some("s")
            && n.children()
                .any(|l| l.attribute("data-rv-state") == Some("result")
                    && l.attribute("stroke") == Some("var(--rv-arrow)")))
    );
}

#[test]
fn look_for_an_old_value_throughout_the_expression() {
    let page = draw("29/vacant_again");
    let d = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let [header]: [_; 1] = marks(&d, "header")
        .filter(|n| n.attribute("data-rv-label") == Some("if result"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(
        header.attribute("data-tooltip-text"),
        Some(
            "s can have a value here, so the result of the if expression has a column of its own."
        )
    );
    assert_eq!(
        details(header)["pieces"],
        json!([[[9, 4, 5]], [[9, 8, 10]], [[10, 8, 9]]])
    );
    assert!(marks(&d, "dot").all(|n| !at(n, "4", "if result")));
    assert!(marks(&d, "dot").any(|n| at(n, "11", "if result")));
    let install = marks(&d, "dot").find(|&n| at(n, "14", "s")).unwrap();
    assert_eq!(install.attribute("data-rv-drop-ways"), Some("1"));
    assert_eq!(
        install.attribute("data-tooltip-text"),
        Some("If s owns a String, that String is dropped first. Then the result moves into s.")
    );
}

#[test]
fn an_earlier_last_read_needs_a_qualification() {
    let p = draw("29/last_on_a_leg");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, qualifier) in [
        ("5", "In this branch, "),
        ("14", "In this branch, "),
        ("16", ""),
    ] {
        let arrow = marks(&d, "arrow")
            .find(|&n| at(n, row, "r") && n.attribute("data-rv-event") == Some("end_borrow"))
            .unwrap();
        assert_eq!(
            arrow.attribute("data-tooltip-text").unwrap(),
            format!(
                "{qualifier}r isn’t used after L{row}, so this immutable borrow of x ends here."
            )
        );
    }
}

#[test]
fn one_description_keeps_both_mutable_borrow_sites() {
    for (example, row, phrase, count) in [
        ("one_verb", "4", "was borrowed mutably on L4", 5),
        ("one_verb", "13", "was borrowed mutably on L10 or L12", 5),
        (
            "may_change",
            "9",
            "may have been borrowed mutably on L5 or L7 or moved on L6",
            6,
        ),
    ] {
        let p = draw(&format!("29/{example}"));
        let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let line = marks(&d, "line").find(|&n| at(n, row, "r")).unwrap();
        assert_eq!(
            line.attribute("data-tooltip-text").unwrap(),
            format!("x {phrase}, so you can’t use r.")
        );
        assert_eq!(details(line)["pieces"].as_array().unwrap().len(), count);
    }
}

#[test]
fn follow_a_copy_all_the_way_to_the_address() {
    let p = draw("29/where_q_came_from");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let sources = |line| {
        let mark = marks(&d, "line").find(|&n| at(n, line, "x")).unwrap();
        let mut links = details(mark)["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p[0][0].as_u64().unwrap(), p[0][1].as_u64().unwrap()))
            .collect::<Vec<_>>();
        links.sort_unstable();
        links
    };
    assert_eq!(
        sources("4"),
        [(2, 19), (3, 8), (3, 13), (4, 8), (4, 12), (5, 4), (6, 8)]
    );
    assert_eq!(
        sources("12"),
        [(10, 18), (12, 8), (12, 13), (13, 4), (14, 8)]
    );
    let p = draw("29/waiting_copy");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let held = marks(&d, "line").find(|&n| at(n, "7", "x")).unwrap();
    let links = details(held);
    for row in 3..=5 {
        assert_eq!(
            links["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p[0][0] == row)
                .count(),
            2
        );
    }
}

#[test]
fn both_chosen_and_waiting_operands_are_drawn() {
    let p = draw("29/in_an_argument");
    assert!(p.get("notes").is_none());
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true && r["notice"].is_null()));
    let p = draw("29/two_places");
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["drawn"] == true && r["notice"].is_null()));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "dot").any(|n| at(n, "13", "r")));
}

#[test]
fn a_reference_can_be_lost_at_an_installation_with_no_drop() {
    let p = draw("29/flip");
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|d| d["drawn"] == true));
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(marks(&doc, "fork").all(|n| n.attribute("data-rv-label") != Some("r")));
    let dest = marks(&doc, "dot").find(|&n| at(n, "12", "c")).unwrap();
    assert!(!dest.has_attribute("data-rv-drop"));
    let old = marks(&doc, "line").find(|&n| at(n, "12", "r")).unwrap();
    assert_eq!(old.attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        old.attribute("data-rv-state"),
        Some("full_privilege_uninit")
    );
    assert!(old
        .attribute("data-tooltip-text")
        .unwrap()
        .contains("c was reassigned on L12"));
    assert_eq!(details(old)["pieces"][3], json!([[8, 4, 5]]));
    for example in [
        "count_again",
        "ticket_back",
        "which_assignment",
        "when_s_changes",
    ] {
        let p = draw(&format!("29/{example}"));
        assert!(p["inventory"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["drawn"] == true));
    }
}

#[test]
fn the_cause_names_the_left_side_even_when_the_dot_is_on_a_later_row() {
    let p = draw("29/two_rows");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (after, operation, slot, anchor) in [
        ("7", "6", "x", json!([5, 8, 9])),
        ("13", "13", "n", json!([12, 4, 5])),
    ] {
        let lost = marks(&d, "line").find(|&n| at(n, after, "r")).unwrap();
        assert_eq!(details(lost)["pieces"][3][0], anchor);
        let expected = format!("reassigned on L{operation}");
        assert!(lost
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(&expected));
        let dots = marks(&d, "dot")
            .filter(|&n| at(n, operation, slot))
            .collect::<Vec<_>>();
        assert_eq!(dots.len(), if slot == "x" { 2 } else { 1 });
        let dot = *dots.last().unwrap();
        assert_eq!(details(dot)["pieces"][usize::from(slot == "n")][0], anchor);
        assert_eq!(dot.has_attribute("data-rv-drop"), slot == "x");
    }
}

#[test]
fn the_reservation_explains_the_older_borrow_and_links_its_last_use() {
    let p = draw("29/until_its_turn");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for kind in ["dot", "arrow"] {
        let mark = marks(&d, kind)
            .find(|&n| {
                at(n, "7", "v")
                    && n.attribute("data-tooltip-text")
                        .unwrap()
                        .starts_with("push reserves")
            })
            .unwrap();
        assert_eq!(mark.attribute("data-tooltip-text"),Some("push reserves a mutable borrow of v. That’s allowed while r borrows v, because this immutable borrow ends before push uses its mutable borrow."));
        let links = &details(mark)["pieces"];
        assert_eq!(
            links,
            &json!([
                [[7, 8, 9]],
                [[7, 10, 14]],
                [[7, 20, 21]],
                [[7, 15, 19]],
                [[5, 13, 14]],
                [[5, 8, 9]]
            ])
        );
    }
    let p = draw("29/two_waiting");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let mut found = 0;
    for m in marks(&d, "arrow").filter(|n| {
        n.attribute("data-tooltip-text")
            .unwrap()
            .contains("while r and q borrow v")
    }) {
        assert!(m
            .attribute("data-tooltip-text")
            .unwrap()
            .contains(if found == 0 {
                "this immutable borrow ends before push uses its mutable borrow"
            } else {
                "both immutable borrows end before push uses its mutable borrow"
            }));
        found += 1;
    }
    assert_eq!(found, 2);
}

#[test]
fn a_grey_heading_explains_occupancy_while_a_triangle_tells_of_a_drop() {
    let p = draw("29/a_column_for_the_result");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let heads = marks(&d, "header")
        .filter(|n| {
            details(*n)["items"][0]["fact"]
                .get("ResultColumn")
                .is_some()
        })
        .collect::<Vec<_>>();
    assert_eq!(heads.len(), 3);
    for (i, (keyword, start, row, mask)) in [
        ("if", 3, "3", None),
        ("if", 7, "12", Some("1")),
        ("match", 16, "19", Some("3")),
    ]
    .into_iter()
    .enumerate()
    {
        let h = heads[i];
        let why = format!(
            "s can still have a value here, so the result of the {keyword} expression has a column of its own."
        );
        assert_eq!(h.attribute("data-tooltip-text"), Some(why.as_str()));
        assert_eq!(
            details(h)["pieces"],
            json!([[[start, 4, 5]], [[start, 8, 8 + keyword.len()]]])
        );
        let s = marks(&d, "dot")
            .filter(|&n| at(n, row, "s"))
            .last()
            .unwrap();
        assert_eq!(s.attribute("data-rv-drop-ways"), mask);
        let words = details(s);
        let items = words["items"].as_array().unwrap();
        assert_eq!(items.len(), 1 + usize::from(mask.is_some()));
        if let Some(mask) = mask {
            assert_eq!(items[0]["fact"]["Prior"], items[1]["fact"]["At"][0]);
            assert_eq!(items[1]["fact"]["At"][2], "Write");
            assert_eq!(items[0]["pieces"], json!([1]));
            assert_eq!(items[1]["pieces"], json!([1, 2]));
            assert_eq!(
                items[0]["text"],
                if mask == "1" {
                    "If s still owns a String, that String is dropped first."
                } else {
                    "The old String of s is dropped."
                }
            );
            assert_eq!(items[1]["text"], "Then the result moves into s.");
        } else {
            assert_eq!(
                items[0]["text"],
                "The value of the if expression moves into s."
            );
        }
    }
    let p = draw("29/starts_empty");
    let d = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let [result]: [_; 1] = marks(&d, "header")
        .filter(|n| n.attribute("data-rv-label") == Some("if result"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_eq!(
        details(result)["pieces"],
        json!([[[4, 4, 5]], [[4, 8, 10]], [[5, 8, 9]], [[8, 8, 9]]])
    );
    assert!(result
        .attribute("data-tooltip-text")
        .unwrap()
        .starts_with("s can have"));
}

#[test]
fn nested_field_tests_keep_their_own_binding_notice() {
    let p = draw("113/subtests");
    assert_eq!(
        p["notes"],
        json!([
            "Not drawn, because this version doesn’t show a name bound this way: `named`.",
            "Not drawn, because this version doesn’t show a test on a field in a pattern: `test`."
        ])
    );
    assert_eq!(p["inventory"][2]["drawn"], true);
    let q = draw("29/with_a_field");
    assert!(q["notes"].is_null());
    let doc = Document::parse(q["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(
        marks(&doc, "arrow")
            .filter(|m| m.attribute("data-rv-to-label") == Some("text"))
            .count(),
        1
    );
}

#[test]
fn four_operands_for_the_same_call_on_one_row_keep_their_own_support() {
    let p = draw("30/one_row_arguments");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for row in ["5", "9"] {
        let signs = marks(&doc, "fn")
            .filter(|&n| at(n, row, "two"))
            .collect::<Vec<_>>();
        assert_eq!(signs.len(), 4);
        let mut sites = BTreeSet::new();
        let mut calls = BTreeSet::new();
        for (s, ways) in signs.iter().zip(["3", "c", "5", "a"]) {
            let word = match (row, ways) {
                ("5", "3" | "5") => "The if block supplies a u8 to two.",
                ("5", "c" | "a") => "The else branch supplies a u8 to two.",
                ("9", _) => "n is copied into two.",
                _ => unreachable!(),
            };
            assert_eq!(s.attribute("data-rv-ways"), Some(ways));
            assert_eq!(s.attribute("data-tooltip-text"), Some(word));
            let d = details(*s);
            assert_eq!(d["pieces"].as_array().unwrap().len(), 2);
            calls.insert(d["pieces"][1].to_string());
            assert!(sites.insert(d["pieces"][0].to_string()));
        }
        assert_eq!(calls.len(), 1);
    }
    assert_eq!(marks(&doc, "temporary").count(), 0);
}

#[test]
fn chosen_arguments_link_both_the_use_and_the_callee() {
    let p = draw("30/take_a_choice");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, name, ways) in [("6", "x", "1"), ("8", "y", "2")] {
        let sign = marks(&doc, "fn").find(|&n| at(n, row, "take")).unwrap();
        let arrow = marks(&doc, "arrow").find(|&n| at(n, row, name)).unwrap();
        assert_eq!(details(sign), details(arrow));
        assert_eq!(sign.attribute("data-rv-ways"), Some(ways));
        assert_eq!(details(sign)["pieces"][1], json!([[5, 4, 8]]));
    }
    assert_eq!(marks(&doc, "temporary").count(), 0);
}

#[test]
fn a_waiting_argument_does_not_occupy_its_previous_name() {
    let p = draw("30/refill_argument");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let write = marks(&doc, "dot").find(|&n| at(n, "8", "s")).unwrap();
    assert_eq!(write.attribute("data-rv-ways"), Some("3"));
    assert_eq!(write.attribute("data-rv-drop-ways"), Some("2"));
    let p = draw("30/earlier_input");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "temporary").count(), 0);
    assert!(doc
        .descendants()
        .any(|n| n.attribute("data-rv-state") == Some("result")
            && n.attribute("data-rv-label") == Some("s")));
}

#[test]
fn both_arms_give_their_address_to_one_occurrence_of_r() {
    let page = draw("31/first_pointer");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let supplying = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-to-label") == Some("r"))
        .collect::<Vec<_>>();
    assert_eq!(supplying.len(), 2);
    for (n, (leg, owner, row)) in supplying.into_iter().zip([("1", "a", 6), ("2", "b", 8)]) {
        assert_eq!(n.attribute("data-rv-event"), Some("borrow"));
        assert_eq!(n.attribute("data-rv-ways"), Some(leg));
        assert_eq!(n.attribute("data-rv-label"), Some(owner));
        assert_eq!(details(n)["pieces"], json!([[[row, 9, 10]], [[5, 4, 5]]]));
    }
    let holder = marks(&doc, "fork")
        .find(|n| n.attribute("data-rv-label") == Some("r"))
        .unwrap();
    assert_eq!(holder.children().filter(|n| n.is_element()).count(), 2);
    let visits = marks(&doc, "line")
        .filter(|n| n.attribute("data-rv-label") == Some("r"))
        .map(|n| {
            (
                n.attribute("data-rv-line").unwrap(),
                n.attribute("data-rv-ways").unwrap(),
                n.attribute("data-rv-state").unwrap(),
            )
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        visits,
        std::collections::BTreeSet::from([
            ("4", "3", "full_privilege_uninit"),
            ("5", "1", "full_privilege_uninit"),
            ("7", "2", "full_privilege_uninit"),
            ("9", "3", "partial_privilege"),
            ("10", "3", "partial_privilege"),
        ])
    );
    assert_eq!(marks(&doc, "stem").count(), 1);
    assert_eq!(
        marks(&doc, "arrow")
            .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
            .count(),
        2
    );
}

#[test]
fn the_temporary_has_only_the_rings_it_reaches() {
    for (example, test, ends) in [
        ("two_endings", "if let", vec![("8", "1"), ("8", "2")]),
        ("one_ending", "match", vec![("11", "3")]),
    ] {
        let p = draw(&format!("32/{example}"));
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let temp = |n: &Node<'_, '_>| n.attribute("data-rv-label") == Some("get result");
        let headers = marks(&doc, "header").filter(temp).collect::<Vec<_>>();
        assert_eq!(headers.len(), 1);
        assert_eq!(
            details(headers[0])["items"][0]["text"],
            format!("The result of get is a temporary. The {test} tests this value.")
        );
        let incoming = marks(&doc, "arrow")
            .find(|n| n.attribute("data-rv-to-label") == Some("get result"))
            .unwrap();
        assert!(at(incoming, "6", "get"));
        assert_eq!(
            details(incoming)["items"][0]["text"],
            format!("get returns an Option<String>. The {test} checks its variant.")
        );
        assert_eq!(details(incoming)["pieces"].as_array().unwrap().len(), 2);
        let rings = marks(&doc, "fork")
            .filter(temp)
            .map(|g| g.children().count())
            .collect::<Vec<_>>();
        let slopes = marks(&doc, "leg")
            .filter(temp)
            .map(|g| g.children().count())
            .collect::<Vec<_>>();
        if test == "if let" {
            assert_eq!(rings, [1]);
            assert_eq!(slopes, [1, 1]);
        } else {
            assert!(rings.is_empty() && slopes.is_empty());
        }
        assert!(marks(&doc, "fork")
            .any(|n| n.attribute("data-rv-label") == Some("t") && n.children().count() == 2));
        let drops = marks(&doc, "dot")
            .filter(temp)
            .filter(|n| n.has_attribute("data-rv-drop"))
            .collect::<Vec<_>>();
        assert_eq!(drops.len(), ends.len());
        let mut keys = BTreeSet::new();
        for (n, (row, ways)) in drops.iter().zip(ends) {
            let d = details(*n);
            assert!(keys.insert(d["items"][0]["fact"].to_string()));
            assert_eq!(d["pieces"][0], details(incoming)["pieces"][0]);
            assert_eq!(
                d["items"][0]["text"],
                "The temporary holding the result of get is dropped here."
            );
            assert_eq!(n.attribute("data-rv-line"), Some(row));
            assert_eq!(n.attribute("data-rv-drop"), Some("true"));
            assert_eq!(n.attribute("data-rv-drop-ways"), Some(ways));
            assert_eq!(n.attribute("data-rv-ways"), Some(ways));
        }
    }
}

#[test]
fn inner_and_outer_temporaries_have_separate_columns() {
    let p = draw("32/two_temporaries");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let labels = marks(&doc, "header")
        .filter(|n| !details(*n)["items"][0]["fact"]["TestColumn"].is_null())
        .map(|n| n.attribute("data-rv-label").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(labels, ["get result", "get result₂"]);
    for (label, line, ways) in [("get result", "11", "7"), ("get result₂", "9", "3")] {
        let drop = marks(&doc, "dot").find(|&n| at(n, line, label)).unwrap();
        assert_eq!(drop.attribute("data-rv-drop-ways"), Some(ways));
    }
}

#[test]
fn one_sign_for_a_call_with_only_a_discriminant_test() {
    let p = draw("32/just_the_variant");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "header").count(), 0);
    for (name, line, text) in [
        (
            "today",
            "7",
            "today returns a Shift. The match checks its variant.",
        ),
        (
            "number",
            "14",
            "number returns an Option<u8>. The if let checks its variant.",
        ),
    ] {
        let signs = marks(&doc, "fn")
            .filter(|&n| at(n, line, name))
            .collect::<Vec<_>>();
        assert_eq!(signs.len(), 1);
        let d = details(signs[0]);
        assert_eq!(d["items"][0]["text"], text);
        assert_eq!(d["pieces"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn a_lone_wildcard_links_the_name_and_the_pattern_and_needs_no_fork() {
    let p = draw("33/through_a_group");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let a = marks(&doc, "dot").find(|&n| at(n, "6", "a")).unwrap();
    assert_eq!(details(a)["pieces"], json!([[[6, 8, 9]], [[8, 9, 10]]]));
    assert_eq!(
        a.attribute("data-tooltip-text"),
        Some("This pattern doesn’t read a.")
    );
    assert_eq!(marks(&doc, "fork").count(), 1);
    let p = draw("33/already_gone");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let dots = marks(&doc, "dot")
        .filter(|n| n.attribute("data-tooltip-text") == Some("This pattern doesn’t read s."))
        .collect::<Vec<_>>();
    assert_eq!(dots.len(), 3);
    assert_eq!(dots[1].attribute("data-rv-ways"), Some("3"));
    assert_eq!(
        details(dots[1])["pieces"],
        json!([[[13, 10, 11]], [[14, 8, 9]]])
    );
    assert_eq!(marks(&doc, "leg").count(), 2);
    let triangle = marks(&doc, "dot").find(|&n| at(n, "16", "s")).unwrap();
    assert_eq!(triangle.attribute("data-rv-drop-ways"), Some("2"));
}

#[test]
fn the_mention_of_a_pointer_can_be_the_end_of_a_borrow() {
    let p = draw("33/still_needed");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let ends = marks(&doc, "arrow")
        .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
        .collect::<Vec<_>>();
    assert_eq!(ends.len(), 3);
    for line in ["6", "13"] {
        let on = |n: Node<'_, '_>| at(n, line, "r");
        let dot = marks(&doc, "dot")
            .find(|&n| {
                on(n)
                    && n.attribute("data-tooltip-text")
                        .unwrap()
                        .contains("The reference still has to be valid here.")
            })
            .unwrap();
        let end = ends.iter().copied().find(|&n| on(n)).unwrap();
        assert_eq!(details(end)["pieces"][0], details(dot)["pieces"][0]);
    }
}

#[test]
fn the_result_can_carry_the_only_join() {
    for (example, label, rings, count) in [
        ("34/one_join", "n", 1, 2),
        ("34/one_join", "if result", 1, 2),
        ("34/join_twice", "n", 2, 4),
        ("34/eight_values", "n", 1, 8),
        ("34/shared_height", "s", 2, 4),
        ("29/flip", "if result", 1, 2),
        ("23/choose_one", "z", 1, 2),
    ] {
        let p = draw(example);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        assert!(
            !doc.descendants()
                .any(|n| n.has_attribute("data-rv-control")),
            "{example}"
        );
        let selected = |n: &Node| n.attribute("data-rv-label") == Some(label);
        let joins = marks(&doc, "fork")
            .filter(selected)
            .map(|n| n.children().count())
            .collect::<Vec<_>>();
        assert_eq!(joins, vec![1; rings], "{example} {label}");
        let legs = marks(&doc, "leg").filter(selected).collect::<Vec<_>>();
        assert_eq!(legs.len(), count);
        for leg in legs {
            assert_eq!(leg.children().count(), 1);
            // Each grey result has one stroke. An immutable name
            // has two. Their two short vertical ends are on
            // opposite sides, so read the common height from both.
            let mut strokes: Vec<_> = leg
                .descendants()
                .filter(|n| n.has_tag_name("polyline") && n.attribute("class") != Some("hit"))
                .map(|line| {
                    line.attribute("points")
                        .unwrap()
                        .split_whitespace()
                        .map(|p| p.split_once(',').unwrap().1.parse::<usize>().unwrap())
                        .collect::<Vec<_>>()
                })
                .collect();
            let start = strokes.iter().map(|line| line[0]).max().unwrap();
            let end = start + 16 + 36 * if count == 8 { 2 } else { 0 };
            if label == "if result" {
                assert_eq!(strokes, [vec![start, end]]);
            } else {
                strokes.sort();
                assert_eq!(
                    strokes,
                    [
                        vec![start - 2, end - 2, end],
                        vec![start, start + 2, end + 2],
                    ]
                );
            }
        }
    }
}

#[test]
fn bare_forks_belong_to_choices_without_a_join_and_the_paths_between_them() {
    for (example, bare, others) in [
        ("34/one_join", 0, 2),
        ("34/no_new_value", 1, 2),
        ("34/middle_choice", 4, 2),
        ("34/only_a_test", 2, 1),
        ("34/short_calculation", 0, 5),
    ] {
        let p = draw(example);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let plain = marks(&doc, "fork")
            .filter(|n| n.has_attribute("data-rv-control"))
            .collect::<Vec<_>>();
        assert_eq!(plain.len(), bare, "{example}");
        assert_eq!(marks(&doc, "fork").count(), bare + others, "{example}");
        for fork in plain {
            assert_eq!(fork.children().count(), 2);
            if example == "34/no_new_value" {
                // Only the inner if is bare.
                assert_eq!(fork.attribute("data-rv-ways"), Some("3"));
            }
        }
    }
}

#[test]
fn the_wire_limit_applies_to_whole_checked_pages() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("wire.rs");
    let body = |n| {
        (0..n)
            .map(|i| format!("let π_{i} = {i};\n"))
            .collect::<String>()
    };
    let write = |a, b| {
        std::fs::write(&path,
        format!("fn left(x: String) {{}}\nfn bigger() {{\n{}}}\nfn big() {{\n{}}}\nfn right(y: i32) {{}}", body(a), body(b))).unwrap()
    };
    let send = |limit| super::driver("page", &path, &[], super::EDITION, Some(limit));
    let receive = |limit, decisions: [&str; 4]| {
        let reply = send(limit);
        assert!(
            reply.status.success(),
            "{}",
            String::from_utf8_lossy(&reply.stderr)
        );
        assert_eq!(reply.stdout.last(), Some(&b'\n'));
        assert!(reply.stdout.len() <= limit);
        let page: Value = serde_json::from_slice(&reply.stdout).unwrap();
        let items = page["inventory"].as_array().unwrap();
        assert_eq!(items.len(), decisions.len());
        for (r, dimension) in items.iter().zip(decisions) {
            if dimension.is_empty() {
                assert_eq!(r["drawn"], true);
            } else {
                assert_eq!(r["dimension"], dimension);
                assert_eq!(r["drawn"], false);
                assert_eq!(r["notice"], "PageLimit");
                assert!(r["measured"].as_u64().unwrap() > r["limit"].as_u64().unwrap());
                if dimension == "page" {
                    assert_eq!(r["limit"], limit);
                }
            }
        }
        reply.stdout
    };
    write(32, 24);
    let all = receive(4 * 1024 * 1024, [""; 4]);
    assert_eq!(receive(all.len(), [""; 4]), all);
    let one = receive(all.len() - 1, ["", "page", "", ""]);
    receive(one.len() - 1, ["", "page", "page", ""]);
    let none = send(1);
    assert!(!none.status.success() && none.stdout.is_empty());
    assert!(String::from_utf8_lossy(&none.stderr).contains("fit this example on one page"));
    write(190, 3);
    receive(4 * 1024 * 1024, ["", "marks", "", ""]);
}

#[test]
fn a_type_path_can_be_ambiguous_even_when_only_one_type_is_used() {
    let page = draw("15/type_names");
    let timeline = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let text = timeline
        .descendants()
        .filter_map(|node| node.attribute("data-tooltip-text"))
        .collect::<Vec<_>>()
        .join("\n");
    for label in [
        "a: m::X (L8), which can be moved.",
        "b: m::X (L4), which can be moved.",
        "pair: (m::X (L8), Option<m::X (L4)>), which can be moved.",
        "borrow: &(m::X (L8), Option<m::X (L4)>), which can be copied.",
        "x: m::X (L8), which can be moved.",
        "y: &m::X (L4), which can be copied.",
        "first: n::E (L26, C44), which can be moved.",
        "second: n::E (L26, C18), which can be moved.",
    ] {
        assert!(text.contains(label), "missing {label}\n{text}");
    }
}

#[test]
fn a_scalar_uses_the_written_sign_and_only_a_bare_field_can_be_silent() {
    let p = draw("15/immediates");
    assert!(p.get("notes").is_none(), "{}", p["notes"]);
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for (line, start, end) in [(4, 6, 25), (8, 14, 18)] {
        let arrow = marks(&doc, "arrow")
            .find(|&n| at(n, &line.to_string(), "literal"))
            .unwrap();
        assert_eq!(details(arrow)["pieces"], json!([[[line, start, end]]]));
    }
    let mut paid = BTreeSet::new();
    for n in doc
        .descendants()
        .filter(|n| n.has_attribute("data-rv-details"))
    {
        for item in details(n)["items"].as_array().unwrap() {
            if let Some(pos) = item["fact"]["Element"][1].as_u64() {
                paid.insert(pos);
            }
        }
    }
    assert_eq!(paid, BTreeSet::from([4, 5, 6, 7]));
    let link = marks(&doc, "arrow")
        .find(|n| {
            n.attribute("data-tooltip-text")
                == Some("println! has returned, so this immutable borrow of s ends here.")
        })
        .unwrap();
    assert_eq!(
        details(link)["pieces"],
        json!([
            [[21, 4, 12]],
            [[19, 13, 14]],
            [[21, 15, 16]],
            [[21, 19, 20]]
        ])
    );
    assert!(marks(&doc, "temporary")
        .any(|n| n.attribute("data-rv-label") == Some("the temporary Vec<u8>")));
    assert!(marks(&doc, "temporary")
        .any(|n| n.attribute("data-rv-label") == Some("the temporary String₂")));
}

#[test]
fn admitted_invocations_have_an_exact_path_and_input_list() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("invocations.rs");
    std::fs::write(
        &path,
        r##"#![allow(unused)]
use std::eprintln as log;
use std::vec as start;
fn both(a: i32, b: usize, r#type: String) {
    let numbers: Vec<i32> = start /* spare */ ! [ /* empty */ ];
    log /* here */ ! ("{a} {} {name:?}", b, name = r#type,);
    println!();
    eprintln! {}
    let s = std::format!(r#"{a}{b}"#);
    println!("{{{s}}}");
}
fn continued(x: i32) {
    print!("a\\n{x}");
}"##,
    )
    .unwrap();
    let p = output("page", "invocations", &path);
    assert!(p.get("notes").is_none(), "{}", p["notes"]);
    let panel = p["timeline_panel"].as_str().unwrap();
    assert!(panel.contains("an empty Vec&lt;i32&gt;"));
    assert!(panel.contains("log! borrows a"));
    assert!(panel.contains("std::format! moves a String into s"));
}

#[test]
fn a_type_limit_can_be_checked_at_a_signature_or_an_erased_binding() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("capacity.rs");
    let code=format!("#![allow(unused)]\ntype Big=({});\ntype Wide=({});\nfn take(x:Big){{}}\nfn local(){{ let x: Big; }}\nfn many(z:Wide){{}}\nfn next(y: i32){{}}",
        "i32,".repeat(106),"u8,".repeat(4096));
    std::fs::write(&path, code).unwrap();
    let p = output("page", "capacity", &path);
    let entries = p["inventory"].as_array().unwrap();
    for (item, limit) in entries.iter().zip([512, 512, 4096]) {
        assert_eq!(item["dimension"], "type", "{item}");
        assert_eq!(item["limit"], limit);
        assert_eq!(item["notice"], "TooLong");
    }
    assert_eq!(entries[3]["drawn"], true);
}

#[test]
fn refused_hides_keep_the_source_and_print_advice_only_for_authors() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("steps/15/excerpts.rs");
    let out = super::driver("page", &path, &[], "--edition=2024", None);
    let log = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{log}");
    let p: Value = serde_json::from_slice(&out.stdout).unwrap();
    let notes: &Vec<Value> = p["author_warnings"].as_array().unwrap();
    let expected = [8usize, 13, 17, 21, 31, 36, 39, 46, 48];
    assert_eq!(
        notes
            .iter()
            .map(|note| note[0].as_u64().unwrap() as usize)
            .collect::<Vec<_>>(),
        expected,
        "{log}"
    );
    assert_eq!(
        log.lines().filter(|s| s.starts_with("rustviz: ")).count(),
        expected.len(),
        "{log}"
    );
    for row in expected {
        assert!(log.contains(&format!("excerpts.rs:{row}: ")), "{log}");
    }
    let code = p["code_panel"].as_str().unwrap();
    let doc = Document::parse(code).unwrap();
    let lines = doc
        .descendants()
        .filter(|e| e.has_tag_name("text"))
        .map(|line| {
            line.first_element_child()
                .unwrap()
                .next_siblings()
                .skip(1)
                .flat_map(|e| e.descendants())
                .filter(|e| e.is_text())
                .map(|e| e.text().unwrap())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    let visible = include_str!("15/excerpts.rs")
        .split('\n')
        .enumerate()
        .map(|(i, line)| {
            if expected.contains(&(i + 1)) || i + 1 == 41 {
                line.rsplit_once("//").unwrap().0
            } else {
                line
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(lines, visible);
    let records = p["inventory"].as_array().unwrap();
    for (name, line) in [("prefix", 41), ("prefix::child", 41)] {
        let entry = records.iter().find(|e| e["name"] == name).unwrap();
        assert_eq!(entry["decision"], "Author");
        assert_eq!(entry["line"], line);
        assert_eq!(entry["hidden"], false);
        assert!(entry["notice"].is_null());
    }
    assert_eq!(
        records.iter().filter(|e| e["decision"] == "Author").count(),
        2
    );
    let art = p["timeline_panel"].as_str().unwrap();
    assert!(art.contains("t is copied into u."), "{:?}", p["notes"]);
    assert!(art.contains("ferry moves a String into take."));
    assert!(!art.contains("rustviz:"));
    let checked = super::trace("checked", "15/excerpts");
    let child = checked
        .iter()
        .find(|e| e["name"] == "prefix::child")
        .unwrap();
    assert_eq!(child["decision"], "Inside");
    assert!(child["proof"]["Ok"].is_object());
}

#[test]
fn an_arm_name_in_two_visible_declarations_does_not_hide_another_notice() {
    let page = draw("15/notice_names");
    let notes = page["notes"].as_array().unwrap();
    let notice = notes
        .iter()
        .filter_map(Value::as_str)
        .find(|s| s.contains("block on the right"))
        .unwrap();
    assert!(notice.contains("f::g (L6)") && notice.contains("same::g (L9, C41)"));
    let columns = page["timeline_panel"].as_str().unwrap();
    assert!(columns.contains("value: bool,"), "{notes:?}");
    assert!(notes
        .iter()
        .filter_map(Value::as_str)
        .all(|s| !s.contains("f::g (L5)") && !s.contains("same::g (L9, C6)")));
}

#[test]
fn same_path_notices_distinguish_visible_declarations_even_with_one_refusal() {
    let page = draw("111/homonyms");
    let notes = page["notes"].as_array().unwrap();
    let find = |why: &str| {
        notes
            .iter()
            .filter_map(Value::as_str)
            .find(|s| s.contains(why))
            .unwrap()
    };
    let a = find("show loops");
    let b = find("block on the right");
    for dated in [
        "f::g (L5)",
        "same::g (L9, C6)",
        "either::g (L13)",
        "masked::g (L17)",
    ] {
        assert!(a.contains(dated) && !b.contains(dated), "{notes:?}");
    }
    for dated in ["f::g (L6)", "same::g (L9, C41)"] {
        assert!(b.contains(dated) && !a.contains(dated), "{notes:?}");
    }
    assert!(!a.contains("(L12)") && !a.contains("(L16)"));
    let art = page["timeline_panel"].as_str().unwrap();
    assert!(art.contains("x: i32, which can be copied."));
}

#[test]
fn skip_is_closed_under_every_mark_link_and_name() {
    let p = draw("15/groups");
    let inventory = p["inventory"].as_array().unwrap();
    assert!(
        inventory.iter().all(|f| f["drawn"] == true),
        "{:?}",
        p["notes"]
    );
    let warnings = p["author_warnings"].as_array().unwrap();
    let rows: Vec<_> = warnings
        .iter()
        .map(|w| {
            assert!(w[1].as_str().unwrap().contains("needed elsewhere"));
            w[0].as_u64().unwrap()
        })
        .collect();
    assert_eq!(rows, [14, 19, 23, 24, 33, 38, 39, 51, 61, 66, 77]);
    let code = Document::parse(p["code_panel"].as_str().unwrap()).unwrap();
    for row in [8, 9, 28, 44, 45, 46, 47, 56, 71, 72, 82] {
        let line = marks(&code, "code_line")
            .find(|e| e.attribute("data-rv-line").unwrap() == row.to_string())
            .unwrap();
        assert!(
            line.descendants().all(|e| !e.has_attribute("data-hash")),
            "name still coloured at {row}"
        );
    }
    let timeline = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let group = |name| {
        let who = inventory.iter().find(|f| f["name"] == name).unwrap()["owner"].to_string();
        timeline
            .descendants()
            .find(|e| e.attribute("data-rv-owner") == Some(&who))
            .unwrap()
    };
    for (name, labels) in [
        ("independent", "x y"),
        ("joint", "x t"),
        ("forward", "t"),
        ("chain", "s a b"),
        ("order", "x"),
        ("names", "x₁ x₂"),
        ("captured", "s r q"),
        ("together", ""),
        ("pair", "x t"),
        ("disjoint", "k"),
        ("preserved", "p"),
        ("arithmetic", "n"),
        ("diamonds", "s"),
        ("alone", "a"),
        ("free", "x w"),
    ] {
        let actual = group(name)
            .children()
            .filter(|n| n.attribute("data-rv-kind") == Some("header"))
            .map(|n| n.attribute("data-rv-label").unwrap())
            .collect::<Vec<_>>();
        assert_eq!(actual.join(" "), labels, "{name}");
    }
    assert!(!group("together").has_children());
    assert!(group("preserved")
        .children()
        .any(|n| n.attribute("data-rv-kind") == Some("temporary")));
    calls::from_column(
        &timeline,
        "15",
        "t moves into relay.",
        "relay moves a String into take.",
    );
    assert!(group("diamonds")
        .children()
        .any(|n| n.attribute("data-rv-label") == Some("◇2")));
    // The removed write still separates the direct argument and end.
    assert_eq!(
        marks(&timeline, "dot")
            .filter(|&n| at(n, "29", "x"))
            .count(),
        2
    );
    let checked = super::trace("checked", "15/groups");
    assert!(checked.iter().all(|r| r["proof"]["Ok"].is_object()));
    let read = checked.iter().find(|f| f["name"] == "independent").unwrap();
    assert_eq!(
        read["written"]["Ok"]["bindings"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn a_pointer_close_joins_all_its_lenders_even_when_they_share_a_print() {
    let p = draw("17/loan_groups");
    let entries = p["inventory"].as_array().unwrap();
    assert!(entries.iter().all(|r| r["drawn"] == true), "{entries:?}");
    let rows = p["author_warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w[0].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows, [5, 6, 8, 30, 37, 38]);
    let svg = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let columns = marks(&svg, "header")
        .map(|n| n.attribute("data-rv-label").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(columns.join(" "), "x s here also pen y x y x s old y p a b");
    let survives = marks(&svg, "dot")
        .filter_map(|n| n.attribute("data-tooltip-text"))
        .filter(|s| s.contains("s stays borrowed, because here and also are still used."))
        .count();
    assert_eq!(survives, 1);
}

#[test]
fn the_two_halves_of_a_saved_copy_cross_the_excerpt_cut_together() {
    let p = draw("18/two_stars");
    let rows = p["author_warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w[0].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows, [4, 6, 7]);
    let svg = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let columns = marks(&svg, "header")
        .map(|n| n.attribute("data-rv-label").unwrap())
        .collect::<Vec<_>>();
    assert_eq!(columns.join(" "), "x y source target n saved");
    let stars = marks(&svg, "dot")
        .filter(|n| n.children().any(|c| c.has_tag_name("path")))
        .map(|n| {
            (
                n.attribute("data-rv-label").unwrap(),
                n.attribute("data-rv-line").unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(stars, [("source", "8"), ("target", "8")]);
}

#[test]
fn the_lost_loan_the_conflict_and_the_survivor_can_concern_different_places() {
    let p = draw("19/borrowed_place");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let on = |kind, line, name| {
        marks(&doc, kind)
            .filter(|&n| at(n, line, name))
            .map(|n| n.attribute("data-tooltip-text").unwrap())
            .collect::<Vec<_>>()
    };
    // Identical earlier loans. Only the second conflict is through r.
    assert_eq!(
        on("line", "5", "old"),
        ["r was borrowed immutably on L5, so you can’t use old."]
    );
    assert_eq!(
        on("line", "10", "old"),
        ["What r points to was borrowed immutably on L10, so you can’t use old."]
    );
    for kind in ["dot", "arrow"] {
        assert_eq!(on(kind, "16", "r"), ["println! borrows r immutably until it returns. After that, what r points to is still borrowed."]);
    }
    assert_eq!(on("dot", "25", "r"), ["see has returned, so this immutable borrow of what r points to ends here, but what r points to is still borrowed."]);
    // The formatter uses the last copy too. Both end at its return.
    assert_eq!(
        on("arrow", "31", "r"),
        ["println! borrows r immutably until it returns."]
    );
    assert_eq!(on("line", "42", "q"), ["What r points to was borrowed mutably once add’s arguments were ready, on L42, so you can’t use q."]);
    assert!(on("line", "40", "r")
        .iter()
        .any(|s| s
            .ends_with("You can read through r, but you can’t write through it or move it here.")));
}

#[test]
fn a_reservation_names_every_current_reader_and_counts_distinct_loans() {
    // A reader created inside the block is absent at reservation.
    // While it lives the answer at the break is still the same.
    let p = draw("19/activation");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    let line = marks(&doc, "line").find(|&n| at(n, "34", "v")).unwrap();
    assert_eq!(line.attribute("data-tooltip-text").unwrap(), "v is borrowed immutably by r. push has reserved a mutable borrow of v. The last of these borrows ends on L36. Until push begins, you can only read v or borrow it immutably.");
    for (example, expected) in [
        (
            "19/activation",
            vec![
                (
                    5,
                    "r borrows v, because this immutable borrow ends",
                    vec![[5, 11, 12], [5, 13, 16], [4, 13, 14], [4, 8, 9]],
                ),
                (
                    11,
                    "r and q borrow v, because both immutable borrows end",
                    vec![
                        [11, 11, 12],
                        [11, 13, 16],
                        [11, 21, 22],
                        [11, 23, 26],
                        [9, 13, 14],
                        [9, 8, 9],
                        [10, 13, 14],
                        [10, 8, 9],
                    ],
                ),
                (
                    18,
                    "q and r borrow v, because this immutable borrow ends",
                    vec![
                        [18, 21, 22],
                        [18, 23, 26],
                        [18, 11, 12],
                        [16, 13, 14],
                        [16, 8, 9],
                        [17, 10, 11],
                        [15, 8, 9],
                    ],
                ),
                (
                    23,
                    "view borrows what p points to, because this immutable borrow ends",
                    vec![[23, 11, 15], [23, 16, 19], [22, 17, 18], [22, 8, 12]],
                ),
            ],
        ),
        (
            "19/earlier",
            vec![
                (
                    9,
                    "r borrows what p points to, because this immutable borrow ends",
                    vec![[9, 12, 13], [8, 14, 15], [8, 8, 9]],
                ),
                (
                    15,
                    "next borrows v, because this immutable borrow ends",
                    vec![
                        [15, 11, 15],
                        [15, 16, 19],
                        [13, 13, 14],
                        [13, 8, 9],
                        [14, 15, 16],
                        [14, 8, 12],
                    ],
                ),
                (
                    21,
                    "a borrows v, because this immutable borrow ends",
                    vec![[21, 11, 12], [21, 13, 16], [19, 13, 14], [19, 8, 9]],
                ),
                (
                    28,
                    "a, b, and c borrow v, because all 3 immutable borrows end",
                    vec![
                        [28, 11, 12],
                        [28, 13, 16],
                        [28, 21, 22],
                        [28, 23, 26],
                        [28, 31, 32],
                        [28, 33, 36],
                        [25, 13, 14],
                        [25, 8, 9],
                        [26, 13, 14],
                        [26, 8, 9],
                        [27, 13, 14],
                        [27, 8, 9],
                    ],
                ),
                (
                    31,
                    "r borrows v, because this immutable borrow ends",
                    vec![[31, 48, 49], [31, 50, 53], [31, 38, 39], [31, 33, 34]],
                ),
                (
                    35,
                    "r borrows v, because this immutable borrow ends",
                    vec![[36, 18, 19], [37, 10, 13], [34, 13, 14], [34, 8, 9]],
                ),
            ],
        ),
    ] {
        let p = draw(example);
        let svg = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        for kind in ["dot", "arrow"] {
            let hits = marks(&svg, kind)
                .filter(|n| {
                    n.attribute("data-tooltip-text")
                        .unwrap()
                        .contains("That’s allowed while ")
                })
                .collect::<Vec<_>>();
            assert_eq!(hits.len(), expected.len(), "{example} {kind}");
            for (line, why, links) in &expected {
                let mark = hits
                    .iter()
                    .find(|n| n.attribute("data-rv-line").unwrap() == line.to_string())
                    .unwrap();
                let title = mark.attribute("data-tooltip-text").unwrap();
                let call = if *line == 9 { "add" } else { "push" };
                assert!(
                    title.ends_with(&format!(
                        "That’s allowed while {why} before {call} uses its mutable borrow."
                    )),
                    "{title}"
                );
                let d = details(*mark);
                // On one line the dot can also say where the earlier
                // borrow started. Follow only the reservation's links.
                let items = d["items"].as_array().unwrap();
                let mut claims = items.iter().filter(|item| {
                    item["text"]
                        .as_str()
                        .unwrap()
                        .contains("That’s allowed while ")
                });
                let sites = claims.next().unwrap()["pieces"].as_array().unwrap();
                assert!(claims.next().is_none());
                assert_eq!(sites.len(), 2 + links.len());
                // The read and last demand precede the route back
                // through any intermediate copies to the issue.
                for (index, expected) in sites[2..].iter().zip(links) {
                    let site = &d["pieces"][index.as_u64().unwrap() as usize - 1];
                    assert_eq!(*site, json!([expected]), "{title}");
                }
            }
        }
    }
}

#[test]
fn a_multiline_let_has_a_scope_explanation_only_as_far_as_its_semicolon_row() {
    let page = draw("15/lines");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let scopes: Vec<_> = marks(&doc, "scope").collect();
    let dates: Vec<_> = scopes
        .iter()
        .map(|s| {
            let label = s.attribute("data-rv-label").unwrap();
            let last = s.attribute("data-rv-line-end").unwrap();
            assert_eq!(
                s.attribute("data-tooltip-text").unwrap(),
                format!("{label} comes into scope after the ; on L{last}.")
            );
            assert!(s.first_element_child().unwrap().has_attribute("class"));
            assert_eq!(details(*s)["items"][0]["pieces"], json!([1, 2]));
            (label, last)
        })
        .collect();
    assert_eq!(
        dates,
        [
            ("price", "6"),
            ("price₂", "14"),
            ("total", "29"),
            ("amount", "36")
        ]
    );
    assert_eq!(
        details(scopes[0])["pieces"],
        json!([[[4, 8, 13]], [[6, 5, 6]]])
    );
    assert_eq!(
        details(scopes[1])["pieces"],
        json!([[[12, 8, 13]], [[14, 5, 6]]])
    );
    let start = marks(&doc, "dot").find(|&s| at(s, "5", "price")).unwrap();
    let next = marks(&doc, "line").find(|&s| at(s, "6", "price")).unwrap();
    assert_eq!(next.attribute("data-rv-state"), Some("partial_privilege"));
    // The semicolon separates the assignments on line 18.
    // The other variables keep their ink inside a comment or
    // while a later initializer is in progress.
    let between = marks(&doc, "line")
        .find(|&m| at(m, "18", "amount") && m.attribute("data-rv-line-end") == Some("18"))
        .unwrap();
    assert_eq!(between.attribute("data-rv-state"), Some("full_privilege"));
    let joins = |faded: bool| {
        marks(&doc, "connector")
            .filter(|m| m.has_attribute("opacity") == faded)
            .map(|m| {
                let state = m.attribute("data-rv-state").unwrap_or_default();
                (m.attribute("data-rv-label").unwrap(), state)
            })
            .collect::<Vec<_>>()
    };
    assert!(joins(true).is_empty());
    assert_eq!(
        joins(false),
        [
            ("price₁", "partial_privilege"),
            ("amount", "full_privilege"),
            ("label₂", "partial_privilege"),
            ("book", "full_privilege_uninit"),
            ("label₁", "hidden"),
            ("title", "partial_privilege"),
            ("amount", "partial_privilege"),
        ]
    );
    let mut shapes = BTreeSet::new();
    for m in marks(&doc, "connector").chain(scopes.iter().copied()) {
        let widths = strokes(m);
        let dash = m
            .children()
            .find(|n| n.attribute("class") != Some("hit"))
            .unwrap()
            .attribute("stroke-dasharray");
        shapes.insert((widths, dash));
    }
    assert_eq!(
        shapes,
        BTreeSet::from([
            (vec!["5".into()], None),
            (vec!["4".into()], Some("0 7")),
            (vec!["1.6".into(), "1.6".into()], None),
            (vec!["1.6".into(), "1.6".into()], Some("4 3")),
        ])
    );
    // No insertion inside the comment. The line still joins up at
    // exactly the same height, but the scope sentence stops here.
    assert_eq!(ends(scopes[0]), (center(start), ends(next).0));
    let last = ends(scopes[3]);
    assert!(marks(&doc, "connector")
        .any(|m| m.attribute("data-rv-label") == Some("amount") && ends(m).0 == last.1));
}

fn last_tracks(code: &Document<'_>) -> Vec<usize> {
    std::iter::once(0)
        .chain(
            code.descendants()
                .filter(|n| n.attribute("data-rv-kind") == Some("code_line"))
                .map(|n| {
                    let read = |key| n.attribute(key).unwrap().parse::<usize>().unwrap();
                    read("y") - 5
                        + if read("data-rv-tracks") > 1 {
                            read("data-rv-spread") / 2
                        } else {
                            0
                        }
                }),
        )
        .collect()
}

fn ends(mark: Node<'_, '_>) -> (usize, usize) {
    let path = mark.children().find(|p| !p.has_attribute("class"));
    let points = path.unwrap().attribute("points").unwrap();
    let y = |p: &str| p.split_once(',').unwrap().1.parse::<usize>().unwrap();
    let (a, b) = points.split_once(' ').unwrap();
    (y(a), y(b))
}

// Row, column, shared and mutable borrows of that variable, faded ink.
type Join<'a> = (usize, &'a str, (bool, bool), bool);

fn read_joins<'a>(doc: &'a Document<'a>, lasts: &[usize]) -> Vec<Join<'a>> {
    read_strokes(marks(doc, "connector").chain(marks(doc, "scope")), lasts)
}

fn read_strokes<'a>(lines: impl Iterator<Item = Node<'a, 'a>>, lasts: &[usize]) -> Vec<Join<'a>> {
    let mut joins = vec![];
    for mark in lines {
        let (a, b) = ends(mark);
        let paths: Vec<_> = mark
            .children()
            .filter(|p| !p.has_attribute("class"))
            .collect();
        let shape = match (paths.len(), paths[0].attribute("stroke-dasharray")) {
            (1, None) => (true, true),
            (2, None) => (true, false),
            (2, Some("4 3")) => (false, false),
            other => panic!("{other:?}"),
        };
        let faded = mark.has_attribute("opacity");
        assert_ne!(faded, mark.has_attribute("data-rv-state"));
        let name = mark.attribute("data-rv-label").unwrap();
        for row in 1..lasts.len() {
            if a <= lasts[row - 1] && lasts[row - 1] < b {
                joins.push((row, name, shape, faded));
            }
        }
    }
    joins.sort_unstable();
    joins
}

#[test]
fn a_borrow_for_a_call_ends_before_any_grouping_around_the_call() {
    let page = draw("11/returns");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let joins = read_joins(&doc, &last_tracks(&code));
    let src = include_str!("11/returns.rs");
    for (row, writable) in [(39, false), (40, false), (41, true), (44, true), (47, true)] {
        assert!(
            joins.contains(&(row, "book", (true, writable), false)),
            "{row}: {joins:?}"
        );
    }
    for edit in ["&book", "&mut book"] {
        // In a later argument the first call is still waiting.
        let next = src.replace("title, //", &format!("{{ let _ = {edit}; title }}, //"));
        super::check_compiler(
            &next,
            if edit == "&book" {
                &[]
            } else {
                &[("E0502", 39, 38)]
            },
        );
        // Immediately before each outer ')' it has already returned.
        for row in [41, 44, 47] {
            let mut lines: Vec<_> = src.lines().map(str::to_owned).collect();
            lines[row - 1].insert_str(0, &format!(", {{ let _ = {edit}; }}"));
            super::check_compiler(&lines.join("\n"), &[]);
        }
    }
}

#[test]
fn a_join_keeps_its_ink_exactly_where_rustc_agrees() {
    let page = draw("15/joins");
    let src = include_str!("15/joins.rs");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let code = Document::parse(page["code_panel"].as_str().unwrap()).unwrap();
    let lasts = last_tracks(&code);
    let joins = read_joins(&doc, &lasts);
    let pale: Vec<_> = joins
        .iter()
        .filter(|j| j.3)
        .map(|&(row, name, ..)| (row, name))
        .collect();
    assert_eq!(
        pale,
        [
            // The macro has its dots on the last row.
            (49, "price"),
            (50, "price"),
            // The name isn't in scope yet.
            (58, "order"),
            // The borrow checker skips this place.
            (65, "day"),
            (65, "name"),
            // The loan ends with the initializer.
            (71, "view"),
            // No name.
            (79, "the temporary String"),
            // No body yet.
            (91, "day"),
            (92, "day"),
            // No body yet.
            (148, "name"),
            (149, "day"),
            (149, "name"),
            // A probe inside the right side would still see the move.
            (163, "name"),
            // This probe can observe the loan before the write.
            (171, "name"),
            (171, "view"),
            // The lender is fixed and stays readable.
            (178, "first"),
            (182, "view"),
        ]
    );
    // The call has returned at the dot, so the last piece of its row
    // shows the state after it.
    assert!(marks(&doc, "connector").any(|m| {
        let (a, b) = ends(m);
        m.attribute("data-rv-label") == Some("book")
            && m.attribute("data-rv-state") == Some("full_privilege")
            && lasts[24] < a
            && b == lasts[25]
    }));
    // Two loans end at that return. Between their dots the row isn't
    // over, so nothing there is offered as an answer.
    let between: Vec<_> = marks(&doc, "connector")
        .filter(|&m| {
            let (a, b) = ends(m);
            m.attribute("data-rv-label") == Some("book") && lasts[101] < a && b <= lasts[102]
        })
        .collect();
    assert_eq!(faded(between[0]), ["1.6", "1.6"]);
    // The borrow of price ends in the column of day, with the last
    // argument. The line is double down to that height.
    let input = marks(&doc, "dot").filter(|&m| at(m, "157", "day")).last();
    let price = marks(&doc, "dot").find(|&m| at(m, "157", "price"));
    double_join_between(
        &doc,
        "price",
        center(price.unwrap()),
        center(input.unwrap()),
    );
    // Nothing else cuts the line of a call.
    assert_eq!(
        marks(&doc, "connector")
            .filter(|&m| {
                let (a, b) = ends(m);
                m.attribute("data-rv-label") == Some("day") && lasts[19] <= a && b <= lasts[25]
            })
            .count(),
        3
    );

    // Put a use on either side of the break above the row. After a
    // return it can only be a statement. Otherwise pair it with the
    // operand above, or put it into a block before the next one. A
    // macro borrows its operands. A lone brace isn't an operand.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let accepts = |row: usize, way: usize, using: &str| {
        let mut lines: Vec<_> = src.lines().map(str::to_owned).collect();
        let head = src.lines().take(row - 1).filter(|l| {
            let text = l.trim_start();
            l.len() == text.len() + 4 && text.starts_with(char::is_alphabetic)
        });
        let printing = head.last().is_some_and(|l| l.contains("println!("));
        let code = |i: &usize| {
            let text = lines[*i].trim();
            !(text.starts_with("//") || text.starts_with("/*") || text.ends_with("*/"))
        };
        let next = if way == 0 {
            (0..row - 1).rev().find(code)
        } else {
            (row - 1..lines.len()).find(code)
        };
        let line = &mut lines[next.unwrap()];
        let text = line.trim_start();
        if text == "{" {
            return false;
        }
        let start = [": ", " = ", "+ ", "- "]
            .iter()
            .find_map(|s| Some(line.find(s)? + s.len()))
            .unwrap_or(line.len() - text.len());
        let end = line.trim_end_matches([',', ';']).len();
        let (indent, rest) = line.split_at(start.min(end));
        let (operand, tail) = rest.split_at(end - indent.len());
        *line = match (way, printing) {
            (0, false) if line.ends_with(';') => format!("{line} let _ = {using};"),
            (0, false) => format!("{indent}({operand}, {{ let _ = {using}; }}).0{tail}"),
            (0, true) => format!("{indent}*(&{operand}, {{ let _ = {using}; }}).0{tail}"),
            (_, false) => format!("{indent}{{ let _ = {using}; {operand} }}{tail}"),
            (_, true) => format!("{indent}*{{ let _ = {using}; &{operand} }}{tail}"),
        };
        let place = format!(
            "{row}_{way}_{}",
            using.replace(|c: char| !c.is_alphanumeric(), "_")
        );
        let file = dir.path().join(format!("edit{place}.rs"));
        std::fs::write(&file, lines.join("\n")).unwrap();
        let out = std::process::Command::new(&rustc)
            .args([
                super::EDITION,
                "--crate-type=lib",
                "--emit=metadata",
                "--out-dir",
            ])
            .arg(dir.path())
            .arg(&file)
            .output()
            .unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            using == "()"
                || out.status.success()
                || ["E0381", "E0382", "E0425", "E0502", "E0596"]
                    .iter()
                    .any(|code| err.contains(&format!("error[{code}]"))),
            "{using} on L{row}: {err}"
        );
        out.status.success()
    };
    let rows: BTreeSet<_> = joins.iter().map(|j| j.0).collect();
    let rows = Vec::from_iter(rows);
    let untried = std::sync::Mutex::new(BTreeSet::new());
    let (accepts, joins, tried) = (&accepts, &joins, &untried);
    std::thread::scope(|threads| {
        for rows in rows.chunks(rows.len().div_ceil(8)) {
            threads.spawn(move || {
                for &row in rows {
                    let above = src.lines().take(row - 1).flat_map(str::chars);
                    let in_text = above.filter(|&c| c == '"').count() % 2 == 1;
                    let ways = [0, 1]
                        .into_iter()
                        .filter(|&way| !in_text && accepts(row, way, "()"));
                    let ways = Vec::from_iter(ways);
                    if ways.is_empty() {
                        tried.lock().unwrap().insert(row);
                    }
                    for &(_, name, shape, faded) in joins.iter().filter(|j| j.0 == row) {
                        if name.starts_with("the ") {
                            continue;
                        }
                        for &way in &ways {
                            let answer = (
                                accepts(row, way, &format!("&{name}")),
                                accepts(row, way, &format!("&mut {name}")),
                            );
                            assert_eq!(answer != shape, faded, "{name} on L{row}: {answer:?}");
                        }
                    }
                }
            });
        }
    });
    // The text of a macro, a semicolon after a call, rows inside a
    // string, those in signatures and a call after an equals sign.
    assert_eq!(
        untried.into_inner().unwrap(),
        BTreeSet::from([47, 79, 84, 85, 91, 92, 113, 118, 148, 149])
    );
}

#[test]
fn standard_names_have_to_mean_the_standard_call() {
    let page = draw("19/which_calls");
    assert_eq!(
        page["notes"],
        json!([
            "Not drawn, because it calls `drop`: `finish`.",
            "Not drawn, because it uses `vec!` with elements: `pair`."
        ])
    );
    let timeline = page["timeline_panel"].as_str().unwrap();
    assert!(timeline.contains("counts moves into other."));
    assert!(timeline.contains("ticket moves into library::drop."));
}

#[test]
fn spelling_and_the_selected_arm_both_matter_to_the_notice() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let path = dir.path().join("standard_names.rs");
    std::fs::write(
        &path,
        r#"
        #![allow(unused)]
        use std::mem::drop as discard;
        use std::vec as books;
        fn qualified(book: String) { std::mem::drop::<String>(book); }
        fn raw(book: String) { std::mem::r#drop(book); }
        fn grouped(book: String) { ((std::mem::drop::<String>))(book); }
        fn renamed(book: String) { discard(book); }
        fn filled() { let shelf = std::vec![{ let n = 1; n }, 2]; }
        fn also_filled() { let list = ::std::vec /* A */ ! (3,); }
        fn with_inner_list() { let list = std::r#vec![vec![0; 2]]; }
        fn renamed_list() { let shelf = books![1]; }
        fn repeat() { let shelf = vec![0; 0]; }
        fn guarded(used: bool, book: String) { if used { drop(book); } }
        macro_rules! vec { ($n:expr) => { $n } }
        fn namesake() { let count = vec![5]; }
    "#,
    )
    .unwrap();
    let p = output("page", "standard_names", &path);
    let reasons: Vec<_> = p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["notice"].as_str().unwrap())
        .collect();
    assert_eq!(
        reasons,
        [
            "DropCall",
            "DropCall",
            "DropCall",
            "Outside",
            "VectorElements",
            "VectorElements",
            "VectorElements",
            "Outside",
            "Outside",
            "DropCall",
            "Outside"
        ]
    );
    assert_eq!(p["notes"],json!([
        "Not drawn, because RustViz doesn't cover everything used here yet: `renamed`, `renamed_list`, `repeat`, `namesake`.",
        "Not drawn, because each calls `drop`: `qualified`, `raw`, `grouped`, `guarded`.",
        "Not drawn, because each uses `vec!` with elements: `filled`, `also_filled`, `with_inner_list`."
    ]));
}

#[test]
fn a_format_conflict_links_the_name_and_dates_the_dot() {
    for (example, name, dot, row, start, end) in [
        ("17/last_loan", "price", "28", 26, 8, 13),
        ("19/last_pointer", "r", "9", 7, 8, 9),
        ("19/call_ends", "price", "32", 30, 19, 24),
    ] {
        let p = draw(example);
        let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
        let reason = format!(
            "{name} was borrowed immutably by the call that ended on L{dot}, so you can’t use old."
        );
        let line = marks(&doc, "line")
            .find(|n| n.attribute("data-tooltip-text") == Some(&reason))
            .unwrap();
        let piece = json!([[row, start, end]]);
        assert_eq!(details(line)["pieces"][3], piece);
        for kind in ["dot", "arrow"] {
            let issue = marks(&doc, kind).find(|&n| at(n, dot, name)).unwrap();
            assert_eq!(details(issue)["pieces"][0], piece);
        }
    }
}

#[test]
fn simultaneous_releases_show_children_before_parents_and_keep_sibling_order() {
    let p = draw("19/call_ends");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    assert!(p["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["drawn"] == true));
    let returns = |line| {
        let mut dots = marks(&doc, "dot")
            .filter(|n| n.attribute("data-rv-line") == Some(line))
            .filter_map(|dot| {
                Some((
                    center(dot),
                    details(dot)["items"][0]["fact"]["Release"].as_u64()?,
                    dot,
                ))
            })
            .collect::<Vec<_>>();
        // A named end has a dot on each side. Use the receiving dot.
        dots.sort_by_key(|&(y, ..)| y);
        let mut ordered = Vec::new();
        for (_, id, dot) in dots {
            let label = dot.attribute("data-rv-label").unwrap();
            if marks(&doc, "arrow").any(|a| {
                a.attribute("data-rv-line") == Some(line)
                    && a.attribute("data-rv-to-label") == Some(label)
                    && details(a)["items"][0]["fact"]["Release"] == id
            }) {
                ordered.push((id, label));
            }
        }
        ordered
    };
    // Each number is still the identity in the original trace.
    assert_eq!(returns("4"), [(1, "r"), (0, "v")]);
    assert_eq!(returns("14"), [(1, "r"), (3, "r"), (0, "x"), (2, "y")]);
    // The intermediate pointer is already gone.
    assert_eq!(returns("24"), [(2, "p"), (1, "x")]);
}

#[test]
fn temporary_numbers_belong_to_statements_even_on_ways_that_skip_them() {
    let page = draw("45/unkept");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "temporary").count(), 5);
    let mut ends: Vec<_> = marks(&doc, "dot")
        .filter(|e| {
            e.attribute("data-rv-label")
                .is_some_and(|s| s.starts_with("the temporary "))
                && e.attribute("data-rv-drop") == Some("true")
        })
        .map(|e| {
            (
                e.attribute("data-rv-line")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap(),
                e.attribute("data-rv-label").unwrap(),
                e.attribute("data-rv-ways").unwrap(),
            )
        })
        .collect();
    ends.sort_unstable();
    assert_eq!(
        ends,
        [
            (3, "the temporary String", "1"),
            (5, "the temporary String₂", "2"),
            (8, "the temporary String₃", "3"),
            (13, "the temporary String", "1"),
            (14, "the temporary String₂", "2"),
        ]
    );
}

#[test]
fn an_offer_is_about_one_visible_binding_and_one_possible_edit() {
    let page = draw("19/one_statement");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    let words = |row: &str, name: &str| {
        marks(&doc, "line")
            .find(|&n| at(n, row, name))
            .unwrap()
            .attribute("data-tooltip-text")
            .unwrap()
    };
    assert_eq!(words("5", "x₁"), "x₁ has a value, but here x means x₂.");
    assert_eq!(
        words("10", "text₁"),
        "text₁ has a value, but here text means text₂."
    );
    // The shared loan survives the read in +=. The store ends it.
    for (row, cause) in [("17", "updated"), ("24", "reassigned")] {
        assert_eq!(
            words(row, "r₁"),
            format!("x was {cause} on L{row}, so you can’t use r₁, and here r means r₂.")
        );
    }
    assert_eq!(
        words("18", "r₁"),
        "x was updated on L17, so you can’t use r₁ until you assign it a new value."
    );
    assert!(words("28", "r").ends_with("You can’t move r or read or write through it here."));
    assert!(words("34", "r")
        .ends_with("You can reassign r, but you can’t move it or read or write through it here."));
    assert_eq!(words("39", "r"), "r moved on L39, so you can’t use r.");
}

#[test]
fn every_column_links_the_last_use_of_its_keepers() {
    let page = draw("19/last_use");
    assert!(page.get("notes").is_none());
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    for (row, columns, last) in [
        ("7", &["x", "r"][..], 9),
        ("17", &["r", "p"], 20),
        ("17", &["x"], 21),
        ("30", &["p", "x"], 34),
    ] {
        for name in columns {
            let mark = marks(&doc, "line").find(|&n| at(n, row, name)).unwrap();
            let d = details(mark);
            let words = d["items"][0]["text"].as_str().unwrap();
            assert!(words.contains(&format!("ends on L{last}.")), "{words}");
            assert!(
                d["pieces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|link| link[0][0] == last),
                "{d}"
            );
        }
    }
}

#[test]
fn a_discarded_option_gets_a_drop_exactly_when_its_type_needs_one() {
    let page = draw("methods/pop");
    let doc = Document::parse(page["timeline_panel"].as_str().unwrap()).unwrap();
    assert_eq!(marks(&doc, "temporary").count(), 1);
    assert!(marks(&doc, "dot")
        .any(|n| at(n, "14", "the temporary Option<String>") && n.has_attribute("data-rv-drop")));
    for (line, ty) in [("15", "i32"), ("30", "Ticket")] {
        let text = format!("The Option<{ty}> from pop isn’t kept.");
        assert!(
            marks(&doc, "fn")
                .any(|n| at(n, line, "pop")
                    && n.attribute("data-tooltip-text") == Some(text.as_str()))
        );
        assert!(!marks(&doc, "dot")
            .any(|n| n.attribute("data-rv-line") == Some(line) && n.has_attribute("data-rv-drop")));
    }
    assert!(marks(&doc, "dot").any(|n| at(n, "19", "last")
        && n.has_attribute("data-rv-drop")
        && n.attribute("data-tooltip-text")
            == Some(
                "The old value of last is dropped here. pop moves an Option<String> into last."
            )));
}

#[test]
fn a_formatted_call_lends_its_inputs_only_until_its_own_return() {
    let p = draw("everyday/measure");
    let doc = Document::parse(p["timeline_panel"].as_str().unwrap()).unwrap();
    for kind in ["dot", "arrow"] {
        let mut length = marks(&doc, kind).filter(|x| x.attribute("data-rv-line") == Some("3"));
        let only = length.next().unwrap();
        assert!(length.next().is_none());
        assert!(at(only, "3", "v"));
        assert_eq!(
            only.attribute("data-tooltip-text"),
            Some("len borrows v immutably until it returns.")
        );
        assert_eq!(
            details(only)["pieces"],
            json!([[[3, 19, 20]], [[3, 21, 24]]])
        );
        let view = marks(&doc, kind).find(|&n| at(n, "20", "view")).unwrap();
        assert_eq!(
            details(view)["pieces"],
            json!([[[20, 8, 12]], [[18, 4, 12]]])
        );
    }
    let end = marks(&doc, "arrow").find(|&n| at(n, "11", "len")).unwrap();
    assert_eq!(
        end.attribute("data-tooltip-text"),
        Some("len has returned, so this immutable borrow of v ends here.")
    );
    assert_eq!(
        details(end)["pieces"],
        json!([[[11, 12, 15]], [[8, 15, 16]], [[11, 8, 11]]])
    );
    assert!(marks(&doc, "arrow").any(|n| at(n, "12", "v")
        && n.attribute("data-tooltip-text") == Some("push borrows v mutably until it returns.")));
    // The loan on label survives the inner block because the
    // formatter needs view. Link the name, lender and earlier use.
    let mut ends = marks(&doc, "arrow").filter(|&n| at(n, "25", "println!"));
    let view = ends.next().unwrap();
    let label = ends.next().unwrap();
    assert!(ends.next().is_none());
    assert_eq!(view.attribute("data-rv-to-label"), Some("view"));
    assert_eq!(
        details(view)["pieces"],
        json!([[[18, 4, 12]], [[20, 8, 12]]])
    );
    assert_eq!(label.attribute("data-rv-to-label"), Some("label"));
    assert_eq!(
        details(label)["pieces"],
        json!([[[18, 4, 12]], [[17, 16, 21]], [[20, 8, 12]]])
    );
}
