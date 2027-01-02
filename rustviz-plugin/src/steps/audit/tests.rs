//! Use the real compiler, ordinary evidence and public serialization
//! function. Each changed panel must still be well-formed XML.
use super::super::{compiler_test::with_compiler, evidence, page, read, Trace};
use super::*;
use history::History;

mod answers;
mod calls;
mod claims;
mod fields;
mod parts;
mod positions;
mod strokes;

fn first(s: &mut String, old: &str, new: &str) {
    assert!(s.contains(old), "absent mutation target {old}");
    *s = s.replacen(old, new, 1);
}

// Both of these fixtures have one-byte target names. Replace a
// specialized key by a well-formed ordinary action on that name.
fn ordinary_action(text: &mut String, label: &str, op: &str) {
    let tag = format!("&quot;{label}&quot;:");
    let value = text.split_once(&tag).unwrap().1;
    let at = value.split_once('}').unwrap().0.parse::<usize>().unwrap();
    let wrong = format!("&quot;At&quot;:[{at},{},&quot;{op}&quot;]", at + 1);
    first(text, &format!("{tag}{at}}}"), &format!("{wrong}}}"));
}

fn reject_word_change(case: &str, original: &str, changed: &str) {
    with_compiler(case, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        assert!(
            page.timeline_panel.matches(original).count() >= 2,
            "{original}"
        );
        page.timeline_panel = page.timeline_panel.replace(original, changed);
        Document::parse(&page.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, page).is_err(), "{changed}");
    });
}

#[test]
fn the_return_arrow_identifies_the_field_and_the_conversion() {
    for (from, to) in [
        (
            "a slice of the String in self.name.",
            "an immutable reference to self.name.",
        ),
        (
            "a slice of the String in self.name.",
            "a slice of the String in self.author.",
        ),
        (
            "an immutable reference to self.author.",
            "a slice of the String in self.author.",
        ),
    ] {
        reject_word_change("50/book_name", from, to);
    }

    alter_both(
        "50/book_name",
        "Book::name",
        "wrong implicit conversions",
        |h| {
            assert_eq!(h.shared.slices.len(), 1);
            h.shared.slices.clear();
        },
    );
    alter_both(
        "50/book_name",
        "Book::author",
        "wrong implicit conversions",
        |h| {
            let id = h
                .events
                .iter()
                .position(|e| {
                    matches!(
                        e.action,
                        history::Action::Read {
                            mode: history::Mode::Share,
                            field: Some(_),
                            ..
                        }
                    )
                })
                .unwrap();
            assert!(h.shared.slices.insert(id));
        },
    );
}

#[test]
fn the_pointer_in_the_return_place_must_come_through_the_conversion() {
    use crate::steps::replay::Source;
    with_compiler("50/title_slice", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let proof = records[0]
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        // Keep both histories and every dated region constraint.
        // Replace the implicit call with an ordinary reborrow.
        let ptr = proof
            .loans
            .instructions
            .pointers
            .iter_mut()
            .find(|p| matches!(p.from, Source::Conversion(_)))
            .unwrap();
        let Source::Conversion(input) = ptr.from else {
            unreachable!()
        };
        ptr.from = Source::Local(input);
        let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong field reference in the return place"),
            "{err:#}"
        );
    });
}

#[test]
fn the_keyword_and_operand_do_not_leave_a_place_for_an_insertion() {
    alter_both("49/last_reference", "text", "extra insertion point", |h| {
        let [gap] = &mut h.gaps[..] else {
            panic!("expected one gap")
        };
        assert_eq!((gap.first, gap.last), (4, 4));
        gap.last = 5;
    });
    alter_both(
        "49/last_field",
        "Book::value",
        "extra insertion point",
        |h| {
            let [gap] = &mut h.gaps[..] else {
                panic!("expected one gap")
            };
            assert_eq!((gap.first, gap.last), (14, 14));
            gap.last = 15;
        },
    );
}

#[test]
fn the_method_and_the_activation_date_must_agree_with_the_call() {
    for (case, from, to) in [
        (
            "ready",
            "push_str borrowed y mutably once its arguments were ready, on L10",
            "push_str borrowed y mutably once its arguments were ready, on L7",
        ),
        (
            "ready",
            "push_str borrowed y mutably once its arguments were ready, on L10",
            "y was borrowed mutably on L10",
        ),
        (
            "ready",
            "push_str borrows y mutably for the call.",
            "push_str borrows x mutably for the call.",
        ),
        (
            "ready",
            "That borrow ends when push_str returns.",
            "That borrow ends when pair returns.",
        ),
        (
            "same_row",
            "s was borrowed mutably on L11",
            "s was borrowed mutably on L10",
        ),
        (
            "same_row",
            "s was borrowed mutably on L11",
            "push_str borrowed s mutably once its arguments were ready, on L11",
        ),
        (
            "ready_values",
            "push_str() borrowed s mutably",
            "push_str borrowed s mutably",
        ),
        (
            "ready_values",
            "push borrowed values mutably",
            "len borrowed values mutably",
        ),
    ] {
        reject_word_change(&format!("48/{case}"), from, to);
    }
}

#[test]
fn matching_names_need_parentheses_even_when_all_wording_agrees() {
    for (case, original, changed) in [
        ("same_owner", "make()", "make"),
        ("same_number", "number()", "number"),
        ("same_getter", "name()", "name"),
        ("same_getter", "that name() returns", "that name returns"),
        (
            "same_getter",
            "By name()’s signature",
            "By name’s signature",
        ),
        ("same_slice", "as_str()", "as_str"),
        ("same_number", "crate::take", "crate::take()"),
        ("same_number", "println!", "println!()"),
    ] {
        reject_word_change(&format!("47/{case}"), original, changed);
    }
}

#[test]
fn reassignment_links_the_target_but_dates_the_delivery() {
    with_compiler("46/split_assignment", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (text, altered) in [
            ("s was reassigned on L6", "s was reassigned on L5"),
            ("n was reassigned on L12", "n was reassigned on L11"),
            ("use r’s old value.", "use r."),
            ("using that value would keep", "using r would keep"),
        ] {
            let mut page = draft();
            assert!(page.timeline_panel.matches(text).count() >= 2, "{text}");
            page.timeline_panel = page.timeline_panel.replace(text, altered);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, page).is_err(), "{altered}");
        }
    });
}

#[test]
fn only_a_checked_pair_can_be_published() {
    with_compiler("5/receipts", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert_eq!(good.inventory.iter().filter(|v| v.drawn).count(), 4);
        assert!(good.inventory.iter().any(|v| v.name == "borrow" && v.drawn));
        assert!(good
            .inventory
            .iter()
            .any(|v| v.name == "nested" && !v.drawn));
        assert_eq!(good.notes.len(), 1);
        publish(tcx, &file, &records, good).unwrap();

        let reject = |label: &str, m: &mut dyn FnMut(&mut Page<'_>)| {
            let mut p = draft();
            m(&mut p);
            Document::parse(&p.timeline_panel).unwrap();
            Document::parse(&p.code_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "published {label}"
            );
        };
        reject("height", &mut |p| p.height += 36);
        reject("extra track", &mut |p| {
            first(
                &mut p.code_panel,
                r#"data-rv-tracks="1""#,
                r#"data-rv-tracks="2""#,
            );
        });
        reject("notice", &mut |p| p.notes.clear());
        reject("clipping despite consistent dimensions", &mut |p| {
            let width = {
                let doc = Document::parse(&p.timeline_panel).unwrap();
                doc.root_element()
                    .attribute("width")
                    .unwrap()
                    .trim_end_matches("px")
                    .to_owned()
            };
            first(
                &mut p.timeline_panel,
                &format!(r#"width="{width}px""#),
                r#"width="128px""#,
            );
            first(
                &mut p.timeline_panel,
                &format!("viewBox=\"0 0 {width} "),
                "viewBox=\"0 0 128 ",
            );
        });
        reject("replacement without the old value's drop", &mut |p| {
            let msg = "The String that x owned is dropped here.";
            let (range, replacement) = {
                let doc = Document::parse(&p.timeline_panel).unwrap();
                let dot = doc
                    .descendants()
                    .find(|n| {
                        n.attribute("data-tooltip-text")
                            .is_some_and(|s| s.starts_with(msg))
                    })
                    .unwrap();
                let attr = dot.attribute_node("data-rv-details").unwrap();
                let mut data: serde_json::Value = serde_json::from_str(attr.value()).unwrap();
                assert_eq!(data["items"][0]["text"], msg);
                data["items"].as_array_mut().unwrap().remove(0);
                (attr.range_value(), data.to_string().replace('"', "&quot;"))
            };
            p.timeline_panel.replace_range(range, &replacement);
            first(
                &mut p.timeline_panel,
                &format!("data-tooltip-text=\"{msg} "),
                "data-tooltip-text=\"",
            );
        });
        reject("inventory", &mut |p| p.inventory.swap(0, 1));
        reject("disposition", &mut |p| p.inventory[0].drawn = false);
        reject("missing empty body", &mut |p| {
            let entry = p.inventory.iter().find(|r| r.name == "empty").unwrap();
            first(
                &mut p.timeline_panel,
                &format!(r#"<g data-rv-owner="{}"></g>"#, entry.owner),
                "",
            );
        });
        reject("same false statement in every representation", &mut |p| {
            let before = "old moves into keep.";
            assert!(p.timeline_panel.contains(before));
            p.timeline_panel = p.timeline_panel.replace(before, "old is copied into keep.");
        });
        for (target, wrong) in [
            ("amber", "umber"),
            (r#"class="var""#, r#"class="comment""#),
            (r#"data-hash="v"#, r#"data-hash="v7"#),
            (r#"hash="f"#, r#"hash="f7"#),
            (r#"class="code" x="12""#, r#"class="code" x="13""#),
            ("white-space:pre", "white-space:normal"),
        ] {
            reject(target, &mut |p| first(&mut p.code_panel, target, wrong));
        }
        for (target, wrong) in [
            (r#"data-rv-label=""#, r#"data-rv-label="?"#),
            ("&quot;Event&quot;:", "&quot;Event&quot;:19"),
            ("&quot;pieces&quot;:[[[", "&quot;pieces&quot;:[[[7"),
            (r#"data-rv-line=""#, r#"data-rv-line="7"#),
            (r#"data-rv-destruction=""#, r#"data-rv-destruction="7"#),
            (r#"class="notch""#, r#"class="label""#),
            (r#"stroke-dasharray="4 3""#, r#"stroke-dasharray="3 4""#),
            (r#"stroke-width="4""#, r#"stroke-width="2""#),
            (r#"stroke-width="5""#, r#"stroke-width="1""#),
            (
                r#"data-rv-state="partial_privilege""#,
                r#"data-rv-state="full_privilege""#,
            ),
            (
                r#"data-rv-state="full_privilege_uninit""#,
                r#"data-rv-state="partial_privilege""#,
            ),
            (r#"stroke-width="1.6""#, r#"stroke-width="5""#),
            (r#"data-rv-kind="connector""#, r#"data-rv-kind="line""#),
            (r#"data-rv-event="move""#, r#"data-rv-event="copy""#),
            (r#"data-rv-to=""#, r#"data-rv-to="v7"#),
            (
                r#"class="shaft arrow-shaft" points=""#,
                r#"class="shaft arrow-shaft" points="8,8 "#,
            ),
            ("rotate(-30.964)", "rotate(180.000)"),
            ("rotate(180.000)", "rotate(0.000)"),
            (r#"data-rv-to-label=""#, r#"data-rv-to-label="wrong"#),
            ("--ink:var(--rv-c", "--ink:var(--rv-c0"),
            ("<circle ", "<circle opacity=\"0\" "),
            (r#"r="6" fill="#, r#"r="4" fill="#),
            ("ƒ</text>", "f</text>"),
            (r#"width="20" height="26""#, r#"width="0" height="26""#),
            (r#"</svg>"#, r#"<text>extra</text></svg>"#),
        ] {
            reject(target, &mut |p| first(&mut p.timeline_panel, target, wrong));
        }

        // A missing check is visible even on a valid history.
        let victim = records.iter_mut().find(|r| r.name == "receipts").unwrap();
        victim.proof = None;
        let fallback = page::render(&file, &records);
        let v = fallback
            .inventory
            .iter()
            .find(|r| r.name == "receipts")
            .unwrap();
        assert!(!v.drawn && v.notice == Some(Notice::Unchecked));
        assert_eq!(fallback.notes.len(), 2);
        publish(tcx, &file, &records, fallback).unwrap();
    });
}

#[test]
fn a_second_receipt_cannot_hide_on_the_first_dot() {
    with_compiler("4/tokens", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        // Recreate the old hover grouping. Both claims have exactly the
        // same text. Accepting a prefix of two changes would consume
        // both writes before the reader reaches the second dot.
        let msg = "u is assigned a unit value.";
        let old = serde_json::json!({
            "pieces": [[[6,8,9]]],
            "items": [{"text":msg,"pieces":[1],"fact":{"Event":1}}]
        });
        let merged = serde_json::json!({
            "pieces": [[[6,8,9]], [[4,4,5]]],
            "items": [{"text":msg,"pieces":[1],"fact":{"Event":1}},
                      {"text":msg,"pieces":[2],"fact":{"Event":2}}]
        });
        let span = {
            let tree = Document::parse(&p.timeline_panel).unwrap();
            let dot = tree
                .descendants()
                .find(|el| {
                    el.attribute("data-tooltip-text") == Some(msg)
                        && el.attribute("data-rv-kind") == Some("dot")
                })
                .unwrap();
            let details = dot.attribute_node("data-rv-details").unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(details.value()).unwrap(),
                old
            );
            details.range_value()
        };
        p.timeline_panel
            .replace_range(span, &merged.to_string().replace('"', "&quot;"));
        first(
            &mut p.timeline_panel,
            &format!("data-tooltip-text=\"{msg}\""),
            &format!("data-tooltip-text=\"{msg} {msg}\""),
        );
        Document::parse(&p.timeline_panel).unwrap();
        let error = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{error:#}").contains("write on an occupied dot"),
            "{error:#}"
        );
    });
}

#[test]
fn numbering_by_activation_is_wrong_even_if_every_label_agrees() {
    with_compiler("8/names", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let f = records
            .iter_mut()
            .find(|r| r.name == "written")
            .unwrap()
            .written
            .as_mut()
            .ok()
            .unwrap();
        f.bindings[1].label = "x₃".into();
        f.bindings[2].label = "x₂".into();
        let p = page::render(&file, &records);
        let error = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{error:#}").contains("wrong declaration number"),
            "{error:#}"
        );
    });
}

#[test]
fn a_shadow_has_a_distinct_stroke_a_winner_and_an_ending() {
    with_compiler("8/names", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (old, new) in [
            ("x₁ has a value", "x₂ has a value"),
            ("here x means x₃.", "here y means x₃."),
            ("here x means x₃.", "here x means x₂."),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old));
            p.timeline_panel = p.timeline_panel.replace(old, new);
            let error = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{error:#}").contains("wrong hidden declaration"),
                "{error:#}"
            );
        }
        for (old, new) in [
            ("stroke-dasharray=\"0 7\"", "stroke-dasharray=\"4 3\""),
            (
                "data-rv-state=\"hidden\"",
                "data-rv-state=\"full_privilege\"",
            ),
            ("[[3,15,16]],[[6,12,13]]", "[[3,15,16]],[[9,12,13]]"),
            ("[[[10,4,5]]]", "[[[13,0,1]]]"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old), "absent {old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "published {new}");
        }
    });
}

#[test]
fn an_omission_requires_a_distinct_operand() {
    with_compiler("9/contributions", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let h = records
            .iter_mut()
            .find(|r| r.name == "only")
            .unwrap()
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        let history::Action::Compute { args, .. } = &mut h.events[4].action else {
            panic!("expected a + b");
        };
        assert_eq!(
            args.as_slice(),
            &[history::Input::From(2), history::Input::From(3)]
        );
        // Alter both histories independently. Both inputs name the
        // first read and leave the second one unaccounted for.
        args[1] = history::Input::From(2);
        let checked = &mut records
            .iter_mut()
            .find(|r| r.name == "only")
            .unwrap()
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        let history::Action::Compute { args, .. } = &mut checked.events[4].action else {
            panic!("checked a + b")
        };
        args[1] = history::Input::From(2);
        let p = page::render(&file, &records);
        let error = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{error:#}").contains("operator used an operand twice"),
            "{error:#}"
        );
    });
}

#[test]
fn a_continued_underline_must_skip_indentation() {
    with_compiler("9/arithmetic", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        first(&mut p.timeline_panel, "[21,8,10]", "[21,0,10]");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn the_checked_loan_reaches_the_page_even_if_the_drawing_input_changes() {
    // Change only the source-side proposal *after* replay has succeeded.
    // The serialized page is now internally consistent with the wrong
    // history. A checker using that same history would publish it.
    with_compiler("10/copies", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = page::render(&file, &records);
        publish(tcx, &file, &records, draft).unwrap();
        let change = |records: &mut [Record], edit: fn(&mut History)| {
            let target = records.iter_mut().find(|r| r.name == "separate").unwrap();
            let h = target.values.as_mut().unwrap().as_mut().unwrap();
            edit(h.single_mut());
        };
        // Before a = r, both r and s are needed. Omit r without
        // changing the owner's access, final date or winning name.
        change(&mut records, |h| {
            h.gaps[2].slots[0].demands.remove(0);
        });
        let page = page::render(&file, &records);
        let err = publish(tcx, &file, &records, page).unwrap_err();
        assert!(format!("{err:#}").contains("Gap(2, 0)"), "{err:#}");
    });
}

#[test]
fn every_return_arrow_owes_an_issue_and_a_last_reader() {
    with_compiler("10/copies", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for (old, new) in [
            ("data-rv-event=\"end_borrow\"", "data-rv-event=\"copy\""),
            ("stroke-dasharray=\"5 3\"", "stroke-dasharray=\"4 3\""),
            ("&quot;Release&quot;:0", "&quot;Release&quot;:1"),
            ("last isn’t used after L9", "s isn’t used after L9"),
            ("last isn’t used after L9", "last isn’t used after L8"),
            ("ends on L9.", "ends on L8."),
            ("The last of these borrows ends", "This borrow ends"),
        ] {
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(old), "no {old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "accepted {new}");
        }
        let h = records
            .iter_mut()
            .find(|r| r.name == "separate")
            .unwrap()
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        h.shared.ends[0].last_mut().by = history::Holder::Named {
            slot: 1,
            receipt: 2,
        };
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn two_copies_in_one_call_need_both_argument_links() {
    with_compiler("11/holders", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for (old, new) in [
            ("pair has returned", "one has returned"),
            ("&quot;Direct&quot;:[1,0]", "&quot;Event&quot;:1"),
            ("&quot;Direct&quot;:[2,1]", "&quot;Direct&quot;:[2,0]"),
            ("&quot;Direct&quot;:[2,1]", "&quot;Event&quot;:2"),
            ("[8,12,13]", "[8,9,10]"),
            ("r and pair.", "pair and r."),
        ] {
            let mut p = page::render(&file, &records);
            first(&mut p.timeline_panel, old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "accepted {new}");
        }
        // Keep the name, date and access identical. Hide just one
        // saved operand from the drawing after a successful replay.
        let h = records
            .iter_mut()
            .find(|r| r.name == "repeated")
            .unwrap()
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        h.gaps[2].slots[0].demands.pop().unwrap();
        let p = page::render(&file, &records);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(format!("{err:#}").contains("link count"), "{err:#}");
    });
}

#[test]
fn a_joint_return_cannot_restore_access_between_two_arguments() {
    with_compiler("11/holders", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        // Change only the shape, keeping the fade between the dots.
        let (range, replacement) = {
            let xml = &page.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let mut dots = doc
                .descendants()
                .filter(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-line") == Some("29")
                })
                .map(|n| n.first_element_child().unwrap());
            let first = dots.next().unwrap();
            let x = first.attribute("cx").unwrap();
            let a = first.attribute("cy").unwrap();
            let b = dots.next().unwrap().attribute("cy").unwrap();
            let part = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("connector")
                        && n.attribute("data-rv-label") == Some("x")
                        && n.first_element_child()
                            .unwrap()
                            .attribute("points")
                            .unwrap()
                            .ends_with(&format!(",{b}"))
                })
                .unwrap();
            let start = &xml[part.range().start..part.first_element_child().unwrap().range().end];
            let replacement =
                format!(r#"{start}<polyline stroke-width="5" points="{x},{a} {x},{b}"/></g>"#);
            (part.range(), replacement)
        };
        page.timeline_panel.replace_range(range, &replacement);
        Document::parse(&page.timeline_panel).unwrap();
        let err = publish(tcx, &file, &records, page).unwrap_err();
        assert!(format!("{err:#}").contains("lines of column"), "{err:#}");
    });
}

#[test]
fn simultaneous_ends_keep_their_own_issues() {
    with_compiler("11/holders", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let h = records
            .iter_mut()
            .find(|r| r.name == "two")
            .unwrap()
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        let ends = &mut h.shared.ends;
        assert_eq!(ends[0].last().unwrap().after, ends[1].last().unwrap().after);
        assert_ne!(ends[0].issue, ends[1].issue);
        // Same text, same owner, same return. The two distinct
        // arguments still determine the order of the links.
        ends.swap(0, 1);
        let altered = page::render(&file, &records);
        assert!(publish(tcx, &file, &records, altered).is_err());
    });
}

#[test]
fn a_simultaneous_end_is_different_from_a_later_one() {
    with_compiler("11/holders", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for (old, new) in [
            (", but x is still borrowed.", "."),
            (" After that, x is still borrowed.", ""),
            (
                "this immutable borrow of x ends here.",
                "this immutable borrow of x ends here, but x is still borrowed.",
            ),
        ] {
            let mut draft = page::render(&file, &records);
            assert!(draft.timeline_panel.contains(old));
            draft.timeline_panel = draft.timeline_panel.replace(old, new);
            Document::parse(&draft.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, draft).is_err());
        }
        let h = records
            .iter_mut()
            .find(|r| r.name == "share")
            .unwrap()
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        let i = h
            .closes
            .iter()
            .position(|c| c.block.first == 49 && c.slots.is_empty())
            .unwrap();
        h.closes.remove(i);
        let joined = page::render(&file, &records);
        assert!(publish(tcx, &file, &records, joined).is_err());
    })
}

#[test]
fn a_capture_cannot_lose_its_underline_or_its_inner_loan() {
    with_compiler("12/borrowed", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for (old, new) in [
            ("[6,15,16]", "[6,19,20]"),
            ("[6,19,20]", "[6,17,22]"),
            ("println! borrows r", "println! borrows x"),
            (
                "this immutable borrow of x ends here.",
                "this immutable borrow of r ends here.",
            ),
        ] {
            let mut drawing = page::render(&file, &records);
            first(&mut drawing.timeline_panel, old, new);
            Document::parse(&drawing.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, drawing).is_err(),
                "accepted {new}"
            );
        }
        // Lose one path behind the first capture. A second operand
        // still keeps the same loan and the same return arrow.
        let h = records
            .iter_mut()
            .find(|r| r.name == "copies")
            .unwrap()
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        h.shared.arguments.get_mut(&7).unwrap().issues.truncate(1);
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn losing_a_value_and_dropping_one_have_distinct_evidence() {
    with_compiler("13/shelves", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|v| v.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (old, new) in [
            ("Its value isn’t kept.", "Its value is dropped here."),
            (
                "The old value of items is dropped here.",
                "The old value of label is dropped here.",
            ),
            ("items was reassigned on L38", "items was reassigned on L39"),
            ("Option&lt;Book&gt;", "Option&lt;String&gt;"),
            ("Vec&lt;Box&lt;Book&gt;&gt;", "Vec&lt;Book&gt;"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old), "absent target {old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "published {new}");
        }
    });
}

#[test]
fn a_number_must_match_both_ends_the_field_and_the_resolved_variant() {
    with_compiler("14/variants", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|v| v.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (old, new) in [
            ("Message (Label)", "Message (Order)"),
            ("Message (Order)", "Message (Label)"),
            ("◇2", "◇1"),
            ("field name", "field copies"),
            ("into tag (Label).", "into tag (field 1 of Label)."),
            ("data-rv-to-label=\"◇1\"", "data-rv-to-label=\"◇2\""),
            ("&quot;ResultType&quot;:", "&quot;ResultType&quot;:1"),
            ("font-size:12px", "font-size:9px"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old), "absent target {old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "published {new}");
        }
        for edit in ["number", "missing", "repeat", "label", "position"] {
            let mut p = draft();
            let xml = &mut p.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let endpoint = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("build")
                        && n.attribute("data-rv-label") == Some("◇2")
                        && n.attribute("data-tooltip-text")
                            .is_some_and(|s| s.contains("Message (Order)"))
                })
                .unwrap();
            let numeral = endpoint.last_element_child().unwrap();
            let range = endpoint.range();
            let (region, replacement) = match edit {
                "number" => (numeral.first_child().unwrap().range(), "1".into()),
                "missing" => (range, String::new()),
                "repeat" => (range.clone(), xml[range].repeat(2)),
                "label" => (
                    endpoint
                        .attribute_node("data-rv-label")
                        .unwrap()
                        .range_value(),
                    "◇1".into(),
                ),
                "position" => (
                    numeral.attribute_node("y").unwrap().range_value(),
                    "20".into(),
                ),
                _ => unreachable!(),
            };
            xml.replace_range(region, &replacement);
            Document::parse(xml).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "published {edit}"
            );
        }
    });
}

#[test]
fn a_shared_caption_does_not_make_two_replacements_interchangeable() {
    with_compiler("14/replace_whole", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        // Reverse the sentences everywhere at once. Even the first
        // item of the two-item hover on the diamond still agrees
        // with the arrow and the receipt.
        let text = "The old value of p is dropped. Then ◇1 moves into p.";
        for wrong in [
            "◇1 moves into p. Then the old value of p is dropped.",
            "◇1 moves into p. The old value of p is dropped first.",
        ] {
            let mut reversed = draft();
            assert!(reversed.timeline_panel.contains(text));
            reversed.timeline_panel = reversed.timeline_panel.replace(text, wrong);
            Document::parse(&reversed.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, reversed).is_err());
        }

        for (row, edit) in ["7", "12"]
            .into_iter()
            .flat_map(|row| ["destruction", "caption", "build", "link"].map(|kind| (row, kind)))
        {
            let mut p = draft();
            let xml = &mut p.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let dot = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some(row) && n.has_attribute("data-rv-drop")
                })
                .unwrap();
            let attr = dot.attribute_node("data-rv-details").unwrap();
            let mut data: serde_json::Value = serde_json::from_str(attr.value()).unwrap();
            let items = data["items"].as_array_mut().unwrap();
            assert_eq!(items.len(), 1);
            let drop = dot.attribute_node("data-rv-destruction").unwrap();
            let old = drop.value().parse::<u64>().unwrap();
            let build = items[0]["fact"]["Event"].as_u64().unwrap();
            assert_ne!(old, build);
            if edit == "destruction" {
                xml.replace_range(drop.range_value(), &build.to_string());
                Document::parse(xml).unwrap();
                assert!(publish(tcx, &file, &records, p).is_err());
                continue;
            }
            match edit {
                "caption" => {
                    items[0]["text"] =
                        "◇1 moves into p. The old value of p is dropped afterwards.".into()
                }
                "build" => items[0]["fact"]["Event"] = old.into(),
                "link" => items[0]["pieces"].as_array_mut().unwrap().reverse(),
                _ => unreachable!(),
            }
            let title = items
                .iter()
                .map(|v| v["text"].as_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ");
            let mut changes = [
                (attr.range_value(), data.to_string().replace('"', "&quot;")),
                (
                    dot.attribute_node("data-tooltip-text")
                        .unwrap()
                        .range_value(),
                    title,
                ),
            ];
            changes.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
            for (range, new) in changes {
                xml.replace_range(range, &new)
            }
            Document::parse(xml).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn taking_a_slice_and_copying_a_reference_have_different_claims() {
    with_compiler("34/after_call", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for (before, after) in [
            (r#"data-rv-event="slice""#, r#"data-rv-event="copy""#),
            (
                "z is assigned a slice of that String.",
                "z is assigned the immutable reference that id returns.",
            ),
            (
                "z holds a slice of the String that id’s result refers to.",
                "z holds the immutable reference returned by id.",
            ),
            (
                "A slice of the String that p refers to goes into z.",
                "p is copied into z.",
            ),
            (
                "Rust takes a slice through the returned reference. That slice goes to z",
                "Its result goes to z",
            ),
        ] {
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(before));
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{before}");
        }

        // Move the conversion in the drawing input. Both calls have
        // the same signature and keep the same owner borrowed.
        for (index, expected, wrong) in [(1, 3, 6), (2, 6, 3)] {
            let replace = |row: &mut Record, old, new| {
                let h = row.values.as_mut().unwrap().as_mut().unwrap().single_mut();
                assert!(h.shared.slices.remove(&old));
                assert!(h.shared.slices.insert(new));
            };
            replace(&mut records[index], expected, wrong);
            assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
            replace(&mut records[index], wrong, expected);
        }
    });
}

#[test]
fn the_heading_cannot_promise_a_write_through_a_lent_pointer() {
    with_compiler("43/waiting_method", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let fixed = "p isn’t mut, so you can’t reassign it.";
        assert!(p.timeline_panel.matches(fixed).count() >= 2);
        p.timeline_panel = p.timeline_panel.replace(
            fixed,
            &format!("{fixed} You can still change what it points to."),
        );
        Document::parse(&p.timeline_panel).unwrap();
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong sentence for Fixed(1)")
                && format!("{err:#}").contains("The mut in &mut is for writing through"),
            "{err:#}"
        );
    });
}

#[test]
fn the_whole_temporary_argument_and_its_drop_are_checked_again() {
    use history::Action;
    alter_both(
        "42/duplicate",
        "duplicate",
        "wrong end at clone or push_str",
        |h| {
            let shared = h.shared.ends.iter_mut().find(|e| e.issue == 2).unwrap();
            let shared = shared.last_mut();
            assert_eq!(shared.after, 3);
            shared.after = 6;
        },
    );
    alter_both("42/duplicate", "duplicate", "wrong temporary", |h| {
        let Action::Borrow { source, .. } = &mut h.events[5].action else {
            panic!()
        };
        source.token.start += 1;
    });
    alter_both("42/duplicate", "duplicate", "wrong temporary source", |h| {
        let Action::Borrow { receipt, .. } = &mut h.events[5].action else {
            panic!()
        };
        *receipt = 0;
        h.shared.loans.get_mut(&5).unwrap().receipt = 0;
    });
    alter_both(
        "42/scoped_clone",
        "inside",
        "wrong temporary disposal",
        |h| {
            assert!(matches!(h.events[10].action, Action::Drop { .. }));
            assert_eq!(h.events[10].row, 7);
            h.events[10].row = 8;
        },
    );
}

#[test]
fn a_returned_field_needs_the_right_projection_and_the_right_token() {
    use history::{Action, Mode};
    alter_both(
        "41/named_fields",
        "Pair::left",
        "wrong field identity, spelling or type",
        |h| {
            let field = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Read {
                        mode: Mode::Share,
                        field: Some(f),
                        ..
                    } => Some(f),
                    _ => None,
                })
                .unwrap();
            assert_eq!(field.index, 0);
            assert_eq!(field.spelling, "left");
            field.index = 1;
        },
    );
    alter_both(
        "41/spelled_field",
        "Flag::kind",
        "missing field selection",
        |h| {
            let field = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Read {
                        mode: Mode::Share,
                        field: Some(f),
                        ..
                    } => Some(f),
                    _ => None,
                })
                .unwrap();
            assert_eq!(field.spelling, "r#type");
            field.token.start += 2;
            field.spelling = "type".into();
        },
    );
}

