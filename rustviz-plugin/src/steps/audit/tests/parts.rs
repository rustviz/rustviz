//! The picture may trust neither an omitted sibling nor a permission
//! that happens to agree in the two accounts.
use super::*;

fn both(r: &mut Record, change: impl Fn(&mut History)) {
    let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
    let b = &mut r
        .proof
        .as_mut()
        .unwrap()
        .as_mut()
        .unwrap()
        .single_mut()
        .observed;
    change(a);
    change(b);
    assert_eq!(a, b);
}

fn facts(tcx: rustc_middle::ty::TyCtxt<'_>, file: &File, r: &Record) -> Result<()> {
    let proof = r.proof.as_ref().unwrap().as_ref().unwrap();
    let f = r.written.as_ref().ok().unwrap();
    Facts::check(tcx, r.def, file, f, proof).map(drop)
}

#[test]
fn even_two_agreeing_readers_must_identify_the_pattern_receiver() {
    with_compiler("110/catalogue", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let i = records.iter().position(|r| r.name == "keep").unwrap();
        for change in [
            (|h: &mut History| {
                let history::Action::Borrow { source, .. } = &mut h.events[1].action else {
                    panic!()
                };
                source.receiver = None;
            }) as fn(&mut History),
            |h| {
                let history::Action::Borrow {
                    field: Some(second),
                    ..
                } = &h.events[3].action
                else {
                    panic!()
                };
                let destination = second.token;
                let history::Action::Borrow {
                    source,
                    field: Some(first),
                    ..
                } = &mut h.events[1].action
                else {
                    panic!()
                };
                first.token = destination;
                source.receiver = Some(destination);
            },
        ] {
            let first = records[i].written.as_ref().ok().unwrap().bindings[2].token;
            both(&mut records[i], change);
            assert!(listing::inspect(tcx, &file, &records).is_err());
            both(&mut records[i], |h| {
                let history::Action::Borrow {
                    source,
                    field: Some(selection),
                    ..
                } = &mut h.events[1].action
                else {
                    panic!()
                };
                selection.token = first;
                source.receiver = Some(first);
            });
            listing::inspect(tcx, &file, &records).unwrap();
        }
    });
}

#[test]
fn a_pattern_frame_is_neither_the_inner_block_nor_the_subject() {
    with_compiler("111/arms", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let i = records.iter().position(|r| r.name == "open").unwrap();
        facts(tcx, &file, &records[i]).unwrap();
        both(&mut records[i], |h| h.closes.swap(0, 1));
        assert!(facts(tcx, &file, &records[i]).is_err());
        both(&mut records[i], |h| h.closes.swap(0, 1));
        both(&mut records[i], |h| {
            let history::Action::Read { source, .. } = &mut h.events[1].action else {
                panic!()
            };
            let day = source.token;
            source.arrival = Some(day);
            h.events[1].row = day.first;
            h.events[2].row = day.first;
            let history::Action::Write { rhs, .. } = &mut h.events[2].action else {
                panic!()
            };
            *rhs = day;
        });
        assert!(listing::inspect(tcx, &file, &records).is_err());
    });
}

#[test]
fn record_answers_from_operations_and_definitions_alone() {
    for lesson in [
        "110/catalogue",
        "113/envelopes",
        "113/tariff",
        "113/postcards",
        "71/mail",
        "71/destinations",
        "71/birthday",
        "71/limits",
        "71/versions",
        "72/contacts",
        "72/field_calls",
        "72/side_by_side",
        "73/account",
        "73/field_routes",
        "73/inspecting",
        "73/handing_on",
        "73/queues",
        "73/receiving",
        "73/remaining",
        "73/routes",
        "73/scores",
        "73/subjects",
        "positions/parcel",
        "positions/corners",
        "positions/numbers_owed",
        "positions/labels_by_number",
        "positions/number_limits",
        "74/atlas",
        "74/outside_path",
        "74/district",
        "74/labels",
        "74/post",
        "74/prefix",
        "74/refill",
        "61/letters",
        "61/people",
        "61/records",
        "61/operands",
        "61/evaluating",
        "60/field_limits",
        "60/field_inputs",
    ] {
        with_compiler(lesson, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            listing::inspect(tcx, &file, &records).unwrap();
            for r in &records {
                if let Decision::Inside = r.decision {
                    facts(tcx, &file, r).unwrap_or_else(|e| panic!("{}: {e:#}", r.name))
                }
            }
        });
    }
}

