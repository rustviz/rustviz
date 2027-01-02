//! Change only local copies. Keep the other side of every comparison.
use crate::steps::{
    audit,
    compiler_test::with_compiler,
    evidence,
    history::{Action, State},
    page, read, replay, values, Trace,
};
use roxmltree::Document;

mod continuing;
mod leaving;
mod plain;
mod positions;
mod tested;
mod words;

#[test]
fn a_true_answer_does_not_excuse_a_missing_reason() {
    with_compiler("69/while_examples", |tcx, mut file| {
        let records = read(tcx, &mut file);
        for (name, visit, edit) in [
            ("empty_body", 1, "repeat"),
            ("replace_then_take", 3, "age"),
            ("take_then_replace", 1, "later"),
            ("replace_once", 3, "supplier"),
            ("replace_twice", 3, "rank"),
            ("replace_then_take", 1, "drop"),
            ("replace_once", 1, "edge"),
            ("empty_body", 0, "copy"),
            ("take_then_replace", 3, "first"),
            ("replace_then_take", 3, "assignment"),
            ("replace_then_take", 4, "move"),
        ] {
            let r = records.iter().find(|r| r.name == name).unwrap();
            let f = r.written.as_ref().ok().unwrap();
            let p = r.lowered.as_ref().ok().unwrap();
            let mut histories = values::evaluate(f).unwrap();
            let check = |h: &crate::steps::paths::Paths<crate::steps::history::History>| {
                replay::check(tcx, &file, r.def, f, h, p)
            };
            check(&histories).unwrap();
            let h = histories.values_mut().nth(visit).unwrap();
            let piece = h.piece.as_mut().unwrap();
            let b = &mut piece.cuts[0];
            match edit {
                "repeat" => {
                    assert_eq!(b.gap.slots[1].take, Some(false));
                    assert_eq!(b.failures.remove(&1).unwrap().len(), 1);
                }
                "age" => {
                    assert!(piece.back);
                    piece.back = false;
                }
                "later" => piece.cuts[2].failures.get_mut(&1).unwrap()[0].route.clear(),
                "supplier" => {
                    assert_ne!(b.gap.slots[1].state, State::Full(1));
                    b.gap.slots[1].state = State::Full(1);
                }
                "rank" => piece.cuts.swap(1, 2),
                "drop" => {
                    let wrong = h
                        .events
                        .iter_mut()
                        .find_map(|e| match &mut e.action {
                            Action::Drop { value, .. } => Some(value),
                            _ => None,
                        })
                        .unwrap();
                    *wrong = 0;
                }
                "edge" => assert!(piece.to.take().is_some()),
                "copy" => b.gap.slots[0].take = Some(true),
                "first" => piece.first -= 1,
                "assignment" => h.gaps[0].slots[1].assign = false,
                "move" => h.gaps[0].slots[1].take = Some(true),
                _ => unreachable!(),
            }
            assert!(check(&histories).is_err(), "accepted {edit}");
        }
    });
}

