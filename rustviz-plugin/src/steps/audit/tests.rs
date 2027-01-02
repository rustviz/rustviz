//! Use the real compiler, ordinary evidence and public serialization
//! function. Each changed panel must still be well-formed XML.
use super::super::{compiler_test::with_compiler, evidence, page, read, Trace};
use super::*;
use history::History;

mod answers;
mod calls;

fn first(s: &mut String, old: &str, new: &str) {
    assert!(s.contains(old), "absent mutation target {old}");
    *s = s.replacen(old, new, 1);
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
        // Independently alter both histories. Both inputs name the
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
        h.shared.ends[0].by = history::Holder::Named {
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
        assert_eq!(ends[0].after, ends[1].after);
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
        h.shared.arguments.get_mut(&7).unwrap().through = None;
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
            ("field 0", "field 1"),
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
                "words was borrowed mutably once push’s arguments were ready, on L49",
                "words was borrowed mutably once push’s arguments were ready, on L47",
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
                "s was borrowed mutably once push_str’s arguments were ready, on L21",
                "s was borrowed mutably once push_str’s arguments were ready, on L18",
            ),
            ("once push_str’s arguments were ready, ", ""),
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
            let proof = r
                .proof
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .single()
                .unwrap();
            let e = Facts::check(
                &file,
                r.written.as_ref().ok().expect("admitted through"),
                proof,
            )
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
fn a_reference_result_needs_a_consumer_even_if_both_histories_omit_it() {
    use crate::steps::{history::Action, words::Ground};
    with_compiler("16/change", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        // Model a result rule that admitted a reference-returning
        // change(&mut s) but forgot its discard on *both* walks.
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
            let p = page::render(&file, &records);
            assert!(p.inventory.iter().any(|r| r.name == "greeting" && r.drawn));
            let error = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{error:#}").contains("result without a consumer"),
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
        // pattern really has an if. The reader stopped at its binding.
        let e = p
            .inventory
            .iter_mut()
            .find(|e| e.name == "pattern")
            .unwrap();
        assert_eq!(e.notice, Some(Notice::Outside));
        e.notice = Some(Notice::If);
        p.notes[0] = Notice::Outside.say(&["repeat".into()]);
        p.notes[1] = Notice::If.say(&["choose".into(), "another".into(), "pattern".into()]);
        assert!(publish(tcx, &file, &records, p).is_err());
    });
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
        let r = records.iter_mut().find(|r| r.name == "pattern").unwrap();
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
    with_compiler("15/notice_names", |tcx, mut file| {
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
                "text stays borrowed, because last is still used",
                "first stays borrowed, because last is still used",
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
            ("y moves into x through r.", "y moves into r."),
            (
                "The old value of x is dropped first.",
                "The old value of r is dropped first.",
            ),
            (
                "You can’t move the String out of *r.",
                "You can copy a String through r.",
            ),
            (
                "y moves into what r points to.",
                "y moves into x through r.",
            ),
            ("[[3,15,16]]", "[[3,26,27]]"),
            ("x₂ moves into x₁ through r.", "x₂ moves into x₂ through r."),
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
        ("18/store_tracks", "assignment on L9", "assignment on L7"),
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
fn an_omission_needs_the_actual_function_or_the_list_arm() {
    use crate::steps::{Exclusion, Reason::*};
    for (lesson, name, token, reason) in [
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
        ("18/last_write", "replace", 11, "wrong right operand"),
        ("93/replace_a_title", "rename", 14, "wrong assignment date"),
        ("18/last_write", "update", 27, "early read of update target"),
        ("17/last_loan", "borrowed", 6, "inspection before the end"),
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
        let mut bodies = members(&file, &records, &p, &BTreeMap::new()).unwrap();
        let doc = Document::parse(&p.timeline_panel).unwrap();
        let check = |bodies: &[Member<'_>]| {
            let mut grid = Grid::new(&file);
            code::inspect(
                &file,
                &Document::parse(&p.code_panel).unwrap(),
                bodies,
                &mut grid,
                p.height as Px,
            )
            .unwrap();
            marks::inspect(&doc, bodies, &mut grid, p.height as Px)
        };
        check(&bodies).unwrap();
        // Both issues, their own endpoints and their own words still
        // match. Only the two simultaneous returns exchange ranks.
        let order = &mut bodies[0].contract.release_rank;
        assert_eq!(order, &[1, 0]);
        order.swap(0, 1);
        let err = check(&bodies).unwrap_err();
        assert!(
            format!("{err:#}").contains("effects out of order"),
            "{err:#}"
        );
    });
}

#[test]
fn the_star_belongs_to_the_write_below_the_return() {
    with_compiler("19/swap", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        let bodies = members(&file, &records, &p, &BTreeMap::new()).unwrap();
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
            &Document::parse(&p.timeline_panel).unwrap(),
            &bodies,
            &mut grid,
            p.height as Px,
        )
        .unwrap();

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
                    Ok(inspect(&file, records, page, &BTreeMap::new())?.text)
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
        assert!(inspect(&file, &records, bad, &BTreeMap::new()).is_err());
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