#[test]
fn two_identical_dash_patterns_need_different_answers() {
    with_compiler("61/letters", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "letters").unwrap();
        facts(tcx, &file, r).unwrap();
        let edits: [fn(&mut history::Answer) -> &mut bool; 6] = [
            |a| &mut a.assign,
            |a| &mut a.fields[1].assign,
            |a| a.fields[0].take.as_mut().unwrap(),
            |a| &mut a.fields[0].read,
            |a| &mut a.fields[1].read,
            |a| &mut a.fields[0].exclusive,
        ];
        for (row, free) in [(11, false), (12, true)] {
            let h = r
                .values
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .single()
                .unwrap();
            let a = &h.gaps.iter().find(|g| g.first == row).unwrap().slots[0];
            assert!(!a.read && !a.exclusive && a.fields[0].read && !a.fields[1].read);
            assert!(a.fields[1].assign);
            assert_eq!(a.fields[0].take, Some(free));
            assert_eq!(a.assign, free);
            for edit in edits {
                let flip = |h: &mut History| {
                    let a = &mut h.gaps.iter_mut().find(|g| g.first == row).unwrap().slots[0];
                    let bit = edit(a);
                    *bit = !*bit;
                };
                both(r, flip);
                let err = facts(tcx, &file, r).unwrap_err();
                assert!(
                    format!("{err:#}").contains("wrong permissions at break"),
                    "{err:#}"
                );
                both(r, flip);
            }
        }
        for change in [
            (|h: &mut History| h.parts.remaining.values_mut().next().unwrap()[0].index ^= 1)
                as fn(&mut History),
            |h| h.parts.drops.values_mut().next().unwrap()[0].index ^= 1,
            |h| h.parts.exit.get_mut(&0).unwrap().swap(0, 1),
        ] {
            both(r, change);
            let err = facts(tcx, &file, r).unwrap_err();
            assert!(format!("{err:#}").contains("wrong remainder"), "{err:#}");
            both(r, change);
        }
        both(r, |h| {
            h.shared.loans.values_mut().next().unwrap().field = Some(1);
        });
        let err = facts(tcx, &file, r).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong loan ancestry"),
            "{err:#}"
        );
    });
}

#[test]
fn the_bracket_and_the_survivors_each_have_a_witness() {
    with_compiler("61/letters", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        publish(tcx, &file, &records, render()).unwrap();
        for (before, after) in [
            (r#"data-rv-family="v"#, r#"data-rv-family="w"#),
            (r#"v -5 H "#, r#"v -5 H 1"#),
            (r#"opacity="0.07""#, r#"opacity="0""#),
            (r#"pointer-events="none" x="#, r#"pointer-events="all" x="#),
            (">p.name</text>", ">p.note</text>"),
            ("p.name stays in p.", "p.note stays in p."),
            ("You can still read p.name.", "You can still move p.name."),
            ("You can assign to p.note.", "You can give p a new value."),
            ("You can also move p.name.", "You can also move p.note."),
            ("All its fields have moved.", "It has no fields."),
        ] {
            let mut p = render();
            assert!(p.timeline_panel.contains(before), "{before}");
            // Change both the visible wording and the structured item.
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "accepted {after}"
            );
        }
    });
}

#[test]
fn equal_accounts_cannot_reverse_the_glue_or_swap_field_answers() {
    with_compiler("61/records", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "label").unwrap();
        both(r, |h| h.parts.drops.values_mut().next().unwrap().reverse());
        let bad = facts(tcx, &file, r).unwrap_err();
        assert!(format!("{bad:#}").contains("wrong remainder"), "{bad:#}");
    });
    with_compiler("61/evaluating", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "waiting").unwrap();
        both(r, |h| {
            let a = &mut h.gaps.iter_mut().find(|g| g.first == 14).unwrap().slots[0];
            a.fields.swap(0, 1);
        });
        let bad = facts(tcx, &file, r).unwrap_err();
        assert!(format!("{bad:#}").contains("wrong permissions"), "{bad:#}");
    });
}

#[test]
fn a_print_of_a_pointer_must_keep_the_original_field_loan() {
    with_compiler("61/evaluating", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for r in records
            .iter_mut()
            .filter(|r| matches!(r.name.as_str(), "pointer" | "both_paths" | "through_copy"))
        {
            facts(tcx, &file, r).unwrap();
            both(r, |h| {
                let a = h
                    .shared
                    .arguments
                    .values_mut()
                    .find(|a| a.issues.len() == 2)
                    .unwrap();
                let i = a.issues.pop().unwrap();
                assert_eq!(h.shared.loans[&i].field, Some(0));
            });
            let bad = facts(tcx, &file, r).unwrap_err();
            assert!(
                format!("{bad:#}").contains("wrong held operands"),
                "{bad:#}"
            );
        }
    });
}