#[test]
fn the_page_checks_the_required_inputs_of_each_method_result() {
    for (source, old, new) in [
        (
            "41/named_fields",
            "immutable reference to self.left.",
            "immutable reference to self.right.",
        ),
        ("41/spelled_field", "[[11,13,19]]", "[[10,28,33]]"),
        (
            "39/elided_receiver",
            "using z keeps y borrowed.",
            "using z keeps s borrowed.",
        ),
        ("39/elided_receiver", "[[19,22,24]]", "[[19,12,13]]"),
        (
            "39/impl_lifetime",
            "using r keeps s and y borrowed.",
            "using r keeps y borrowed.",
        ),
        (
            "39/receiver_bounds",
            "using direct keeps b and s borrowed.",
            "using direct keeps s borrowed.",
        ),
        (
            "39/receiver_paths",
            "other is assigned the immutable reference that as_str returns.",
            "other is assigned an immutable reference into d.",
        ),
    ] {
        with_compiler(source, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(old), "{old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{old}");
        });
    }
}

#[test]
fn the_saved_reference_and_the_owners_cannot_replace_each_other() {
    with_compiler("38/slice_origins", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for (claim, changed) in [
            (
                "a is assigned a slice of the String that p refers to.",
                "a is assigned an immutable reference into x.",
            ),
            (
                "using a keeps x and y borrowed.",
                "using a keeps x borrowed.",
            ),
            (
                "b is assigned the immutable reference that as_str returns.",
                "b is assigned a slice of the String that p refers to.",
            ),
        ] {
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(claim));
            p.timeline_panel = p.timeline_panel.replace(claim, changed);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{claim}");
        }

        // Both calls consume p and both owe x and y. Move the claim
        // together with its rendered text, or name either owner.
        for (position, changed) in [(0, None), (0, Some(0)), (0, Some(1)), (1, Some(2))] {
            let replace = |rec: &mut Record, next| {
                let h = rec.values.as_mut().unwrap().as_mut().unwrap().single_mut();
                let at = h
                    .events
                    .iter_mut()
                    .filter_map(|e| match &mut e.action {
                        history::Action::Call {
                            definition,
                            slice_of,
                            ..
                        } if definition.ends_with("as_str") => Some(slice_of),
                        _ => None,
                    })
                    .nth(position)
                    .unwrap();
                std::mem::replace(at, next)
            };
            let saved = replace(&mut records[2], changed);
            assert_ne!(changed, saved);
            assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
            replace(&mut records[2], saved);
        }
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
    });
}

#[test]
fn the_method_and_its_namesake_cannot_exchange_evidence() {
    with_compiler("32/namesake", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let mut p = page::render(&file, &records);
        let claim="b is assigned the immutable reference that as_str returns. By as_str’s signature, using b keeps s borrowed.";
        assert!(p.timeline_panel.contains(claim));
        p.timeline_panel = p
            .timeline_panel
            .replace(claim, "b is assigned an immutable reference into s.");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());

        // Change the proposed origin together with the rendered claim.
        // The independent replay must reject either direction of change.
        for (i, wrong) in [(3, None), (8, Some(0))] {
            let change = |records: &mut [super::super::Record], source| {
                let h = records[1]
                    .values
                    .as_mut()
                    .unwrap()
                    .as_mut()
                    .unwrap()
                    .single_mut();
                let history::Action::Call { slice_of, .. } = &mut h.events[i].action else {
                    unreachable!()
                };
                std::mem::replace(slice_of, source)
            };
            let saved = change(&mut records, wrong);
            assert_ne!(wrong, saved);
            assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
            change(&mut records, saved);
        }
    });
}

#[test]
fn a_unit_literal_cannot_take_the_place_of_an_assignments_result() {
    with_compiler("14/ingredients", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        // In `((), n = 1, ...)` the assignment owes a unit result
        // even though the literal in position zero does not.
        for edit in ["exchange", "omit", "repeat"] {
            let mut p = draft();
            let xml = &mut p.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let sign = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some("23")
                        && n.attribute("data-tooltip-text")
                            .is_some_and(|s| s.contains("unit value"))
                })
                .unwrap();
            let r = sign.range();
            let extra = match edit {
                "exchange" => xml[r.clone()].replace("element 1", "element 0"),
                "omit" => String::new(),
                "repeat" => xml[r.clone()].repeat(2),
                _ => unreachable!(),
            };
            assert_ne!(&xml[r.clone()], extra);
            xml.replace_range(r, &extra);
            Document::parse(xml).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "published {edit}"
            );
        }
    });
}

#[test]
fn empty_is_owed_only_for_the_checked_list() {
    with_compiler("15/empty_vectors", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert_eq!(good.inventory.iter().filter(|r| r.drawn).count(), 6);
        publish(tcx, &file, &records, good).unwrap();
        let mut changed = draft();
        let panel = &mut changed.timeline_panel;
        assert!(panel.contains("an empty Vec"));
        // Keep the joined tooltip and each individual sentence
        // consistent with one another while changing their claim.
        *panel = panel.replace("an empty Vec", "a full Vec");
        Document::parse(panel).unwrap();
        assert!(publish(tcx, &file, &records, changed).is_err());
    });
}

#[test]
fn read_the_dashes_the_reservation_the_loss_and_the_pointee() {
    with_compiler("16/reservations", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let page = draft();
        assert_eq!(page.inventory.iter().filter(|b| b.drawn).count(), 7);
        publish(tcx, &file, &records, page).unwrap();
        for (find, replace) in [
            ("format! borrows view immutably", "format! moves view"),
            (
                "push borrowed words mutably once its arguments were ready, on L49",
                "push borrowed words mutably once its arguments were ready, on L47",
            ),
            (
                r#"stroke-width="4" stroke-dasharray="5 3""#,
                r#"stroke-width="2" stroke-dasharray="5 3""#,
            ),
            (
                r#"stroke-width="2" stroke-dasharray="5 3""#,
                r#"stroke-width="4" stroke-dasharray="5 3""#,
            ),
            ("reserves a mutable borrow", "takes an immutable borrow"),
            (
                "mutably for the call. That borrow ends",
                "mutably from the start. That borrow ends",
            ),
            (
                "borrows values mutably for the call",
                "borrows values mutably from the start",
            ),
            (
                "That borrow ends when push returns",
                "That borrow ends before push begins",
            ),
            (
                "Until push begins, you can only read words",
                "Until push returns, you can only read words",
            ),
            (
                "push_str borrowed s mutably once its arguments were ready, on L21",
                "push_str borrowed s mutably once its arguments were ready, on L18",
            ),
            ("once its arguments were ready, ", ""),
            (
                "You can read through r, but",
                "You can reassign r or read through it, but",
            ),
            ("read or write through r", "only read through r"),
            ("so you can’t use s here.", "so you can use s here."),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(find), "{find}");
            p.timeline_panel = p.timeline_panel.replace(find, replace);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{replace}");
        }
    });
}

// The artist and the reader start with the very same planted mistake.
// The application and the loan evidence still come from rustc.
fn alter_both(source: &str, name: &str, reason: &str, alter: impl Fn(&mut History) + Send) {
    with_compiler(source, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == name).unwrap();
        let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let observed = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        alter(proposed);
        alter(observed);
        assert_eq!(*proposed, *observed);
        // An altered end may make even the local strokes impossible.
        // Require its precise independent rejection in either case.
        let err = match page::offer(&file, &records, &BTreeMap::new()) {
            Ok(p) => {
                Document::parse(&p.timeline_panel).unwrap();
                publish(tcx, &file, &records, p).unwrap_err()
            }
            Err(_) => {
                let record = records.iter().find(|r| r.name == name).unwrap();
                Member::derive(tcx, &file, &Grid::new(&file), record)
                    .err()
                    .expect("accepted altered history")
            }
        };
        assert!(format!("{err:#}").contains(reason), "{name} {err:#}");
    });
}

#[test]
fn the_same_usize_can_supply_either_end_of_a_range() {
    use crate::steps::history::{Action, SliceRange};
    // Swapping the sides changes neither the number of operands
    // nor their types, their order, or the required lifetime.
    for (from, to) in [
        (SliceRange::From, SliceRange::To),
        (SliceRange::To, SliceRange::From),
    ] {
        alter_both("64/two_halves", "split", "wrong range", move |h| {
            let mut found = false;
            for event in &mut h.events {
                if let Action::Call { range, .. } = &mut event.action {
                    if *range == Some(from) {
                        assert!(!found);
                        *range = Some(to);
                        found = true;
                    }
                }
            }
            assert!(found);
        });
    }
}

