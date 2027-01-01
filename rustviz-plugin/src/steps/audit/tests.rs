//! Use the real compiler, ordinary evidence and public serialization
//! function. Each changed panel must still be well-formed XML.
use super::super::{compiler_test::with_compiler, evidence, page, read, Trace};
use super::*;

fn first(s: &mut String, old: &str, new: &str) {
    assert!(s.contains(old), "absent mutation target {old}");
    *s = s.replacen(old, new, 1);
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
        h.shared.ends[0].last_mut().by = history::Holder::Named {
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
        assert_eq!(ends[0].last().unwrap().after, ends[1].last().unwrap().after);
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
        h.shared.arguments.get_mut(&7).unwrap().through = None;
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
                "words was borrowed exclusively on L49",
                "words was borrowed exclusively on L47",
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
                "becomes exclusive for the call",
                "is exclusive from the beginning",
            ),
            (
                "s was borrowed exclusively on L21",
                "s was borrowed exclusively on L18",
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

#[test]
fn a_reference_result_needs_a_consumer_even_if_both_histories_omit_it() {
    use crate::steps::{history::Action, words::Ground};
    with_compiler("16/change", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(&file, &records, page::render(&file, &records)).unwrap();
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
            let error = publish(&file, &records, p).unwrap_err();
            assert!(
                format!("{error:#}").contains("result without a consumer"),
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
        p.notes.insert(1, Notice::If.say(&["pattern".into()]));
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
fn the_receiver_starts_inside_the_arms() {
    with_compiler("23/choose_one", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
                publish(&file, &records, p).is_err(),
                "{kind} before the first installation"
            );
        }
    });
}

#[test]
fn a_let_leg_cannot_use_the_subject_as_its_pattern() {
    with_compiler("24/is_none", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        assert!(p.timeline_panel.contains("[[[5,11,15]]]"));
        p.timeline_panel = p.timeline_panel.replace("[[[5,11,15]]]", "[[[5,18,19]]]");
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn a_target_must_not_claim_its_siblings_ink() {
    for source in ["24/reach", "22/eight", "23/smaller_choice"] {
        with_compiler(source, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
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
                assert!(publish(&file, &records, p).is_err());
            }
        });
    }
}

#[test]
fn every_issue_on_a_leg_has_its_own_return() {
    with_compiler("25/reserved_in_arm", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        for (before, after) in [
            ("&quot;ReleaseAt&quot;:", "&quot;DirectAt&quot;:"),
            ("&quot;DirectAt&quot;:", "&quot;At&quot;:"),
            (
                "becomes exclusive for the call",
                "is exclusive while waiting",
            ),
        ] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            assert!(text.contains(before));
            *text = text.replace(before, after);
            Document::parse(text).unwrap();
            assert!(publish(&file, &records, p).is_err(), "{before}");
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
        assert!(publish(&file, &records, p).is_err());
    });
}

#[test]
fn the_entrance_is_an_obligation_even_on_a_skip() {
    with_compiler("26/on_skip", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        for (a, b) in [
            ("ends on L5 or L6", "ends on L6"),
            ("On this way r isn’t used any more", "r was read here"),
            (
                "the immutable borrow of x ends here",
                "the immutable borrow of r ends here",
            ),
        ] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            assert!(text.contains(a), "{a}");
            *text = text.replace(a, b);
            Document::parse(text).unwrap();
            assert!(publish(&file, &records, p).is_err(), "{a}");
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
            assert!(publish(&file, &records, p).is_err());
        }
    });
}

#[test]
fn a_change_on_only_one_leg_can_rule_out_using_a_reference() {
    with_compiler("26/changed", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        for replacement in ["moved", "was borrowed mutably", "may have moved"] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let before = "may have been borrowed mutably";
            assert!(text.contains(before));
            *text = text.replace(before, replacement);
            assert!(publish(&file, &records, p).is_err(), "{replacement}");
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
        with_compiler(source, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let mut draft = page::render(&file, &records);
            publish(&file, &records, page::render(&file, &records)).unwrap();
            let text = &mut draft.timeline_panel;
            assert!(text.contains(from), "{source}");
            *text = text.replace(from, to);
            Document::parse(text).unwrap();
            assert!(publish(&file, &records, draft).is_err(), "{source}");
        });
    }
}

#[test]
fn one_common_return_requires_both_tips_and_their_exact_support() {
    with_compiler("28/either_owner", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{change}");
        }
    });
}

#[test]
fn the_two_origins_and_any_missing_value_have_to_be_read_back() {
    for (source, before, after) in [
        ("28/either_owner", "reference to a or b", "reference to a"),
        ("28/either_owner", "a may be borrowed", "a is borrowed"),
        ("28/other_owner", "On the other way a", "On the other way b"),
        (
            "28/other_owner",
            "can’t assign to a either",
            "can assign to a",
        ),
        ("28/opposite_arms", "b may have moved", "b moved"),
    ] {
        with_compiler(source, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
            let mut p = page::render(&file, &records);
            let text = &mut p.timeline_panel;
            assert!(text.contains(before), "{source} {before}");
            *text = text.replace(before, after);
            Document::parse(text).unwrap();
            assert!(publish(&file, &records, p).is_err(), "{source} {after}");
        });
    }
}

#[test]
fn a_saved_value_needs_its_own_column_arms_and_assignment() {
    with_compiler("29/replace_a_value", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory[0].drawn);
        publish(&file, &records, p).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{a}");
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
            assert!(publish(&file, &records, p).is_err(), "{kind}");
        }
    });
}