#[test]
fn exchanging_the_two_sides_of_the_same_field_is_visible_in_the_typed_source() {
    with_compiler("71/destinations", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let r = records.iter_mut().find(|r| r.name == "single").unwrap();
        // p.right = p.right. Same name, definition, type and line,
        // even the same column. Only the operand positions change.
        both(r, |h| {
            let (a, b) = h.events.split_at_mut(4);
            let history::Action::Read {
                source,
                field: Some(given),
                ..
            } = &mut a[3].action
            else {
                panic!()
            };
            let history::Action::WriteField {
                target,
                field: taken,
                ..
            } = &mut b[0].action
            else {
                panic!()
            };
            assert_eq!(given.definition, taken.definition);
            assert_ne!(given.token, taken.token);
            std::mem::swap(given, taken);
            std::mem::swap(source, target);
        });
        let err = listing::inspect(tcx, &file, &records).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong source use of field"),
            "{err:#}"
        );
    })
}

#[test]
fn the_implicit_read_and_the_store_are_one_written_selector() {
    with_compiler("71/birthday", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "add").unwrap();
        both(r, |h| {
            let mut fields = h.events.iter_mut().filter_map(|e| match &mut e.action {
                history::Action::Read { field: Some(f), .. } if e.row == 37 => Some(f),
                _ => None,
            });
            // Replace the implicit read's site by that of the
            // explicit age operand. Leave the write at its own site.
            let rhs = fields.next().unwrap().token;
            let lhs = fields.next().unwrap();
            assert_ne!(rhs, lhs.token);
            lhs.token = rhs;
        });
        let err = listing::inspect(tcx, &file, &records).unwrap_err();
        assert!(format!("{err:#}").contains("split field update"), "{err:#}");
    })
}

#[test]
fn field_names_belong_to_their_own_end_of_the_shaft() {
    with_compiler("71/destinations", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let original = draft().timeline_panel;
        let doc = Document::parse(&original).unwrap();
        let arrow = |line| {
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("arrow")
                        && n.attribute("data-rv-line") == Some(line)
                })
                .unwrap()
        };
        let pair = arrow("9");
        let labels = pair
            .children()
            .filter(|n| n.has_tag_name("text"))
            .collect::<Vec<_>>();
        let [source, receipt] = labels[..] else {
            panic!()
        };
        let reject = |at: std::ops::Range<usize>, replacement: &str| {
            let mut page = draft();
            page.timeline_panel.replace_range(at, replacement);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, page).is_err(),
                "accepted {replacement}"
            );
        };
        reject(receipt.range(), "");
        reject(source.range(), &original[receipt.range()]);
        reject(receipt.first_child().unwrap().range(), "a.right");
        reject(
            receipt.attribute_node("text-anchor").unwrap().range_value(),
            "end",
        );
        let ink = receipt.attribute_node("style").unwrap();
        let wrong = ink.value().replace("--rv-c1", "--rv-c2");
        assert_ne!(wrong, ink.value());
        reject(ink.range_value(), &wrong);
        for label in labels {
            let x = label.attribute_node("x").unwrap();
            reject(
                x.range_value(),
                &(x.value().parse::<usize>().unwrap() + 1).to_string(),
            );
        }
        let combined = arrow("14").last_element_child().unwrap();
        assert_eq!(combined.text(), Some("p.right to p.left"));
        reject(combined.first_child().unwrap().range(), "p.left to p.right");
    })
}

#[test]
fn two_receipts_on_one_row_are_not_interchangeable_triangles() {
    with_compiler("71/mail", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let original = draft().timeline_panel;
        let doc = Document::parse(&original).unwrap();
        for name in ["p", "p.name"] {
            let mut page = draft();
            let dot = doc
                .descendants()
                .find(|g| {
                    g.attribute("data-rv-kind") == Some("dot")
                        && g.attribute("data-rv-line") == Some("80")
                        && g.attribute("data-rv-label") == Some(name)
                })
                .unwrap();
            let notch = dot.last_element_child().unwrap();
            assert!(notch.has_tag_name("polygon"));
            let mut without = original[dot.range()].to_owned();
            first(&mut without, &original[notch.range()], "");
            first(&mut without, r#" data-rv-drop="true""#, "");
            page.timeline_panel.replace_range(dot.range(), &without);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, page).is_err(),
                "lost drop at {name}"
            );
        }
        for (before, after) in [
            (
                "The String that user.email owned is dropped here.",
                "The String that user.name owned is dropped here.",
            ),
            (
                "After the assignment, user has all its fields again.",
                "All fields of user are now empty.",
            ),
            (
                "After the assignment, only user.name has a value.",
                "After the assignment, only user.email has a value.",
            ),
            (
                "After the assignment, only user.email has a value.",
                "user.name stays in user.",
            ),
            (
                "The old value of p.name is dropped here. next moves into p.",
                "The old value of p.email is dropped here. next moves into p.",
            ),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(before), "{before}");
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "accepted {after}"
            );
        }
    })
}