#[test]
fn index_needs_a_link_on_each_bracket() {
    with_compiler("55/text_range", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for bracket in ["[", "]"] {
            let mut p = page::render(&file, &records);
            let code = &mut p.code_panel;
            let tree = Document::parse(code).unwrap();
            let token = tree
                .descendants()
                .find(|n| n.attribute("class") == Some("fn") && n.text() == Some(bracket))
                .unwrap();
            let attr = token.attribute_node("hash").unwrap().range();
            code.replace_range(attr, "");
            Document::parse(code).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn index_range_endpoints_cannot_exchange_places() {
    alter_both("55/text_range", "part", "wrong index source", |h| {
        let history::Action::Call { args, .. } = &mut h.events[7].action else {
            panic!()
        };
        args.swap(1, 2);
    });
}

#[test]
fn copying_through_a_result_tracks_the_pointer_without_guessing_an_owner() {
    for slot in [0, 1] {
        // Each argument has the right type. Neither is known to be
        // the place that the copy reads.
        alter_both("65/a_score", "play", "wrong current contents", move |h| {
            let (_, c) = h.shared.contents.iter_mut().next().unwrap();
            assert_eq!(c.object.root, 3);
            c.object.root = slot;
            c.since = slot;
        });
    }
    // A new pointer is initialized at q. The thing it refers to
    // was already available to p.
    alter_both("65/saved_reader", "show", "wrong current contents", |h| {
        let (&later, _) = h
            .shared
            .references
            .iter()
            .find(|(_, r)| r.slot == 2)
            .unwrap();
        let (_, c) = h.shared.contents.iter_mut().next().unwrap();
        assert_eq!(c.object.root, 1);
        assert!(later > c.since);
        c.since = later;
    });
}

#[test]
fn copying_an_integer_need_not_identify_the_argument() {
    reject_word_change(
        "65/a_score",
        "What m points to is copied into n.",
        "a is copied through m into n.",
    );
    reject_word_change(
        "65/saved_reader",
        "What q points to is copied for this calculation.",
        "card is copied through q for this calculation.",
    );
}

#[test]
fn index_result_keeps_its_loan_until_the_element_copy() {
    with_compiler("55/copied_number", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "main").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
        let raw = &mut proof.loans.instructions;
        let (date, ..) = raw.elements.values_mut().next().unwrap();
        *date = raw.points[9]; // the call itself
        let e = Member::derive(tcx, &file, &grid, r)
            .err()
            .expect("accepted an earlier copy");
        assert!(
            format!("{e:#}").contains("element")
                || format!("{e:#}").contains("reference operation"),
            "{e:#}"
        );
    });
}

#[test]
fn index_explanations_identify_the_endpoint_and_the_borrowed_place() {
    reject_word_change(
        "55/text_range",
        "as the start of the range",
        "as the end of the range",
    );
    reject_word_change(
        "55/copied_number",
        "until it copies values[i] into number",
        "until it copies values[0] into number",
    );
}

#[test]
fn the_page_needs_every_operand_even_when_their_origins_agree() {
    use history::Action::Call;
    alter_both(
        "40/operand_sites",
        "same",
        "missing required argument",
        |h| {
            let r = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Call { requires, .. } if requires.len() == 2 => Some(requires),
                    _ => None,
                })
                .unwrap();
            assert_eq!(r.pop().unwrap().position, 1);
        },
    );
    alter_both(
        "40/operand_sites",
        "same",
        "wrong required argument or extent",
        |h| {
            let r = h
                .events
                .iter_mut()
                .filter_map(|e| match &mut e.action {
                    Call { requires, .. } => Some(requires),
                    _ => None,
                })
                .nth(1)
                .unwrap();
            // Underlining x alone still contains the whole identifier.
            assert_eq!(r[0].site.end - r[0].site.start, 2);
            r[0].site.start += 1;
        },
    );
    alter_both(
        "40/operand_sites",
        "literals",
        "wrong required argument or extent",
        |h| {
            let mut sites = h.events.iter_mut().filter_map(|e| match &mut e.action {
                Call { requires, .. } => Some(&mut requires[0].site),
                _ => None,
            });
            let first = *sites.next().unwrap();
            let second = sites.next().unwrap();
            assert!(first.end < second.start);
            *second = first;
        },
    );
}

#[test]
fn trimming_needs_its_operand_but_has_no_as_str_guarantee() {
    use history::Action::Call;
    alter_both("52/trimmed", "main", "missing required argument", |h| {
        let Call { requires, .. } = &mut h.events[4].action else {
            panic!()
        };
        assert_eq!(requires.len(), 1);
        requires.clear();
    });
    alter_both("52/trimmed", "main", "wrong String guarantee", |h| {
        let Call { slice_of, .. } = &mut h.events[4].action else {
            panic!()
        };
        assert!(slice_of.replace(0).is_none());
    });
    alter_both("52/length", "main", "incomplete saved arguments", |h| {
        assert!(h.shared.arguments.remove(&4).is_some());
    });
    reject_word_change(
        "52/length",
        "len has returned, so this immutable borrow of s ends here.",
        "trim has returned, so this immutable borrow of s ends here.",
    );
}

#[test]
fn only_the_resolved_method_and_conversion_supply_slice_claims() {
    use history::Action::Call;
    alter_both("32/namesake", "separate", "wrong String guarantee", |h| {
        let view = h
            .events
            .iter_mut()
            .find_map(|e| match &mut e.action {
                Call {
                    definition,
                    slice_of,
                    ..
                } if definition == "as_str" => Some(slice_of),
                _ => None,
            })
            .unwrap();
        assert!(view.replace(0).is_none());
    });
    alter_both("32/namesake", "separate", "wrong String guarantee", |h| {
        let view = h.events.iter_mut().find_map(|e| match &mut e.action {
            Call { slice_of, .. } => slice_of.take(),
            _ => None,
        });
        assert_eq!(view, Some(0));
    });
    alter_both(
        "34/after_call",
        "later",
        "wrong implicit conversions",
        |h| {
            assert_eq!(h.shared.slices.len(), 1);
            h.shared.slices.clear();
        },
    );
}

#[test]
fn the_second_issue_and_the_first_loss_have_their_own_evidence() {
    alter_both(
        "40/several_routes",
        "routes",
        "incomplete saved arguments",
        |h| {
            let a = h
                .shared
                .arguments
                .values_mut()
                .find(|a| a.issues.len() == 2)
                .unwrap();
            a.issues.pop();
        },
    );
    alter_both("40/first_loss", "first", "wrong conflicts", |h| {
        for v in h.shared.references.values_mut() {
            if let Some((_, first)) = v.conflicts.pop() {
                assert_eq!(v.lost, Some(first));
                v.lost = Some(v.conflicts[0].1);
            }
        }
        // Keep the later hovers consistent with the altered columns.
        for answer in h.gaps.iter_mut().flat_map(|g| &mut g.slots) {
            if answer.invalid == Some(history::Loss::Activation(13)) {
                answer.invalid = Some(history::Loss::Activation(16));
            }
        }
    });
    alter_both("40/first_loss", "first", "wrong loss at gap", |h| {
        let gap = h.gaps.iter_mut().find(|g| g.first == 9).unwrap();
        let first = gap.slots[2].invalid.replace(history::Loss::Activation(16));
        assert_eq!(first, Some(history::Loss::Activation(13)));
    });
    alter_both("40/first_loss", "first", "wrong first loss", |h| {
        let mut n = 0;
        for v in h.shared.references.values_mut() {
            // x is the first argument, but y is activated first.
            let [(_, other), (_, first)] = v.conflicts[..] else {
                continue;
            };
            assert_eq!(v.lost, Some(first));
            assert_ne!(other, first);
            v.lost = Some(other);
            n += 1;
        }
        assert_eq!(n, 2);
    });
}

#[test]
fn recover_the_permissions_even_if_both_readings_change_the_same_answer() {
    use history::Answer;
    with_compiler("16/reservations", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let flip = |records: &mut [Record], bit: fn(&mut Answer) -> &mut bool| {
            let r = records.iter_mut().find(|r| r.name == "through").unwrap();
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let observed = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed;
            for h in [proposed, observed] {
                let g = h.gaps.iter_mut().find(|g| g.first == 38).unwrap();
                let value = bit(&mut g.slots[0]);
                *value = !*value;
            }
        };
        // The reservation restricts *r. Reassignment of r is legal.
        let answers: [fn(&mut Answer) -> &mut bool; 6] = [
            |a| &mut a.assign,
            |a| &mut a.read,
            |a| &mut a.exclusive,
            |a| a.take.as_mut().unwrap(),
            |a| &mut a.through.as_mut().unwrap().read,
            |a| &mut a.through.as_mut().unwrap().write,
        ];
        for bit in answers {
            flip(&mut records, bit);
            // A false read answer can already stop layout at a dot.
            // Exercise the page reader independently of that check.
            let r = records.iter().find(|r| r.name == "through").unwrap();
            let e = Member::derive(tcx, &file, &Grid::new(&file), r)
                .err()
                .expect("accepted a changed permission");
            assert!(
                format!("{e:#}").contains("wrong permissions at break"),
                "{e:#}"
            );
            flip(&mut records, bit);
        }
        // Assignment changes the words alone. Even a matching page
        // and two matching histories must fail publication.
        flip(&mut records, |a| &mut a.assign);
        let p = page::render(&file, &records);
        assert!(p.inventory.iter().all(|r| r.drawn));
        assert!(p
            .timeline_panel
            .contains("You can read through r, but you can’t write through it or move it here."));
        let e = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{e:#}").contains("wrong permissions at break"),
            "{e:#}"
        );
        flip(&mut records, |a| &mut a.assign);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
    });
}

#[test]
fn a_mutable_result_keeps_its_loan_even_if_both_histories_omit_it() {
    with_compiler("54/update_count", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "slot").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        for value in [None, Some(0)] {
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let observed = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed;
            for h in [proposed, observed] {
                h.shared.returned = value;
            }
            let e = Member::derive(tcx, &file, &grid, r)
                .err()
                .expect("accepted a different loan");
            assert!(format!("{e:#}").contains("wrong mutable return"), "{e:#}");
        }
    });
}

#[test]
fn a_mutable_result_sign_does_not_consume_the_result() {
    use history::Action;
    with_compiler("54/unused_id", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "main").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        // Leave the call, all positions and the sign unchanged.
        // Remove the statement and substitute a non-consuming event.
        r.written.as_mut().ok().unwrap().discards.clear();
        let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let observed = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        for h in [proposed, observed] {
            let event = h
                .events
                .iter_mut()
                .find(|e| matches!(e.action, Action::Unused { .. }))
                .unwrap();
            let Action::Unused { value } = event.action else {
                unreachable!()
            };
            event.action = Action::Complete { call: value };
        }
        let e = Member::derive(tcx, &file, &grid, r)
            .err()
            .expect("accepted an unconsumed mutable result");
        assert!(
            format!("{e:#}").contains("result without a consumer"),
            "{e:#}"
        );
    });
}

#[test]
fn a_mutable_result_does_not_identify_the_object_stored_into() {
    reject_word_change("54/first_number", "what left points to.", "pair.");
    reject_word_change(
        "54/update_count",
        "By slot’s signature, using c keeps count borrowed mutably",
        "c points to count",
    );
    reject_word_change(
        "54/update_count",
        "q holds a mutable reborrow of the reference returned by slot.",
        "q is a mutable reference to total.",
    );
    reject_word_change(
        "54/unused_id",
        "The mutable reference that id returns isn’t used.",
        "id",
    );
}

#[test]
fn a_reference_result_needs_a_consumer_even_if_both_histories_omit_it() {
    use crate::steps::{history::Action, words::Ground};
    fn change_to(h: &mut History, ty: Kind) {
        let result = h
            .events
            .iter_mut()
            .find_map(|e| match &mut e.action {
                Action::Call {
                    definition, result, ..
                } if definition == "change" => Some(result),
                _ => None,
            })
            .expect("change after completing its argument");
        *result = ty;
    }
    with_compiler("16/change", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        // Use a page without any result mark for change. Alter both
        // walks independently of its rendering, so even an incomplete
        // pair of histories reaches the reader.
        let mut original = read(tcx, &mut file);
        evidence(tcx, &file, &mut original, Trace::Page);
        for ty in [Kind::Mutable(Ground::String), Kind::Shared(Ground::String)] {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let r = records.iter_mut().find(|r| r.name == "greeting").unwrap();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            change_to(proposed, ty.clone());
            change_to(&mut proof.observed, ty.clone());
            assert_eq!(proposed, &proof.observed);
            let p = page::render(&file, &original);
            assert!(p.inventory.iter().any(|r| r.name == "greeting" && r.drawn));
            let error = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{error:#}").contains(if ty.is_mutable_reference() {
                    "mutable result"
                } else {
                    "missing result"
                }),
                "{error:#}"
            );
        }
    });
}

