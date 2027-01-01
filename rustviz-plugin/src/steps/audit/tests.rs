//! Use the real compiler, ordinary evidence and public serialization
//! function. Each changed panel must still be well-formed XML.
use super::super::{compiler_test::with_compiler, evidence, page, read, Trace};
use super::*;

fn first(s: &mut String, old: &str, new: &str) {
    assert!(s.contains(old), "absent mutation target {old}");
    *s = s.replacen(old, new, 1);
}

fn reject_word_change(case: &str, original: &str, changed: &str) {
    with_compiler(case, |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        assert!(
            page.timeline_panel.matches(original).count() >= 2,
            "{original}"
        );
        page.timeline_panel = page.timeline_panel.replace(original, changed);
        Document::parse(&page.timeline_panel).unwrap();
        assert!(publish(&file, &records, page).is_err(), "{changed}");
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
                            mode: history::Mode::Field(_),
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
    with_compiler("50/title_slice", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
        let err = publish(&file, &records, page::render(&file, &records)).unwrap_err();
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
fn a_reassignment_names_the_underlined_line_and_the_old_value() {
    with_compiler("46/split_assignment", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        for (text, altered) in [
            ("s was reassigned on L5", "s was reassigned on L6"),
            ("n was reassigned on L11", "n was reassigned on L12"),
            ("use r’s old value.", "use r."),
            ("using that value would keep", "using r would keep"),
        ] {
            let mut page = draft();
            assert!(page.timeline_panel.matches(text).count() >= 2, "{text}");
            page.timeline_panel = page.timeline_panel.replace(text, altered);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(&file, &records, page).is_err(), "{altered}");
        }
    });
}

#[test]
fn only_a_checked_pair_can_be_published() {
    with_compiler("5/receipts", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        publish(&file, &records, good).unwrap();

        let reject = |label: &str, m: &mut dyn FnMut(&mut Page<'_>)| {
            let mut p = draft();
            m(&mut p);
            Document::parse(&p.timeline_panel).unwrap();
            Document::parse(&p.code_panel).unwrap();
            assert!(publish(&file, &records, p).is_err(), "published {label}");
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
        publish(&file, &records, fallback).unwrap();
    });
}

#[test]
fn a_second_receipt_cannot_hide_on_the_first_dot() {
    with_compiler("4/tokens", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        let error = publish(&file, &records, p).unwrap_err();
        assert!(
            format!("{error:#}").contains("write on an occupied dot"),
            "{error:#}"
        );
    });
}

#[test]
fn a_forwarding_sentence_dates_the_result() {
    with_compiler("5/forward", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        // Move only the result to the earlier input's height. It is
        // still on the right line, in free space with a matching hit box.
        let range = {
            let doc = Document::parse(&page.timeline_panel).unwrap();
            doc.descendants()
                .find(|node| {
                    node.attribute("data-rv-kind") == Some("fn")
                        && node.attribute("data-tooltip-text")
                            == Some("keep moves a String into keep.")
                })
                .unwrap()
                .range()
        };
        let mut sign = page.timeline_panel[range.clone()].to_owned();
        let offsets: Vec<_> = sign.match_indices(" y=\"").map(|(i, _)| i + 4).collect();
        assert_eq!(offsets.len(), 2);
        for start in offsets.into_iter().rev() {
            let end = start + sign[start..].find('"').unwrap();
            let y = sign[start..end].parse::<usize>().unwrap();
            sign.replace_range(start..end, &(y - 36).to_string());
        }
        page.timeline_panel.replace_range(range, &sign);
        let error = publish(&file, &records, page).unwrap_err();
        assert!(
            format!("{error:#}").contains("effects out of order"),
            "{error:#}"
        );
    });
}

#[test]
fn numbering_by_activation_is_wrong_even_if_every_label_agrees() {
    with_compiler("8/names", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        let error = publish(&file, &records, p).unwrap_err();
        assert!(
            format!("{error:#}").contains("wrong declaration number"),
            "{error:#}"
        );
    });
}