#[test]
fn a_verified_page_needs_its_ink_and_its_links() {
    with_compiler("69/while_examples", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert_eq!(good.inventory.iter().filter(|e| e.drawn).count(), 7);
        audit::publish(tcx, &file, &records, good).unwrap();
        let bad = |name: &str, change: &dyn Fn(&mut String)| {
            let mut page = draft();
            let old = page.timeline_panel.clone();
            change(&mut page.timeline_panel);
            assert_ne!(page.timeline_panel, old, "absent target {name}");
            Document::parse(&page.timeline_panel).unwrap();
            let why =
                audit::publish(tcx, &file, &records, page).expect_err(&format!("published {name}"));
            assert!(
                !format!("{why:#}").contains("timeline group sizes"),
                "only the byte count caught {name}"
            );
        };
        for (was, now) in [
            ("in an earlier iteration", "on this iteration"),
            ("the next iteration", "the same iteration"),
            ("may have moved on L7", "moved on L7"),
            (
                "because take(s) on L7 needs it.",
                "because make on L6 needs it.",
            ),
            (
                "The old String is dropped here only in the first iteration.",
                "The new String is dropped here.",
            ),
            ("only after zero iterations", "at every exit"),
            (
                "until you assign it a new value",
                "until the next iteration",
            ),
            ("s owns a String.", "s no longer owns a String."),
            (
                "the next iteration would move it again.",
                "the next iteration would assign it a new value.",
            ),
            (r#"data-rv-next="18""#, r#"data-rv-next="1e""#),
            (r#"data-rv-ways="14""#, r#"data-rv-ways="10""#),
            (r#"data-rv-drop-ways="2""#, r#"data-rv-drop-ways="8""#),
            (r#"data-rv-drop="may""#, r#"data-rv-drop="true""#),
            (r#"opacity="0.32""#, r#"opacity="0""#),
        ] {
            bad(was, &|s| *s = s.replace(was, now));
        }
        let by_kind = |s: &str, kind: &str, label: &str| {
            let doc = Document::parse(s).unwrap();
            doc.descendants()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some(kind)
                        && m.attribute("data-tooltip-text")
                            .is_some_and(|t| t.contains(label))
                })
                .unwrap()
                .range()
        };
        for kind in ["leave", "back", "line", "connector"] {
            bad(kind, &|s| s.replace_range(by_kind(s, kind, ""), ""));
        }
        bad("flipped arrowhead", &|s| {
            let part = by_kind(s, "back", "");
            let panel = Document::parse(s).unwrap();
            let mark = panel.descendants().find(|x| x.range() == part).unwrap();
            let head = mark.children().nth(2).unwrap();
            let points = head.attribute("points").unwrap();
            let [p, q, r] = points.split(' ').collect::<Vec<_>>().try_into().unwrap();
            let (x, y) = q.split_once(',').unwrap();
            let flipped = format!("{p} {},{y} {r}", x.parse::<usize>().unwrap() - 18);
            let broken = s[part.clone()].replace(points, &flipped);
            s.replace_range(part, &broken);
        });
        bad("missing paint despite a working target", &|s| {
            let part = by_kind(s, "leave", "");
            // Keep the byte count unchanged. The hit target still
            // works but there is no longer a visible route.
            let broken = s[part.clone()].replacen(r#"stroke-width="2""#, r#"stroke-width="0""#, 1);
            s.replace_range(part, &broken);
        });
        bad("changed arrow hit", &|s| {
            let part = by_kind(s, "arrow", "make moves a String");
            let broken =
                s[part.clone()].replacen(r#"stroke-width="11""#, r#"stroke-width="40""#, 1);
            s.replace_range(part, &broken);
        });
        bad("move points at assignment", &|s| {
            let part = by_kind(s, "line", "take(s) on L7 needs it");
            // Keep the gap identity [7,1] and the wire length. Only
            // the code range of the call is wrong.
            let broken = s[part.clone()].replace("[7,8,12]", "[6,8,12]");
            s.replace_range(part, &broken);
        });
        bad("selection changes permission", &|s| {
            let part = by_kind(s, "line", "next iteration");
            let broken = s[part.clone()].replace(r#"data-rv-ways="a""#, r#"data-rv-ways="2""#);
            s.replace_range(part, &broken);
        });
        bad("remove a backwards link", &|s| {
            let part = by_kind(s, "line", "would move it again in the next iteration");
            let broken = s[part.clone()].replace("[1,2,3,4,5]", "[1,2,3,4,4]");
            s.replace_range(part, &broken);
        });
    });
}

#[test]
fn the_same_wrong_answer_in_both_histories_still_fails() {
    with_compiler("69/while_examples", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = records;
        let mut records = read(tcx, &mut file);
        let page = page::render(&file, &original);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "empty_body").unwrap();
        let values = r.values.as_mut().unwrap().as_mut().unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        // Both copies lose the justification of a negative answer.
        // Recheck with the original ink, including its correct hover.
        let seen = proof.values_mut().nth(1).unwrap();
        for h in [values.values_mut().nth(1).unwrap(), &mut seen.observed] {
            let cut = &mut h.piece.as_mut().unwrap().cuts[0];
            assert_eq!(cut.failures.remove(&1).unwrap().len(), 1);
        }
        let failure = audit::publish(tcx, &file, &records, page).err().unwrap();
        assert!(
            format!("{failure:#}").contains("checking the loop in empty_body"),
            "{failure:#}"
        );
    });
}

#[test]
fn a_missing_loop_is_not_a_valid_omission_notice() {
    with_compiler("69/while_examples", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "empty_body").unwrap();
        r.proof = None;
        let page = page::render(&file, &records);
        assert!(audit::publish(tcx, &file, &records, page).is_err());
    });
}

#[test]
fn the_test_and_the_body_have_different_roles() {
    use crate::steps::roles::Role;
    with_compiler("69/while_examples", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "empty_body").unwrap();
        let p = r
            .positions
            .edges
            .values_mut()
            .find(|v| v.role == Role::Condition)
            .unwrap();
        p.role = Role::Then;
        let page = page::render(&file, &records);
        let failure = audit::publish(tcx, &file, &records, page).unwrap_err();
        assert!(format!("{failure:#}").contains("wrong expression role"));
    });
}

