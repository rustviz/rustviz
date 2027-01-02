//! Deliberate errors upstream of the painter. Make the same edit
//! to both accounts and, when the history is drawable, ask the
//! actual publication gate about a page made from that account.
use super::*;
use history::{Demand, Holder, Loss, State, Through};

mod returned;
mod sentences;

fn reject(example: &str, name: &str, edit: fn(&mut History), reason: &str, sentence: Option<&str>) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == name).unwrap();
        let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        let b = &mut proof.single_mut().observed;
        edit(a);
        edit(b);
        assert_eq!(a, b);
        // A compiler witness can reject the same change earlier at
        // publication. Require the page derivation's own diagnosis.
        let err = Facts::check(tcx, r.def, &file, r.written.as_ref().ok().unwrap(), proof)
            .err()
            .expect("accepted changed history");
        if let Some(text) = sentence {
            let draft = page::render(&file, &records);
            assert!(draft.inventory.iter().any(|e| e.name == name && e.drawn));
            assert!(draft.timeline_panel.contains(text), "{text}");
            publish(tcx, &file, &records, draft).unwrap_err();
        }
        assert!(format!("{err:#}").contains(reason), "{err:#}");
    });
}

#[test]
fn extending_a_child_requires_its_whole_ancestry() {
    reject(
        "17/obstacles",
        "before",
        |h| {
            let q = h.shared.references.get_mut(&5).unwrap();
            assert_eq!((q.lost, q.ancestor), (Some(Loss::Read(7)), Some(1)));
            q.lost = None;
            q.ancestor = None;
            for g in h.gaps.iter_mut().filter(|g| g.cut > 7) {
                let a = &mut g.slots[2];
                assert_eq!(a.invalid.take(), Some(Loss::Read(7)));
                a.read = true;
                a.take = Some(true);
                a.through = Some(Through {
                    read: true,
                    write: true,
                });
            }
        },
        "first obstacle",
        Some("You can read or write through q."),
    );
}

#[test]
fn an_unused_parent_is_not_an_extra_keeper() {
    reject(
        "17/keepers",
        "finish",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 19).unwrap();
            let owed = &mut g.slots[0].demands;
            assert_eq!(owed.len(), 1);
            owed.insert(
                0,
                Demand {
                    issue: 1,
                    by: Holder::Named {
                        slot: 1,
                        receipt: 2,
                    },
                },
            );
        },
        "wrong permissions at break",
        Some("through pen and view"),
    );
}

#[test]
fn each_waiting_argument_counts_exactly_once() {
    reject(
        "19/braces",
        "local",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 31).unwrap();
            let owed = &mut g.slots[0].demands;
            assert_eq!(owed.len(), 1);
            owed.push(owed[0]);
        },
        "wrong permissions at break",
        None,
    );
}

#[test]
fn every_statement_break_counts_even_after_the_last_use() {
    reject(
        "17/obstacles",
        "before",
        |h| {
            assert_eq!(h.gaps.pop().unwrap().last, 8);
        },
        "missing or extra statement break",
        Some("q is a mutable reference"),
    );
}

#[test]
fn a_break_has_an_exact_prefix_and_an_exact_set_of_columns() {
    reject(
        "19/braces",
        "local",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 31).unwrap();
            assert_eq!(g.cut, 6);
            g.cut -= 1;
        },
        "wrong permissions at break",
        None,
    );
    reject(
        "17/obstacles",
        "before",
        |h| {
            let g = h.gaps.last_mut().unwrap();
            g.active.pop().unwrap();
            g.slots.pop().unwrap();
        },
        "wrong permissions at break",
        None,
    );
}

#[test]
fn the_supplier_and_the_final_demand_are_obligations_even_between_breaks() {
    reject(
        "17/obstacles",
        "before",
        |h| {
            h.shared.references.get_mut(&5).unwrap().origin = history::Origin::Issue(1);
        },
        "wrong reference",
        None,
    );
    reject(
        "17/obstacles",
        "before",
        |h| {
            // Installation and inspection are on one line with no gap.
            let end = h.shared.ends[0].last_mut();
            assert_eq!(end.after, 6);
            end.after = 5;
        },
        "wrong last demand",
        None,
    );
    reject(
        "17/obstacles",
        "before",
        |h| {
            *h.exit.last_mut().unwrap() = State::Empty;
        },
        "wrong exit state",
        None,
    );
}

// Insert the same error in the proposed and expected prose. Passing
// the vocabulary and the grammar is insufficient without the answer.
fn wrong_words(
    example: &str,
    function: &str,
    change: fn(&mut Contract),
    sentence: &str,
    reason: &str,
) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter().find(|r| r.name == function).unwrap();
        let f = r.written.as_ref().ok().unwrap();
        let mut member = Member::derive(tcx, &file, &Grid::new(&file), r).unwrap();
        let h = member.visits.pop().unwrap();
        let mut c = member.contracts.pop().unwrap();
        assert!(member.visits.is_empty() && member.contracts.is_empty());
        change(&mut c);
        let claim = c
            .columns
            .iter()
            .flat_map(|col| &col.intervals)
            .map(|g| &g.word.claim)
            .find(|claim| claim.say().contains(sentence))
            .expect("missing changed sentence");
        speech::check(claim, &claim.say()).unwrap();
        let err = c.statements(&file, f, &h).unwrap_err();
        assert!(format!("{err:#}").contains(reason), "{err:#}");
    });
}