#[test]
fn a_shadow_has_a_distinct_stroke_a_winner_and_an_ending() {
    with_compiler("8/names", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        for (old, new) in [
            ("x₁ still has", "x₂ still has"),
            ("here x means x₃.", "here y means x₃."),
            ("here x means x₃.", "here x means x₂."),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old));
            p.timeline_panel = p.timeline_panel.replace(old, new);
            let error = publish(&file, &records, p).unwrap_err();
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
            assert!(publish(&file, &records, p).is_err(), "published {new}");
        }
    });
}

#[test]
fn an_omission_requires_a_distinct_operand() {
    with_compiler("9/contributions", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        let error = publish(&file, &records, p).unwrap_err();
        assert!(
            format!("{error:#}").contains("operator used an operand twice"),
            "{error:#}"
        );
    });
}

#[test]
fn a_continued_underline_must_skip_indentation() {
    with_compiler("9/arithmetic", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        first(&mut p.timeline_panel, "[21,8,10]", "[21,0,10]");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn the_checked_loan_reaches_the_page_even_if_the_drawing_input_changes() {
    // Change only the source-side proposal *after* replay has succeeded.
    // The serialized page is now internally consistent with the wrong
    // history. A checker using that same history would publish it.
    with_compiler("10/copies", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = page::render(&file, &records);
        publish(&file, &records, draft).unwrap();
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
        let err = publish(&file, &records, page).unwrap_err();
        assert!(format!("{err:#}").contains("Gap(2, 0)"), "{err:#}");
    });
}

#[test]
fn every_return_arrow_owes_an_issue_and_a_last_reader() {
    with_compiler("10/copies", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "accepted {new}");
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
        h.shared.ends[0].by = history::Holder::Named {
            slot: 1,
            receipt: 2,
        };
        assert!(publish(&file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn two_copies_in_one_call_need_both_argument_links() {
    with_compiler("11/holders", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "accepted {new}");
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
        let err = publish(&file, &records, p).unwrap_err();
        assert!(format!("{err:#}").contains("link count"), "{err:#}");
    });
}

#[test]
fn a_joint_return_cannot_restore_access_between_two_arguments() {
    with_compiler("11/holders", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        // Replace both the state and the actual ink with a
        // well-formed writable stroke between the two dots.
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
            let start = &xml[part.range().start..part.first_element_child().unwrap().range().start];
            let replacement =
                format!(r#"{start}<polyline stroke-width="5" points="{x},{a} {x},{b}"/></g>"#)
                    .replace("partial_privilege", "full_privilege");
            (part.range(), replacement)
        };
        page.timeline_panel.replace_range(range, &replacement);
        Document::parse(&page.timeline_panel).unwrap();
        let err = publish(&file, &records, page).unwrap_err();
        assert!(format!("{err:#}").contains("lines of column"), "{err:#}");
    });
}

#[test]
fn simultaneous_ends_keep_their_own_issues() {
    with_compiler("11/holders", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        assert_eq!(ends[0].after, ends[1].after);
        assert_ne!(ends[0].issue, ends[1].issue);
        // Same text, same owner, same return. The two distinct
        // arguments still determine the order of the links.
        ends.swap(0, 1);
        let altered = page::render(&file, &records);
        assert!(publish(&file, &records, altered).is_err());
    });
}

#[test]
fn a_simultaneous_end_is_different_from_a_later_one() {
    with_compiler("11/holders", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
            assert!(publish(&file, &records, draft).is_err());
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
        assert!(publish(&file, &records, joined).is_err());
    })
}

#[test]
fn a_capture_cannot_lose_its_underline_or_its_inner_loan() {
    with_compiler("12/borrowed", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
            assert!(publish(&file, &records, drawing).is_err(), "accepted {new}");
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
        assert!(publish(&file, &records, page::render(&file, &records)).is_err());
    });
}