#[test]
fn even_matching_notes_and_inventory_need_the_actual_reason() {
    with_compiler("15/notices", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        // The if is real. Its condition contains no &&.
        let e = p.inventory.iter_mut().find(|e| e.name == "array").unwrap();
        assert_eq!(e.notice, Some(Notice::Destructure));
        e.notice = Some(Notice::And);
        p.notes[1] = Notice::And.say(&["array".into()]);
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn masks_shapes_and_words_are_checked_even_when_the_paths_rejoin() {
    with_compiler("21/successive", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let reject = |label: &str, change: &dyn Fn(&mut String)| {
            let mut page = draft();
            let original = page.timeline_panel.clone();
            change(&mut page.timeline_panel);
            assert_ne!(original, page.timeline_panel, "absent target {label}");
            Document::parse(&page.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, page).is_err(),
                "published {label}"
            );
        };
        for (a, b) in [
            (r#"data-rv-drop-ways="f7""#, r#"data-rv-drop-ways="fb""#),
            (r#"data-rv-drop-ways="30""#, r#"data-rv-drop-ways="33""#),
            (
                r#"class="possible" fill="none""#,
                r#"class="notch" fill="var(--rv-drop-notch)""#,
            ),
            (r#"data-rv-ways="ff""#, r#"data-rv-ways="fe""#),
            (r#"data-rv-ways="f""#, r#"data-rv-ways="f0""#),
            (r#"r="5""#, r#"r="0""#),
            (r#"data-rv-choice=""#, r#"data-rv-choice="2"#),
            ("&quot;Way&quot;:[", "&quot;Way&quot;:[1"),
            ("s may have moved on L5", "s moved on L5"),
            ("c is read here.", "c moves here."),
            (
                "If s still owns a String, that String is dropped first.",
                "The String that s owned is dropped here.",
            ),
        ] {
            reject(a, &|text| *text = text.replace(a, b));
        }
        reject("prior without a destruction", &|text| {
            ordinary_action(text, "Prior", "Write")
        });
        for kind in ["leg", "rail", "fork", "line", "arrow", "dot", "fn"] {
            reject(kind, &|text| {
                let range = Document::parse(text)
                    .unwrap()
                    .descendants()
                    .find(|n| {
                        n.has_attribute("data-rv-ways") && n.attribute("data-rv-kind") == Some(kind)
                    })
                    .unwrap()
                    .range();
                text.replace_range(range, "");
            });
        }
        reject("slope over ring", &|text| {
            let d = Document::parse(text).unwrap();
            let leg = d
                .descendants()
                .find(|n| n.attribute("data-rv-kind") == Some("leg"))
                .unwrap()
                .range();
            let ring = d
                .descendants()
                .find(|n| n.attribute("data-rv-kind") == Some("fork"))
                .unwrap()
                .range();
            let markup = text[ring.clone()].to_owned();
            text.replace_range(ring, "");
            text.insert_str(leg.start, &markup);
        });
        // Move the entire slant, not just the hitbox or its data.
        reject("slant bent off track", &|text| {
            let doc = Document::parse(text).unwrap();
            let leg = doc
                .descendants()
                .find(|n| n.attribute("data-rv-kind") == Some("leg"))
                .unwrap();
            let edits: Vec<_> = leg
                .descendants()
                .filter_map(|el| el.attribute_node("points"))
                .map(|a| {
                    let moved = a
                        .value()
                        .split_whitespace()
                        .map(|p| {
                            let (x, y) = p.split_once(',').unwrap();
                            format!("{},{}", x.parse::<usize>().unwrap() + 1, y)
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    (a.range_value(), moved)
                })
                .collect();
            for (range, replacement) in edits.into_iter().rev() {
                text.replace_range(range, &replacement);
            }
        });
    });
}

#[test]
fn a_copy_and_its_sign_agree_on_the_call_and_the_unused_result() {
    with_compiler("37/unused_copies", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (old, new) in [
            (
                "p is copied into id. The reference it returns isn’t used.",
                "p is copied into id.",
            ),
            ("p is copied into id.", "p moves into id."),
            ("The immutable reference that id returns isn’t used.", "id"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old));
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{old}");
        }

        // The two calls have identical text. Keep the function and
        // operand tokens paired, but give the first sign the second
        // sign's ranges. Also try putting the separate sign back.
        for extra in [false, true] {
            let mut p = draft();
            let xml = &mut p.timeline_panel;
            let (target, replacement) = {
                let doc = Document::parse(xml).unwrap();
                let mut signs = doc.descendants().filter(|n| {
                    n.attribute("data-rv-kind") == Some("fn")
                        && n.attribute("data-rv-line") == Some("15")
                });
                let sign = signs.next().unwrap();
                let other = signs.next().unwrap();
                assert!(signs.next().is_none());
                assert_eq!(
                    sign.attribute("data-tooltip-text"),
                    other.attribute("data-tooltip-text")
                );
                if extra {
                    let at = sign.range().end;
                    (at..at, xml[sign.range()].to_owned())
                } else {
                    let attr = sign.attribute_node("data-rv-details").unwrap();
                    let mut data: serde_json::Value = serde_json::from_str(attr.value()).unwrap();
                    let second: serde_json::Value =
                        serde_json::from_str(other.attribute("data-rv-details").unwrap()).unwrap();
                    assert_ne!(data["pieces"], second["pieces"]);
                    data["pieces"] = second["pieces"].clone();
                    (attr.range_value(), data.to_string().replace('"', "&quot;"))
                }
            };
            xml.replace_range(target, &replacement);
            Document::parse(xml).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn the_sign_on_the_second_argument_cannot_move_to_the_first() {
    with_compiler("37/unused_ends", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let xml = &mut p.timeline_panel;
        // Both signs name the same call, have the same Function
        // fact, and share a height. Exchange only their captions.
        let mut edits = vec![];
        {
            let doc = Document::parse(xml).unwrap();
            let mut signs = doc.descendants().filter(|n| {
                n.attribute("data-rv-kind") == Some("fn")
                    && n.attribute("data-rv-line") == Some("7")
            });
            let left = signs.next().unwrap();
            let right = signs.next().unwrap();
            assert!(signs.next().is_none());
            assert_eq!(
                left.attribute("data-rv-var"),
                right.attribute("data-rv-var")
            );
            for key in ["data-rv-details", "data-tooltip-text"] {
                let a = left.attribute_node(key).unwrap().range_value();
                let b = right.attribute_node(key).unwrap().range_value();
                assert_ne!(xml[a.clone()], xml[b.clone()]);
                let swap = (xml[b.clone()].to_owned(), xml[a.clone()].to_owned());
                edits.extend([(a, swap.0), (b, swap.1)]);
            }
        }
        edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        for (r, s) in edits {
            xml.replace_range(r, &s);
        }
        Document::parse(xml).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn both_attached_and_separate_function_signs_are_required() {
    for (name, kind, phrase) in [
        (
            "30/last_use",
            "fn",
            "The immutable reference that id returns isn’t used.",
        ),
        (
            "37/unused_signs",
            "fn",
            "The immutable reference that keep returns isn’t used.",
        ),
        (
            "37/unused_signs",
            "fn",
            "The immutable reference that pass returns isn’t used.",
        ),
        (
            "30/forward",
            "arrow",
            "The immutable reference that keep returns is passed to see.",
        ),
    ] {
        with_compiler(name, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            let range = {
                let doc = Document::parse(&p.timeline_panel).unwrap();
                doc.descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some(kind)
                            && n.attribute("data-tooltip-text")
                                .is_some_and(|s| s.contains(phrase))
                    })
                    .unwrap()
                    .range()
            };
            p.timeline_panel.replace_range(range, "");
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "missing sign for {name}"
            );
        });
    }
}

#[test]
fn the_same_three_arms_must_be_read_in_order_in_both_columns() {
    with_compiler("22/order_of_arms", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let mut changed = draft();
        let text = &mut changed.timeline_panel;
        assert!(text.contains("Arm 2."));
        *text = text.replace("Arm 2.", "Arm 3.");
        assert!(publish(tcx, &file, &records, changed).is_err());

        // Keep all the shapes and the union of masks. Exchange just
        // the two effects in one column. It would now be possible to
        // follow the first way and falsely infer both moves.
        let mut changed = draft();
        let text = &mut changed.timeline_panel;
        let doc = Document::parse(text).unwrap();
        let exchange = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-label") == Some("x"))
            .filter_map(|n| n.attribute_node("data-rv-ways"))
            .filter_map(|a| {
                Some((
                    a.range_value(),
                    match a.value() {
                        "1" => "4",
                        "4" => "1",
                        _ => return None,
                    },
                ))
            })
            .collect::<Vec<_>>();
        assert!(exchange.len() >= 2);
        for (at, value) in exchange.into_iter().rev() {
            text.replace_range(at, value);
        }
        Document::parse(text).unwrap();
        assert!(publish(tcx, &file, &records, changed).is_err());
    });
}

#[test]
fn signs_on_disjoint_ways_cannot_cover_one_another() {
    with_compiler("21/parallel_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let mut p = draft();
        let text = &mut p.timeline_panel;
        let doc = Document::parse(text).unwrap();
        // Move the two source signs together. Each supplies an
        // arrow to the receiving sign for f on its own arm.
        let mut ways = vec![];
        let signs = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("fn")
                    && n.attribute("data-rv-label") == Some("Vec::new")
            })
            .map(|el| {
                ways.push(el.attribute("data-rv-ways").unwrap());
                el.first_child().unwrap().range().start..el.last_child().unwrap().range().end
            })
            .collect::<Vec<_>>();
        assert_eq!(ways, ["1", "2"]);
        let position = text[signs[0].clone()].to_owned();
        assert_ne!(&text[signs[1].clone()], position);
        text.replace_range(signs[1].clone(), &position);
        Document::parse(text).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn the_unwritten_way_points_at_the_whole_keyword() {
    with_compiler("21/perhaps", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        // Change every copy of this token on every participating
        // column. The code panel itself still prints both letters.
        assert!(p.timeline_panel.contains("[[[5,4,6]]]"));
        p.timeline_panel = p.timeline_panel.replace("[[[5,4,6]]]", "[[[5,4,5]]]");
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn one_exclusive_use_cannot_stand_in_for_another_on_a_result() {
    with_compiler("36/two_changes", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        for (from, to) in [
            (
                "b was borrowed mutably on L13",
                "a was borrowed mutably on L14",
            ),
            (
                "using q would keep a and b borrowed.",
                "using q would keep b borrowed.",
            ),
            (
                "by r (from either). The last of these borrows",
                "by r and r. The last of these borrows",
            ),
        ] {
            let mut page = draw();
            assert!(page.timeline_panel.contains(from));
            page.timeline_panel = page.timeline_panel.replace(from, to);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, page).is_err(), "{to}");
        }
    });
}

#[test]
fn the_star_belongs_to_the_test_and_the_copy_to_one_arm() {
    with_compiler("53/larger_number", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for omit in [true, false] {
            let mut draft = page::render(&file, &records);
            let s = &mut draft.timeline_panel;
            let doc = Document::parse(s).unwrap();
            let dot = |ways| {
                doc.descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some("dot")
                            && n.attribute("data-rv-label") == Some("a")
                            && n.attribute("data-rv-line") == Some("4")
                            && n.attribute("data-rv-ways") == Some(ways)
                    })
                    .unwrap()
            };
            let star = dot("3")
                .children()
                .find(|n| n.has_tag_name("path"))
                .unwrap()
                .range();
            let after = dot("1")
                .children()
                .find(|n| n.has_tag_name("circle"))
                .unwrap()
                .range()
                .end;
            if omit {
                s.replace_range(star, "");
            } else {
                let extra = s[star].to_owned();
                s.insert_str(after, &extra);
            }
            Document::parse(s).unwrap();
            let err = publish(tcx, &file, &records, draft).unwrap_err();
            let reason = if omit {
                "missing star"
            } else {
                "extra shape on dot"
            };
            assert!(format!("{err:#}").contains(reason), "{err:#}");
        }
    });
}

#[test]
fn the_copy_to_the_caller_belongs_to_the_selected_arm() {
    with_compiler("53/larger_number", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        // Substitute b for a in both accounts, including the
        // receipt and token. The row and the lifetimes agree.
        let r = &mut records[0];
        let histories = r.values.as_mut().unwrap().as_mut().unwrap();
        let proofs = r.proof.as_mut().unwrap().as_mut().unwrap();
        let source = histories
            .iter()
            .find_map(|p| {
                if p.via[0].arm != 1 {
                    return None;
                }
                p.value.events.iter().find_map(|e| match e.action {
                    history::Action::Read {
                        source,
                        receipt,
                        mode: history::Mode::Copy,
                        field: None,
                    } => Some((source, receipt)),
                    _ => None,
                })
            })
            .unwrap();
        let change = |h: &mut History| {
            for e in &mut h.events {
                if let history::Action::Read {
                    source: s,
                    receipt,
                    mode: history::Mode::Copy,
                    field: None,
                } = &mut e.action
                {
                    assert_eq!((s.slot, source.0.slot), (0, 1));
                    assert_eq!(s.token.first, source.0.token.first);
                    (*s, *receipt) = source;
                    return;
                }
            }
            panic!("missing returned copy")
        };
        for (h, proof) in histories.values_mut().zip(proofs.values_mut()) {
            if h.turns[0].arm == 0 {
                change(h);
                change(&mut proof.observed);
                assert_eq!(*h, proof.observed);
            }
        }
        let error = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(
            format!("{error:#}").contains("wrong parameter at return"),
            "{error:#}"
        );
    });
}

#[test]
fn a_result_cannot_lose_one_input_or_certify_a_target() {
    with_compiler("30/longest", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for (old, new) in [
            ("[8,24,26]", "[8,20,22]"),
            (
                "using r keeps x and y borrowed.",
                "using r keeps x borrowed.",
            ),
            (
                "By longest’s signature, using r keeps x and y borrowed.",
                "It points to x.",
            ),
            ("so this borrow ends on L10.", "so this borrow ends on L9."),
            (
                "using z would keep x and y borrowed.",
                "using z would keep y borrowed.",
            ),
        ] {
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(old));
            // Alter the details and their visible projection together.
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "accepted {new}");
        }
        let h = records[1]
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        let history::Action::Call { requires, .. } = &mut h.events[5].action else {
            unreachable!()
        };
        requires.pop();
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn a_copy_keeps_its_supplier_even_when_no_local_loan_is_needed() {
    use history::Origin;
    alter_both(
        "38/saved_string",
        "read_again",
        "wrong reference origin",
        |h| {
            let kept = h
                .shared
                .references
                .values_mut()
                .find(|r| r.slot == 1)
                .unwrap();
            assert!(matches!(kept.origin, Origin::Result(_)));
            kept.origin = Origin::Literal;
        },
    );
    alter_both("44/two_views", "views", "wrong reference origin", |h| {
        let second = h
            .shared
            .references
            .values()
            .find(|r| r.slot == 3)
            .unwrap()
            .origin;
        let copy = h
            .shared
            .references
            .values_mut()
            .find(|r| r.slot == 4)
            .unwrap();
        assert!(matches!((copy.origin,second),(Origin::Result(a),Origin::Result(b)) if a!=b));
        copy.origin = second;
    });
    alter_both("44/two_views", "incoming", "wrong reference origin", |h| {
        let copy = h
            .shared
            .references
            .values_mut()
            .find(|r| r.slot == 2)
            .unwrap();
        assert_eq!(copy.origin, Origin::Parameter(0));
        copy.origin = Origin::Parameter(1);
    });
}

#[test]
fn every_holder_counts_even_with_one_issue_and_one_name() {
    use history::Holder;
    for (source, name, n) in [
        ("44/two_holders", "copies", 2),
        ("44/waiting_pair", "wait", 2),
        ("44/waiting_pair", "later", 3),
    ] {
        alter_both(source, name, "wrong holders at gap", move |h| {
            let a = h
                .gaps
                .iter_mut()
                .map(|g| &mut g.slots[0])
                .find(|a| a.demands.len() == n)
                .unwrap();
            let removed = a.demands.pop().unwrap();
            assert_eq!(a.demands[0].issue, removed.issue);
            assert_ne!(a.demands[0].by, removed.by);
        });
    }
    alter_both("44/two_holders", "copies", "wrong insertion point", |h| {
        let g = h
            .gaps
            .iter_mut()
            .find(|g| g.slots[0].demands.len() == 2)
            .unwrap();
        assert!(matches!(
            h.events[g.cut - 1].action,
            history::Action::Inspect { .. }
        ));
        g.cut -= 1;
    });
    alter_both("44/waiting_pair", "wait", "wrong holders at gap", |h| {
        let a = h
            .gaps
            .iter_mut()
            .map(|g| &mut g.slots[0])
            .find(|a| a.demands.len() == 2)
            .unwrap();
        a.demands[1] = a.demands[0];
    });
    alter_both("44/waiting_pair", "wait", "wrong last use of a loan", |h| {
        let (&operand, first) = h.shared.arguments.first_key_value().unwrap();
        let end = h.shared.ends[0].last_mut();
        let by = Holder::Argument {
            operand,
            call: first.call,
        };
        assert_ne!(end.by, by);
        end.by = by;
    });
}

#[test]
fn last_use_needs_the_receipt_at_the_compiler_edge() {
    use history::{Action, Holder};
    for name in ["saved", "together"] {
        alter_both("44/two_holders", name, "wrong last use of a loan", |h| {
            let (after, receipt) = h
                .events
                .iter()
                .enumerate()
                .find_map(|(i, e)| match e.action {
                    Action::Inspect { slot: 1, receipt } => Some((i, receipt)),
                    _ => None,
                })
                .unwrap();
            let end = h.shared.ends[0].last_mut();
            assert!(end.after > after);
            end.after = after;
            end.by = Holder::Named { slot: 1, receipt };
            // Also offer the owner for another borrow on the next
            // line. A placement test alone would accept that story.
            for g in &mut h.gaps {
                if g.cut > after && !g.slots[0].demands.is_empty() {
                    let a = &mut g.slots[0];
                    a.demands.clear();
                    a.exclusive = true;
                    a.assign = true;
                    a.take = Some(true);
                }
            }
        });
    }
}

#[test]
fn the_dated_edge_also_has_a_source_line() {
    for (source, name, expected, replacement) in [
        ("44/waiting_pair", "wait", 13, 11),
        ("44/two_holders", "saved", 18, 17),
    ] {
        with_compiler(source, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            for h in [&mut *proposed, &mut proof.observed] {
                let last = h.shared.ends[0].last().unwrap().after;
                assert_eq!(h.events[last].row, expected);
                h.events[last].row = replacement;
            }
            // An earlier date would split a stroke inside a waiting
            // argument. Test the publication rule before laying it out.
            assert_eq!(*proposed, proof.observed);
            let Ok(f) = &r.written else {
                panic!("expected a written function")
            };
            let limits = witnesses::Continuations::collect(std::iter::once(&*proof)).unwrap();
            let err = witnesses::verify(&file, f, proof, &limits).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong line of last use"),
                "{err:#}"
            );
        });
    }
}

#[test]
fn a_loan_end_needs_both_sides_of_the_compiler_transition() {
    for before in [false, true] {
        with_compiler("44/two_holders", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let r = records.iter_mut().find(|r| r.name == "saved").unwrap();
            let end = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .loans
                .ends[0];
            let point = if before {
                &mut end.before
            } else {
                &mut end.after
            };
            point[1] += 1;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong compiler edge at loan end"),
                "{err:#}"
            );
        });
    }
}

#[test]
fn the_receiver_starts_inside_the_arms() {
    with_compiler("23/choose_one", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for kind in ["fork", "leg"] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let doc = Document::parse(text).unwrap();
            let find = |name| {
                doc.descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some(kind)
                            && n.attribute("data-rv-label") == Some(name)
                    })
                    .unwrap()
            };
            let x = find("x");
            let z = find("z");
            let mut children = z.children();
            let start = children.next().unwrap().range().start;
            assert!(children.next().is_none());
            let extra = text[x.first_child().unwrap().range()].to_owned();
            text.insert_str(start, &extra);
            Document::parse(text).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{kind} before the first installation"
            );
        }
    });
}

#[test]
fn a_let_leg_cannot_use_the_subject_as_its_pattern() {
    with_compiler("24/is_none", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        assert!(p.timeline_panel.contains("[[[5,11,15]]]"));
        p.timeline_panel = p.timeline_panel.replace("[[[5,11,15]]]", "[[[5,18,19]]]");
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn a_target_must_not_claim_its_siblings_ink() {
    for source in ["24/reach", "22/eight", "23/smaller_choice", "134/enum_data"] {
        with_compiler(source, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            for upper in [true, false] {
                let mut p = page::render(&file, &records);
                let d = Document::parse(&p.timeline_panel).unwrap();
                let leg = d
                    .descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some("leg") && n.children().count() == 2
                    })
                    .unwrap();
                let ring = leg
                    .next_siblings()
                    .find(|n| n.attribute("data-rv-kind") == Some("fork"))
                    .unwrap();
                let joint = ring.children().nth(usize::from(!upper)).unwrap();
                let path = leg
                    .children()
                    .nth(usize::from(!upper))
                    .unwrap()
                    .first_child()
                    .unwrap();
                let span = path.attribute_node("points").unwrap();
                let (a, b) = span.value().split_once(' ').unwrap();
                let center = format!(
                    "{},{}",
                    joint.attribute("cx").unwrap(),
                    joint.attribute("cy").unwrap()
                );
                let change = if upper {
                    format!("{center} {b}")
                } else {
                    format!("{a} {center}")
                };
                p.timeline_panel.replace_range(span.range_value(), &change);
                assert!(publish(tcx, &file, &records, p).is_err());
            }
        });
    }
}

#[test]
fn every_issue_on_a_leg_has_its_own_return() {
    with_compiler("25/reserved_in_arm", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let mut p = draft();
        ordinary_action(&mut p.timeline_panel, "DirectAt", "Borrow");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
        for (before, after) in [
            ("&quot;ReleaseAt&quot;:", "&quot;DirectAt&quot;:"),
            (
                "mutably for the call. That borrow ends",
                "mutably while waiting. That borrow ends",
            ),
        ] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            assert!(text.contains(before));
            *text = text.replace(before, after);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{before}");
        }
        let mut p = draft();
        let text = &mut p.timeline_panel;
        let doc = Document::parse(text).unwrap();
        let at = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-event") == Some("end_borrow")
                    && n.attribute("data-rv-ways") == Some("1")
            })
            .unwrap();
        let mark = at.range();
        text.replace_range(mark, "");
        Document::parse(text).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn the_entrance_is_an_obligation_even_on_a_skip() {
    with_compiler("26/on_skip", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (a, b) in [
            ("ends on L5 or L6", "ends on L6"),
            ("In this branch, r isn’t used any more", "r was read here"),
            (
                "this immutable borrow of x ends here",
                "this immutable borrow of r ends here",
            ),
        ] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            assert!(text.contains(a), "{a}");
            *text = text.replace(a, b);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{a}");
        }
        for change in 0..3 {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let d = Document::parse(text).unwrap();
            let arrow = d
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-event") == Some("end_borrow")
                        && n.attribute("data-rv-ways") == Some("2")
                })
                .unwrap();
            let replacement = match change {
                0 => String::new(),
                1 => text[arrow.range()].replace("data-rv-ways=\"2\"", "data-rv-ways=\"1\""),
                _ => text[arrow.range()].replace("5 3", "4 2"),
            };
            let at = arrow.range();
            assert_ne!(text[at.clone()], replacement);
            text.replace_range(at, &replacement);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn a_change_on_only_one_leg_can_rule_out_using_a_reference() {
    with_compiler("26/changed", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for replacement in ["moved", "was borrowed mutably", "may have moved"] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let before = "may have been borrowed mutably";
            assert!(text.contains(before));
            *text = text.replace(before, replacement);
            assert!(publish(tcx, &file, &records, p).is_err(), "{replacement}");
        }
    });
}

#[test]
fn both_names_and_remaining_borrows_are_visible() {
    for (source, from, to) in [
        (
            "27/pair_of_names",
            "r and q aren’t used any more",
            "r isn’t used any more",
        ),
        ("27/read_again", ", but x is still borrowed", ""),
        ("27/one_of_three", "on L10 or earlier", "on L10"),
        (
            "27/same_owner",
            "may have been reassigned",
            "may have moved",
        ),
    ] {
        with_compiler(source, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let mut draft = page::render(&file, &records);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let text = &mut draft.timeline_panel;
            assert!(text.contains(from), "{source}");
            *text = text.replace(from, to);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, draft).is_err(), "{source}");
        });
    }
}

#[test]
fn one_common_return_requires_both_tips_and_their_exact_support() {
    with_compiler("28/either_owner", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for change in 0..11 {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let d = Document::parse(text).unwrap();
            let target = |kind: &str, bit: &str| {
                d.descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some(kind)
                            && n.attribute("data-rv-ways") == Some(bit)
                            && (kind == "stem"
                                || n.attribute("data-rv-event") == Some("end_borrow"))
                    })
                    .unwrap()
            };
            let stem = target("stem", "3");
            let top = target("arrow", "1");
            let bottom = target("arrow", "2");
            let mark = match change {
                0..=4 => stem,
                5..=7 => top,
                _ => bottom,
            };
            let before = mark.range();
            let ink = &text[before.clone()];
            let replacement = match change {
                0 | 5 | 8 => String::new(),
                1 => ink.replace("data-rv-ways=\"3\"", "data-rv-ways=\"2\""),
                2 => ink.replace("r=\"5\"", "r=\"6\""),
                3 => ink.replace("One immutable borrow ends", "Two immutable borrows end"),
                4 => {
                    let x = stem
                        .descendants()
                        .find(|n| n.has_tag_name("circle"))
                        .unwrap()
                        .attribute("cx")
                        .unwrap();
                    ink.replace(&format!("cx=\"{x}\""), "cx=\"10\"")
                }
                6 => ink.replace("data-rv-ways=\"1\"", "data-rv-ways=\"3\""),
                7 => ink.replace("of a ends", "of b ends"),
                9 => ink.replace("data-rv-ways=\"2\"", "data-rv-ways=\"1\""),
                _ => {
                    let path = bottom
                        .descendants()
                        .find(|n| n.has_tag_name("polyline"))
                        .unwrap()
                        .attribute("points")
                        .unwrap();
                    let left = top
                        .descendants()
                        .find(|n| n.has_tag_name("polyline"))
                        .unwrap()
                        .attribute("points")
                        .unwrap();
                    ink.replace(path, left)
                }
            };
            assert_ne!(ink, replacement, "{change}");
            text.replace_range(before, &replacement);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{change}");
        }
    });
}

#[test]
fn the_two_origins_and_any_missing_value_have_to_be_read_back() {
    for (source, before, after) in [
        ("28/either_owner", "reference to a or b", "reference to a"),
        ("28/either_owner", "a may be borrowed", "a is borrowed"),
        ("28/other_owner", "Otherwise, a", "Otherwise, b"),
        (
            "28/other_owner",
            "can’t assign to a either",
            "can assign to a",
        ),
        ("28/opposite_arms", "b may have moved", "b moved"),
    ] {
        with_compiler(source, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            let text = &mut p.timeline_panel;
            assert!(text.contains(before), "{source} {before}");
            *text = text.replace(before, after);
            Document::parse(text).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{source} {after}"
            );
        });
    }
}

#[test]
fn a_saved_value_needs_its_own_column_arms_and_assignment() {
    with_compiler("29/replace_a_value", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory[0].drawn);
        publish(tcx, &file, &records, p).unwrap();
        for (a, b) in [
            (">if result</text>", ">s</text>"),
            (
                "data-rv-state=\"result\"",
                "data-rv-state=\"full_privilege\"",
            ),
            ("font-style:italic", "font-style:normal"),
            (
                "s moves into the result of the if expression.",
                "s moves into s.",
            ),
            (
                "The value of the if expression moves into s.",
                "The value of the if expression is copied into s.",
            ),
            ("data-rv-drop-ways=\"2\"", "data-rv-drop-ways=\"1\""),
        ] {
            let mut p = draft();
            first(&mut p.timeline_panel, a, b);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{a}");
        }
        for kind in ["leg", "dot", "arrow", "fork"] {
            let mut p = draft();
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let mark = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some("if result")
                })
                .unwrap();
            p.timeline_panel.replace_range(mark.range(), "");
            assert!(publish(tcx, &file, &records, p).is_err(), "{kind}");
        }
    });
}

#[test]
fn the_grey_part_of_a_named_column_is_not_a_right_on_the_name() {
    with_compiler("29/first_receipt", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();
        for (kind, attribute, from, to) in [
            ("dot", "fill", "var(--rv-arrow)", "var(--ink)"),
            ("leg", "stroke", "var(--rv-arrow)", "var(--ink)"),
            ("leg", "data-rv-state", "result", "full_privilege"),
        ] {
            let mut p = draft();
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let mark = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some("s")
                        && (n
                            .children()
                            .any(|l| l.attribute("data-rv-state") == Some("result"))
                            || kind == "dot" && n.attribute("data-rv-line") == Some("15"))
                })
                .unwrap();
            let range = mark.range();
            let mut part = p.timeline_panel[range.clone()].to_owned();
            first(
                &mut part,
                &format!("{attribute}=\"{from}\""),
                &format!("{attribute}=\"{to}\""),
            );
            p.timeline_panel.replace_range(range, &part);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{kind} {attribute}"
            );
        }
    });
}