#[test]
fn an_offer_cannot_be_carried_back_under_a_shadow() {
    use crate::steps::words::Line;
    wrong_words(
        "19/one_statement",
        "hidden",
        |c| {
            let lines = &mut c.columns[1].intervals;
            let Claim::AtBreak(Line::Invalid { hidden: None, .. }, later) =
                lines.last().unwrap().word.claim
            else {
                panic!()
            };
            assert!(later.offers_assignment());
            let rights = lines
                .iter_mut()
                .find_map(|g| match &mut g.word.claim {
                    Claim::AtBreak(
                        Line::Invalid {
                            hidden: Some(_), ..
                        },
                        rights,
                    ) => Some(rights),
                    _ => None,
                })
                .unwrap();
            assert!(!rights.offers_assignment());
            *rights = later;
        },
        "until you assign it a new value, and here r means r₂",
        "wrong offer of reassignment",
    );
}

#[test]
fn a_borrow_is_still_due_when_the_intermediate_pointer_leaves() {
    use crate::steps::words::Line;
    // The compilation has a real storage kill at L8. Both readings
    // must also report the later use independently of that kill.
    reject(
        "19/last_use",
        "across",
        |h| {
            let end = h.shared.ends[0].last_mut();
            let Holder::Storage { last, .. } = &mut end.by else {
                panic!()
            };
            let crate::steps::answer::Requirement::Use(k) = last else {
                panic!()
            };
            assert!(end.after < *k);
            *k = end.after;
        },
        "wrong last demand",
        Some("This borrow ends on L8."),
    );
    wrong_words(
        "19/last_use",
        "across",
        |c| {
            let word = &mut c.columns[2].intervals.last_mut().unwrap().word;
            let Claim::AtBreak(Line::Borrowed { until, .. }, _) = &mut word.claim else {
                panic!()
            };
            assert_eq!(*until, [9]);
            until[0] = 8;
        },
        "What r points to is borrowed mutably by q. This borrow ends on L8.",
        "sentence contradicts the answer",
    );
}

#[test]
fn the_line_vocabulary_never_promises_the_same_value() {
    with_compiler("19/one_statement", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        assert!(p.inventory.iter().all(|e| e.drawn));
        assert!(p
            .timeline_panel
            .contains("x₁ has a value, but here x means x₂"));
        p.timeline_panel = p
            .timeline_panel
            .replace("has a value, but here", "still has its value, but here");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn the_name_beside_a_pointer_must_name_the_object_it_reaches() {
    use crate::steps::words::{Line, Referent};
    wrong_words(
        "19/one_statement",
        "changed",
        |c| {
            let word = &mut c.columns[1].intervals[0].word;
            let Claim::AtBreak(Line::MutableReference(_, target), _) = &mut word.claim else {
                panic!()
            };
            assert_eq!(*target, Referent::Local("x₁".into()));
            *target = Referent::Local("x₂".into());
        },
        "x₂ is a mutable reference to x₂.",
        "sentence contradicts the answer",
    );
}

#[test]
fn even_identical_answers_belong_to_one_statement_boundary() {
    reject(
        "19/strokes",
        "same_cut",
        |h| {
            let mut inline = h.gaps.iter_mut().filter(|g| g.inline.is_some());
            let left = inline.next().unwrap();
            let right = inline.next().unwrap();
            assert_eq!((left.cut, &left.slots), (right.cut, &right.slots));
            assert_ne!(left.inline, right.inline);
            std::mem::swap(&mut left.inline, &mut right.inline);
        },
        "wrong permissions at break",
        None,
    );
    reject(
        "4/order",
        "swap",
        |h| {
            let i = h.gaps.iter().position(|g| g.inline.is_some()).unwrap();
            h.gaps.remove(i);
        },
        "missing or extra statement break",
        Some("t owns a String"),
    );
}

#[test]
fn a_value_restored_below_a_stroke_does_not_pay_for_its_hover() {
    with_compiler("4/order", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let m = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("connector")
                    && n.attribute("data-rv-label") == Some("x")
                    && n.attribute("data-rv-line") == Some("26")
            })
            .unwrap();
        let text = m.attribute("data-tooltip-text").unwrap();
        assert_eq!(text, "x moved into keep on L26. It has no value here.");
        let group = &xml[m.range()];
        let reject = |bad: &str, why: &str| {
            let mut p = draft();
            assert_ne!(bad, group);
            p.timeline_panel.replace_range(m.range(), bad);
            Document::parse(&p.timeline_panel).unwrap();
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(format!("{err:#}").contains(why), "{err:#}");
        };
        // Both the title and the structured sentence agree.
        reject(&group.replace(text, "x owns a String."), "wrong sentence");
        reject(&group.replace(text, "You can read x."), "wrong sentence");
        reject(&group.replace("Between", "Gap"), "wrong fact");
        reject(&group.replace("tooltip-trigger", ""), "class");
        reject(
            &group.replace("stroke-width=\"13\"", "stroke-width=\"1\""),
            "lines of column",
        );
        reject(
            &group.replace("data-rv-line-end=\"26\"", "data-rv-line-end=\"27\""),
            "lines of column",
        );
    });
}

#[test]
fn two_identical_sentences_on_one_row_cannot_trade_evidence() {
    with_compiler("19/strokes", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let xml = &p.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let lines: Vec<_> = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("line")
                    && n.attribute("data-rv-line") == Some("17")
                    && n.attribute("data-rv-line-end") == Some("17")
            })
            .collect();
        let [l, r] = lines[..] else {
            panic!("two inline edits")
        };
        assert_eq!(
            l.attribute("data-tooltip-text"),
            r.attribute("data-tooltip-text")
        );
        let a = l.attribute_node("data-rv-details").unwrap().range();
        let b = r.attribute_node("data-rv-details").unwrap().range();
        let other = xml[b].to_owned();
        assert_ne!(&xml[a.clone()], other);
        p.timeline_panel.replace_range(a, &other);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(format!("{err:#}").contains("wrong fact"), "{err:#}");
    });
}