#[test]
fn identical_routes_from_both_readers_must_still_follow_each_selection() {
    let reject = |lesson, name: &str, alter: fn(&mut History)| {
        with_compiler(lesson, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            facts(tcx, &file, r).unwrap();
            both(r, alter);
            assert!(
                facts(tcx, &file, r).is_err(),
                "accepted a false account of {name}"
            );
        })
    };
    // A missing parent may be reinstalled. Its absent children
    // cannot. After separate moves the answer at that depth flips.
    reject("74/refill", "last", |h| {
        let field = &mut h.gaps[1].slots[0].fields[1];
        assert!(!field.assign);
        field.assign = true;
    });
    reject("74/refill", "separate", |h| {
        let field = &mut h.gaps[2].slots[0].fields[1];
        assert!(field.assign);
        field.assign = false;
    });
    reject("74/refill", "other_side", |h| {
        let parts = h.parts.drops.get_mut(&12).unwrap();
        assert_eq!(parts[0].receipt, 7);
        parts[0].receipt = 0;
    });
    reject("74/post", "finish", |h| {
        h.parts.drops.get_mut(&7).unwrap().swap(0, 1);
    });
    // Same root and issue, different address.
    reject("73/inspecting", "viewed", |h| {
        assert_eq!(h.shared.targets.get_mut(&5).unwrap().path.pop(), Some(1));
    });
    // Same shape and type, different sibling. Retiring the
    // intermediate pointer did not make these interchangeable.
    reject("73/routes", "saved", |h| {
        h.shared.writable.get_mut(&10).unwrap()[0].object.path[1] = 0;
    });
    // The newer write to the right does not supply the left.
    reject("73/scores", "change", |h| {
        let c = h.shared.contents.get_mut(&15).unwrap();
        assert_eq!(c.since, 11);
        c.since = 14;
    });
    // A child can be free at the intermediate base while
    // completely unavailable at the root. Check both directions.
    reject("73/routes", "through", |h| {
        h.gaps[2].slots[0].fields[0].read = true;
    });
    reject("73/routes", "through", |h| {
        h.gaps[2].slots[1].fields[0].assign = false;
    });
    reject("73/routes", "through", |h| {
        h.gaps[2].slots[1].fields[1].demands.clear();
    });
    reject("73/queues", "Inbox::add", |h| {
        h.shared
            .at_reservation
            .get_mut(&7)
            .unwrap()
            .push(history::Demand {
                issue: 1,
                by: history::Holder::Named {
                    slot: 1,
                    receipt: 2,
                },
            });
    });
}

#[test]
fn a_pointer_field_must_keep_its_adjustment_and_its_written_end_of_the_arrow() {
    with_compiler("73/scores", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let r = records.iter_mut().find(|r| r.name == "update").unwrap();
        both(r, |h| {
            // The first line writes r.right. The second reads it.
            // Same type, same definition, same owner and spelling.
            let (a, b) = h.events.split_at_mut(4);
            let history::Action::Store {
                field: Some(target),
                ..
            } = &mut a[3].action
            else {
                panic!()
            };
            let history::Action::Load {
                field: Some(source),
                ..
            } = &mut b[0].action
            else {
                panic!()
            };
            assert_eq!(target.definition, source.definition);
            std::mem::swap(source, target);
        });
        assert!(listing::inspect(tcx, &file, &records).is_err());
    });
    with_compiler("73/routes", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "through").unwrap();
        both(r, |h| {
            let history::Action::Borrow { access, .. } = &mut h.events[4].action else {
                panic!()
            };
            assert!(access.through);
            access.through = false;
        });
        assert!(listing::inspect(tcx, &file, &records).is_err());
    });
}