#[test]
fn dates_need_the_right_extent_and_one_cause_per_verb() {
    for (example, from, to) in [
        (
            "29/last_on_a_leg",
            "In this branch, r isn’t used after L5",
            "r isn’t used after L5",
        ),
        (
            "29/one_verb",
            "mutably on L4,",
            "mutably on L4 or was borrowed mutably on L4,",
        ),
        (
            "29/one_verb",
            "mutably on L10 or L12",
            "mutably on L12 or L10",
        ),
        ("29/may_change", "on L5 or L7 or moved", "on L5 or moved"),
        (
            "36/one_reservation",
            "v may have been borrowed mutably once push’s arguments were ready, on L10",
            "v may have been borrowed mutably on L8",
        ),
        (
            "36/one_reservation",
            "What v points to was borrowed mutably once push’s arguments were ready, on L20",
            "v was borrowed mutably once push’s arguments were ready, on L20",
        ),
        ("29/flip", "reassigned on L12", "reassigned on L8"),
        ("29/two_rows", "reassigned on L6", "reassigned on L5"),
        ("29/two_rows", "reassigned on L13", "reassigned on L12"),
        ("29/which_assignment","s was reassigned on L9, and s may have been reassigned on L5","s was reassigned on L5 or L9"),
        ("29/which_assignment","s was reassigned on L9,","s was reassigned on L4,"),
        ("35/a_reserved_borrow","v moved on L11, and v may have been borrowed mutably once push’s arguments were ready, on L9","v may have been borrowed mutably once push’s arguments were ready, on L9, or moved on L11"),
        ("66/common_reads","l may have no value yet, and n was read on L18","l may have no value yet, and n may have been read on L18"),
        (
            "29/until_its_turn",
            "That’s allowed while r borrows v, because this immutable borrow ends before push uses its mutable borrow.",
            "The reservation still allows reads.",
        ),
        (
            "29/until_its_turn",
            "ends before push uses its mutable borrow.",
            "ends after push uses its mutable borrow.",
        ),
        (
            "29/two_waiting",
            "while r and q borrow v",
            "while q and r borrow v",
        ),
    ] {
        with_compiler(example, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let draft = || page::render(&file, &records);
            publish(tcx, &file, &records, draft()).unwrap();
            let mut p = draft();
            assert!(p.timeline_panel.contains(from), "{example} {from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{example} {to}");
        });
    }
}

#[test]
fn the_holder_cannot_stand_in_for_its_supplier_at_a_break() {
    with_compiler("29/where_q_came_from", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for token in ["[[3,13,14]]", "[[3,8,9]]", "[[4,12,13]]"] {
            let mut p = draft();
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let range = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("line")
                        && n.attribute("data-rv-label") == Some("x")
                        && n.attribute("data-rv-line") == Some("4")
                })
                .unwrap()
                .range();
            let mut changed = p.timeline_panel[range.clone()].to_owned();
            first(&mut changed, token, "[[4,8,9]]");
            p.timeline_panel.replace_range(range, &changed);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{token}");
        }
    });
}

#[test]
fn a_specific_notice_needs_the_claimed_construct_in_this_function() {
    use crate::steps::Reason;
    for (source, row, changed) in [
        ("65/chosen_index", 1, Reason::PatternFields),
        ("113/subtests", 1, Reason::PatternFields),
        ("65/chosen_index", 1, Reason::MatchArgument),
        ("65/chosen_index", 1, Reason::MatchWithReference),
        ("65/chosen_index", 1, Reason::IfArgument),
        ("65/choosing_end", 1, Reason::MatchArgument),
        ("65/choosing_end", 1, Reason::IfWithReference),
        ("65/choosing_end", 1, Reason::IfArgument),
        ("65/choosing_start", 1, Reason::MatchArgument),
        ("30/which_calls", 5, Reason::IfWithReference),
        ("113/subtests", 0, Reason::PatternBinding),
        ("113/subtests", 1, Reason::MatchArgument),
    ] {
        with_compiler(source, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let refusal = records[row].written.as_mut().err().unwrap();
            assert_ne!(refusal.reason, changed);
            refusal.reason = changed;
            // The first refusal keeps its own evidence, even when
            // the visible sentence has a separate proof.
            let p = page::render(&file, &records);
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{source} {changed:?}"
            );
        });
    }
}

#[test]
fn a_reference_stroke_can_be_wrong_even_with_no_question_on_it() {
    for (source, kind, ways, usable, pale) in [
        ("29/flip", "connector", "3", true, false),
        ("29/ticket_back", "rail", "2", false, true),
        ("47/which_line", "rail", "2", false, false),
    ] {
        with_compiler(source, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let full = "partial_privilege";
            let lost = "full_privilege_uninit";
            let part = doc
                .descendants()
                .filter(|e| {
                    e.attribute("data-rv-kind") == Some(kind)
                        && e.attribute("data-rv-label") == Some("r")
                        && e.attribute("data-rv-ways") == Some(ways)
                        && e.attribute("data-rv-state")
                            == (!pale).then_some(if usable { full } else { lost })
                        && e.attribute("opacity") == pale.then_some("0.32")
                        && (!pale || p.timeline_panel[e.range()].contains("stroke-dasharray"))
                })
                .last()
                .unwrap();
            // Start the dashes at the literal on the last leg, or
            // continue the solid line after a move. In ticket_back
            // the same dashes are now pale, even beside the brace.
            // In held the row of the ')' is inside the arm.
            // These are legal SVG strokes. Every answer survives.
            let double = r#"stroke-width="1.6""#;
            let dashes = r#"stroke-width="1.6" stroke-dasharray="4 3""#;
            let range = part.range();
            let segment = &p.timeline_panel[range.clone()];
            let other = if usable {
                assert_eq!(segment.matches(double).count(), 2);
                segment.replace(full, lost).replace(double, dashes)
            } else {
                assert_eq!(segment.matches(dashes).count(), 2);
                segment.replace(lost, full).replace(dashes, double)
            };
            p.timeline_panel.replace_range(range, &other);
            Document::parse(&p.timeline_panel).unwrap();
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{err:#}").contains(if pale {
                    "missing stroke-dasharray"
                } else {
                    "wrong data-rv-state"
                }),
                "{err:#}"
            );
        });
    }
}

#[test]
fn the_order_on_a_replacing_dot_is_checked_even_when_every_link_is_present() {
    with_compiler("29/a_column_for_the_result", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for row in ["12", "19"] {
            let mut p = draft();
            let xml = &mut p.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let mark = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some(row) && n.has_attribute("data-rv-drop")
                })
                .unwrap();
            let details = mark.attribute_node("data-rv-details").unwrap();
            let tip = mark.attribute_node("data-tooltip-text").unwrap();
            let mut d: serde_json::Value = serde_json::from_str(details.value()).unwrap();
            let items = d["items"].as_array_mut().unwrap();
            assert_eq!(items.len(), 2);
            items.reverse();
            let text = items
                .iter()
                .map(|i| i["text"].as_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ");
            let mut changes = [
                (details.range_value(), d.to_string().replace('"', "&quot;")),
                (tip.range_value(), text),
            ];
            changes.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
            for (part, replacement) in changes {
                xml.replace_range(part, &replacement);
            }
            Document::parse(xml).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn an_empty_name_on_entry_needs_an_inner_write_to_explain_a_separate_column() {
    with_compiler("29/starts_empty", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (a, b) in [
            ("can have a value here", "can still have a value here"),
            (
                "the result of the if expression has a column",
                "the result of the `if` has a column",
            ),
            ("[[5,8,9]]", "[[8,8,9]]"),
            ("[[8,8,9]]", "[[5,8,9]]"),
        ] {
            let mut p = draft();
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let range = doc
                .descendants()
                .find(|e| {
                    e.attribute("data-rv-kind") == Some("header")
                        && e.attribute("data-rv-label") == Some("if result")
                })
                .unwrap()
                .range();
            let part = &p.timeline_panel[range.clone()];
            assert!(part.contains(a));
            let altered = part.replace(a, b);
            p.timeline_panel.replace_range(range, &altered);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn equal_values_on_one_row_cannot_pay_for_each_others_transfers() {
    with_compiler("30/one_row_arguments", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();
        for row in ["5", "9"] {
            for change in 0..5 {
                let mut p = draft();
                let text = &mut p.timeline_panel;
                let doc = Document::parse(text).unwrap();
                let signs = doc
                    .descendants()
                    .filter(|n| {
                        n.attribute("data-rv-kind") == Some("fn")
                            && n.attribute("data-rv-line") == Some(row)
                    })
                    .collect::<Vec<_>>();
                assert_eq!(signs.len(), 4);
                let range = |i: usize| match change {
                    0 => signs[i].range(),
                    1 => signs[i].attribute_node("data-rv-details").unwrap().range(),
                    2 => signs[i].attribute_node("data-rv-ways").unwrap().range(),
                    3 => {
                        signs[i].first_child().unwrap().range().start
                            ..signs[i].last_child().unwrap().range().end
                    }
                    _ => signs[i]
                        .attribute_node("data-tooltip-text")
                        .unwrap()
                        .range(),
                };
                let old = range(0);
                let other = match change {
                    0 => String::new(),
                    4 => "data-tooltip-text=\"two\"".into(),
                    _ => text[range(2)].to_owned(),
                };
                assert_ne!(&text[old.clone()], other);
                text.replace_range(old, &other);
                Document::parse(text).unwrap();
                assert!(
                    publish(tcx, &file, &records, p).is_err(),
                    "{row} change {change}"
                );
            }
        }
    });
}

#[test]
fn a_temporary_dropped_twice_on_paper_needs_two_different_ways() {
    with_compiler("32/two_endings", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();
        for change in 0..11 {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let doc = Document::parse(text).unwrap();
            let select = |kind| {
                doc.descendants().filter(move |n| {
                    n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some("get result")
                })
            };
            let split = select("fork").next().unwrap();
            let leg = select("leg").next().unwrap();
            let mut dots = select("dot");
            let receipt = dots.next().unwrap();
            let a = dots.next().unwrap();
            let b = dots.next().unwrap();
            assert!(dots.next().is_none());
            let mut addition = String::new();
            let range = match change {
                0 => a.range(),
                1 => b.range(),
                2 => leg.range(),
                3 => split.range(),
                4 => receipt.range(),
                5 => a.last_child().unwrap().range(),
                6 => {
                    addition = text[split.first_child().unwrap().range()].to_owned();
                    let y = split.last_child().unwrap().range().end;
                    y..y
                }
                7 => {
                    addition = text[leg.first_child().unwrap().range()].to_owned();
                    let y = leg.last_child().unwrap().range().end;
                    y..y
                }
                8..=10 => {
                    let field =
                        ["data-rv-details", "data-rv-ways", "data-rv-drop-ways"][change - 8];
                    addition = text[b.attribute_node(field).unwrap().range()].to_owned();
                    a.attribute_node(field).unwrap().range()
                }
                _ => unreachable!(),
            };
            assert_ne!(&text[range.clone()], addition);
            text.replace_range(range, &addition);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "change {change}");
        }
    })
}

#[test]
fn the_mention_cannot_disappear_or_become_a_read_on_either_way() {
    with_compiler("33/already_gone", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();
        for which in 0..3 {
            for change in 0..3 {
                let mut page = draft();
                let text = &mut page.timeline_panel;
                let doc = Document::parse(text).unwrap();
                let mark = doc
                    .descendants()
                    .filter(|n| {
                        n.attribute("data-tooltip-text") == Some("This pattern doesn’t read s.")
                    })
                    .nth(which)
                    .unwrap();
                let range = mark.range();
                let mut alt = text[range.clone()].to_string();
                match change {
                    0 => alt.clear(),
                    1 => alt = alt.replace("This pattern doesn’t read s.", "s is read here."),
                    2 => {
                        let other = doc
                            .descendants()
                            .filter(|n| {
                                n.attribute("data-tooltip-text")
                                    == Some("This pattern doesn’t read s.")
                            })
                            .nth((which + 1) % 3)
                            .unwrap();
                        let key = |n: roxmltree::Node<'_, '_>| {
                            n.attribute_node("data-rv-details").unwrap().range()
                        };
                        let at = key(mark);
                        alt.replace_range(
                            at.start - range.start..at.end - range.start,
                            &text[key(other)],
                        );
                    }
                    _ => unreachable!(),
                }
                assert_ne!(alt, text[range.clone()]);
                text.replace_range(range, &alt);
                Document::parse(text).unwrap();
                assert!(publish(tcx, &file, &records, page).is_err());
            }
        }
    })
}

#[test]
fn a_first_dot_and_a_join_fix_the_leg_even_without_an_upper_ring() {
    with_compiler("34/join_twice", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();
        for change in 0..8 {
            let mut page = draft();
            let text = &mut page.timeline_panel;
            let doc = Document::parse(text).unwrap();
            let named = |kind| {
                doc.descendants().filter(move |n| {
                    n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some("n")
                })
            };
            let [a, b] = named("fork").collect::<Vec<_>>()[..] else {
                panic!("two nested joins")
            };
            let inner = if a.attribute("data-rv-ways") == Some("3") {
                a
            } else {
                b
            };
            let outer = if inner == a { b } else { a };
            let first = named("dot")
                .find(|d| d.attribute("data-rv-ways") == Some("1"))
                .unwrap();
            let next = named("dot")
                .find(|d| d.attribute("data-rv-ways") == Some("2"))
                .unwrap();
            let slope = named("leg")
                .find(|d| d.attribute("data-rv-ways") == Some("1"))
                .unwrap();
            let mut extra = String::new();
            let span = match change {
                0 => inner.range(),
                1 => outer.range(),
                2 => slope.range(),
                3 => first.range(),
                4 => {
                    let ring = inner.first_element_child().unwrap().range();
                    extra = text[ring.clone()].to_owned();
                    ring.start..ring.start
                }
                5 => {
                    let axis = |n: roxmltree::Node<'_, '_>| {
                        n.first_element_child()
                            .unwrap()
                            .attribute_node("cx")
                            .unwrap()
                            .range()
                    };
                    extra = text[axis(next)].to_owned();
                    axis(first)
                }
                6 => {
                    extra = text[outer.first_element_child().unwrap().range()].to_owned();
                    inner.first_element_child().unwrap().range()
                }
                7 => {
                    let line = slope.first_element_child().unwrap().range();
                    extra = text[line.clone()].to_owned();
                    line.start..line.start
                }
                _ => unreachable!(),
            };
            assert_ne!(&text[span.clone()], extra);
            text.replace_range(span, &extra);
            Document::parse(text).unwrap();
            assert!(
                publish(tcx, &file, &records, page).is_err(),
                "change {change}"
            );
        }
    })
}

#[test]
fn a_common_answer_about_a_definition_needs_an_independent_check() {
    with_compiler("15/type_names", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let title = file
            .names
            .values_mut()
            .flatten()
            .find(|n| n.text == "m::X (L4)")
            .unwrap();
        title.text = "m::X (L8)".into();
        // The page and both histories still agree with one another.
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn a_returned_constant_keeps_its_compiler_operand() {
    with_compiler("15/immediates", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let offset = file.text.find("12").unwrap();
        let short = file.range(offset, offset + 2).unwrap();
        let signed = records.iter_mut().find(|r| r.name == "signed").unwrap();
        signed
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .literal = Some(short);
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn a_refusal_needs_the_source_interval_and_the_original_cost() {
    use crate::steps::Reason;
    with_compiler("15/notices", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == "array").unwrap();
        r.written.as_mut().err().unwrap().reason = Reason::If;
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
    with_compiler("4/neighbors", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let busy = records
            .iter()
            .position(|r| matches!(r.decision, Decision::Crowded { .. }))
            .unwrap();
        let decision = records[busy].decision;
        if let Decision::Crowded { transfers, .. } = &mut records[busy].decision {
            *transfers += 1;
        }
        records[busy]
            .written
            .as_mut()
            .ok()
            .unwrap()
            .busiest
            .as_mut()
            .unwrap()
            .1 += 1;
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
        records[busy]
            .written
            .as_mut()
            .ok()
            .unwrap()
            .busiest
            .as_mut()
            .unwrap()
            .1 -= 1;
        records[busy].decision = decision;
        let good = records
            .iter_mut()
            .find(|r| r.decision == Decision::Inside)
            .unwrap();
        good.lowered.as_mut().ok().unwrap().size.occurrences = 1_200_001;
        good.decision = Decision::TooLarge {
            dimension: "uses",
            measured: 1_200_001usize.saturating_mul(1_200_001),
            limit: 1_200_000,
        };
        assert!(publish(tcx, &file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn a_shared_reborrow_without_a_loan_adds_no_issue_to_the_price() {
    with_compiler("75/common_input", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records
            .iter_mut()
            .find(|r| r.name == "print_title")
            .unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, r.def);
        let issued = facts.input_facts.as_ref().unwrap().loan_issued_at.len();
        let expressions = facts
            .body
            .basic_blocks
            .iter()
            .flat_map(|b| &b.statements)
            .filter(|s| {
                matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if
                matches!(a.1, rustc_middle::mir::Rvalue::Ref(..)))
            })
            .count();
        assert!(issued > 0 && issued < expressions);
        let refs = facts
            .body
            .local_decls
            .iter()
            .filter(|d| d.ty.is_ref())
            .count();
        let size = &mut r.lowered.as_mut().ok().unwrap().size;
        let cells = refs * size.rows.max(size.locations);
        assert_eq!(size.witnesses, cells * issued);
        size.witnesses = cells * expressions;
        let error = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(
            format!("{error:#}").contains("MIR cost differs"),
            "{error:#}"
        );
    });
}

#[test]
fn a_common_change_to_both_projection_and_page_is_still_wrong() {
    with_compiler("15/excerpts", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let verify = |file: &File| publish(tcx, file, &records, page::render(file, &records));
        verify(&file).unwrap();
        let mut shortened = page::render(&file, &records);
        let row = Document::parse(&shortened.code_panel)
            .unwrap()
            .descendants()
            .find(|node| node.attribute("data-rv-line") == Some("17"))
            .unwrap()
            .range();
        shortened.code_panel.replace_range(row, "");
        assert!(publish(tcx, &file, &records, shortened).is_err());
        let item = records.iter().find(|e| e.name == "stays").unwrap().owner;
        file.listing.author.owners.insert(
            item,
            Decision::Author {
                line: 35,
                hidden: false,
            },
        );
        assert!(verify(&file)
            .unwrap_err()
            .to_string()
            .contains("author inventory"));
        file.listing.author.owners.remove(&item);
        file.listing.author.cuts.remove(&46);
        assert!(verify(&file).unwrap_err().to_string().contains("directive"));
    });
}

#[test]
fn names_alone_cannot_check_a_refusal_when_two_declarations_share_a_path() {
    with_compiler("111/homonyms", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        let exact = page
            .notes
            .iter_mut()
            .find(|n| n.contains("f::g (L5)"))
            .unwrap();
        first(exact, "f::g (L5)", "f::g (L6)");
        assert!(publish(tcx, &file, &records, page)
            .unwrap_err()
            .to_string()
            .contains("omission notice"));
    });
}

#[test]
fn a_projection_must_be_exact_even_with_complete_consistent_panels() {
    with_compiler("15/groups", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let exact = page::render(&file, &records);
        publish(tcx, &file, &records, exact).unwrap();
        // Change only the artist's instructions. The links, headers
        // and geometry of each new pair agree with each other.
        assert!(file.listing.author.skip.remove(&8));
        let extra = page::render(&file, &records);
        file.listing.author.skip.insert(8);
        assert!(extra.timeline_panel.contains("old: String,"));
        assert!(publish(tcx, &file, &records, extra).is_err());
        file.listing.author.skip.insert(34);
        let missing = page::render(&file, &records);
        file.listing.author.skip.remove(&34);
        assert!(!missing.timeline_panel.contains("x₁: i32,"));
        assert!(publish(tcx, &file, &records, missing).is_err());
    });
}

#[test]
fn a_shared_child_can_keep_an_exclusive_ancestor() {
    with_compiler("17/keepers", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (a, b) in [
            (
                "s is still borrowed mutably through pen and view",
                "s is still borrowed mutably through pen and copy",
            ),
            (
                "view is an immutable reference to it",
                "view is a mutable reference to it",
            ),
            (
                "show receives an immutable reference",
                "show receives a mutable reference",
            ),
            (
                "pen is a mutable reference to s.",
                "pen is a mutable reference to copy.",
            ),
            (
                "read through pen, but you can’t write",
                "read through pen, and you can write",
            ),
            (
                "this mutable borrow of s ends",
                "this immutable borrow of s ends",
            ),
        ] {
            let mut p = draft();
            first(&mut p.timeline_panel, a, b);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{a}");
        }
    });
}

#[test]
fn a_pointer_close_can_end_a_different_loan_from_its_childs_last_use() {
    with_compiler("17/surviving", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (a, b) in [
            (
                "s stays borrowed, because pen is still used",
                "s stays borrowed, because r is still used",
            ),
            (
                "text stays borrowed, because first and last are still used",
                "first stays borrowed, because first and last are still used",
            ),
            (
                "text stays borrowed, because first and last are still used",
                "text stays borrowed, because last is still used",
            ),
            (
                "x stays borrowed, because a and b are still used",
                "x stays borrowed, because a is still used",
            ),
            ("What it pointed to stays borrowed", "p stays borrowed"),
            (
                "last mutably reborrows what middle points to",
                "last borrows middle",
            ),
        ] {
            let mut p = draft();
            first(&mut p.timeline_panel, a, b);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{a}");
        }
    });
}

