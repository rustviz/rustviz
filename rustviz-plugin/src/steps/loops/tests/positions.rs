//! Read the public panels back. Leave every other row intact.
use super::*;
use crate::steps::history::{Holder, Requirement};

pub(super) fn check_marks(fixture: &'static str, changes: &[(&str, &str, &str, &str, &str)]) {
    with_compiler(fixture, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        assert!(good.inventory.iter().all(|entry| entry.drawn));
        audit::publish(tcx, &file, &records, good).unwrap();
        for &(kind, line, subject, old, new) in changes {
            let mut picture = draft();
            let xml = Document::parse(&picture.timeline_panel).unwrap();
            let mark = xml
                .descendants()
                .find(|e| {
                    e.attribute("data-rv-line") == Some(line)
                        && e.attribute("data-rv-kind") == Some(kind)
                        && e.attribute("data-rv-label") == Some(subject)
                        && e.attribute("data-rv-details")
                            .is_some_and(|d| d.contains(old))
                })
                .unwrap_or_else(|| panic!("{fixture} L{line} {subject}: {old}"));
            let range = mark.range();
            let encoded = &picture.timeline_panel[range.clone()];
            let replacement = encoded.replace(old, new);
            assert_ne!(encoded, replacement);
            picture.timeline_panel.replace_range(range, &replacement);
            Document::parse(&picture.timeline_panel).unwrap();
            let error = audit::publish(tcx, &file, &records, picture).expect_err(old);
            assert!(
                !format!("{error:#}").contains("timeline group sizes"),
                "{error:#}"
            );
        }
    });
}

#[test]
fn field_delivery_precedes_ownership() {
    check_marks(
        "86/build_a_pair",
        &[
            (
                "connector",
                "13",
                "pair",
                "The value for pair is still being built.",
                "pair owns a (String, String).",
            ),
            (
                "connector",
                "21",
                "pair",
                "The value for pair is still being built.",
                "pair owns a (String, String).",
            ),
            (
                "line",
                "13",
                "pair",
                "pair owns a (String, String).",
                "The value for pair is still being built.",
            ),
        ],
    );
}

#[test]
fn the_test_consumes_the_ticket_on_both_ways() {
    check_marks(
        "86/after_a_read",
        &[
            (
                "connector",
                "58",
                "ticket",
                "ticket owns a String.",
                "ticket moved into check on L58. It has no value here.",
            ),
            (
                "connector",
                "58",
                "ticket",
                "ticket moved into check on L58. It has no value here.",
                "ticket owns a String.",
            ),
            (
                "connector",
                "59",
                "ticket",
                "ticket moved into check on L58. It has no value here.",
                "ticket owns a String.",
            ),
            (
                "connector",
                "62",
                "ticket",
                "ticket moved into check on L58. It has no value here.",
                "ticket owns a String.",
            ),
        ],
    );
}

#[test]
fn the_owner_the_issue_and_the_conflict_are_separate_links() {
    // The original and competing borrow have exactly the
    // same text and hence the same link number, twice.
    check_marks(
        "86/move_an_address",
        &[
            ("line", "12", "m", "[1,2,3,3]", "[1,2,3]"),
            ("line", "12", "m", "[1,2,3,3]", "[1,2,3,2]"),
            ("line", "12", "m", "second was", "second may have been"),
        ],
    );
    check_marks(
        "86/after_a_read",
        &[
            ("line", "13", "r", "[1,2,3,4]", "[1,2,4,3]"),
            (
                "line",
                "13",
                "r",
                "borrowed mutably on L13",
                "borrowed mutably on L12",
            ),
            (
                "line",
                "48",
                "p",
                "borrowed mutably on L48",
                "borrowed mutably on L46",
            ),
        ],
    );
}