#[test]
fn address_combinations_can_exceed_the_page_limit() {
    use crate::steps::Decision;
    with_compiler("86/many_addresses", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let index = records
            .iter()
            .position(|r| r.name == "remember_addresses")
            .unwrap();
        let r = &records[index];
        assert!(
            replay::exceeds_visits(
                tcx,
                &file,
                r.def,
                r.written.as_ref().ok().unwrap(),
                r.lowered.as_ref().ok().unwrap()
            ),
            "compiler stopped before reaching limit"
        );
        assert!(matches!(
            records[index].decision,
            Decision::TooLarge {
                dimension: "loop",
                measured: 65,
                limit: 64
            }
        ));
        let page = page::render(&file, &records);
        assert!(
            page.notes.iter().any(|n| {
                n=="Not drawn, because its loop has too many different cases: `remember_addresses`."
            }),
            "{:?}",
            page.notes
        );
        audit::publish(tcx, &file, &records, page).unwrap();
        if let Decision::TooLarge { measured, .. } = &mut records[index].decision {
            *measured -= 1;
        }
        let page = page::render(&file, &records);
        assert!(audit::publish(tcx, &file, &records, page).is_err());
    });
}

#[test]
fn statements_and_tests_around_the_loop() {
    with_compiler("69/other_loops", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn a_borrow_across_the_test_needs_the_right_use() {
    with_compiler("86/borrow_in_while", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|entry| entry.drawn));
        audit::publish(tcx, &file, &records, good).unwrap();
        // Change both the visible sentence and its structured copy.
        // A replacement of the same length also evades size checking.
        for (was, now) in [
            (
                "r may be used on L8 in the next iteration",
                "r may be used on L9 in the next iteration",
            ),
            ("so b stays borrowed here.", "so a stays borrowed here."),
            ("so b may stay borrowed here.", "so b stays borrowed here."),
            (
                "r may be used on L18 after the loop",
                "r may be used on L18 in the next iteration",
            ),
            (
                "Immutable borrows of d from different iterations end together here.",
                "This immutable borrow of d ends here.",
            ),
            (
                "r is an immutable reference to a or b.",
                "r is an immutable reference to b.",
            ),
            (
                "[[8,8,12]],[[8,13,14]],[[9,13,14]]",
                "[[8,8,12]],[[8,13,14]],[[8,13,14]]",
            ),
            ("[[6,12,13]],[[8,8,12]]", "[[6,12,13]],[[9,8,12]]"),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(was), "{was}");
            p.timeline_panel = p.timeline_panel.replace(was, now);
            Document::parse(&p.timeline_panel).unwrap();
            let why = audit::publish(tcx, &file, &records, p).expect_err(was);
            assert!(
                !format!("{why:#}").contains("timeline group sizes"),
                "size alone rejected {was}"
            );
        }
    });
}