#[test]
fn losing_a_value_and_dropping_one_have_distinct_evidence() {
    with_compiler("13/shelves", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|v| v.drawn));
        publish(&file, &records, good).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "published {new}");
        }
    });
}

#[test]
fn a_number_must_match_both_ends_the_field_and_the_resolved_variant() {
    with_compiler("14/variants", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|v| v.drawn));
        publish(&file, &records, good).unwrap();
        for (old, new) in [
            ("Message (Label)", "Message (Order)"),
            ("Message (Order)", "Message (Label)"),
            ("◇2", "◇1"),
            ("field name", "field copies"),
            ("field 0", "field 1"),
            ("data-rv-to-label=\"◇1\"", "data-rv-to-label=\"◇2\""),
            ("&quot;ResultType&quot;:", "&quot;ResultType&quot;:1"),
            ("font-size:12px", "font-size:9px"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(old), "absent target {old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(&file, &records, p).is_err(), "published {new}");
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
            assert!(publish(&file, &records, p).is_err(), "published {edit}");
        }
    });
}

#[test]
fn a_shared_caption_does_not_make_two_replacements_interchangeable() {
    with_compiler("14/replace_whole", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
                assert!(publish(&file, &records, p).is_err());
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
            assert!(publish(&file, &records, p).is_err());
        }
    });
}

#[test]
fn taking_a_slice_and_copying_a_reference_have_different_claims() {
    with_compiler("34/after_call", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{before}");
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
            assert!(publish(&file, &records, page::render(&file, &records)).is_err());
            replace(&mut records[index], wrong, expected);
        }
    });
}

#[test]
fn the_heading_cannot_promise_a_write_through_a_lent_pointer() {
    with_compiler("43/waiting_method", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        let err = publish(&file, &records, p).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong fixed pointer"),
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
        "wrong projected field",
        |h| {
            let field = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Read {
                        mode: Mode::Field(f),
                        ..
                    } => Some(f),
                    _ => None,
                })
                .unwrap();
            assert_eq!(field.index, 0);
            assert_eq!(field.name, "left");
            field.index = 1;
        },
    );
    alter_both(
        "41/spelled_field",
        "Flag::kind",
        "wrong field tokens",
        |h| {
            let field = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Read {
                        mode: Mode::Field(f),
                        ..
                    } => Some(f),
                    _ => None,
                })
                .unwrap();
            assert_eq!(field.name, "r#type");
            field.token.start += 2;
            field.name = "type".into();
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
        with_compiler(source, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(old), "{old}");
            p.timeline_panel = p.timeline_panel.replace(old, new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(&file, &records, p).is_err(), "{old}");
        });
    }
}

#[test]
fn the_saved_reference_and_the_owners_cannot_replace_each_other() {
    with_compiler("38/slice_origins", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{claim}");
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
            assert!(publish(&file, &records, page::render(&file, &records)).is_err());
            replace(&mut records[2], saved);
        }
        publish(&file, &records, page::render(&file, &records)).unwrap();
    });
}

#[test]
fn the_method_and_its_namesake_cannot_exchange_evidence() {
    with_compiler("32/namesake", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
        let mut p = page::render(&file, &records);
        let claim="b is assigned the immutable reference that as_str returns. By as_str’s signature, using b keeps s borrowed.";
        assert!(p.timeline_panel.contains(claim));
        p.timeline_panel = p
            .timeline_panel
            .replace(claim, "b is assigned an immutable reference into s.");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(&file, &records, p).is_err());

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
            assert!(publish(&file, &records, page::render(&file, &records)).is_err());
            change(&mut records, saved);
        }
    });
}

#[test]
fn a_unit_literal_cannot_take_the_place_of_an_assignments_result() {
    with_compiler("14/ingredients", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "published {edit}");
        }
    });
}