#[test]
fn the_next_use_can_outlast_the_original_pointer() {
    check_marks(
        "86/another_visit",
        &[
            (
                "line",
                "11",
                "q",
                "You can reassign q",
                "You can’t reassign q",
            ),
            ("line", "11", "q", "[1,2,3,4,5", "[1,2,3,4,6"),
        ],
    );
    with_compiler("86/another_visit", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records
            .iter()
            .find(|r| r.name == "exchange_addresses")
            .unwrap();
        let f = r.written.as_ref().ok().unwrap();
        let p = r.lowered.as_ref().ok().unwrap();
        let mut changes = values::evaluate(f).unwrap();
        let mut count = 0;
        for h in changes.values_mut() {
            let Some(gap) = h.gaps.iter().find(|g| g.first == 12) else {
                continue;
            };
            let q = &gap.slots[gap.active.binary_search(&4).unwrap()];
            assert!(q.assign && !q.through.unwrap().write);
            let issue = q.demands[0].issue;
            assert!(!h.shared.suspended.contains_key(&issue));
            let end = h.shared.ends.iter_mut().find(|e| e.issue == issue).unwrap();
            let last = end.last_mut();
            let Holder::Replaced { slot, last: object } = &mut last.by else {
                panic!()
            };
            assert_eq!(*slot, 4);
            assert_eq!(
                *object,
                Requirement::Across {
                    cut: h.events.len()
                }
            );
            *object = Requirement::Use(last.after);
            count += 1;
        }
        assert!(count > 1);
        assert!(replay::check(tcx, &file, r.def, f, &changes, p).is_err());
    });
}

#[test]
fn a_repaired_move_may_still_have_happened_on_every_arrival() {
    check_marks(
        "121/move_before_a_loop",
        &[
            (
                "line",
                "5",
                "book",
                "book moved on L4",
                "book may have moved on L4",
            ),
            (
                "dot",
                "11",
                "book",
                "book moved on L4.",
                "book may have moved on L4.",
            ),
            (
                "dot",
                "26",
                "book",
                "If it still owns",
                "book moved on L16. If it still owns",
            ),
            (
                "dot",
                "37",
                "book",
                "If it still owns",
                "book moved on L32. If it still owns",
            ),
            (
                "dot",
                "50",
                "page",
                "page moved on L42",
                "page may have moved on L42",
            ),
        ],
    );
}

#[test]
fn a_returned_reference_can_keep_its_argument_through_the_test() {
    check_marks(
        "121/results_in_a_loop",
        &[
            (
                "arrow",
                "7",
                "book",
                "still active at the top of the loop on L8",
                "still active at the test on L8",
            ),
            (
                "dot",
                "7",
                "book",
                "still active at the top of the loop on L8",
                "still active at the top of the loop on L9",
            ),
            ("arrow", "14", "second", "ends on L15", "ends on L16"),
            (
                "arrow",
                "41",
                "first",
                "still active at the test on L42",
                "still active at the top of the loop on L39",
            ),
        ],
    );
}

#[test]
fn a_local_can_end_at_either_the_jump_or_the_brace() {
    check_marks(
        "121/local_book",
        &[
            ("line", "6", "page", "on L11", "on L12"),
            (
                "line",
                "6",
                "page",
                "on L11 in an earlier iteration",
                "on L11",
            ),
            (
                "rail",
                "7",
                "page",
                "on L11 in an earlier iteration",
                "on L11 in this iteration",
            ),
            ("line", "18", "page", "on L24", "on L25"),
            ("line", "38", "page", "on L35", "on L36"),
            ("line", "44", "page", "on L48 or L51", "on L48"),
            ("line", "44", "page", "on L48 or L51", "on L51"),
            (
                "line",
                "56",
                "page",
                "in an earlier iteration",
                "in this iteration",
            ),
        ],
    );
}

#[test]
fn an_arm_can_end_directly_at_the_header() {
    check_marks(
        "121/last_choice",
        &[
            (
                "back",
                "7",
                "book",
                "on L10 in the next iteration",
                "on L10 after the loop",
            ),
            (
                "rail",
                "42",
                "page",
                "holds an immutable reference",
                "may hold an immutable reference",
            ),
        ],
    );
}