#[test]
fn two_identical_readers_cannot_discharge_a_missing_borrow() {
    with_compiler("86/borrow_in_while", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = records;
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &original);
        let r = records
            .iter_mut()
            .find(|r| r.name == "read_in_the_next_iteration")
            .unwrap();
        let h = r
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .nth(1)
            .unwrap();
        let proof = r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .nth(1)
            .unwrap();
        for word in [h, &mut proof.observed] {
            assert_eq!(word.shared.suspended.len(), 1);
            let d = word.shared.suspended.values_mut().next().unwrap();
            assert_eq!(d[0].uses[0].first, 8);
            d[0].uses.clear();
        }
        let failure = audit::publish(tcx, &file, &records, page).unwrap_err();
        assert!(
            format!("{failure:#}").contains("checking the loop in read_in_the_next_iteration"),
            "{failure:#}"
        );
    });
}

#[test]
fn a_lifetime_can_outlast_the_last_copy_of_an_address() {
    with_compiler("86/borrow_kept_by_a_copy", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|entry| entry.drawn));
        let doc = Document::parse(&page.timeline_panel).unwrap();
        let repeated = "Immutable borrows of y from different iterations end together here.";
        let possible = "Immutable borrows of y from different iterations can end together here.";
        let line = |k: &str, row: &str, what: &str| {
            doc.descendants()
                .filter(|e| {
                    e.attribute("data-rv-kind") == Some(k)
                        && e.attribute("data-rv-line") == Some(row)
                        && e.attribute("data-tooltip-text")
                            .is_some_and(|s| s.ends_with(what))
                })
                .count()
        };
        assert_eq!(
            (line("dot", "10", repeated), line("arrow", "10", repeated)),
            (1, 0)
        );
        assert_eq!(
            (line("dot", "10", possible), line("arrow", "10", possible)),
            (1, 0)
        );
        assert_eq!(
            (line("dot", "21", repeated), line("arrow", "21", repeated)),
            (1, 0)
        );
        assert_eq!(
            (line("dot", "21", possible), line("arrow", "21", possible)),
            (1, 0)
        );
        // The final example reaches the exit with p either still
        // pointing to x or actually pointing to y. Only the latter
        // owes an arrow from p, while both can owe the joint end.
        assert_eq!(line("arrow", "47", repeated), 1);
        assert_eq!(line("arrow", "47", possible), 0);
        assert_eq!(line("dot", "47", repeated), 2);
        assert_eq!(line("dot", "47", possible), 1);
        let mut false_certainty = page::render(&file, &records);
        false_certainty.timeline_panel = false_certainty.timeline_panel.replace(possible, repeated);
        audit::publish(tcx, &file, &records, false_certainty).expect_err("only some visits");
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn reaching_the_test_does_not_put_the_use_in_the_body() {
    with_compiler("86/where_the_use_is", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|entry| entry.drawn));
        assert!(!good
            .timeline_panel
            .contains("move it here. You can’t move it here"));
        audit::publish(tcx, &file, &records, good).unwrap();
        for (was, now) in [
            (
                "take(s) on L8 needs it after the loop",
                "take(s) on L8 needs it in the next iteration",
            ),
            (
                "L24 needs book after the loop",
                "L24 needs book at the next test",
            ),
            ("L30 needs book after the loop", "L30 needs book"),
            (
                "L36 needs book after the loop",
                "L36 needs book in the next iteration",
            ),
            ("L42 needs r after the loop", "L42 needs r at the next test"),
            (
                "L58 needs m after the loop",
                "L58 needs m in the next iteration",
            ),
            (
                "L62 would move it again at the next test",
                "L62 would move it again after the loop",
            ),
            (
                "L69 would move it again in the next iteration",
                "L69 would move it again after the loop",
            ),
            (
                "move it here. L48 needs m",
                "move it here. You can’t move it here, because L48 needs m",
            ),
        ] {
            let mut p = draft();
            assert!(p.timeline_panel.contains(was), "{was}");
            p.timeline_panel = p.timeline_panel.replace(was, now);
            audit::publish(tcx, &file, &records, p).expect_err(was);
        }
    });
}