#[test]
fn the_grey_part_of_a_named_column_is_not_a_right_on_the_name() {
    with_compiler("29/first_receipt", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(&file, &records, p).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{kind} {attribute}");
        }
    });
}

#[test]
fn dates_need_the_right_extent_and_one_cause_per_verb() {
    for (example, from, to) in [
        (
            "29/last_on_a_leg",
            "On this way r isn’t used after L5",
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
        ("29/flip", "reassigned on L8", "reassigned on L12"),
        ("29/two_rows", "reassigned on L5", "reassigned on L6"),
        ("29/two_rows", "reassigned on L12", "reassigned on L13"),
        ("29/which_assignment", "on L4 or L5", "on L5 or L9"),
        (
            "29/until_its_turn",
            "That’s allowed while r borrows v, because push only uses v after r’s last use.",
            "The reservation still allows reads.",
        ),
        (
            "29/until_its_turn",
            "after r’s last use.",
            "before r’s last use.",
        ),
        (
            "29/two_waiting",
            "while r and q borrow v",
            "while q and r borrow v",
        ),
    ] {
        with_compiler(example, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let draft = || page::render(&file, &records);
            publish(&file, &records, draft()).unwrap();
            let mut p = draft();
            assert!(p.timeline_panel.contains(from), "{example} {from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(&file, &records, p).is_err(), "{example} {to}");
        });
    }
}

#[test]
fn the_holder_cannot_stand_in_for_its_supplier_at_a_break() {
    with_compiler("29/where_q_came_from", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "{token}");
        }
    });
}

#[test]
fn a_specific_notice_needs_the_claimed_construct_in_this_function() {
    use crate::steps::Reason;
    for (source, row, changed) in [
        ("29/in_an_argument", 0, Reason::PatternFields),
        ("29/with_a_field", 3, Reason::PatternFields),
        ("29/in_an_argument", 0, Reason::MatchArgument),
        ("29/in_an_argument", 0, Reason::MatchWithReference),
        ("29/in_an_argument", 0, Reason::IfArgument),
        ("29/in_an_argument", 2, Reason::MatchArgument),
        ("29/in_an_argument", 2, Reason::SecondReference),
        ("29/two_places", 1, Reason::IfArgument),
        ("30/which_calls", 4, Reason::MatchArgument),
        ("30/which_calls", 5, Reason::IfWithReference),
        ("29/after_the_block", 2, Reason::SecondReference),
    ] {
        with_compiler(source, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
            let refusal = records[row].written.as_mut().err().unwrap();
            assert_ne!(refusal.reason, changed);
            refusal.reason = changed;
            // The inventory and sentence now agree with the new
            // category, but the source of that body cannot justify it.
            let p = page::render(&file, &records);
            assert!(publish(&file, &records, p).is_err(), "{source} {changed:?}");
        });
    }
}

#[test]
fn a_reference_stroke_can_be_wrong_even_with_no_question_on_it() {
    for (source, kind, ways, usable) in [
        ("29/flip", "connector", "3", true),
        ("29/ticket_back", "rail", "2", false),
    ] {
        with_compiler(source, |tcx| {
            let mut file = File::select(tcx, None).unwrap();
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            publish(&file, &records, page::render(&file, &records)).unwrap();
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
                        && e.attribute("data-rv-state") == Some(if usable { full } else { lost })
                })
                .last()
                .unwrap();
            // Start the dashes at the literal on the last leg, or keep
            // the double line after the move on the middle leg. These
            // are legal SVG strokes. Every answer at a break survives.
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
            let err = publish(&file, &records, p).unwrap_err();
            assert!(
                format!("{err:#}").contains("wrong data-rv-state"),
                "{err:#}"
            );
        });
    }
}

#[test]
fn the_order_on_a_replacing_dot_is_checked_even_when_every_link_is_present() {
    with_compiler("29/a_column_for_the_result", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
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
            assert!(publish(&file, &records, p).is_err());
        }
    });
}

#[test]
fn an_empty_name_on_entry_needs_an_inner_write_to_explain_a_separate_column() {
    with_compiler("29/starts_empty", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(&file, &records, draft()).unwrap();
        for (a, b) in [
            ("can have a value here", "can still have a value here"),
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
            assert!(publish(&file, &records, p).is_err());
        }
    });
}

#[test]
fn equal_values_on_one_row_cannot_pay_for_each_others_transfers() {
    with_compiler("30/one_row_arguments", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(&file, &records, p).unwrap();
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
                    publish(&file, &records, p).is_err(),
                    "{row} change {change}"
                );
            }
        }
    });
}

#[test]
fn a_temporary_dropped_twice_on_paper_needs_two_different_ways() {
    with_compiler("32/two_endings", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(&file, &records, p).unwrap();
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
            assert!(publish(&file, &records, p).is_err(), "change {change}");
        }
    })
}

#[test]
fn the_mention_cannot_disappear_or_become_a_read_on_either_way() {
    with_compiler("33/already_gone", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(&file, &records, p).unwrap();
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
                assert!(publish(&file, &records, page).is_err());
            }
        }
    })
}

#[test]
fn a_first_dot_and_a_join_fix_the_leg_even_without_an_upper_ring() {
    with_compiler("34/join_twice", |tcx| {
        let mut file = File::select(tcx, None).unwrap();
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let p = draft();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(&file, &records, p).unwrap();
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
            assert!(publish(&file, &records, page).is_err(), "change {change}");
        }
    })
}