#[test]
fn the_hidden_place_still_owes_its_date() {
    with_compiler("17/breaks", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for sentence in [
            "words₁ has a value, but here words means words₂. push has reserved a mutable borrow of words₁.",
            "text₁ has a value, but here text means text₂. text₁ is borrowed mutably by pen.",
            "r₁ has a value, but here r means r₂. What r₁ points to is borrowed immutably by view."
        ] {
            let mut p=draft();
            for line in [7,16,26] {
                p.timeline_panel=p.timeline_panel.replace(&format!("{sentence} This borrow ends on L{line}."),sentence);
            }
            assert_ne!(p.timeline_panel,draft().timeline_panel,"{sentence}");
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx,&file,&records,p).is_err(),"{sentence}");
        }
    });
}

#[test]
fn the_field_and_the_entire_input_have_independent_source_witnesses() {
    for name in ["pair", "calculate"] {
        with_compiler("15/field_words", move |tcx, mut file| {
            use history::Action;
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let good = page::render(&file, &records);
            assert!(good.inventory.iter().all(|entry| entry.drawn));
            for field in ["_a", "a", "r#type", "_type", "cafe\u{301}"] {
                assert!(
                    good.timeline_panel.contains(&format!("(field {field}")),
                    "{field}"
                );
            }
            publish(tcx, &file, &records, good).unwrap();
            let record = records.iter_mut().find(|r| r.name == name).unwrap();
            let values = record
                .values
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut();
            let proof = record
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut();
            // Let both walks and the writer agree on the altered input.
            for h in [values, &mut proof.observed] {
                for event in &mut h.events {
                    match &mut event.action {
                        Action::Build { fields, .. } if name == "pair" => {
                            assert_eq!(fields[1].field.name.as_deref(), Some("_a"));
                            fields[1].field.name = Some("a".into());
                        }
                        Action::Build { fields, .. } => fields[0].field.expression.start += 2,
                        Action::Compute { site, .. } => site.start += 2,
                        _ => (),
                    }
                }
            }
            let page = page::render(&file, &records);
            let err = publish(tcx, &file, &records, page).unwrap_err();
            assert!(
                format!("{err:#}").contains(&format!("inputs for {name}")),
                "{err:#}"
            );
        });
    }
}

#[test]
fn full_ink_requires_a_known_state_and_every_known_state_requires_full_ink() {
    // Change every stroke, including those wholly within a row.
    for name in ["15/lines", "15/joins", "15/stops"] {
        ink(name);
    }
}

fn ink(name: &'static str) {
    with_compiler(name, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|e| e.drawn));
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let mut kinds = BTreeSet::new();
        for el in doc.descendants() {
            let Some(kind @ ("line" | "scope" | "connector")) = el.attribute("data-rv-kind") else {
                continue;
            };
            let faded = el.has_attribute("opacity");
            kinds.insert((kind, faded));
            // The failure must be on the stroke itself. The separate
            // group size check would catch some changes as well.
            let reject = |replacement: String| {
                assert_ne!(replacement, xml[el.range()]);
                let mut page = draft();
                page.timeline_panel.replace_range(el.range(), &replacement);
                Document::parse(&page.timeline_panel).unwrap();
                let err = publish(tcx, &file, &records, page).unwrap_err();
                assert!(format!("{err:#}").contains("lines of column"), "{err:#}");
            };
            let group = &xml[el.range()];
            let fade = r#" opacity="0.32""#;
            if !faded {
                reject(group.replacen("<g", &format!("<g{fade}"), 1));
            } else {
                reject(group.replace(fade, ""));
                reject(group.replace(fade, r#" opacity="0.99""#));
                reject(group.replacen("<g", r#"<g data-rv-state="partial_privilege""#, 1));
            }
            if kind == "scope" {
                reject(group.replace("after the ;", "before the ;"));
                reject(group.replace("on L", "on L9"));
                if el.attribute("data-rv-label") == Some("price₂") {
                    reject(group.replace("price₂ comes", "price₁ comes"));
                }
            }
        }
        let mut expected = BTreeSet::from([("connector", false), ("line", false), ("scope", true)]);
        if name != "15/lines" {
            expected.insert(("connector", true));
        }
        assert_eq!(kinds, expected);
        publish(tcx, &file, &records, good).unwrap();
    });
}

#[test]
fn read_the_star_and_the_triangle_independently() {
    with_compiler("18/through", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert_eq!(good.inventory.iter().filter(|v| v.drawn).count(), 5);
        let ranges = {
            let tree = Document::parse(&good.timeline_panel).unwrap();
            let dot = tree
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-line") == Some("5")
                        && n.attribute("data-rv-label") == Some("r")
                })
                .unwrap();
            let plain = tree
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-line") == Some("5")
                        && n.attribute("data-rv-label") == Some("y")
                })
                .unwrap();
            let triangle = dot.children().find(|n| n.has_tag_name("polygon")).unwrap();
            let star = dot.children().find(|n| n.has_tag_name("path")).unwrap();
            (
                star.range(),
                triangle.range(),
                plain.first_element_child().unwrap().range().end,
            )
        };
        publish(tcx, &file, &records, good).unwrap();
        for variant in 0..6 {
            let mut page = draft();
            let s = &mut page.timeline_panel;
            let (star, triangle, slot) = ranges.clone();
            let mark = s[star.clone()].to_owned();
            match variant {
                0 => s.replace_range(star, ""),
                1 => s.replace_range(triangle, ""),
                2 => s.insert_str(star.end, &mark),
                3 => s.replace_range(star, &mark.replace(" v 8 ", " v 10 ")),
                4 => s.insert_str(slot, &mark),
                _ => {
                    s.replace_range(star.clone(), "");
                    let other = if slot > star.start {
                        slot - mark.len()
                    } else {
                        slot
                    };
                    s.insert_str(other, &mark);
                }
            }
            Document::parse(s).unwrap();
            assert!(
                publish(tcx, &file, &records, page).is_err(),
                "variant {variant}"
            );
        }
        for (old, new) in [
            (
                "The old value of x is dropped. Then the value from y moves into x through r.",
                "y moves into x through r. The old value of x is dropped first.",
            ),
            (
                "The old value of x is dropped. Then the value from y moves into x through r.",
                "y moves into x through r. Then the old value of x is dropped.",
            ),
            (
                "the value from y moves into x through r.",
                "the value from y moves into r.",
            ),
            (
                "The old value of x is dropped.",
                "The old value of r is dropped.",
            ),
            (
                "the result of String::new moves",
                "the result of String::from moves",
            ),
            (
                "the result of String::new moves into x through r.",
                "the result of String::new moves into x through q.",
            ),
            (
                "The old value is dropped. Then the value from y moves into what r points to.",
                "The value from y moves into what r points to.",
            ),
            (
                "You can’t move the String out of *r.",
                "You can copy a String through r.",
            ),
            (
                "the value from y moves into what r points to.",
                "the value from y moves into x through r.",
            ),
            ("[[3,15,16]]", "[[3,26,27]]"),
            (
                "the value from x₂ moves into x₁ through r.",
                "the value from x₂ moves into x₂ through r.",
            ),
        ] {
            let mut p = draft();
            let s = &mut p.timeline_panel;
            assert!(s.contains(old), "{old}");
            // All appearances agree, including the visible title,
            // the structured hover and both endpoints of an arrow.
            *s = s.replace(old, new);
            Document::parse(s).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{old}");
        }
    });
}

#[test]
fn two_matching_accounts_still_have_to_describe_the_right_contents() {
    with_compiler("18/filling", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let change = |r: &mut Record, edit: fn(&mut History)| {
            edit(r.values.as_mut().unwrap().as_mut().unwrap().single_mut());
            edit(
                &mut r
                    .proof
                    .as_mut()
                    .unwrap()
                    .as_mut()
                    .unwrap()
                    .single_mut()
                    .observed,
            );
        };
        let i = records.iter().position(|r| r.name == "reset").unwrap();
        // The result type is recovered from the heading of r.
        // Substitute a user type of the same spelling with drop glue on both walks.
        // Even the words on the arrow are unchanged.
        let original = page::render(&file, &records).timeline_panel;
        change(&mut records[i], |h| {
            use crate::steps::words::{Ground, Transfer, Whole};
            let history::Action::Call { result, .. } = &mut h.events[6].action else {
                panic!("expected give")
            };
            assert_eq!(*result, Kind::STRING);
            *result = Kind::Value(Ground::Whole(std::rc::Rc::new(Whole {
                name: "String".into(),
                definitions: vec![],
                transfer: Transfer::MoveWithDrop,
            })));
        });
        let p = page::render(&file, &records);
        assert_eq!(original, p.timeline_panel);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong contents delivered"),
            "{err:#}"
        );
        change(&mut records[i], |h| {
            let history::Action::Call { result, .. } = &mut h.events[6].action else {
                unreachable!()
            };
            *result = Kind::STRING;
        });

        // Drop what arrived at entry, skipping the possible change
        // by give(). Neither the name nor the drop symbol changes.
        change(&mut records[i], |h| {
            for k in [7, 8] {
                h.shared.contents.get_mut(&k).unwrap().since = 0;
            }
        });
        let page = page::render(&file, &records);
        let err = publish(tcx, &file, &records, page).unwrap_err();
        assert!(format!("{err:#}").contains("wrong current contents"));
        change(&mut records[i], |h| {
            for k in [7, 8] {
                h.shared.contents.get_mut(&k).unwrap().since = 6;
            }
            h.shared.writable.clear();
        });
        let page = page::render(&file, &records);
        let err = publish(tcx, &file, &records, page).unwrap_err();
        assert!(format!("{err:#}").contains("wrong mutable arguments"));
    });
}

#[test]
fn read_both_ends_of_a_handoff_and_the_intervening_close() {
    with_compiler("19/handoffs", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        let reject = |p: Page<'_>| {
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        };
        // Change both the item text and the flattened title.
        let receipt = "q gets the mutable reference from L21.";
        let transfer = "Rust borrows through r for q.";
        let moved = "r moves out of the block.";
        for (a, b) in [
            (receipt, "q gets the mutable reference from L20."),
            (transfer, moved),
            (moved, transfer),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.matches(a).count() >= 2);
            p.timeline_panel = p.timeline_panel.replace(a, b);
            reject(p);
        }
        for msg in [transfer, receipt] {
            let mut p = draft();
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let dot = doc
                .descendants()
                .find(|n| n.attribute("data-tooltip-text") == Some(msg))
                .unwrap();
            let at = dot.range();
            let attr = dot.attribute_node("data-rv-details").unwrap();
            let mut data: serde_json::Value = serde_json::from_str(attr.value()).unwrap();
            let range = attr.range_value();
            // Keep the sentence and the declaration and operand links.
            // Point to a different character instead of the brace.
            let end = &mut data["pieces"][2][0];
            let first = end[1].as_u64().unwrap();
            assert_eq!(end[2], first + 1);
            end[1] = first.saturating_sub(1).into();
            end[2] = first.into();
            p.timeline_panel
                .replace_range(range, &data.to_string().replace('"', "&quot;"));
            reject(p);
            let mut p = draft();
            p.timeline_panel.replace_range(at, "");
            reject(p);
        }

        // Even two matching histories cannot explain an installation
        // dated at the wrong reborrow. Keep the picture intact.
        let r = records.iter_mut().find(|r| r.name == "inner").unwrap();
        let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let observed = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        for h in [proposed, observed] {
            let link = &mut h.shared.forwarded.get_mut(&4).unwrap()[0];
            assert_eq!(link.cut, 6);
            link.cut = 5;
        }
        let altered = page::render(&file, &records);
        assert!(altered.inventory.iter().all(|r| r.drawn));
        let err = publish(tcx, &file, &records, altered).unwrap_err();
        assert!(
            format!("{err:#}").contains("missing final reborrow"),
            "{err:#}"
        );
    });
}

#[test]
fn even_two_matching_texts_must_explain_the_right_loan() {
    for (example, before, after) in [
        ("19/braces", " add still needs the reference.", ""),
        ("18/store_tracks", "reassigned on L9", "reassigned on L7"),
        (
            "18/store_tracks",
            "reassigned on L9. A borrow needed to use old",
            "reassigned on L7. A borrow needed to use old",
        ),
        (
            "18/store_tracks",
            "What p points to was reassigned on L9. A borrow needed",
            "p was reassigned on L9. A borrow needed",
        ),
        (
            "19/last_pointer",
            "r was borrowed immutably by the call that ended on L9",
            "What r points to was borrowed immutably by the call that ended on L9",
        ),
        (
            "17/last_loan",
            "price was borrowed immutably by the call that ended on L28",
            "price was borrowed immutably by the call that ended on L26",
        ),
        (
            "19/last_pointer",
            "r was borrowed immutably by the call that ended on L9",
            "r was borrowed immutably by the call that ended on L7",
        ),
        (
            "19/last_pointer",
            "r was borrowed immutably by the call that ended on L9",
            "r was borrowed immutably on L9",
        ),
        (
            "19/borrowed_place",
            "What r points to was borrowed immutably on L10",
            "r was borrowed immutably on L10",
        ),
        (
            "19/speak",
            "This borrow ends on L27. You can read through r, but you can’t write through it or move it here.",
            "This borrow ends on L27. Until push begins, you can only read through r or borrow what it points to immutably.",
        ),
        (
            "19/speak",
            "After that, what r points to is still borrowed.",
            "After that, r is still borrowed.",
        ),
        (
            "19/borrowed_place",
            "ends here, but what r points to is still borrowed.",
            "ends here, but r is still borrowed.",
        ),
        (
            "19/borrowed_place",
            "once add’s arguments were ready, on L42",
            "once see’s arguments were ready, on L42",
        ),
        (
            "19/same_place",
            "q and r point to the same value.",
            "q immutably reborrows what r points to.",
        ),
        (
            "19/speak",
            "The mut in &amp;mut is for writing through r.",
            "You can always write through r.",
        ),
        (
            "19/receivers",
            "s is copied into len.",
            "len borrows s immutably until it returns.",
        ),
    ] {
        with_compiler(example, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let draft = || page::render(&file, &records);
            publish(tcx, &file, &records, draft()).unwrap();
            let mut p = draft();
            assert!(p.timeline_panel.matches(before).count() >= 2, "{before}");
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{before}");
        });
    }
}

#[test]
fn the_reservation_needs_the_other_readers_even_on_matching_histories() {
    with_compiler("19/activation", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, page).unwrap();
        for (before, after) in [
            ("both immutable borrows end", "this immutable borrow ends"),
            ("q and r borrow v", "r and q borrow v"),
            ("ends before push uses", "ends after push uses"),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            assert!(s.matches(before).count() >= 2);
            *s = s.replace(before, after);
            assert!(publish(tcx, &file, &records, p).is_err(), "{before}");
        }
        let record = records.iter_mut().find(|r| r.name == "copied").unwrap();
        let proposed = record
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut();
        let observed = &mut record
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        // Losing the second carrier leaves the *set of loans* intact.
        for h in [proposed, observed] {
            let earlier = h.shared.at_reservation.values_mut().next().unwrap();
            assert_eq!(earlier.len(), 2);
            earlier.pop();
        }
        let p = page::render(&file, &records);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{err:#}").contains("incomplete group of readers"),
            "{err:#}"
        );
    });
}

#[test]
fn the_omitted_field_or_call_needs_the_actual_operation_at_its_site() {
    use crate::steps::{words::FieldLimit, Exclusion, Reason::*};
    for (lesson, name, token, reason) in [
        (
            "60/field_limits",
            "before",
            "p.x",
            FieldUse(FieldLimit::Packed),
        ),
        (
            "60/field_limits",
            "before",
            "p.x",
            FieldUse(FieldLimit::Base),
        ),
        (
            "60/field_limits",
            "before",
            "p.x",
            FieldUse(FieldLimit::Through),
        ),
        ("19/which_calls", "return_ticket", "library::drop", DropCall),
        (
            "19/which_calls",
            "empty",
            "vec![ /* later */ ]",
            VectorElements,
        ),
        ("15/which_vec", "repeat", "std::vec![s; 0]", VectorElements),
    ] {
        with_compiler(lesson, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
            let start = file.text.find(token).unwrap();
            let site = Some(file.range(start, start + token.len()).unwrap());
            // Let the proposed classification, words and inventory
            // all agree. This occurrence still needs its own witness.
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            r.written = Err(Exclusion { reason, site });
            r.values = None;
            r.proof = None;
            r.decision = Decision::Outside;
            let result = publish(tcx, &file, &records, page::render(&file, &records));
            assert!(result
                .unwrap_err()
                .to_string()
                .contains("no source witness"));
        });
    }
}

#[test]
fn matching_histories_cannot_date_a_change_by_an_outer_parenthesis() {
    use crate::steps::written::Enclosure;
    // Move the entire group of actions, including delivery. Neither
    // agreement between histories nor order within a group can help.
    for (example, name, row, reason) in [
        ("11/returns", "grouped", 40, "wrong call completion"),
        ("15/parentheses", "pack", 34, "wrong completion"),
        ("15/parentheses", "leaving", 13, "wrong end of return"),
        ("18/last_write", "replace", 11, "wrong line of last use"),
        ("93/replace_a_title", "rename", 14, "wrong assignment date"),
        ("18/last_write", "update", 27, "early read of update target"),
        ("17/last_loan", "borrowed", 6, "wrong line of last use"),
        ("4/book", "book", 12, "wrong call completion"),
        (
            "18/last_write",
            "read_later",
            46,
            "wrong date of copy through a pointer",
        ),
    ] {
        with_compiler(example, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let good = page::render(&file, &records);
            assert!(good.inventory.iter().all(|r| r.drawn));
            publish(tcx, &file, &records, good).unwrap();
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            if name == "leaving" {
                let body = &mut r.written.as_mut().ok().unwrap().body;
                let Some(Enclosure::Terminal { end, .. }) = &mut body.enclosure else {
                    panic!("expected an explicit return")
                };
                assert_eq!(*end, row);
                *end += 1;
            } else {
                let values = r.values.as_mut().unwrap().as_mut().unwrap();
                let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
                for h in [values.single_mut(), &mut proof.single_mut().observed] {
                    if name == "replace" {
                        // Substitute a genuine earlier token for the
                        // extent of the entire right operand.
                        let mut call = None;
                        for e in &mut h.events {
                            match e.action {
                                history::Action::Call { path, .. } => call = Some(path),
                                history::Action::Store { ref mut rhs, .. } => {
                                    assert_eq!(rhs.last, row);
                                    *rhs = call.take().unwrap();
                                    assert!(rhs.last < e.row);
                                }
                                _ => {}
                            }
                        }
                        assert!(call.is_none());
                        continue;
                    }
                    let mut found = false;
                    for e in &mut h.events {
                        if e.row != row {
                            continue;
                        }
                        match name {
                            // Keep the right operand, callee and all
                            // links. Move only the effects of the write.
                            "rename" if matches!(e.action, history::Action::Call { .. }) => {
                                continue
                            }
                            "update"
                                if !matches!(
                                    e.action,
                                    history::Action::Load { implicit: true, .. }
                                ) =>
                            {
                                continue
                            }
                            "rename" | "update" | "borrowed" => e.row -= 1,
                            _ => e.row += 1,
                        }
                        found = true;
                    }
                    assert!(found);
                }
            }
            let page = page::render(&file, &records);
            let err = publish(tcx, &file, &records, page).unwrap_err();
            assert!(format!("{err:#}").contains(reason), "{name}: {err:#}");
        });
    }
}

#[test]
fn grouping_before_and_after_an_arm_needs_three_independent_witnesses() {
    use history::{Action, Input};
    // Give both producers the same altered date. Draw a fresh pair
    // of panels, even in cases where the changed date has no ink.
    for (example, name, reason) in [
        ("35/call_and_test", "grouped", "wrong call completion"),
        ("35/join_and_store", "operand", "wrong split or join date"),
        ("35/old_address", "after", "wrong assignment date"),
        ("35/grouped_number", "number", "incomplete arm value"),
        ("35/grouped_number", "other", "wrong arm value date"),
    ] {
        with_compiler(example, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let good = page::render(&file, &records);
            assert!(good.inventory.iter().all(|e| e.drawn));
            publish(tcx, &file, &records, good).unwrap();
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let values = r.values.as_mut().unwrap().as_mut().unwrap();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
            for (a, b) in values.values_mut().zip(proof.values_mut()) {
                for h in [a, &mut b.observed] {
                    let t = &mut h.turns[0];
                    match name {
                        "grouped" => {
                            let Input::From(call) = t.input else {
                                unreachable!()
                            };
                            assert!(matches!(h.events[call - 1].action, Action::Complete { .. }));
                            h.events[call - 1].row = t.fork.test.last;
                        }
                        "operand" => {
                            assert!(t.fork.join < t.fork.extent.last);
                            t.fork.join = t.fork.extent.last;
                        }
                        "after" => {
                            let s = h
                                .events
                                .iter()
                                .position(|e| matches!(e.action, Action::Save { .. }))
                                .unwrap();
                            let e = &mut h.events[s + 1];
                            assert!(
                                matches!(e.action,Action::Write{input:Input::From(k),..}if k==s)
                            );
                            e.row = t.fork.join;
                        }
                        "number" if t.arm == 1 => {
                            let e = h.events.iter_mut().find(|e| e.arm_value.is_some()).unwrap();
                            let two = file.text.find("\n                2\n").unwrap() + 17;
                            e.arm_value = Some(file.range(two, two + 1).unwrap());
                        }
                        "other" if t.arm == 0 => {
                            let e = h.events.iter_mut().find(|e| e.arm_value.is_some()).unwrap();
                            assert!(matches!(
                                e.action,
                                Action::Return {
                                    input: Input::Constant
                                }
                            ));
                            e.row = e.arm_value.unwrap().last;
                        }
                        _ => {}
                    }
                }
            }
            let page = page::render(&file, &records);
            let err = publish(tcx, &file, &records, page).unwrap_err();
            assert!(format!("{err:#}").contains(reason), "{name}: {err:#}");
        });
    }
}