#[test]
fn field_sentences_keep_all_the_surviving_subjects() {
    with_compiler("73/remaining", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut draft = page::render(&file, &records);
        first(
            &mut draft.timeline_panel,
            "*q and q.name stay borrowed",
            "q.name stays borrowed",
        );
        assert!(publish(tcx, &file, &records, draft).is_err());
    });
    with_compiler("73/subjects", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for (phrase, substitute) in [
            (
                "r, what r points to, and r.name are still borrowed",
                "r and r.name are still borrowed",
            ),
            (
                "What r points to is borrowed immutably by s",
                "r is borrowed immutably by s",
            ),
            (
                "r.name is borrowed immutably by q",
                "r.count is borrowed immutably by q",
            ),
            (
                "You can read through r, but you can’t write through it or move it here.",
                "You can read or write through r.",
            ),
        ] {
            let mut draft = page::render(&file, &records);
            first(&mut draft.timeline_panel, phrase, substitute);
            assert!(
                publish(tcx, &file, &records, draft).is_err(),
                "accepted {substitute}"
            );
        }
    });
}

#[test]
fn the_last_definition_alone_cannot_identify_a_field_path() {
    for (lesson, name) in [("74/district", "distance"), ("positions/corners", "width")] {
        with_compiler(lesson, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            listing::inspect(tcx, &file, &records).unwrap();
            for edit in 0..3 {
                let r = records.iter_mut().find(|r| r.name == name).unwrap();
                let alter = |h: &mut History| {
                    let (a, b) = h.events.split_at_mut(2);
                    let history::Action::Read {
                        field: Some(left), ..
                    } = &mut a[1].action
                    else {
                        panic!()
                    };
                    let history::Action::Read {
                        field: Some(right), ..
                    } = &mut b[0].action
                    else {
                        panic!()
                    };
                    assert_eq!(left.definition, right.definition);
                    assert_eq!(left.path.last(), right.path.last());
                    assert_ne!(left.path[0], right.path[0]);
                    match edit {
                        0 => std::mem::swap(&mut left.path, &mut right.path),
                        1 => std::mem::swap(&mut left.prefix, &mut right.prefix),
                        _ => std::mem::swap(&mut left.index, &mut right.index),
                    }
                };
                both(r, alter);
                let err = listing::inspect(tcx, &file, &records).unwrap_err();
                assert!(
                    format!("{err:#}").contains("wrong field identity"),
                    "{err:#}"
                );
                both(records.iter_mut().find(|r| r.name == name).unwrap(), alter);
            }
            listing::inspect(tcx, &file, &records).unwrap();
        })
    }
}

#[test]
fn a_whole_payment_cannot_lend_certainty_to_one_part() {
    with_compiler("100/parts_by_arm", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (before, after) in [
            (
                "Either row.left or row.right is dropped here.",
                "row.left and row.right are dropped here.",
            ),
            ("row.left may be dropped here.", "row.left is dropped here."),
            (
                "row.left moved on L20 and may not have a new value",
                "row.left may have moved on L20",
            ),
            (
                "row.right may still be borrowed.",
                "row.right is still borrowed.",
            ),
            (
                "row.left was borrowed mutably on L47, so you can’t use p.right.",
                "row.right was borrowed mutably on L47, so you can’t use p.right.",
            ),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.matches(before).count() >= 2, "{before}");
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{after}");
        }
    });
}

#[test]
fn even_the_raw_private_ladder_cannot_omit_a_sibling() {
    with_compiler("113/tariff", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "extra").unwrap();
        facts(tcx, &file, r).unwrap();
        let proposal = r
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .nth(3)
            .unwrap();
        let proof = r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .nth(3)
            .unwrap();
        let fields = proof.tables.get_mut(&0).unwrap()[0].as_mut().unwrap();
        assert_eq!(fields.len(), 2);
        fields.pop();
        for h in [proposal, &mut proof.observed] {
            let due = h.parts.ladders.get_mut(&0).unwrap().0.get_mut(&0).unwrap();
            assert_eq!(*due, history::Payment::Fields(vec![1, 2]));
            *due = history::Payment::Fields(vec![1]);
        }
        let failure = facts(tcx, &file, r).unwrap_err();
        assert!(
            format!("{failure:#}").contains("missing or extra field in private ladder"),
            "{failure:#}"
        );
    });
}