#[test]
fn empty_is_owed_only_for_the_checked_list() {
    with_compiler("15/empty_vectors", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert_eq!(good.inventory.iter().filter(|r| r.drawn).count(), 6);
        publish(&file, &records, good).unwrap();
        let mut changed = draft();
        let panel = &mut changed.timeline_panel;
        assert!(panel.contains("an empty Vec"));
        // Keep the joined tooltip and each individual sentence
        // consistent with one another while changing their claim.
        *panel = panel.replace("an empty Vec", "a full Vec");
        Document::parse(panel).unwrap();
        assert!(publish(&file, &records, changed).is_err());
    });
}

#[test]
fn read_the_dashes_the_reservation_the_loss_and_the_pointee() {
    with_compiler("16/reservations", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let page = draft();
        assert_eq!(page.inventory.iter().filter(|b| b.drawn).count(), 7);
        publish(&file, &records, page).unwrap();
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
                "push_str borrowed s mutably once its arguments were ready, on L21",
                "push_str borrowed s mutably once its arguments were ready, on L18",
            ),
            ("You can replace r.", "You can move r."),
            ("read or write through r", "only read through r"),
            ("so you can’t use s here.", "so you can use s here."),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(find), "{find}");
            p.timeline_panel = p.timeline_panel.replace(find, replace);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(&file, &records, p).is_err(), "{replace}");
        }
    });
}

// The artist and the reader start with the very same planted mistake.
// The application and the loan evidence still come from rustc.
fn alter_both(source: &str, name: &str, reason: &str, alter: impl Fn(&mut History) + Send) {
    with_compiler(source, move |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
        let p = page::render(&file, &records);
        Document::parse(&p.timeline_panel).unwrap();
        let err = publish(&file, &records, p).unwrap_err();
        assert!(format!("{err:#}").contains(reason), "{name} {err:#}");
    });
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
fn a_reference_result_needs_a_consumer_even_if_both_histories_omit_it() {
    use crate::steps::{history::Action, words::Ground};
    with_compiler("16/change", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
        // Use a page without any result mark for change. Alter both
        // walks independently of its rendering, so even an incomplete
        // pair of histories reaches the reader.
        let mut original = read(tcx, &mut file);
        evidence(tcx, &file, &mut original, Trace::Page);
        for ty in [Kind::Mutable(Ground::String), Kind::Shared(Ground::String)] {
            let r = records.iter_mut().find(|r| r.name == "greeting").unwrap();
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
                *result = ty.clone();
            }
            let p = page::render(&file, &original);
            assert!(p.inventory.iter().any(|r| r.name == "greeting" && r.drawn));
            let error = publish(&file, &records, p).unwrap_err();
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
    with_compiler("15/notices", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        // pattern really has an if. The reader stopped at its binding.
        let e = p
            .inventory
            .iter_mut()
            .find(|e| e.name == "pattern")
            .unwrap();
        assert_eq!(e.notice, Some(Notice::Outside));
        e.notice = Some(Notice::If);
        p.notes[0] = Notice::Outside.say(&["repeat".into()]);
        p.notes[1] = Notice::If.say(&["choose".into(), "pattern".into()]);
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn masks_shapes_and_words_are_checked_even_when_the_paths_rejoin() {
    with_compiler("21/successive", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        let reject = |label: &str, change: &dyn Fn(&mut String)| {
            let mut page = draft();
            let original = page.timeline_panel.clone();
            change(&mut page.timeline_panel);
            assert_ne!(original, page.timeline_panel, "absent target {label}");
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(&file, &records, page).is_err(), "published {label}");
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
            ("&quot;Prior&quot;:", "&quot;At&quot;:"),
            ("s may have moved on L5", "s moved on L5"),
            ("c is read here.", "c moves here."),
            (
                "If s still owns a String, that String is dropped first.",
                "The String that s owned is dropped here.",
            ),
        ] {
            reject(a, &|text| *text = text.replace(a, b));
        }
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
    with_compiler("37/unused_copies", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{old}");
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
            assert!(publish(&file, &records, p).is_err());
        }
    });
}

#[test]
fn the_sign_on_the_second_argument_cannot_move_to_the_first() {
    with_compiler("37/unused_ends", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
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
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn both_attached_and_separate_function_signs_are_required() {
    for (name, phrase) in [
        (
            "30/last_use",
            "The immutable reference that id returns isn’t used.",
        ),
        (
            "37/unused_signs",
            "The immutable reference that keep returns isn’t used.",
        ),
        (
            "37/unused_signs",
            "The immutable reference that pass returns isn’t used.",
        ),
        (
            "30/forward",
            "The immutable reference that keep returns is passed to see.",
        ),
    ] {
        with_compiler(name, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            let range = {
                let doc = Document::parse(&p.timeline_panel).unwrap();
                doc.descendants()
                    .find(|n| {
                        n.attribute("data-rv-kind") == Some("fn")
                            && n.attribute("data-tooltip-text")
                                .is_some_and(|s| s.contains(phrase))
                    })
                    .unwrap()
                    .range()
            };
            p.timeline_panel.replace_range(range, "");
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(&file, &records, p).is_err(),
                "missing sign for {name}"
            );
        });
    }
}

#[test]
fn the_same_three_arms_must_be_read_in_order_in_both_columns() {
    with_compiler("22/order_of_arms", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        let mut changed = draft();
        let text = &mut changed.timeline_panel;
        assert!(text.contains("Arm 2."));
        *text = text.replace("Arm 2.", "Arm 3.");
        assert!(publish(&file, &records, changed).is_err());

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
        assert!(publish(&file, &records, changed).is_err());
    });
}