#[test]
fn the_answer_is_for_every_visit_to_this_break() {
    use history::Answer;
    type Bit = fn(&mut Answer) -> &mut bool;
    let take: Bit = |a| a.take.as_mut().unwrap();
    let assign: Bit = |a| &mut a.assign;
    let use_name: Bit = |a| &mut a.read;
    for (file_name, cases) in [
        // The mention on one arm needs no value. The other
        // arm still needs it until its call. At 24 neither does.
        (
            "36/only_a_place",
            vec![("use_it", 13, 1, take, false), ("after", 24, 1, take, true)],
        ),
        // A fixed binding may already have been initialized or
        // may still have an initialization ahead on just one way.
        (
            "21/refill",
            vec![
                ("maybe", 6, 2, assign, false),
                ("maybe", 9, 2, assign, false),
                ("maybe", 9, 2, use_name, false),
                ("restore", 26, 1, assign, true),
            ],
        ),
        // The denial follows the shared loan. The two names
        // have different permissions to replace the address.
        (
            "36/which_write",
            vec![
                ("copies", 29, 2, use_name, false),
                ("copies", 29, 2, assign, true),
                ("copies", 29, 3, assign, false),
            ],
        ),
    ] {
        with_compiler(file_name, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let grid = Grid::new(&file);
            for (name, row, slot, bit, expected) in cases {
                let r = records.iter_mut().find(|r| r.name == name).unwrap();
                Member::derive(tcx, &file, &grid, r).unwrap();
                for value in [!expected, expected] {
                    let proposed = r.values.as_mut().unwrap().as_mut().unwrap();
                    let observed = r.proof.as_mut().unwrap().as_mut().unwrap();
                    assert_eq!(proposed.len(), 2);
                    for (a, b) in proposed.values_mut().zip(observed.values_mut()) {
                        for h in [a, &mut b.observed] {
                            let g = h.gaps.iter_mut().find(|g| g.first == row).unwrap();
                            let at = g.active.binary_search(&slot).unwrap();
                            let v = bit(&mut g.slots[at]);
                            assert_ne!(*v, value);
                            *v = value;
                        }
                    }
                    let error = Member::derive(tcx, &file, &grid, r).err();
                    if value == expected {
                        assert!(error.is_none(), "{name}: {error:?}");
                    } else {
                        let e = error.expect("accepted two identical wrong answers");
                        assert!(
                            format!("{e:#}").contains("wrong permissions at break"),
                            "{name}: {e:#}"
                        );
                    }
                }
            }
        });
    }
}

#[test]
fn the_same_refusal_still_needs_the_right_reason_after_the_join() {
    with_compiler("36/which_write", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "copies").unwrap();
        let values = r.values.as_mut().unwrap().as_mut().unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        // Keep the common refusal and the conflict on the issue.
        // Remove the reason on just the visit that owes it.
        let mut changes = 0;
        for (a, b) in values.values_mut().zip(proof.values_mut()) {
            for h in [a, &mut b.observed] {
                let g = h.gaps.iter_mut().find(|g| g.first == 29).unwrap();
                let old = &mut g.slots[2];
                assert!(!old.read && old.assign);
                if old.invalid.take().is_some() {
                    changes += 1;
                }
            }
        }
        assert_eq!(changes, 2);
        let changed = page::render(&file, &records);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong cause or date of expiry"),
            "{err:#}"
        );
    });
}

#[test]
fn a_reference_changes_at_the_write_even_if_another_borrow_ends_next() {
    with_compiler("36/which_write", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let code = Document::parse(&good.code_panel).unwrap();
        let input = code
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("code_line")
                    && n.attribute("data-rv-line") == Some("19")
            })
            .unwrap()
            .attribute("y")
            .unwrap()
            .parse::<usize>()
            .unwrap()
            - 5;
        let tracks: Vec<_> = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("dot")
                    && n.attribute("data-rv-label") == Some("p")
                    && n.attribute("data-rv-line") == Some("20")
            })
            .map(|n| n.first_element_child().unwrap().attribute("cy").unwrap())
            .collect();
        let [drop, release] = tracks[..] else {
            panic!("expected the write and then the release")
        };
        let (mut early, mut pale) = (draft(), draft());
        // Move the joint of the two strokes, including the targets.
        // The first now ends at title(), before the assignment. In a
        // second copy leave the joint in place but fade the dashes
        // until the return on p. Neither change affects a caption.
        let mut count = 0;
        for line in doc.descendants().filter(|n| {
            n.attribute("data-rv-kind") == Some("connector")
                && n.attribute("data-rv-label") == Some("old")
        }) {
            let original = &xml[line.range()];
            let y = format!(",{drop}");
            if !original.contains(&y) {
                continue;
            }
            count += 1;
            let moved = original.replace(&y, &format!(",{input}"));
            assert_eq!(moved.len(), original.len());
            early.timeline_panel.replace_range(line.range(), &moved);
            if original.contains(&format!(",{release}")) {
                let faded = original.replace(
                    r#"data-rv-state="full_privilege_uninit""#,
                    r#"opacity="0.32""#,
                );
                assert_ne!(original, faded);
                pale.timeline_panel.replace_range(line.range(), &faded);
            }
        }
        assert_eq!(count, 2);
        for changed in [early, pale] {
            Document::parse(&changed.timeline_panel).unwrap();
            let err = publish(tcx, &file, &records, changed).unwrap_err();
            assert!(format!("{err:#}").contains("lines of column"), "{err:#}");
        }
        publish(tcx, &file, &records, good).unwrap();
    });
}

#[test]
fn a_name_changes_on_the_leg_and_below_the_ring() {
    for (program, label) in [("38/after_the_ring", "price"), ("30/earlier_input", "s")] {
        with_compiler(program, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let draft = || page::render(&file, &records);
            let good = draft();
            let xml = &good.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let mut inline = (0, 0);
            let mut connections = (0, 0);
            let mut arm = false;
            for e in doc.descendants() {
                let Some(kind @ ("rail" | "connector" | "line")) = e.attribute("data-rv-kind")
                else {
                    continue;
                };
                if e.attribute("data-rv-label") != Some(label)
                    || e.attribute("data-rv-state") == Some("result")
                {
                    continue;
                }
                let group = &xml[e.range()];
                let pale = r#"opacity="0.32""#;
                let full = if group.contains("stroke-dasharray") {
                    arm |= kind == "rail" && e.has_attribute("opacity");
                    r#"data-rv-state="full_privilege_uninit""#
                } else if label == "s" {
                    r#"data-rv-state="full_privilege""#
                } else {
                    r#"data-rv-state="partial_privilege""#
                };
                if label == "s" && kind == "connector" {
                    if e.has_attribute("opacity") {
                        connections.0 += 1;
                    } else {
                        connections.1 += 1;
                    }
                }
                if label == "price" && kind == "line" && group.contains("Inline") {
                    if e.attribute("data-rv-ways") == Some("1") {
                        inline.0 += 1;
                    } else {
                        inline.1 += 1;
                    }
                }
                // Keep the shape and all the insertion answers. Change
                // only whether this part of the stroke offers a state.
                let (from, to, error) = if e.has_attribute("opacity") {
                    (pale, full, "missing opacity")
                } else {
                    (full, pale, "missing data-rv-state")
                };
                assert!(group.contains(from), "{group}");
                let mut p = draft();
                p.timeline_panel
                    .replace_range(e.range(), &group.replacen(from, to, 1));
                Document::parse(&p.timeline_panel).unwrap();
                let err = publish(tcx, &file, &records, p).unwrap_err();
                assert!(format!("{err:#}").contains(error), "{err:#}");
            }

            if label == "price" {
                assert!(arm);
                // After the ring and within the arm the next statement
                // now has an insertion answer occupying the connection.
                assert_eq!(inline, (2, 3));
            } else {
                // A move in the first argument still leaves both pale
                // and settled connections in the conditional argument.
                assert_eq!(connections, (2, 1));
            }
            publish(tcx, &file, &records, good).unwrap();
        });
    }
}

#[test]
fn ink_on_both_legs_has_to_follow_the_visits() {
    for example in [
        "35/ink_on_arms",
        "35/join_and_store",
        "35/waiting_for_let",
        "35/keeping_the_test",
    ] {
        with_compiler(example, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let draft = || page::render(&file, &records);
            let page = draft();
            let xml = &page.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let mut tried = BTreeSet::new();
            for mark in doc.descendants() {
                let Some(kind @ ("scope" | "leg" | "rail" | "fork")) =
                    mark.attribute("data-rv-kind")
                else {
                    continue;
                };
                let target = if kind == "leg" {
                    mark.first_element_child().unwrap()
                } else {
                    mark
                };
                let faint = target.has_attribute("opacity");
                let name = mark.attribute("data-rv-label");
                let grey = name.is_none_or(|s| s.ends_with(" result"));
                if !tried.insert((kind, grey, faint)) {
                    continue;
                }
                let original = &xml[target.range()];
                let mut changed = if faint {
                    original.replacen(r#" opacity="0.32""#, "", 1)
                } else {
                    original.replacen("<g", r#"<g opacity="0.32""#, 1)
                };
                if let Some(state) = target.attribute("data-rv-state") {
                    changed = changed.replacen(&format!(" data-rv-state=\"{state}\""), "", 1);
                } else if kind == "rail" && faint {
                    changed = changed.replacen("<g", r#"<g data-rv-state="full_privilege""#, 1);
                }
                assert_ne!(original, changed);
                let mut p = draft();
                p.timeline_panel.replace_range(target.range(), &changed);
                Document::parse(&p.timeline_panel).unwrap();
                assert!(
                    publish(tcx, &file, &records, p).is_err(),
                    "{example} {kind}"
                );
            }
            assert!(tried.contains(&("fork", example == "35/keeping_the_test", false)));
            if example == "35/ink_on_arms" {
                assert!(tried.contains(&("rail", false, false)));
                assert!(tried.contains(&("rail", false, true)));
            }
            if example == "35/join_and_store" {
                assert!(tried.contains(&("leg", true, false)));
                assert!(tried.contains(&("leg", false, true)));
            }
            if example == "35/waiting_for_let" {
                assert!(tried.contains(&("scope", false, true)));
            }
            publish(tcx, &file, &records, page).unwrap();
        });
    }
}

#[test]
fn a_group_ends_after_the_call_and_before_the_next_use() {
    for (file, name, range, row, why) in [
        (
            "51/grouped_calls",
            "together",
            13..16,
            14,
            "wrong call completion",
        ),
        (
            "51/grouped_calls",
            "together",
            16..17,
            15,
            "wrong line of last use",
        ),
        (
            "51/grouped_title",
            "Book::title",
            1..3,
            8,
            "wrong field date",
        ),
        (
            "51/grouped_title",
            "Book::title",
            2..3,
            8,
            "wrong return date",
        ),
        (
            "51/grouped_inputs",
            "title",
            5..6,
            10,
            "wrong line of last use",
        ),
        ("51/grouped_inputs", "saved", 6..7, 17, "wrong read date"),
        (
            "51/grouped_inputs",
            "saved",
            7..8,
            17,
            "wrong direct receipt",
        ),
        ("51/grouped_inputs", "saved", 6..8, 17, "wrong read date"),
        (
            "51/grouped_inputs",
            "saved",
            8..9,
            18,
            "wrong line of last use",
        ),
    ] {
        alter_both(file, name, why, move |h| {
            for e in &mut h.events[range.clone()] {
                assert_eq!(e.row, row);
                if matches!(e.action, history::Action::Inspect { .. }) {
                    e.row -= 1;
                } else {
                    e.row += 1;
                }
            }
        });
    }
}

#[test]
fn two_bare_forks_cannot_cross_or_exchange_places_on_one_row() {
    with_compiler("41/two_forks", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert_eq!(good.inventory.len(), 1);
        assert!(good.inventory[0].drawn);
        publish(tcx, &file, &records, good).unwrap();

        // Move whole junctions with the corresponding slopes, knees
        // and targets. Each projection still sees its two rings in
        // order. The middle exchange overlays four pixels of rail.
        for order in [[0, 2, 1, 3], [2, 3, 0, 1]] {
            let mut changed = draft();
            let text = &mut changed.timeline_panel;
            let doc = Document::parse(text).unwrap();
            let bare = || {
                doc.descendants()
                    .filter(|n| n.has_attribute("data-rv-control"))
            };
            let mut rings: Vec<_> = bare()
                .flat_map(|n| n.children())
                .filter(|n| n.has_tag_name("circle"))
                .map(|n| number(n.attribute("cy").unwrap()).unwrap())
                .collect();
            rings.sort_unstable();
            assert_eq!(rings.len(), 4);
            assert_eq!(
                rings.iter().map(|&y| y - rings[0]).collect::<Vec<_>>(),
                [0, 36, 58, 94]
            );
            let mut targets = order.map(|i| rings[i]);
            // The ordinary gap between forks is now 22. In the
            // crossing case put the first join a full pitch below
            // the second split so that their verticals still overlap.
            if order[0] == 0 {
                targets[1] = targets[2] + 36;
            }
            let shift = |s: &str| {
                let y = number(s).unwrap();
                let i = rings.iter().position(|&h| (h - y).abs() <= 16).unwrap();
                y - rings[i] + targets[i]
            };
            let mut edits = vec![];
            for n in bare().flat_map(|g| g.descendants()) {
                for a in n.attributes() {
                    let new = match a.name() {
                        "cy" => shift(a.value()).to_string(),
                        "points" => a
                            .value()
                            .split_whitespace()
                            .map(|p| {
                                let (x, y) = p.split_once(',').unwrap();
                                format!("{x},{}", shift(y))
                            })
                            .collect::<Vec<_>>()
                            .join(" "),
                        _ => continue,
                    };
                    assert_eq!(a.value().len(), new.len());
                    edits.push((a.range_value(), new));
                }
            }
            for (r, new) in edits.into_iter().rev() {
                text.replace_range(r, &new);
            }
            Document::parse(text).unwrap();
            let err = publish(tcx, &file, &records, changed).unwrap_err();
            assert!(
                format!("{err:#}").contains("arms out of source order"),
                "{order:?}: {err:#}"
            );
        }
    });
}

#[test]
fn a_correct_number_cannot_excuse_an_early_dot() {
    with_compiler("91/borrow_ends_after_the_write", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        // Move the actual two dots, shaft, head and hit area together
        // to the track of extra. Keep the date in both the text and
        // the source links. Try with and without redating the tags.
        for change_tags in [false, true] {
            let mut p = draft();
            let doc = Document::parse(&p.timeline_panel).unwrap();
            let height = |name, row| {
                doc.descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some("dot")
                            && n.attribute("data-rv-label") == Some(name)
                            && n.attribute("data-rv-line") == Some(row)
                    })
                    .unwrap()
                    .first_element_child()
                    .unwrap()
                    .attribute("cy")
                    .unwrap()
            };
            let (before, after) = (height("extra", "8"), height("pages", "10"));
            let changes: Vec<_> = doc
                .descendants()
                .filter(|n| {
                    n.attribute("data-tooltip-text")
                        .is_some_and(|s| s.contains("isn’t used after L10"))
                })
                .map(|m| {
                    let mut text = p.timeline_panel[m.range()].replace(after, before);
                    if change_tags {
                        text = text
                            .replace("data-rv-line=\"10\"", "data-rv-line=\"8\"")
                            .replace("data-rv-line-end=\"10\"", "data-rv-line-end=\"8\"");
                    }
                    assert_ne!(text, p.timeline_panel[m.range()]);
                    assert!(text.contains("isn’t used after L10"));
                    (m.range(), text)
                })
                .collect();
            assert_eq!(changes.len(), 3);
            for (range, text) in changes.into_iter().rev() {
                p.timeline_panel.replace_range(range, &text);
            }
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "accepted early release"
            );
        }
    });
}

#[test]
fn measured_tracks_have_to_realize_the_required_order_of_ends() {
    with_compiler("19/call_ends", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        let mut bodies = members(
            tcx,
            &file,
            &Grid::new(&file),
            &records,
            &p,
            &BTreeMap::new(),
        )
        .unwrap();
        let doc = Document::parse(&p.timeline_panel).unwrap();
        let check = |bodies: Vec<Member<'_>>| {
            let mut grid = Grid::new(&file);
            code::inspect(
                &file,
                &Document::parse(&p.code_panel).unwrap(),
                &bodies,
                &mut grid,
                p.height as Px,
            )
            .unwrap();
            marks::inspect(&file, &doc, bodies, &mut grid, p.height as Px)
        };
        check(
            members(
                tcx,
                &file,
                &Grid::new(&file),
                &records,
                &p,
                &BTreeMap::new(),
            )
            .unwrap(),
        )
        .unwrap();
        // Both issues, their own endpoints and their own words still
        // match. Only the two simultaneous returns exchange ranks.
        let order = &mut bodies[0].contracts[0].release_rank;
        assert_eq!(order, &[1, 0]);
        order.swap(0, 1);
        let err = check(bodies).unwrap_err();
        assert!(
            format!("{err:#}").contains("effects out of order"),
            "{err:#}"
        );
    });
}

fn with_grid(case: &str, inspect: impl FnOnce(Grid) + Send) {
    with_compiler(case, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        let bodies = members(
            tcx,
            &file,
            &Grid::new(&file),
            &records,
            &p,
            &BTreeMap::new(),
        )
        .unwrap();
        let mut grid = Grid::new(&file);
        code::inspect(
            &file,
            &Document::parse(&p.code_panel).unwrap(),
            &bodies,
            &mut grid,
            p.height as Px,
        )
        .unwrap();
        marks::inspect(
            &file,
            &Document::parse(&p.timeline_panel).unwrap(),
            bodies,
            &mut grid,
            p.height as Px,
        )
        .unwrap();
        grid.complete().unwrap();
        inspect(grid);
    });
}

#[test]
fn the_calls_and_returns_on_the_line_of_a_split_have_their_own_spacing() {
    with_grid("30/longest", |mut grid| {
        // Two calls, the split, two returns and the join. Only the
        // gap at either end of the diamond needs 36 pixels.
        let first = grid.first(4);
        let split = first + 28 + 22;
        let join = split + 36 + 22 + 36;
        assert_eq!(grid.last(4), join);
        assert_eq!(grid.first(5) - join, (join - first) / 2 + 18);

        // Withdraw each slope or place it in the ordinary gap
        // between returns. The old heights must fail in each case.
        assert!(grid.slope_below.remove(&split));
        assert!(grid.complete().unwrap_err().to_string().ends_with("line 4"));
        grid.slope_below.insert(split);
        assert!(grid.slope_above.remove(&join));
        assert!(grid.complete().unwrap_err().to_string().ends_with("line 4"));
        grid.slope_above.insert(join);
        grid.complete().unwrap();
        grid.slope_above.insert(join - 36);
        assert!(grid.complete().unwrap_err().to_string().ends_with("line 4"));
    });
}

#[test]
fn a_three_way_match_needs_no_extra_tracks_for_wide_calls() {
    with_grid("134/enum_data", |grid| {
        assert_eq!(grid.slope_below, [grid.last(10)].into());
        assert_eq!(grid.slope_above, [grid.first(14)].into());
    });
}

#[test]
fn a_wide_join_keeps_each_gap_even_when_there_is_no_upper_ring() {
    with_grid("34/eight_values", |grid| {
        let join = grid.last(13);
        assert!(grid.slope_below.is_empty());
        assert_eq!(grid.slope_above, (0..=2).map(|i| join - 36 * i).collect());
    });
}