#[test]
fn a_private_empty_case_prevents_the_ring_even_on_a_single_way() {
    with_compiler("113/tariff", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let make = || page::render(&file, &records);
        publish(tcx, &file, &records, make()).unwrap();
        for (from, to) in [
            (r#" data-rv-drop-mixed="8""#, ""),
            (r#"data-rv-drop-mixed="8""#, r#"data-rv-drop-mixed="1""#),
            (
                "ticket (Pair/1) may be dropped here",
                "ticket (Pair/1) is dropped here",
            ),
            (
                "ticket (Pair/0) and then ticket (Pair/1)",
                "ticket (Pair/1) and then ticket (Pair/0)",
            ),
            ("ticket (Single)", "ticket (Pair/0)"),
        ] {
            let mut p = make();
            assert!(p.timeline_panel.contains(from), "{from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{from}");
        }
    });
}

#[test]
fn indirect_pattern_needs_the_actual_inspection_and_the_complete_path() {
    with_compiler("131/inspect_option", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let record = records.iter_mut().find(|r| r.name == "read").unwrap();
        let proposal = record
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        let proof = record
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        for h in [proposal, &mut proof.observed] {
            assert_eq!(h.turns[0].input, history::Input::From(1));
            h.turns[0].input = history::Input::From(2);
        }
        assert!(listing::inspect(tcx, &file, &records).is_err());
    });
    with_compiler("131/reached", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let make = || page::render(&file, &records);
        publish(tcx, &file, &records, make()).unwrap();
        for (from, to) in [
            (
                "(Some) of what left pointed to on entry",
                "what left pointed to on entry",
            ),
            (
                "name of what right pointed to on entry",
                "name of what left pointed to on entry",
            ),
            ("p.left (Some)", "p.right (Some)"),
            (" is read through ", " moves through "),
        ] {
            let mut p = make();
            assert!(p.timeline_panel.contains(from), "{from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{from}");
        }
    });
}

#[test]
fn indirect_pattern_checks_pointer_uses_even_before_a_later_reborrow() {
    with_compiler("131/scrutinize", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter().position(|r| r.name == "use_in_one").unwrap();
        let d = &mut records[r]
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap()
            .loans
            .instructions;
        let [at, _] = d.switches[1];
        let local = d.named[&2];
        let uses = d.uses.get_mut(&local).unwrap();
        assert!(uses.last() > Some(&at));
        let k = uses.binary_search(&(at - 1)).unwrap();
        uses.remove(k);
        let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong uses at tag inspection"),
            "{err:#}"
        );
    });
}

#[test]
fn a_tag_can_cost_a_read_at_one_instruction_and_a_demand_at_another() {
    with_compiler("131/scrutinize", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for (name, full) in [("complete", true), ("open", false)] {
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let Ok(f) = &r.written else { panic!() };
            let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
            let future = witnesses::Continuations::collect(paths.iter().map(|p| &p.value)).unwrap();
            for p in paths.values_mut() {
                witnesses::verify(&file, f, p, &future).unwrap();
                let history::Input::From(k) = p.observed.turns[0].input else {
                    panic!()
                };
                let d = &p.loans.instructions;
                let first = d.switches[0][0];
                assert_eq!(d.points[k], first - 1);
                let date = first - usize::from(!full);
                let pair = |n: usize| (d.path[n - 1], d.path[n]);
                let [end] = &mut p.loans.ends[..] else {
                    panic!()
                };
                assert_eq!((end.after, end.before), pair(date));
                (end.after, end.before) = pair(first - usize::from(full));
                let e = witnesses::verify(&file, f, p, &future).unwrap_err();
                assert!(
                    format!("{e:#}").contains("wrong compiler edge at loan end"),
                    "{e:#}"
                );
                let end = &mut p.loans.ends[0];
                (end.after, end.before) = pair(date);
                witnesses::verify(&file, f, p, &future).unwrap();
            }
        }
    });
}

#[test]
fn every_short_caption_still_identifies_the_field_and_the_action() {
    for (example, edits) in [
        (
            "135/shorter",
            &[
                ("into name (Some).", "into name (None)."),
                ("name is read through r here.", "name moves through r here."),
                (
                    "name (Some) may be dropped here.",
                    "name (Some) is dropped here.",
                ),
                (
                    "into mail (field 1 of Pair).",
                    "into mail (field 0 of Pair).",
                ),
                ("into mail (field address of Post).", "into mail (Post)."),
                (" No fields remain in item.", ""),
            ][..],
        ),
        (
            "134/enum_data",
            &[
                (
                    "This pattern gives text a String.",
                    "This assignment gives text a String.",
                ),
                (
                    "m (Write) moves into text.",
                    "m (Write) moves into text. No fields remain in m.",
                ),
            ][..],
        ),
    ] {
        with_compiler(example, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let make = || page::render(&file, &records);
            publish(tcx, &file, &records, make()).unwrap();
            for &(from, to) in edits {
                let mut p = make();
                assert!(p.timeline_panel.contains(from), "{from}");
                p.timeline_panel = p.timeline_panel.replace(from, to);
                Document::parse(&p.timeline_panel).unwrap();
                assert!(publish(tcx, &file, &records, p).is_err(), "{from}");
            }
        });
    }
}