#[test]
fn signs_on_disjoint_ways_cannot_cover_one_another() {
    with_compiler("21/parallel_calls", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        let mut p = draft();
        let text = &mut p.timeline_panel;
        let doc = Document::parse(text).unwrap();
        // The only marks for these transfers are the signs for
        // Vec::new at the two calls. Neither has an incoming arrow.
        let mut ways = vec![];
        let signs = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-kind") == Some("fn"))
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
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn the_unwritten_way_points_at_the_whole_keyword() {
    with_compiler("21/perhaps", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        // Change every copy of this token on every participating
        // column. The code panel itself still prints both letters.
        assert!(p.timeline_panel.contains("[[[5,4,6]]]"));
        p.timeline_panel = p.timeline_panel.replace("[[[5,4,6]]]", "[[[5,4,5]]]");
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn one_exclusive_use_cannot_stand_in_for_another_on_a_result() {
    with_compiler("36/two_changes", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(&file, &records, draw()).unwrap();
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
            assert!(publish(&file, &records, page).is_err(), "{to}");
        }
    });
}

#[test]
fn a_result_cannot_lose_one_input_or_certify_a_target() {
    with_compiler("30/longest", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "accepted {new}");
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
        assert!(publish(&file, &records, page::render(&file, &records)).is_err());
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
        let end = &mut h.shared.ends[0];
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
            let end = &mut h.shared.ends[0];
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
        with_compiler(source, move |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let proposed = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            for h in [&mut *proposed, &mut proof.observed] {
                let last = h.shared.ends[0].after;
                assert_eq!(h.events[last].row, expected);
                h.events[last].row = replacement;
            }
            // An earlier date would split a stroke inside a waiting
            // argument. Test the publication rule before laying it out.
            assert_eq!(*proposed, proof.observed);
            let Ok(f) = &r.written else {
                panic!("expected a written function")
            };
            let err = witnesses::verify(&file, f, proof).unwrap_err();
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
        with_compiler("44/two_holders", move |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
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
            let err = publish(&file, &records, page::render(&file, &records)).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong compiler edge at loan end"),
                "{err:#}"
            );
        });
    }
}