#[test]
fn a_fresh_walk_recovers_an_earlier_close_from_the_predecessor() {
    with_compiler("121/local_book", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let original = records;
        let picture = page::render(&file, &original);
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "two_ends").unwrap();
        let paths = r.values.as_mut().unwrap().as_mut().unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        let brace = paths
            .iter()
            .flat_map(|p| &p.value.piece.as_ref().unwrap().earlier)
            .find(|e| e.token.first == 51)
            .unwrap()
            .token;
        let (a, b) = paths
            .values_mut()
            .zip(proof.values_mut())
            .find(|(h, _)| {
                h.piece
                    .as_ref()
                    .unwrap()
                    .earlier
                    .iter()
                    .any(|e| e.token.first == 48)
            })
            .unwrap();
        for h in [a, &mut b.observed] {
            let end = h
                .piece
                .as_mut()
                .unwrap()
                .earlier
                .iter_mut()
                .find(|e| e.token.first == 48)
                .unwrap();
            end.token = brace;
        }
        let why = audit::publish(tcx, &file, &records, picture).unwrap_err();
        assert!(
            format!("{why:#}").contains("checking the loop in two_ends: inconsistent with rustc"),
            "{why:#}"
        );
    });
}

#[test]
fn the_change_before_the_loop_is_not_from_an_earlier_iteration() {
    check_marks(
        "122/when_the_book_changed",
        &[
            (
                "line",
                "7",
                "page",
                "reassigned on L6,",
                "reassigned on L6 in an earlier iteration,",
            ),
            (
                "line",
                "22",
                "page",
                "reassigned on L17,",
                "reassigned on L17 in an earlier iteration,",
            ),
            (
                "line",
                "28",
                "page",
                "on L29 in an earlier iteration",
                "on L29",
            ),
            (
                "line",
                "36",
                "page",
                "on L38 or L41 in an earlier iteration",
                "on L41 in an earlier iteration",
            ),
            (
                "line",
                "36",
                "page",
                "may have been reassigned",
                "was reassigned",
            ),
        ],
    );
}

#[test]
fn only_the_last_book_reaches_the_next_test() {
    check_marks("122/new_assignments", &[]);
}

#[test]
fn the_read_in_a_test_precedes_the_dispatch() {
    check_marks(
        "123/reading_the_test",
        &[
            (
                "connector",
                "8",
                "page",
                "page may no longer be usable",
                "page is no longer usable",
            ),
            (
                "line",
                "8",
                "page",
                "open was read on L8",
                "spare was read on L8",
            ),
            (
                "line",
                "11",
                "page",
                "open was read on L8",
                "open was read on L12",
            ),
            ("line", "18", "open", "on L19 or L22", "on L22"),
            (
                "line",
                "19",
                "page",
                "write through page",
                "write through spare",
            ),
            ("line", "72", "page", "borrowed immutably", "read"),
            ("line", "80", "page", "What flag points to", "flag"),
            ("line", "90", "page", "on L89", "on L88"),
            ("line", "99", "page", "book was read", "book moved"),
            ("line", "111", "page", "on L108", "on L110"),
            ("line", "119", "page", "ticket moved", "ticket was read"),
        ],
    );
}

#[test]
fn the_test_result_has_two_ends_at_the_loop() {
    check_marks(
        "123/test_results",
        &[
            ("dot", "36", "find result", "The while let", "The if let"),
            (
                "leg",
                "36",
                "find result",
                "The loop body.",
                "The if block.",
            ),
            (
                "leg",
                "36",
                "find result",
                "The way out of the loop.",
                "The loop body.",
            ),
            (
                "dot",
                "37",
                "find result",
                "is dropped here.",
                "is still waiting.",
            ),
            ("dot", "37", "find result", "[36,4,9]", "[36,14,18]"),
        ],
    );
}