#[test]
fn storage_and_a_loan_through_a_subject_are_separate_obligations() {
    for change in [
        (|h: &mut History| {
            assert!(h.gaps[1].subjects.remove(&1).is_some());
        }) as fn(&mut History),
        |h| h.closes.swap(1, 2),
        |h| h.closes[1].cut += 1,
    ] {
        disputed_subject("137/by_address", "conditional", change);
    }
}

#[test]
fn the_named_place_pays_for_the_test_and_for_each_borrowing_pattern() {
    with_compiler("137/by_address", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let panel = &page::render(&file, &records).timeline_panel;
        assert!(!panel.contains("&amp;₁") && !panel.contains("temporary reference"));
        for (from, to) in [
            // Keep all the words. Change just which operation, or which
            // of the occurrences of the same place, pays for one.
            ("[[22,16,17]],[[22,21,22]]", "[[22,16,17]],[[25,12,13]]"),
            ("[[69,17,22]],[[69,10,11]]", "[[69,10,11]],[[69,17,22]]"),
            ("[[31,6,10]],[[29,26,27]]", "[[31,6,10]],[[32,8,9]]"),
            ("name is read here.", "n is read here."),
            (
                "n borrows name (Some) immutably.",
                "n borrows &amp;₁ (Some) immutably.",
            ),
            (
                "n borrows name (Some) immutably.",
                "n borrows name immutably.",
            ),
            (
                "s borrows o (Some) mutably.",
                "s borrows o (Some) immutably.",
            ),
            (
                "This mutable borrow of o ends here.",
                "This mutable borrow of s ends here.",
            ),
            (
                "t borrows x.inner (Some) mutably.",
                "t borrows x.line (Some) mutably.",
            ),
            (
                "name is borrowed immutably by n",
                "name is borrowed immutably by &amp;₁",
            ),
        ] {
            let mut p = page::render(&file, &records);
            assert!(p.timeline_panel.contains(from), "{from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{from}");
        }
    });
}

fn disputed_subject(example: &str, name: &str, change: fn(&mut History)) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == name).unwrap();
        facts(tcx, &file, r).unwrap();
        let a = r
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        let b = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap()
            .observed;
        change(a);
        change(b);
        assert_eq!(a, b);
        assert!(facts(tcx, &file, r).is_err());
    });
}

#[test]
fn a_result_must_belong_to_its_test_and_remain_until_its_own_exit() {
    use history::Action;
    for change in [
        (|h: &mut History| {
            let Action::Read { receipt, .. } = &mut h.events[3].action else {
                panic!()
            };
            *receipt = 0;
        }) as fn(&mut History),
        |h| {
            let Action::Drop { value, .. } = &mut h.events[7].action else {
                panic!()
            };
            *value = 4;
        },
        |h| h.closes[1].block = h.turns[0].fork.extent,
        |h| h.turns[0].end += 1,
    ] {
        disputed_subject("139/from_calls", "address", change);
    }
}

#[test]
fn an_undropped_result_still_pays_for_every_binding_and_its_source() {
    with_compiler("139/from_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let make = || page::render(&file, &records);
        publish(tcx, &file, &records, make()).unwrap();
        for (from, to) in [
            ("[[24,25,26]],[[24,16,17]]", "[[18,29,30]],[[24,16,17]]"),
            ("[[24,21,24]],[[24,25,26]]", "[[24,21,24]],[[18,29,30]]"),
            ("The result is read here.", "The result is dropped here."),
            ("get() (Some) moves into n.", "get() moves into n."),
            (
                "mail() (Letter/1) stays in mail().",
                "mail() (Letter/0) stays in mail().",
            ),
            ("get() is a temporary of type", "n is a temporary of type"),
            (
                "mail() (Letter/1) may be dropped here.",
                "mail() (Letter/1) is dropped here.",
            ),
            (
                r#"data-rv-drop="may" data-rv-drop-ways="1""#,
                r#"data-rv-drop="may" data-rv-drop-ways="2""#,
            ),
            (
                r#"data-rv-drop="may" data-rv-drop-ways="5""#,
                r#"data-rv-drop="may" data-rv-drop-ways="3""#,
            ),
        ] {
            let mut p = make();
            assert!(p.timeline_panel.contains(from), "{from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{from}");
        }
    });
}