#[test]
fn the_star_belongs_to_the_write_below_the_return() {
    with_grid("19/swap", |mut grid| {
        // Read through b, give back the borrow, write through a.
        // The first step owes its space to the two dots on b.
        // The second pays for both the star and the two dots on a.
        // Remove each obligation in turn and test minimality.
        let (read, write) = (grid.first(29), grid.last(29));
        let end = read + 28;
        assert_eq!(write, end + 28);
        assert!(grid.stars.contains(&read));
        assert!(!grid.stars.contains(&end));
        assert!(grid.pairs.remove(&(read, end)));
        assert!(grid
            .complete()
            .unwrap_err()
            .to_string()
            .ends_with("line 29"));
        grid.pairs.insert((read, end));
        assert!(grid.pairs.remove(&(end, write)));
        grid.complete().unwrap();
        assert!(grid.stars.remove(&write));
        assert!(grid
            .complete()
            .unwrap_err()
            .to_string()
            .ends_with("line 29"));
    });
}

#[test]
fn a_copy_between_stars_needs_both_accesses_and_their_owners() {
    with_compiler("19/swap", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        let (arrow, shaft, stars) = {
            let doc = Document::parse(&good.timeline_panel).unwrap();
            let row = |kind| {
                doc.descendants().filter(move |n| {
                    n.attribute("data-rv-line") == Some("13")
                        && n.attribute("data-rv-kind") == Some(kind)
                })
            };
            let a = row("arrow")
                .find(|n| n.attribute("data-rv-event") == Some("copy"))
                .unwrap();
            let shaft = a
                .descendants()
                .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
                .unwrap();
            let stars = row("dot")
                .flat_map(|n| n.children())
                .filter(|n| n.has_tag_name("path"))
                .map(|n| n.range())
                .collect::<Vec<_>>();
            (a.range(), shaft.range(), stars)
        };
        assert_eq!(stars.len(), 2);
        publish(tcx, &file, &records, good).unwrap();
        for cut in [arrow, stars[0].clone(), stars[1].clone()] {
            let mut p = draft();
            p.timeline_panel.replace_range(cut, "");
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
        let mut p = draft();
        let thick =
            p.timeline_panel[shaft.clone()].replace("stroke-width=\"2\"", "stroke-width=\"4\"");
        assert_ne!(thick, p.timeline_panel[shaft.clone()]);
        p.timeline_panel.replace_range(shaft, &thick);
        assert!(publish(tcx, &file, &records, p).is_err());

        for (before, after) in [
            (
                "y is copied through b into x through a.",
                "x is copied through b into y through a.",
            ),
            (
                "What b points to is copied into what a points to.",
                "b is copied into a.",
            ),
            ("[[9,25,26]],[[9,13,14]]", "[[9,13,14]],[[9,25,26]]"),
        ] {
            let mut p = draft();
            let svg = &mut p.timeline_panel;
            // Both endpoints and the arrow tell the same wrong story.
            assert!(svg.matches(before).count() >= 3, "{before}");
            *svg = svg.replace(before, after);
            Document::parse(svg).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{before}");
        }
    });
}

#[test]
fn only_an_identified_drawing_can_be_omitted() {
    with_compiler("5/receipts", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let mut log = drawing::Diagnostics::default();
        let change =
            |records: &mut [Record], log: &mut drawing::Diagnostics, old: &str, new: &str| {
                drawing::recover(&file, records, log, |records| {
                    let mut page = page::render(&file, records);
                    page.timeline_panel = page.timeline_panel.replace(old, new);
                    Ok(inspect(tcx, &file, records, page, &BTreeMap::new())?.text)
                })
            };
        for (old, new) in [
            ("data-rv-owner", "wrong-owner"),
            ("timeline", "wrong-panel"),
        ] {
            assert!(change(&mut records, &mut log, old, new).is_err());
            assert!(log.text.is_empty());
        }

        // The page says the String is copied, in both versions of
        // the caption. Rust moves it. Keep the callee and all other
        // drawings, including the empty group.
        let good = page::render(&file, &records);
        assert!(good.timeline_panel.contains("old moves into keep."));
        let got = change(
            &mut records,
            &mut log,
            "old moves into keep.",
            "old is copied into keep.",
        )
        .unwrap();
        assert!(
            log.text.contains("receipts") && log.text.contains("marks.rs:"),
            "{}",
            log.text
        );
        let result: serde_json::Value = serde_json::from_str(&got).unwrap();
        let entries = result["inventory"].as_array().unwrap();
        let drawn: Vec<_> = entries
            .iter()
            .filter(|f| f["drawn"] == true)
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        assert_eq!(drawn, ["keep", "borrow", "empty"]);
        assert_eq!(entries[1]["notice"], "InternalError");
        assert!(!got.contains("old is copied"));
        assert!(!got.contains("marks.rs:"));

        let mut bad = page::render(&file, &records);
        bad.notes.pop();
        assert!(inspect(tcx, &file, &records, bad, &BTreeMap::new()).is_err());
    });
}

mod paths;

#[test]
fn a_true_obstacle_belongs_to_one_occurrence() {
    use crate::steps::{Obstacle, Reason};
    with_compiler("48/early", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let i = records.iter().position(|r| r.name == "twice").unwrap();
        let actual = records[i].obstacle.unwrap();
        let [here, there]: [Site; 2] = file
            .text
            .match_indices("&&")
            .map(|(j, s)| file.range(j, j + s.len()).unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        assert_eq!(
            actual,
            Obstacle {
                kind: Notice::And,
                site: here
            }
        );
        let mut p = page::render(&file, &records);
        p.inventory[i].notice_site = Some(there);
        assert!(publish(tcx, &file, &records, p).is_err());
        // Even agreeing inventory, note and checked record, with a
        // deliberately uninformative first membership failure.
        records[i].written.as_mut().err().unwrap().reason = Reason::Expression;
        for bad in [
            None,
            Some(Obstacle {
                site: there,
                ..actual
            }),
            Some(Obstacle {
                kind: Notice::Or,
                ..actual
            }),
            records[i - 1].obstacle,
            Some(Obstacle {
                site: records[i].heading,
                ..actual
            }),
        ] {
            records[i].obstacle = bad;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong obstacle"),
                "{bad:?} {err:#}"
            );
        }
        records[i].obstacle = Some(actual);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
    });
}

#[test]
fn the_artist_cannot_grant_itself_a_hide_or_restore_a_hidden_row() {
    with_compiler("19/count_the_seats", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let helper = records.iter().find(|r| r.name == "helper").unwrap();
        let line = helper.heading.first;
        let plan = &mut file.listing.author;
        assert!(plan.refused_hides.remove(&line).is_some());
        plan.cuts
            .insert(line, crate::steps::author::Cut::Hidden(None));
        plan.owners
            .insert(helper.owner, Decision::Author { line, hidden: true });
        let page = page::render(&file, &records);
        assert!(!page.code_panel.contains("helper"));
        assert!(publish(tcx, &file, &records, page).is_err());
    });
    with_compiler("4/neighbors", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        // Remove a real blank or renumber the next function to
        // close the gap. Both change the original addresses.
        for line in ["2", "6"] {
            let mut page = page::render(&file, &records);
            let part = Document::parse(&page.code_panel)
                .unwrap()
                .descendants()
                .find(|n| n.attribute("data-rv-line") == Some(line))
                .unwrap()
                .range();
            if line == "2" {
                page.code_panel.replace_range(part, "");
            } else {
                let changed = page.code_panel[part.clone()]
                    .replace("code:L6", "code:L3")
                    .replace(r#"line="6""#, r#"line="3""#)
                    .replace("> 6  <", "> 3  <");
                page.code_panel.replace_range(part, &changed);
            }
            Document::parse(&page.code_panel).unwrap();
            assert!(publish(tcx, &file, &records, page).is_err());
        }
        assert!(file.listing.author.cuts.remove(&4).is_some());
        let page = page::render(&file, &records);
        assert!(page.code_panel.contains("&lt;&amp;&gt;"));
        assert!(publish(tcx, &file, &records, page).is_err());
    });
}

#[test]
fn a_reinstallation_is_not_evidence_of_an_obstacle() {
    use crate::steps::Obstacle;
    with_compiler("31/previous_address", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let valid = records[1].heading.end;
        assert!(records
            .iter()
            .all(|r| r.obstacle.is_none() && r.decision == Decision::Inside));
        let first = file.text.find("r = if c").unwrap();
        let other = Obstacle {
            kind: Notice::IfArgument,
            site: file.range(first, first + 1).unwrap(),
        };
        let start = file.text[valid..].find("r = if c").unwrap() + valid;
        let site = file
            .range(start, start + other.site.end - other.site.start)
            .unwrap();
        assert_eq!(file.snippet(site), file.snippet(other.site));
        for bad in [
            Obstacle { site, ..other },
            Obstacle {
                kind: Notice::MatchArgument,
                ..other
            },
            Obstacle {
                kind: Notice::And,
                ..other
            },
            Obstacle {
                kind: Notice::IfWithReference,
                ..other
            },
        ] {
            records[0].obstacle = Some(bad);
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong obstacle"),
                "{bad:?} {err:#}"
            );
        }
    })
}

#[test]
fn a_direct_argument_can_preserve_or_lose_result_position() {
    with_compiler("49/used_by", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        assert!(p
            .inventory
            .iter()
            .map(|e| e.drawn)
            .eq([true, false, true, false, false]));
        publish(tcx, &file, &records, p).unwrap();
        let r = records.last_mut().unwrap();
        let arg = "if c { true } else { false }";
        let earlier = r.heading.end + file.text[r.heading.end..].find(arg).unwrap();
        let why = r.written.as_mut().err().unwrap();
        assert_eq!(why.reason, crate::steps::Reason::IfArgument);
        assert!(earlier < why.site.unwrap().start);
        why.site = file.range(earlier, earlier + arg.len());
        let p = page::render(&file, &records);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{err:#}").contains("no source witness for IfArgument"),
            "{err:#}"
        );
    });
}

#[test]
fn an_identical_choice_before_the_brackets_is_no_witness() {
    use crate::steps::Reason;
    with_compiler("65/two_limits", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();

        let why = records[1].written.as_ref().err().unwrap();
        let good = why.site.unwrap();
        let heading = records[1].heading.end;
        let text = file.snippet(good);
        let start = file.text[heading..good.start].find(text).unwrap() + heading;
        let earlier = file.range(start, start + text.len()).unwrap();
        assert_eq!(file.snippet(earlier), text);
        assert_eq!(why.reason, Reason::IfWithReference);

        for (at, reason) in [
            (earlier, Reason::IfWithReference),
            (good, Reason::MatchWithReference),
            (good, Reason::IfArgument),
        ] {
            let why = records[1].written.as_mut().err().unwrap();
            why.site = Some(at);
            why.reason = reason;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(format!("{err:#}").contains("no source witness"), "{err:#}");
        }
        let why = records[1].written.as_mut().err().unwrap();
        why.site = Some(good);
        why.reason = Reason::IfWithReference;

        let obstacle = records[1].obstacle.as_mut().unwrap();
        assert_eq!(obstacle.site, good);
        obstacle.site = earlier;
        let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(format!("{err:#}").contains("wrong obstacle"), "{err:#}");
    });
}

#[test]
fn a_resolved_printing_invocation_alone_cannot_prove_the_argument_notice() {
    use crate::steps::Obstacle;
    with_compiler("50/print_length", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        publish(tcx, &file, &records, p).unwrap();
        let r = &mut records[3];
        let good = r.obstacle.unwrap();
        let text = r#"println!("{}", n)"#;
        let start = r.heading.end + file.text[r.heading.end..].find(text).unwrap();
        assert!(start < good.site.start);
        let earlier = file.range(start, start + text.len()).unwrap();
        for bad in [
            None,
            Some(Obstacle {
                site: earlier,
                ..good
            }),
            Some(Obstacle {
                kind: Notice::VectorElements,
                ..good
            }),
        ] {
            records[3].obstacle = bad;
            let p = page::render(&file, &records);
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong obstacle"),
                "{bad:?} {err:#}"
            );
        }
    });
}

#[test]
fn a_foreign_non_exhaustive_enum_has_another_case() {
    use crate::steps::Obstacle;
    with_compiler("54/variant_list", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        assert_eq!(records[0].name, "away");
        assert!(records[0].obstacle.is_none());
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        // The actual wildcard, with all five constructors accounted for.
        let i = file.text.find("_ =>").unwrap();
        records[0].obstacle = Some(Obstacle {
            site: file.range(i, i + 1).unwrap(),
            kind: Notice::CoveredArm,
        });
        let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(format!("{err:#}").contains("wrong obstacle"), "{err:#}");
    });
}

#[test]
fn a_conditional_loss_does_not_make_the_calculation_read_conditional() {
    with_compiler("66/common_reads", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for how in 0..4 {
            let mut p = page::render(&file, &records);
            let d = Document::parse(&p.timeline_panel).unwrap();
            let r = d
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-label") == Some("n")
                        && n.attribute("data-rv-line") == Some("31")
                })
                .unwrap()
                .range();
            let mut s = p.timeline_panel[r.clone()].to_owned();
            match how {
                0 => s.clear(),
                1 => first(&mut s, "data-rv-ways=\"3\"", "data-rv-ways=\"1\""),
                2 => first(&mut s, "[[31,11,12]]", "[[31,19,20]]"),
                _ => first(&mut s, "data-rv-ways=\"3\"", "data-rv-ways=\"2\""),
            }
            p.timeline_panel.replace_range(r, &s);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{how}");
        }
    });
}

#[test]
fn right_to_left_names_in_a_gap_keep_their_order() {
    with_compiler("92/book_and_ticket", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let names = "`<tspan>ספר</tspan>`, `<tspan>כרטיס</tspan>`";
        assert!(page.code_panel.contains(names));
        publish(tcx, &file, &records, page).unwrap();

        // Identical text can put the second name first on screen.
        let mut bad = page::render(&file, &records);
        bad.code_panel = bad.code_panel.replace(names, "`ספר`, `כרטיס`");
        assert!(publish(tcx, &file, &records, bad).is_err());
    });
}

#[test]
fn an_omission_accounts_for_the_entire_interval() {
    with_compiler("92/a_comment_on_its_helper", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for change in [
            "missing",
            "range",
            "name",
            "colour",
            "height",
            "address",
            "duplicate",
        ] {
            let mut bad = page::render(&file, &records);
            let code = &mut bad.code_panel;
            let doc = Document::parse(code).unwrap();
            let node = doc
                .descendants()
                .find(|n| n.attribute("data-rv-kind") == Some("omission"))
                .unwrap();
            let range = node.range();
            let marker = &code[range.clone()];
            let replacement = match change {
                "missing" => String::new(),
                "range" => marker.replace("7 to 8", "6 to 8"),
                "name" => marker.replace("`give`", "`look`"),
                "colour" => marker.replace("--rv-comment", "--rv-line-number"),
                "height" => marker.replace(
                    &format!("y=\"{}\"", node.attribute("y").unwrap()),
                    "y=\"50\"",
                ),
                "address" => marker.replace("<text ", "<text data-rv-line=\"7\" "),
                "duplicate" => marker.repeat(2),
                _ => unreachable!(),
            };
            assert_ne!(marker, replacement);
            code.replace_range(range, &replacement);
            Document::parse(code).unwrap();
            assert!(publish(tcx, &file, &records, bad).is_err(), "{change}");
        }
        // Even a consistent drawing of the wrong interval must fail.
        file.listing.author.cuts.remove(&7).unwrap();
        let bad = page::render(&file, &records);
        assert!(bad.code_panel.contains("takes ownership"));
        assert!(publish(tcx, &file, &records, bad).is_err());
    });
}

#[test]
fn a_whole_call_and_a_call_in_a_field_do_not_give_the_same_evidence() {
    use crate::steps::Reason;
    with_compiler("71/lost_input", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = page::render(&file, &records);
        assert!(original
            .inventory
            .iter()
            .map(|v| v.drawn)
            .eq([true, false, false, false, true, true]));
        publish(tcx, &file, &records, original).unwrap();
        for (index, reason) in [
            (1, Reason::IfArgument),
            (2, Reason::MatchArgument),
            (3, Reason::IfArgument),
        ] {
            assert_eq!(
                records[index].written.as_ref().err().unwrap().reason,
                reason
            );
        }
        let pair = &mut records[1];
        let text = "if c { 1 } else { 2 }";
        let earlier = file.text.find(text).unwrap();
        let why = pair.written.as_mut().err().unwrap();
        let site = why.site.unwrap();
        assert_eq!(file.snippet(site), text);
        assert!(earlier < site.start);
        why.site = file.range(earlier, earlier + text.len());
        let draft = page::render(&file, &records);
        let err = publish(tcx, &file, &records, draft).unwrap_err();
        assert!(format!("{err:#}").contains("no source witness for IfArgument"));
    });
}

#[test]
fn which_assignment_interrupts_the_argument() {
    use crate::steps::Reason;
    with_compiler("71/reassigned_scope", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        for (i, item) in page.inventory.iter().enumerate() {
            if (2..7).contains(&i) {
                assert_eq!(item.notice, Some(Notice::ReassignedReference), "{i}");
                assert_eq!(
                    records[i].written.as_ref().err().unwrap().reason,
                    Reason::ReassignedReference
                );
            } else {
                assert!(item.drawn, "{i}");
            }
        }
        publish(tcx, &file, &records, page).unwrap();

        // Same bytes in the same body. The first writes a different
        // binding. The last lies outside the call altogether.
        let text = "p = &mut b";
        let mut places = file
            .text
            .match_indices(text)
            .map(|(at, _)| file.range(at, at + text.len()).unwrap());
        let [shadow, during, after] = std::array::from_fn(|_| places.next().unwrap());
        assert_eq!(
            records[2].written.as_ref().err().unwrap().site,
            Some(during)
        );
        for other in [shadow, after] {
            let mut wrong = page::render(&file, &records);
            wrong.inventory[2].notice_site = Some(other);
            let err = publish(tcx, &file, &records, wrong).unwrap_err();
            assert!(format!("{err:#}").contains("wrong disposition"));
            records[2].written.as_mut().err().unwrap().site = Some(other);
            let draft = page::render(&file, &records);
            let err = publish(tcx, &file, &records, draft).unwrap_err();
            assert!(format!("{err:#}").contains("no source witness for ReassignedReference"));
            records[2].written.as_mut().err().unwrap().site = Some(during);
        }
    });
}

#[test]
fn the_short_reborrow_the_parent_and_the_older_reader_have_distinct_ends() {
    with_compiler("methods/clear", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (true_text, false_text) in [
            (
                "clear mutably reborrows what s points to until it returns.",
                "clear borrows text mutably until it returns.",
            ),
            (
                "clear has returned, so this mutable borrow of text ends here.",
                "clear has returned, so this mutable borrow of s ends here.",
            ),
            (
                "What s points to was borrowed mutably on L5, so you can’t use old.",
                "What s points to was borrowed mutably on L4, so you can’t use old.",
            ),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(true_text));
            p.timeline_panel = p.timeline_panel.replace(true_text, false_text);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{false_text}");
        }
    });
}

#[test]
fn a_field_label_its_words_and_links_must_say_the_same_thing() {
    with_compiler("60/field_prints", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (from, to) in [
            (">p.x</text>", ">p.y</text>"),
            (">p.x</text>", "></text>"),
            (
                "println! borrows p.x immutably",
                "println! borrows p.y immutably",
            ),
            (
                "After that, user is still borrowed.",
                "After that, user.name is still borrowed.",
            ),
            (
                "user.name was borrowed immutably",
                "user.age was borrowed immutably",
            ),
            ("[[9,30,34]]", "[[9,41,44]]"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(from), "{from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "published {from} as {to}"
            );
        }
    });
}

#[test]
fn a_strip_halfway_down_the_middle_ray_would_claim_another_arm() {
    with_compiler("134/enum_data", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for side in [0, 1] {
            let mut p = page::render(&file, &records);
            let d = Document::parse(&p.timeline_panel).unwrap();
            let middle = d
                .descendants()
                .filter(|n| n.attribute("data-rv-kind") == Some("leg"))
                .nth(1)
                .unwrap();
            let line = middle.children().nth(side).unwrap().first_child().unwrap();
            let span = line.attribute_node("points").unwrap();
            let mut points = span
                .value()
                .split_whitespace()
                .map(|s| {
                    let (x, y) = s.split_once(',').unwrap();
                    (x, y.parse::<i64>().unwrap())
                })
                .collect::<Vec<_>>();
            assert_eq!(points.len(), 2);
            assert_eq!(points[0].0, points[1].0);
            assert_eq!(points[1].1 - points[0].1, 4);
            points[side].1 += if side == 0 { -4 } else { 4 };
            let changed = points
                .iter()
                .map(|(x, y)| format!("{x},{y}"))
                .collect::<Vec<_>>()
                .join(" ");
            p.timeline_panel.replace_range(span.range_value(), &changed);
            let error = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{error:#}").contains("leg target across a sibling"),
                "{error:#}"
            );
        }
    });
}
