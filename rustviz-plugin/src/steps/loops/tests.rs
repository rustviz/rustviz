//! All changes are made to a local copy of our proposal, compiler
//! body or delivered panels. Exercise the same gates as publication.
use super::*;
use crate::steps::{audit, compiler_test::with_compiler, evidence, page, read, Code, Trace};
use roxmltree::Document;

#[test]
fn a_true_answer_does_not_excuse_a_missing_reason() {
    with_compiler("69/while_examples", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Checked);
        for (name, edit) in [
            ("empty_body", "repeat"),
            ("replace_then_take", "age"),
            ("take_then_replace", "later"),
            ("replace_once", "supplier"),
            ("replace_twice", "rank"),
            ("replace_then_take", "drop"),
            ("replace_once", "edge"),
            ("empty_body", "copy"),
        ] {
            let r = records.iter().find(|r| r.name == name).unwrap();
            let Ok(Code::Loop(p)) = &r.lowered else {
                panic!("{name}")
            };
            let f = r.written.as_ref().ok().unwrap();
            let syntax = f.iteration.as_ref().unwrap();
            let mut h = source::evaluate(&file, f, syntax).unwrap();
            let check = |v: &History| compiler::check(tcx, &file, r.def, f, syntax, v, p);
            check(&h).unwrap();
            match edit {
                "repeat" => {
                    assert_eq!(h.questions[1].cases[0].slots[1].take, Some(false));
                    assert_eq!(h.questions[1].failures.len(), 1);
                    h.questions[1].failures.clear();
                }
                "age" => {
                    let Holding::Lost(loss) = &mut h.questions[1].cases[1].visit.value else {
                        panic!()
                    };
                    loss.age = Age::Here;
                }
                "later" => {
                    let q = &mut h.questions[3];
                    let mut reason = q.failures.pop_first().unwrap();
                    assert!(reason.route.contains(&Leg::Back));
                    reason.route.clear();
                    q.failures.insert(reason);
                }
                "supplier" | "drop" => {
                    let arrival = if edit == "drop" {
                        Arrival::Entry
                    } else {
                        Arrival::Again
                    };
                    let v = h
                        .ports
                        .iter_mut()
                        .find(|v| v.here.at == Point::Body(0) && v.here.arrival == arrival)
                        .unwrap();
                    let Step::Store { drop, .. } = &mut v.outgoing[0].step else {
                        panic!()
                    };
                    if edit == "drop" {
                        assert!(drop.take().is_some());
                    } else {
                        drop.as_mut().unwrap().age = Age::Here;
                    }
                }
                "edge" => {
                    h.ports
                        .iter_mut()
                        .find(|v| v.here.at == Point::Test && v.here.arrival == Arrival::Again)
                        .unwrap()
                        .outgoing
                        .pop();
                }
                "rank" => h.ports.last_mut().unwrap().rank = 0,
                "copy" => h.questions[0].cases[0].slots[0].take = Some(true),
                _ => unreachable!(),
            }
            assert!(check(&h).is_err(), "accepted {edit}");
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
                "Moving s here would break take(s) on L7.",
                "You can move s here.",
            ),
            (
                "The old String is dropped here only in the first iteration.",
                "The new String is dropped here.",
            ),
            (
                "After that, s has already moved on L7.",
                "After that, s still holds a String.",
            ),
            ("only if the loop has zero iterations", "at every exit"),
            ("You can assign to s here.", "You can't assign to s here."),
            ("move it or assign to it here.", "assign to it here."),
            (r#"data-rv-drop="may""#, r#"data-rv-drop="true""#),
            (r#"opacity="0.42""#, r#"opacity="0""#),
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
        for kind in ["leave", "back", "line", "between"] {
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
            let part = by_kind(s, "arrow", "returned by make");
            let broken =
                s[part.clone()].replacen(r#"stroke-width="11""#, r#"stroke-width="40""#, 1);
            s.replace_range(part, &broken);
        });
        bad("move points at assignment", &|s| {
            let part = by_kind(s, "line", "break take(s) on L7");
            let broken = s[part.clone()].replace("[7,", "[6,");
            s.replace_range(part, &broken);
        });
        bad("selection changes permission", &|s| {
            let part = by_kind(s, "line", "next iteration");
            s.insert_str(part.start + 2, r#" data-rv-ways="1""#);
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
        let e = r.iteration.as_mut().unwrap();
        let values = e.values.as_mut().unwrap();
        let proof = e.proof.as_mut().unwrap().as_mut().unwrap();
        // Both copies lose the justification of a negative answer.
        // Recheck with the original ink, including its correct hover.
        for h in [values, &mut proof.observed] {
            assert_eq!(h.questions[1].failures.len(), 1);
            h.questions[1].failures.clear();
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
        r.iteration.as_mut().unwrap().proof = None;
        let page = page::render(&file, &records);
        assert!(audit::publish(tcx, &file, &records, page).is_err());
    });
}