#[test]
fn paying_for_the_only_child_does_not_replace_the_parent() {
    with_compiler("140/covers", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (exact, parent) in [
            ("b.book.title", "b.book"),
            ("n.left.book.title", "n.left.book"),
            ("n.left.book", "n.left"),
            ("p.item.page.name", "p.item"),
            ("n.right.book.title", "n.right"),
        ] {
            let mut p = draft();
            let text = |name: &str| {
                if exact.ends_with(".book") {
                    format!("The old value of {name} is dropped here.")
                } else {
                    format!("The String that {name} owned is dropped here.")
                }
            };
            let old = text(exact);
            let new = text(parent);
            assert!(p.timeline_panel.matches(&old).count() >= 2, "{old}");
            p.timeline_panel = p.timeline_panel.replace(&old, &new);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{new}");
        }
    });
}

#[test]
fn the_first_destructor_depends_on_the_destination() {
    use history::Portion;
    // A drop of p.item closes all its fields. At the earlier
    // replacement only p.item.first gets a new receipt.
    for change in [
        (|h: &mut History| h.parts.drops.get_mut(&6).unwrap()[0].index = 0) as fn(&mut History),
        |h| {
            h.parts.drops.get_mut(&13).unwrap()[0] = Portion {
                index: 1,
                receipt: 7,
            }
        },
        |h| {
            h.parts.drops.get_mut(&13).unwrap().push(Portion {
                index: 1,
                receipt: 7,
            })
        },
        |h| h.gaps[4].slots[0].fields[1].take = Some(true),
        |h| h.gaps[4].slots[0].fields[0].take = Some(false),
    ] {
        disputed_subject("140/packs", "reply", change);
    }
    disputed_subject("140/handles", "both", |h| {
        let case = h.parts.ladders.get_mut(&0).unwrap().0.get_mut(&0).unwrap();
        *case = history::Payment::Fields(vec![3, 4]);
    });
}

#[test]
fn the_page_names_the_enclosing_object_only_where_it_owns_the_drop() {
    for (lesson, examples) in [
        (
            "140/packs",
            [
                (
                    "because the type of p.item implements Drop.",
                    "because the type of p implements Drop.",
                ),
                ("p.item is dropped here.", "p.item.first is dropped here."),
                (
                    "The String that p.item.first owned is dropped here.",
                    "p.item is dropped here.",
                ),
            ],
        ),
        (
            "140/layers",
            [
                (
                    "The String that x.right owned is dropped here.",
                    "The String that x owned is dropped here.",
                ),
                (
                    "If x still has a value, that value is dropped first.",
                    "Its value is dropped first.",
                ),
                (
                    "q.book is dropped here.",
                    "q.book.inside.page is dropped here.",
                ),
            ],
        ),
    ] {
        with_compiler(lesson, |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let make = || page::render(&file, &records);
            publish(tcx, &file, &records, make()).unwrap();
            for (from, to) in examples {
                let mut p = make();
                assert!(p.timeline_panel.matches(from).count() >= 2, "{from}");
                p.timeline_panel = p.timeline_panel.replace(from, to);
                Document::parse(&p.timeline_panel).unwrap();
                assert!(publish(tcx, &file, &records, p).is_err(), "{to}");
            }
        })
    }
}

#[test]
fn one_child_is_distinct_at_a_move_a_loan_and_both_ends() {
    with_compiler("140/lineage", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let make = || page::render(&file, &records);
        publish(tcx, &file, &records, make()).unwrap();
        for (from, to) in [
            (
                "p.bag.book.title moves into send.",
                "p.bag.book moves into send.",
            ),
            (
                "p.bag.book.title may have moved on L15.",
                "p.bag may have moved on L15.",
            ),
            (
                "p.bag.book may have moved on L19.",
                "p.bag.book.title may have moved on L19.",
            ),
            (
                "x borrows p.bag.book.title immutably.",
                "x borrows p.bag.book immutably.",
            ),
            (
                "x borrows p.bag.book immutably.",
                "x borrows p.bag immutably.",
            ),
            (
                "x borrows p.bag.book.title mutably.",
                "x borrows p.bag.book mutably.",
            ),
            (
                "so this immutable borrow of p.bag.book.title ends here.",
                "so this immutable borrow of p.bag.book ends here.",
            ),
            (
                "so this mutable borrow of p.bag.book.title ends here.",
                "so this mutable borrow of p.bag.book ends here.",
            ),
            (
                "the immutable borrow of p.right.bag.book.title on L103 ends here.",
                "the immutable borrow of p.left.bag.book.title on L103 ends here.",
            ),
            (
                "The old value of p.right.bag.book may be dropped here.",
                "The old value of p.right.bag may be dropped here.",
            ),
        ] {
            let mut p = make();
            assert!(p.timeline_panel.matches(from).count() >= 2, "{from}");
            p.timeline_panel = p.timeline_panel.replace(from, to);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{to}");
        }
    });
}
