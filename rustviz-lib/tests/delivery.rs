//! A few positive and negative controls, independent of the wider corpus.
//! In CI both plain and mutable uses are compiled at every offered gap.
mod common;

use common::page::{self, Report};
use rustviz_lib::Rustviz;

fn gap(r: &Report, name: &str, row: usize) -> bool {
    r.gaps
        .iter()
        .find(|g| g.inline.is_none() && g.name == name && g.row == row)
        .unwrap_or_else(|| panic!("no state for {name} after L{row}"))
        .full
}

fn accounting(
    name: &str,
    &(drawn, author, omitted): &(usize, usize, usize),
    rv: &Rustviz,
    r: &Report,
) {
    assert_eq!(
        (r.drawn, r.author, r.bodies),
        (drawn, author, drawn + author + omitted)
    );
    assert!(r.marks > 0);
    match name {
        "lines" => {
            assert!(!r.gaps.iter().any(|g| g.name == "price" && g.row < 6));
            assert!(gap(r, "price", 6));
            assert!(!gap(r, "total", 29));
            assert!(gap(r, "total", 30));
            assert!(!r
                .gaps
                .iter()
                .any(|g| g.inline.is_none() && (g.row == 23 || g.row == 36)));
            let date = include_str!("../../rustviz-plugin/steps/15/lines.rs")
                .find("; let label")
                .unwrap()
                + 1;
            assert!(r
                .gaps
                .iter()
                .any(|g| g.name == "title" && g.row == 23 && g.inline == Some(date) && g.full));
        }
        "gaps" => {
            assert!(!gap(r, "fixed", 11));
            assert!(gap(r, "fixed", 12));
            assert!(gap(r, "s", 12));
            assert!(!gap(r, "s", 13));
            assert!(gap(r, "taken", 13));
            assert!(!gap(r, "ready", 14));
            assert!(gap(r, "ready", 15));
            assert!(!gap(r, "t", 15));
        }
        "arguments" | "holders" | "returns" => {
            let exclusive = |name: &str, row| {
                r.gaps
                    .iter()
                    .find(|g| g.inline.is_none() && g.name == name && g.row == row)
                    .unwrap()
                    .exclusive
            };
            if name == "arguments" {
                for (pending, done) in [(7, 9), (17, 19), (24, 26)] {
                    assert!(gap(r, "x", pending) && !exclusive("x", pending));
                    assert!(exclusive("x", done));
                }
                assert!(exclusive("r", 7));
                assert!(!r.gaps.iter().any(|g| g.row == 17 && g.name == "q"));
            } else if name == "holders" {
                assert!(!exclusive("x", 8));
                assert!(exclusive("x", 10));
                assert!(!exclusive("x", 40) && !exclusive("x", 41));
                assert!(exclusive("x", 42));
                assert!(!exclusive("x", 47) && exclusive("x", 48));
                assert!(!exclusive("x", 52) && !exclusive("x", 53) && exclusive("x", 54));
                assert!(!exclusive("x", 20) && exclusive("y", 20));
            } else {
                assert!(exclusive("x", 9));
                assert!(gap(r, "x", 32) && !gap(r, "y", 32));
                assert!(!r.gaps.iter().any(|g| g.row == 9 && g.name == "delivered"));
            }
        }
        "borrowed" => {
            let writable = |row| {
                r.gaps
                    .iter()
                    .find(|g| g.inline.is_none() && g.name == "x" && g.row == row)
                    .unwrap()
                    .exclusive
            };
            assert!(!writable(4) && !writable(5) && writable(6));
            assert!(gap(r, "r", 6) && gap(r, "q", 6));
            assert!(!gap(r, "r", 7) && !gap(r, "q", 7));
            assert!(!writable(11) && !writable(12) && writable(13));
            assert!(!writable(22) && writable(23));
            assert!(gap(r, "r", 23) && !gap(r, "r", 24));
        }
        "formatting" => {
            assert!(gap(r, "x", 8));
            assert!(gap(r, "x", 14) && gap(r, "x", 15));
        }
        "printing" => {
            assert!(gap(r, "s", 6) && gap(r, "s", 8));
            assert!(gap(r, "n", 7));
        }
        "templates" => {
            assert!(gap(r, "width", 10) && gap(r, "digits", 10));
            assert!(gap(r, "café", 15));
        }
        "tickets" => {
            assert!(gap(r, "a", 11));
            assert!(!gap(r, "a", 12));
            assert!(gap(r, "a", 13));
            assert!(!gap(r, "first", 14));
            assert!(gap(r, "p", 20));
        }
        "shelves" => {
            assert!(gap(r, "slot", 13));
            assert!(!gap(r, "shelf", 20));
            assert!(gap(r, "shelf", 21));
            assert!(!gap(r, "previous", 22));
            assert!(gap(r, "before", 37));
            assert!(!gap(r, "before", 38));
        }
        "parcels" => {
            assert!(gap(r, "x", 19));
            assert!(!gap(r, "next", 34));
            assert!(gap(r, "p", 39));
            assert!(!gap(r, "p", 40));
        }
        "expiry" => {
            assert!(gap(r, "r", 7));
            assert!(!gap(r, "r", 8));
            assert!(gap(r, "q", 13));
            assert!(!gap(r, "q", 14));
            assert!(gap(r, "r", 22));
            assert!(!gap(r, "r", 23));
            assert!(!gap(r, "r", 29));
            assert!(gap(r, "x", 29));
        }
        "names" => {
            assert!(gap(r, "x₁", 5));
            assert!(!gap(r, "x₁", 7));
            assert!(gap(r, "x₂", 7));
            assert!(gap(r, "x₁", 10));
            assert!(!gap(r, "x₁", 17));
            assert!(gap(r, "x₃", 17));
            assert!(!r.gaps.iter().any(|g| g.name == "x₂" && g.row == 17));
            assert!(gap(r, "r#type₁", 31));
        }
        "tails" => {
            assert!(gap(r, "c", 21));
            assert!(!r.gaps.iter().any(|g| g.name == "b" && g.row == 22));
            assert!(gap(r, "b", 23));
        }
        "operands" => {
            assert!(!gap(r, "x", 9));
            assert!(gap(r, "x", 11));
        }
        "pointer_braces" => {
            // The report numbers a break by the row above it.
            assert!(gap(r, "r", 8) && !gap(r, "r", 14));
            assert!(!gap(r, "x", 30) && gap(r, "x", 32));
            assert!(rv
                .timeline_panel_string()
                .contains("x stays borrowed. add still needs the reference."));
        }
        "handoffs" => {
            assert!(!gap(r, "r", 6) && !gap(r, "r", 13) && gap(r, "r", 14));
            assert!(rv
                .timeline_panel_string()
                .contains("r moves out of the block."));
            assert!(rv
                .timeline_panel_string()
                .contains("q gets the mutable reference from L21."));
        }
        "same_place" => {
            assert!(rv
                .timeline_panel_string()
                .contains("q and r point to the same value."));
            assert!(rv
                .timeline_panel_string()
                .contains("q immutably reborrows what r points to."));
            assert!(gap(r, "x", 5) && !gap(r, "x", 13) && gap(r, "r", 13));
        }
        "receivers" => {
            assert!(rv.timeline_panel_string().contains("s is copied into len."));
            assert!(rv
                .timeline_panel_string()
                .contains("text is copied into clone."));
            assert!(gap(r, "view", 15) && !gap(r, "view", 16));
        }
        "borrowed_place" => {
            for (before, after) in [(4, 5), (9, 10)] {
                assert!(gap(r, "old", before) && !gap(r, "old", after));
                assert!(gap(r, "r", before) && gap(r, "r", after));
            }
            assert!(gap(r, "q", 40) && !gap(r, "q", 42));
        }
        "compare" => {
            assert!(gap(r, "score", 9));
            assert!(gap(r, "score", 18) && gap(r, "score", 23));
            assert!(gap(r, "q", 18) && gap(r, "q", 23));
        }
        "speak" => {
            assert!(!gap(r, "x", 5) && gap(r, "x", 6));
            assert!(gap(r, "r", 24) && gap(r, "r", 25));
            assert!(rv
                .timeline_panel_string()
                .contains("The mut in &amp;mut is for writing through r."));
        }
        "pointer_through" => {
            assert!(!gap(r, "x", 5) && gap(r, "r", 5));
            assert!(gap(r, "x", 6) && gap(r, "r", 6));
            assert!(rv.timeline_panel_string().contains(
                "The old value of x is dropped. Then the value from y moves into x through r."
            ));
        }
        "sequence" => {
            assert!(!gap(r, "r", 5) && gap(r, "q", 5));
            assert!(!gap(r, "x", 6) && gap(r, "r", 6) && gap(r, "q", 6));
            assert!(gap(r, "x", 7) && gap(r, "r", 7) && !gap(r, "q", 7));
            assert!(!gap(r, "r", 8));
            assert!(rv
                .timeline_panel_string()
                .contains("s was borrowed mutably on L34, so you can’t use old until you assign it a new value."));
        }
        "copy_out" => {
            assert!(!gap(r, "x", 8) && gap(r, "x", 9));
            assert!(gap(r, "q", 9) && !gap(r, "q", 10));
        }
        "handoff" => {
            assert!(rv
                .timeline_panel_string()
                .contains("push_str mutably reborrows what q points to until it returns."));
            assert!(!gap(r, "r", 5) && !gap(r, "r", 6) && gap(r, "s", 6));
            assert!(!gap(r, "r", 12) && gap(r, "r", 13));
            assert!(gap(r, "q", 13) && !gap(r, "q", 14));
        }
        "keepers" => {
            assert!(rv
                .timeline_panel_string()
                .contains("view immutably reborrows what pen points to."));
            assert!(!gap(r, "s", 6) && gap(r, "pen", 6));
            assert!(gap(r, "view", 7) && !gap(r, "view", 8));
            assert!(gap(r, "s", 8) && !gap(r, "pen", 9));
        }
        "surviving" => {
            assert!(!gap(r, "s", 8) && gap(r, "pen", 8) && gap(r, "s", 9));
            assert!(!gap(r, "first", 19) && gap(r, "first", 20));
        }
        "breaks" => {
            assert!(!gap(r, "words₁", 5) && gap(r, "words₂", 5));
            assert!(!gap(r, "text₁", 13) && gap(r, "text₂", 13));
            assert!(gap(r, "text", 31) && gap(r, "s", 39));
        }
        "updates" => {
            for row in [4, 10, 16, 22] {
                assert!(gap(r, "old", row));
                assert!(!gap(r, "old", row + 1));
            }
        }
        "obstacles" => {
            assert!(gap(r, "r", 5) && gap(r, "q", 5));
            assert!(!gap(r, "r", 6) && !gap(r, "q", 6));
            assert!(gap(r, "pen", 18) && !gap(r, "pen", 19));
        }
        "permissions" => {
            assert!(gap(r, "old", 11) && !gap(r, "old", 12));
            assert!(!gap(r, "x₁", 25) && !gap(r, "x₁", 26));
            assert!(gap(r, "x₂", 26) && gap(r, "x₁", 29));
        }
        "reservations" => {
            assert!(gap(r, "old", 18) && gap(r, "old", 19) && !gap(r, "old", 21));
            assert!(gap(r, "s", 18) && gap(r, "s", 19) && gap(r, "s", 21));
            assert!(!gap(r, "s", 30) && !gap(r, "s", 31) && gap(r, "s", 33));
            assert!(gap(r, "r", 37) && gap(r, "r", 38));
            assert!(gap(r, "view", 47) && !gap(r, "view", 49));
        }
        "tokens" => {
            assert!(gap(r, "r#type", 17));
            assert!(!gap(r, "r#type", 18));
            assert!(gap(r, "θ", 18));
            assert!(gap(r, "文字", 18));
        }
        "pointer_calls" => {
            use rustviz_lib::Notice::{DropCall, VectorElements};
            let reasons: Vec<_> = rv
                .inventory()
                .iter()
                .filter_map(|row| row.notice.as_ref())
                .collect();
            assert_eq!(reasons, [&DropCall, &VectorElements]);
            assert_eq!(rv.notes().len(), 2);
        }
        "reasons" => {
            let rows = rv
                .inventory()
                .iter()
                .filter_map(|row| row.notice.as_ref())
                .collect::<Vec<_>>();
            use rustviz_lib::Notice::{BlockAssignment, Outside};
            assert_eq!(rows, [&Outside, &Outside, &BlockAssignment]);
            assert_eq!(rv.notes().len(), 2);
        }
        "notices" => {
            use rustviz_lib::Notice::{BlockAssignment, Destructure, Outside};
            let reasons: Vec<_> = rv
                .inventory()
                .iter()
                .filter_map(|f| f.notice.as_ref())
                .collect();
            assert_eq!(
                reasons,
                [&BlockAssignment, &BlockAssignment, &Destructure, &Outside]
            );
            assert_eq!(rv.notes().len(), 3);
            assert!(rv.code_panel_string().contains("choose"));
        }
        "read_again" | "pair_of_names" => {
            for offset in [0, 9] {
                let exclusive = |row: usize| {
                    r.gaps
                        .iter()
                        .find(|g| g.name == "x" && g.row == row + offset)
                        .unwrap()
                        .exclusive
                };
                assert!(!exclusive(5));
                assert_eq!(exclusive(8), name == "pair_of_names");
                assert!(exclusive(9));
                assert_eq!(gap(r, "q", 9), name == "read_again");
            }
        }
        "direct_order" => {
            for line in [2, 9] {
                for name in ["a", "b"] {
                    let exclusive = |row| {
                        r.gaps
                            .iter()
                            .find(|g| g.inline.is_none() && g.name == name && g.row == row)
                            .unwrap()
                            .exclusive
                    };
                    assert!(gap(r, name, line) && !exclusive(line));
                    assert!(exclusive(line + 1));
                }
            }
        }
        "reserving" => {
            assert!(rv
                .timeline_panel_string()
                .contains("Rust still needs a for p, and may also need it for q."));
            for line in [4, 10, 23, 29, 35] {
                let entry = r
                    .gaps
                    .iter()
                    .find(|g| g.inline.is_none() && g.name == "a" && g.row == line)
                    .unwrap();
                assert!(entry.full && !entry.exclusive);
            }
        }
        "on_leaving" => {
            for row in [9, 20, 36, 47, 58, 69, 80] {
                assert!(!gap(r, "a", row));
                assert!(gap(r, "x", row) && gap(r, "y", row));
            }
            assert!(gap(r, "a", 70));
            assert!(rv
                .timeline_panel_string()
                .contains("a stays borrowed for x and y."));
        }
        "closing" => {
            for row in [8, 26, 41, 76, 91, 106] {
                assert!(!gap(r, "a", row));
                assert!(gap(r, "x", row));
            }
            assert!(rv.timeline_panel_string().contains("p may have no value yet, so you can’t use p. What p points to may be borrowed immutably by x. This borrow ends on L42."));
            assert!(rv
                .timeline_panel_string()
                .contains("What left points to was updated on L108, so you can’t use x."));
            assert!(!gap(r, "a", 107));
            assert!(gap(r, "a", 108));
            assert!(rv
                .timeline_panel_string()
                .contains("p may have pointed to a value still borrowed for left and x."));
        }
        "after_a_move" => {
            let timeline = rv.timeline_panel_string();
            assert!(!gap(r, "s", 10));
            assert!(timeline.contains("s moved on L7 and may not have a new value, so you can’t use s until you assign it a new value."));
            assert!(timeline
                .contains("s moved on L7. If it has a new value, that value is dropped here."));
            assert!(!timeline.contains("may have moved on L7"));
        }
        "a_ticket" => {
            let timeline = rv.timeline_panel_string();
            assert!(!gap(r, "pass", 11));
            assert!(timeline.contains(
                "pass goes out of scope. pass moved on L8 and may not have a new value."
            ));
            assert!(!timeline.contains("is dropped"));
        }
        "another_value" => {
            let timeline = rv.timeline_panel_string();
            assert!(!gap(r, "s", 13));
            assert!(timeline.contains("Otherwise, s is borrowed immutably by r"));
            assert!(timeline.contains("s moved on L19 and may not have a new value"));
            assert!(timeline.contains("s may have moved on L19"));
            assert!(timeline.contains("s moved on L29 or L33 and may not have a new value"));
            assert!(timeline.contains("s may have moved on L41"));
        }
        "objections" => {
            let timeline = rv.timeline_panel_string();
            for (var, before, missing, shared, exclusive) in [
                ("book", 11, false, true, false),
                ("p", 30, true, true, false),
                ("p", 53, true, true, true),
                ("p", 54, true, false, true),
            ] {
                let g = r
                    .gaps
                    .iter()
                    .find(|g| g.inline.is_none() && g.row + 1 == before && g.name == var)
                    .unwrap();
                assert!(!g.full && !g.exclusive);
                assert_eq!(
                    (g.may_be_empty, g.borrowed_immutably, g.borrowed_mutably),
                    (missing, shared, exclusive)
                );
            }
            assert!(timeline.contains("book may have moved on L5, so you can’t use book. book may be borrowed immutably by r."));
            assert!(timeline.contains("p may have no value yet, so you can’t use p until you assign it a new value. What p points to may be borrowed immutably by x."));
            assert!(timeline.contains("a and b were borrowed immutably on L65 and c and d on L66"));
            assert!(timeline
                .contains("n was read on L78 and n was reassigned on L79, so you can’t use x."));
            assert!(timeline.contains("n was borrowed mutably on L91, so you can’t use x."));
        }
        "competing" => {
            let timeline = rv.timeline_panel_string();
            assert!(timeline.contains("In this arm, p isn’t used after L15,"));
            assert!(!timeline.contains("In this branch, p isn’t used after L15,"));
            assert!(timeline.contains("p isn’t used again before it gets a new value on L5,"));
            assert!(!timeline
                .contains("In this branch, p isn’t used again before it gets a new value on L5,"));
            assert!(timeline.contains("r isn’t used after L32,"));
        }
        "same_line" => {
            assert!(gap(r, "score", 6) && !gap(r, "score", 8));
            assert!(gap(r, "p", 16) && !gap(r, "p", 18));
            assert!(!gap(r, "p", 24));
            assert!(rv
                .timeline_panel_string()
                .contains("red and blue were borrowed immutably on L8"));
        }
        "longer" => {
            assert!(gap(r, "best", 5));
            assert!(rv
                .timeline_panel_string()
                .contains("best is an immutable reference to a or b."));
            let allowed = |name: &str, row| {
                r.gaps
                    .iter()
                    .find(|g| g.name == name && g.row == row)
                    .unwrap()
                    .exclusive
            };
            assert!(!allowed("a", 5) && !allowed("b", 5));
            // Both owners are immutable. An exclusive borrow stays
            // forbidden, even once the final call has returned.
            assert!(!allowed("a", 6) && !allowed("b", 6));
        }
        "changed_base" => {
            assert!(!gap(r, "p", 3) && gap(r, "p", 4));
            assert!(!gap(r, "a", 5) && !gap(r, "b", 5));
            assert!(gap(r, "a", 6) && gap(r, "b", 6));
            assert!(!gap(r, "p", 14) && gap(r, "p", 15));
        }
        "two_intervals" => {
            assert!(!gap(r, "p", 15) && !gap(r, "p", 24));
        }
        "renewed" => {
            for hit in [3, 5, 7, 14, 16, 19, 20] {
                assert!(!gap(r, "p", hit));
            }
            for fresh in [2, 4, 6, 8, 13, 15, 18, 21] {
                assert!(gap(r, "p", fresh));
            }
        }
        "arm_entrances" => {
            assert!(!gap(r, "x", 8) && !gap(r, "r", 8));
            assert!(gap(r, "x", 17) && gap(r, "r", 17));
            assert!(!gap(r, "x", 18) && !gap(r, "r", 18));
        }
        "middle_way" => {
            let exclusive = |row: usize| {
                r.gaps
                    .iter()
                    .find(|g| g.row == row && g.name == "x")
                    .unwrap()
                    .exclusive
            };
            assert!(!exclusive(5));
            assert!(exclusive(8));
            assert!(!gap(r, "q", 9) && !gap(r, "r", 12));
        }
        "one_of_three" => {
            assert!(gap(r, "x", 11) && !gap(r, "r", 11));
        }
        "two_tests" => {
            assert!(gap(r, "r", 7) && gap(r, "r", 10) && !gap(r, "r", 11));
            assert!(gap(r, "x", 18) && !gap(r, "r", 18) && !gap(r, "x", 21));
        }
        "reborrow" => {
            assert!(gap(r, "r", 5) && gap(r, "r", 8) && gap(r, "r", 18));
        }
        "borrow_test" => {
            assert!(gap(r, "r", 7) && !gap(r, "r", 8));
            assert!(!gap(r, "r", 15) && gap(r, "x", 15));
        }
        "branch_same_owner" => {
            for row in [7, 14, 21] {
                assert!(!gap(r, "r", row));
                assert!(
                    r.gaps
                        .iter()
                        .find(|g| g.name == "x" && g.row == row)
                        .unwrap()
                        .exclusive
                );
            }
        }
        "borrow_local" => {
            assert!(gap(r, "r", 6) && gap(r, "r", 9) && !gap(r, "x", 11));
            assert!(gap(r, "q", 17) && gap(r, "x", 18));
        }
        "still_checked" => {
            for (row, available) in [(4, false), (7, true), (12, false), (13, false), (17, true)] {
                let x = r
                    .gaps
                    .iter()
                    .find(|g| g.name == "x" && g.row == row)
                    .unwrap();
                assert!(x.full);
                assert_eq!(x.exclusive, available);
            }
            assert!(rv.inventory()[2].drawn && rv.notes().is_empty());
            assert!(!gap(r, "n", 22) && !gap(r, "n", 23));
        }
        "more_choices" => {
            assert!(gap(r, "r", 9) && !gap(r, "r", 10));
            assert!(gap(r, "r", 18) && gap(r, "x", 18));
        }
        "on_skip" => {
            assert!(gap(r, "r", 7) && !gap(r, "r", 8));
            let x = |row| {
                r.gaps
                    .iter()
                    .find(|g| g.name == "x" && g.row == row)
                    .unwrap()
                    .exclusive
            };
            assert!(!x(4) && !x(5) && x(6) && x(7) && x(8));
        }
        "same_reader" => {
            let free = |row| {
                r.gaps
                    .iter()
                    .find(|g| g.name == "x" && g.row == row)
                    .unwrap()
                    .exclusive
            };
            assert!(free(6) && free(8) && free(9) && free(19));
            assert!(!free(15) && !free(17) && !free(18));
        }
        "left_first" => {
            assert!(gap(r, "r", 5) && !gap(r, "r", 6) && gap(r, "r", 8) && !gap(r, "r", 9));
            assert!(!gap(r, "x", 9));
        }
        "another_borrow" => {
            assert!(gap(r, "r", 7) && !gap(r, "r", 8) && !gap(r, "r", 9));
            assert!(gap(r, "x", 9));
        }
        "changed" => {
            assert!(gap(r, "r", 7) && !gap(r, "r", 8) && gap(r, "x", 8));
            assert!(!gap(r, "r", 13) && !gap(r, "r", 14));
        }
        "two_reasons" => {
            assert!(!gap(r, "r", 9) && !gap(r, "r", 14));
            assert!(!gap(r, "x", 9) && !gap(r, "x", 14));
        }
        "different_lines" => {
            assert!(gap(r, "title", 14) && gap(r, "title", 16) && gap(r, "r", 21));
        }
        "supply_limits" => {
            assert!(gap(r, "r", 5) && !gap(r, "r", 9) && gap(r, "r", 10));
            assert!(gap(r, "r", 21) && gap(r, "r", 22));
            assert!(!gap(r, "p", 20) && !gap(r, "p", 22));
        }
        "replace_a_value" => {
            assert!(gap(r, "s", 3) && gap(r, "s", 5) && gap(r, "s", 7));
            assert!(!gap(r, "t", 7));
        }
        "close_a_local" => {
            assert!(gap(r, "b", 4) && gap(r, "s", 8));
            assert!(!gap(r, "t", 8) && !gap(r, "u", 8));
        }
        "first_store" => {
            assert!(!gap(r, "s", 5) && gap(r, "s", 6) && gap(r, "s", 11));
        }
        "first_receipt" => {
            assert!(gap(r, "b", 4) && gap(r, "s", 8));
            assert!(!gap(r, "s", 12) && gap(r, "b", 14) && gap(r, "s", 18));
        }
        "vacant_again" => {
            assert!(!gap(r, "s", 3) && gap(r, "s", 4));
            assert!(!gap(r, "s", 8) && gap(r, "s", 10) && gap(r, "s", 14));
        }
        "may_have_one" => {
            assert!(!gap(r, "s", 8) && gap(r, "s", 9));
        }
        "matched_value" => {
            assert!(gap(r, "s", 9) && !gap(r, "t", 9));
        }
        "earlier_choice" => {
            assert!(gap(r, "s", 3) && gap(r, "s", 4) && !gap(r, "t", 3));
            assert!(gap(r, "u", 3) && !gap(r, "u", 4));
        }
        "change_in_arm" => {
            assert!(gap(r, "s", 10) && !gap(r, "t", 10) && gap(r, "s", 18));
        }
        "after_show" => {
            assert!(gap(r, "r", 6) && gap(r, "r", 9) && !gap(r, "r", 11) && gap(r, "s", 11));
        }
        "replace_number" => {
            assert!(gap(r, "i", 7) && !gap(r, "x", 12) && gap(r, "x", 13));
        }
        "a_column_for_the_result" => {
            assert!(gap(r, "s", 3) && gap(r, "s", 12) && gap(r, "s", 19));
            let page = rv.timeline_panel_string();
            assert!(page.contains("Then the result moves into s."));
            assert!(page.contains("The old String of s is dropped."));
        }
        "starts_empty" => {
            assert!(!gap(r, "s", 4) && gap(r, "s", 5) && gap(r, "s", 8));
            assert!(!gap(r, "s", 14) && gap(r, "s", 15));
        }
        "when_s_changes" => {
            for row in [9, 18, 27] {
                assert!(!gap(r, "r", row) && gap(r, "s", row));
            }
        }
        "with_a_field" => {
            assert!(rv.inventory().iter().all(|e| e.drawn));
            assert!(gap(r, "n", 4) && gap(r, "n", 11));
            assert!(gap(r, "s", 8) && gap(r, "n", 8));
        }
        "flip" => {
            assert!(gap(r, "r", 8) && gap(r, "r", 10) && !gap(r, "r", 12));
            assert!(gap(r, "c", 12) && gap(r, "s", 2) && gap(r, "s", 15));
        }
        "count_again" => {
            assert!(!gap(r, "r", 4) && !gap(r, "r", 9));
        }
        "ticket_back" => {
            assert!(!gap(r, "r", 10) && gap(r, "s", 10) && !gap(r, "r", 15));
        }
        "two_rows" => {
            assert!(!gap(r, "r", 7) && !gap(r, "r", 13));
        }
        "until_its_turn" => {
            assert!(gap(r, "r", 6) && !gap(r, "r", 8) && !gap(r, "r", 13));
        }
        "two_waiting" => {
            assert!(!gap(r, "r", 7) && !gap(r, "q", 7) && !gap(r, "r", 13) && !gap(r, "q", 13));
        }
        "after_s_moves" => {
            assert!(!gap(r, "s", 6) && gap(r, "s", 11));
        }
        "which_assignment" => {
            assert!(gap(r, "r", 4) && !gap(r, "r", 5) && gap(r, "r", 7) && !gap(r, "r", 9));
            assert!(gap(r, "q", 15) && !gap(r, "q", 19) && !gap(r, "r", 19));
        }
        "kept_value" => {
            assert!(gap(r, "s", 5) && gap(r, "s", 13));
            assert!(!gap(r, "x", 9) && !gap(r, "y", 9));
        }
        "which_calls" => {
            use rustviz_lib::Notice::IfArgument;
            assert_eq!(
                rv.inventory()
                    .iter()
                    .filter_map(|f| f.notice.as_ref())
                    .collect::<Vec<_>>(),
                [&IfArgument]
            );
            assert!(gap(r, "n", 6) && gap(r, "s", 22) && gap(r, "n", 22));
        }
        "take_a_choice" => {
            assert!(!gap(r, "x", 9) && !gap(r, "y", 9) && !gap(r, "x", 13));
        }
        "two_arguments" => {
            for var in ["x", "y", "u", "v"] {
                assert!(!gap(r, var, 8));
            }
        }
        "refill_argument" => {
            assert!(!gap(r, "s", 7) && gap(r, "s", 8));
            assert!(!gap(r, "s", 11) && !gap(r, "t", 11) && !gap(r, "u", 11));
        }
        "earlier_input" => {
            assert!(!gap(r, "s", 6) && gap(r, "s", 7));
            assert!(!gap(r, "s", 15) && gap(r, "s", 16));
        }
        "argument_then_drop" => {
            assert!(gap(r, "b", 7) && !gap(r, "x", 7));
            assert!(!gap(r, "y", 12));
        }
        "literal_input" => {
            assert!(gap(r, "x", 11) && gap(r, "y", 11));
            assert!(rv
                .timeline_panel_string()
                .contains("This arm supplies an i32 to number."));
        }
        "one_row_arguments" => {
            assert!(gap(r, "n", 9));
            let timeline = rv.timeline_panel_string();
            for name in ["The if block", "The else branch"] {
                let supply = format!(r#"data-tooltip-text="{name} supplies a u8 to two.""#);
                assert_eq!(timeline.matches(&supply).count(), 2);
            }
        }
        "maker_input" => {
            assert!(!gap(r, "x", 10));
        }
        "return_argument" => {
            assert!(gap(r, "s", 9) && !gap(r, "t", 9));
        }
        "nested_choice_arguments" => {
            assert!(!gap(r, "x", 10) && !gap(r, "y", 10) && !gap(r, "z", 10));
        }
        "borrow_in_input" => {
            assert!(gap(r, "r", 8) && !gap(r, "r", 12) && !gap(r, "x", 12));
        }
        "missing_book" => {
            assert!(gap(r, "p", 9) && !gap(r, "p", 10) && gap(r, "q", 10));
        }
        "last_on_a_leg" => {
            assert!(gap(r, "r", 5) && gap(r, "r", 7) && gap(r, "r", 8));
            assert!(rv
                .timeline_panel_string()
                .contains("In this branch, r isn’t used after L5"));
        }
        "may_change" | "one_verb" => {
            if name == "one_verb" {
                assert!(!gap(r, "r", 4) && !gap(r, "r", 13));
            } else {
                assert!(!gap(r, "r", 9) && !gap(r, "x", 9));
            }
        }
        "where_q_came_from" => {
            for line in [4, 12] {
                assert!(gap(r, "q", line) && gap(r, "r", line));
                assert!(
                    !r.gaps
                        .iter()
                        .find(|g| g.name == "x" && g.row == line)
                        .unwrap()
                        .exclusive
                );
            }
        }
        "waiting_copy" => {
            let rows = r
                .gaps
                .iter()
                .filter(|g| g.name == "x" && (7..=8).contains(&g.row))
                .collect::<Vec<_>>();
            assert_eq!(rows.len(), 2);
            assert!(rows.iter().all(|g| g.full && !g.exclusive));
        }
        "after_the_block" => {
            assert!(gap(r, "r₁", 9) && gap(r, "r₂", 5) && gap(r, "x₁", 20));
            assert!(rv.inventory()[2].notice.is_none());
            assert!(r
                .gaps
                .iter()
                .any(|g| g.name == "x₁" && g.row == 25 && !g.full));
            assert!(gap(r, "x₂", 25));
        }
        "two_places" => {
            assert!(rv.notes().is_empty());
            assert!(rv.inventory().iter().all(|d| d.drawn && d.notice.is_none()));
            assert!(gap(r, "r", 3) && !gap(r, "r", 7) && gap(r, "r", 8));
            assert!(gap(r, "r", 12) && gap(r, "r", 13));
            assert!(gap(r, "r", 17));
        }
        "add_a_word" => {
            let edits = [
                (3, true),
                (4, false),
                (5, false),
                (6, false),
                (8, false),
                (10, true),
            ];
            for (row, can_change) in edits {
                let note = r
                    .gaps
                    .iter()
                    .find(|g| g.name == "note" && g.inline.is_none() && g.row == row)
                    .unwrap();
                assert!(note.full);
                assert_eq!(note.exclusive, can_change);
            }
        }
        "in_an_argument" => {
            assert!(rv.notes().is_empty());
            assert!(rv.inventory().iter().all(|d| d.drawn && d.notice.is_none()));
            assert!(gap(r, "n", 15));
        }
        "two_endings" => {
            assert!(!gap(r, "s", 6) && gap(r, "t", 6) && gap(r, "b", 7));
            assert!(gap(r, "t", 8) && !gap(r, "t", 9) && !gap(r, "t", 10));
        }
        "one_ending" => {
            assert!(!gap(r, "s", 7) && gap(r, "t", 7) && gap(r, "b", 8));
            assert!(!gap(r, "t", 11));
        }
        "no_other_name" => {
            assert!(r.gaps.is_empty());
            assert!(rv
                .timeline_panel_string()
                .contains("The result of ask is a temporary."));
        }
        "before_the_next_arm" => {
            assert!(!gap(r, "x", 6) && gap(r, "y", 6) && !gap(r, "y", 8) && gap(r, "z", 8));
            assert!(!gap(r, "z", 10));
        }
        "earlier_in_a_tail" => {
            assert!(!gap(r, "u", 7) && gap(r, "b", 7) && gap(r, "b", 11));
            assert!(!gap(r, "t", 12) && !gap(r, "u", 12));
        }
        "the_borrow_ends_first" => {
            assert!(gap(r, "r", 6) && gap(r, "r", 7) && gap(r, "s", 7));
            assert!(!gap(r, "r", 8) && !gap(r, "s", 9));
        }
        "read_a_new_value" => {
            assert!(!gap(r, "s", 15) && !gap(r, "t", 15));
            assert!(rv.timeline_panel_string().contains("book returns a Book."));
        }
        "first_test" => {
            assert!(!gap(r, "x", 9) && !gap(r, "x", 10));
        }
        "grouped_match" => {
            assert!(!r
                .gaps
                .iter()
                .any(|g| g.name == "s" && (9..=10).contains(&g.row)));
            assert!(!gap(r, "s", 11));
        }
        "which_value" => {
            assert!(gap(r, "p", 7) && gap(r, "q", 8) && !gap(r, "p", 8));
            assert!(!gap(r, "s", 13));
        }
        "next_drop" => {
            assert!(!gap(r, "x", 8) && gap(r, "y", 8));
            assert!(gap(r, "x", 13) && !gap(r, "y", 13));
            assert!(!gap(r, "x", 14) && !gap(r, "y", 14) && !gap(r, "t", 14));
        }
        "just_the_variant" => {
            assert!(r.gaps.is_empty());
            let timeline = rv.timeline_panel_string();
            assert!(timeline.contains("today returns a Shift."));
            assert!(timeline.contains("number returns an Option"));
            assert!(!timeline.contains("is a temporary."));
        }
        "from_calls" => {
            let page = rv.timeline_panel_string();
            assert!(page.contains("get() is a temporary of type Option&lt;String&gt;."));
            assert!(page.contains("get returns an Option&lt;String&gt;. The result is read here."));
            assert!(page.contains("mail() (Letter/1) stays in mail()."));
            assert!(page.contains("mail() (Letter/1) may be dropped here."));
            assert!(!page.contains("temp₁") && !page.contains("answer() is a temporary"));
        }
        "from_constructors" => {
            let page = rv.timeline_panel_string();
            assert!(page.contains("s borrows Some(…) (Some) immutably."));
            assert!(page.contains("x borrows Some(…) (Some) mutably."));
            assert!(page.contains("Rust drops Letter(…) (Letter/1) here."));
            assert!(!page.contains("temp₁") && !page.contains("None is a temporary"));
        }
        "binding_in_the_arm" => {
            assert!(rv.inventory().iter().all(|f| f.notice.is_none()));
            let page = rv.timeline_panel_string();
            assert!(page.contains("get(…) (Some) moves into x."));
            assert!(!r.gaps.iter().any(|g| g.name.starts_with("temp")));
            assert!(gap(r, "x", 6) && !gap(r, "s", 6));
            assert!(!gap(r, "s", 12) && !gap(r, "s", 26));
        }
        "branch_temporaries" => {
            assert!(!gap(r, "s", 11) && !gap(r, "t", 11));
        }
        "first_pointer" => {
            assert!(!gap(r, "r", 4) && !gap(r, "r", 5) && !gap(r, "r", 7));
            assert!(gap(r, "r", 9) && gap(r, "r", 10));
            for s in ["a", "b"] {
                for row in [9, 10] {
                    let g = r.gaps.iter().find(|g| g.name == s && g.row == row).unwrap();
                    assert!(g.full);
                    assert_eq!(g.exclusive, row == 10);
                }
            }
        }
        "one_or_two_writes" => {
            assert!(gap(r, "r", 9) && gap(r, "r", 16) && gap(r, "r", 18) && gap(r, "r", 19));
            assert!(r
                .gaps
                .iter()
                .all(|g| g.name != "r" || g.row >= 9 || !g.full));
        }
        "common_address" => assert!(gap(r, "r", 8) && gap(r, "r", 9)),
        "spend_the_other" => {
            assert!(!gap(r, "r", 6) && !gap(r, "r", 9) && gap(r, "r", 11));
            assert!(!gap(r, "a", 11) && !gap(r, "b", 11) && !gap(r, "a", 12) && !gap(r, "b", 12));
        }
        "twice_the_same" => {
            assert!(gap(r, "a", 11) && !gap(r, "b", 11) && gap(r, "r", 11));
            assert!(r
                .gaps
                .iter()
                .all(|g| g.row != 11 || g.name != "a" || !g.exclusive));
        }
        "spelling_the_owner" => {
            assert!(gap(r, "r", 8) && !gap(r, "r", 13) && gap(r, "r", 18));
            assert!(r.gaps.iter().all(|g| g.name != "r" || g.row >= 8));
        }
        "optional_print" => {
            assert!(rv.inventory()[2].notice.is_none());
            assert!(gap(r, "t", 11) && !gap(r, "t", 12));
        }
        "previous_address" => {
            assert!(!gap(r, "r", 10) && gap(r, "r", 11));
            assert!(rv.inventory()[0].drawn && rv.inventory()[0].notice.is_none());
            assert!(gap(r, "r", 5) && gap(r, "r", 6));
            assert!(rv.inventory()[2].notice.is_none());
            assert!(!gap(r, "r", 17) && gap(r, "r", 18));
        }
        "either_owner" | "other_owner" => {
            let at = if name == "either_owner" { 9 } else { 11 };
            for s in ["a", "b"] {
                for row in [at, at + 1] {
                    let var = r.gaps.iter().find(|g| g.name == s && g.row == row).unwrap();
                    assert_eq!(var.full, name == "either_owner");
                    assert_eq!(var.exclusive, name == "either_owner" && row > at);
                }
            }
            assert!(!gap(r, "r", 4) && gap(r, "r", at));
        }
        "same_address" => {
            assert!(gap(r, "a", 9) && gap(r, "b", 9));
            for g in r
                .gaps
                .iter()
                .filter(|g| g.row == 9 && g.name != "c" && g.name != "r")
            {
                assert_eq!(g.exclusive, g.name == "b");
            }
        }
        "picked_address" => {
            assert!(gap(r, "r", 8) && gap(r, "r", 13));
            assert!(r.gaps.iter().all(|g| g.row >= 8 || g.name != "r"));
        }
        "owners_in_order" => {
            assert!(gap(r, "r", 9) && gap(r, "r", 12));
        }
        "mentioned_pointer" => {
            assert!(!gap(r, "n", 33) && gap(r, "n", 34));
            assert!(!gap(r, "p", 40) && gap(r, "p", 42) && !gap(r, "p", 43));
        }
        "after_both" => {
            for row in [4, 5, 10, 11, 20, 21, 22] {
                assert!(!gap(r, "r", row));
            }
            for row in [3, 9, 19] {
                assert!(gap(r, "r", row));
            }
        }
        "both_choices" => {
            for row in [13, 14, 15, 27, 28, 29] {
                assert!(gap(r, "p", row) && gap(r, "q", row));
            }
            assert!(gap(r, "r", 33) && gap(r, "r", 38));
        }
        "alternative_loss" => {
            assert!(gap(r, "old", 6) && !gap(r, "old", 12));
            assert!(gap(r, "p", 18) && !gap(r, "p", 20));
            assert!(r
                .gaps
                .iter()
                .any(|g| g.name == "p" && g.row == 20 && g.may_be_empty));
        }
        "another_choice" => {
            assert!(!gap(r, "p", 12) && gap(r, "p", 13) && !gap(r, "p", 14));
            assert!(gap(r, "p", 23) && !gap(r, "p", 24) && gap(r, "p", 26));
        }
        "carried_out" => {
            assert!(!gap(r, "q", 8) && gap(r, "q", 10));
            assert!(gap(r, "q", 23) && !gap(r, "t", 23) && gap(r, "t", 24));
            assert!(!gap(r, "a", 34) && gap(r, "a", 35) && !gap(r, "q", 35));
        }
        "on_entry" => {
            assert!(gap(r, "p", 3) && !gap(r, "a", 3) && !gap(r, "b", 3));
            assert!(!gap(r, "x", 9) && gap(r, "x", 10));
            assert!(gap(r, "r", 15) && gap(r, "a", 15) && gap(r, "b", 15));
        }
        "paying_visits" => {
            assert!(gap(r, "p", 12) && !gap(r, "p", 13));
            assert!(!gap(r, "a", 22) && !gap(r, "b", 22) && gap(r, "b", 23));
            assert!(gap(r, "r", 23) && !gap(r, "r", 24) && !gap(r, "r", 25));
        }
        "retiring_base" => {
            assert!(!gap(r, "b", 7) && gap(r, "b", 8));
            assert!(gap(r, "b", 17) && !gap(r, "b", 20) && gap(r, "b", 21));
            assert!(!gap(r, "a", 36) && gap(r, "a", 37));
        }
        "tail_mention" => {
            assert!(!gap(r, "a", 9) && gap(r, "a", 10));
            assert!(!gap(r, "a", 19) && gap(r, "a", 24));
            assert!(!gap(r, "a", 33) && gap(r, "a", 34));
        }
        "the_other_arm" => {
            assert!(gap(r, "r", 11) && !gap(r, "r", 12));
            assert!(!gap(r, "r", 14) && !gap(r, "r", 19));
            assert!(gap(r, "t", 14) && gap(r, "t", 19));
        }
        "two_directions" => {
            assert!(!gap(r, "p", 8) && gap(r, "p", 12) && !gap(r, "p", 14));
            assert!(gap(r, "q", 8) && !gap(r, "q", 12) && !gap(r, "q", 14));
            for x in ["p", "q"] {
                assert!(gap(r, x, 26) && gap(r, x, 27) && !gap(r, x, 28));
            }
        }
        "two_strings" => {
            assert!(gap(r, "r", 10) && !gap(r, "r", 11));
            assert!(gap(r, "s", 20) && !gap(r, "s", 21));
        }
        "which_address" => {
            for x in ["a", "b", "d"] {
                assert!(!gap(r, x, 8) && gap(r, x, 9));
            }
            assert!(!gap(r, "input", 16) && gap(r, "p", 16));
            assert!(gap(r, "name", 26));
        }
        "one_call" => {
            assert!(gap(r, "r", 10) && gap(r, "r", 11) && gap(r, "r", 12));
            assert!(gap(r, "r", 17) && gap(r, "r", 24));
        }
        "fresh_only" => {
            assert!(gap(r, "r", 5) && gap(r, "r", 23));
            assert!(gap(r, "r", 16) && gap(r, "r", 17));
            assert!(!gap(r, "p", 15) && !gap(r, "p", 17));
        }
        "at_match" => {
            assert!(gap(r, "r", 7) && gap(r, "r", 16) && gap(r, "r", 24));
        }
        "fresh_if_let" => {
            assert!(gap(r, "r", 10) && gap(r, "a", 10) && !gap(r, "b", 10));
        }
        "opposite_arms" => {
            assert!(gap(r, "r", 10) && !gap(r, "a", 10) && !gap(r, "b", 10));
        }
        "call_on_one" => {
            assert!(gap(r, "s", 8) && !gap(r, "s", 9));
            assert!(gap(r, "s", 14) && !gap(r, "s", 17));
        }
        "call_before_choice" => {
            assert!(gap(r, "s", 8) && !gap(r, "s", 11));
            assert!(gap(r, "s", 18) && !gap(r, "s", 19));
        }
        "wait_in_arm" => {
            for (row, can_read, can_write) in [
                (8, true, false),
                (9, true, false),
                (11, true, true),
                (13, false, false),
                (14, false, false),
                (16, true, true),
                (17, true, true),
            ] {
                let g = r
                    .gaps
                    .iter()
                    .find(|g| g.name == "s" && g.row == row)
                    .unwrap();
                assert_eq!((g.full, g.exclusive), (can_read, can_write));
            }
        }
        "reserved_in_arm" => {
            assert!(gap(r, "v", 8) && gap(r, "v", 16));
            let v = r
                .gaps
                .iter()
                .find(|g| g.name == "v" && g.row == 16)
                .unwrap();
            assert!(!v.exclusive);
            assert!(gap(r, "v", 20) && !gap(r, "word", 20));
        }
        "borrow_result" => {
            assert!(gap(r, "x", 9) && !gap(r, "y", 9) && gap(r, "z", 9));
            assert!(!gap(r, "x", 10) && !gap(r, "z", 11));
        }
        "shared_again" => {
            assert!(gap(r, "x", 8) && gap(r, "y", 8));
            assert!(gap(r, "x", 9) && !gap(r, "x", 10) && gap(r, "s", 19));
        }
        "later_uses" => {
            assert!(!gap(r, "s", 11) && gap(r, "s", 12));
            assert!(gap(r, "z", 17) && gap(r, "z", 18));
        }
        "unit_methods" => {
            assert!(rv.inventory()[3].drawn);
            for (name, row) in [("v", 6), ("s", 12), ("v", 26)] {
                assert!(
                    r.gaps
                        .iter()
                        .find(|g| g.name == name && g.row == row)
                        .unwrap()
                        .exclusive
                );
            }
            assert!(gap(r, "after", 29) && !gap(r, "v", 29));
        }
        "short_cases" => {
            assert!(gap(r, "s", 6) && gap(r, "s", 21));
            assert!(gap(r, "r", 11) && gap(r, "r", 12));
            assert!(gap(r, "r", 16) && gap(r, "x", 16) && gap(r, "y", 16));
        }
        "is_none" => {
            assert!(gap(r, "p", 7) && !gap(r, "s", 7));
            assert!(!gap(r, "p", 8) && gap(r, "after", 8));
        }
        "if_value" => {
            assert!(gap(r, "z", 14) && gap(r, "d", 14));
            assert!(!gap(r, "x", 14) && !gap(r, "y", 14));
            assert!(gap(r, "after", 15) && !gap(r, "d", 15));
        }
        "if_chain" => {
            assert!(!gap(r, "x", 9) && !gap(r, "y", 9));
            assert!(gap(r, "x", 13) && !gap(r, "x", 17));
        }
        "if_subject" => {
            assert!(gap(r, "x", 15) && gap(r, "y", 15));
            assert!(gap(r, "s", 17) && !gap(r, "s", 19));
        }
        "if_bits" => {
            assert!(!gap(r, "x", 7) && gap(r, "y", 7));
            assert!(!gap(r, "y", 10) && !gap(r, "s", 14));
        }
        "if_boundaries" => {
            use rustviz_lib::Notice::{And, IfWildcard};
            let reasons: Vec<_> = rv
                .inventory()
                .iter()
                .filter_map(|v| v.notice.as_ref())
                .collect();
            assert_eq!(reasons, [&IfWildcard, &And]);
            assert!(gap(r, "p", 4) && !gap(r, "s", 4));
            assert!(gap(r, "p", 7) && !gap(r, "p", 8));
            assert!(r.gaps.iter().all(|g| g.row < 11 || g.row >= 20));
            assert!(gap(r, "c", 20) && gap(r, "c", 21));
        }
        "reach" => {
            assert!(r.gaps.is_empty());
            assert!(rv.timeline_panel_string().contains("Arm 3."));
        }
        "anchors" => {
            assert!(gap(r, "x", 5) && gap(r, "x", 19));
            assert!(r.gaps.iter().all(|g| g.row < 12 || g.row > 17));
        }
        "redirect" => {
            assert!(!gap(r, "z", 6) && !gap(r, "z", 13));
            assert!(gap(r, "x", 18) && gap(r, "x", 19));
            assert!(!gap(r, "s", 24) && !gap(r, "s", 28));
            assert!(gap(r, "s", 29) && !gap(r, "fresh", 29));
        }
        "choose_one" => {
            assert!(gap(r, "x", 4) && gap(r, "y", 4));
            assert!(!gap(r, "x", 9) && !gap(r, "y", 9) && gap(r, "z", 9));
            assert!(r.gaps.iter().all(|g| g.name != "z" || g.row >= 9));
        }
        "every_arm" => {
            assert!(gap(r, "z", 10) && !gap(r, "y", 10));
            assert!(gap(r, "z", 18) && !gap(r, "x", 18));
        }
        "smaller_choice" => {
            assert!(gap(r, "z", 9) && !gap(r, "x", 9));
            assert!(gap(r, "w", 15) && gap(r, "z", 19));
        }
        "arm_ends" => {
            assert!(gap(r, "local₁", 6) && gap(r, "local₂", 9));
            assert!(gap(r, "other₁", 17) && gap(r, "other₂", 20));
            for (name, row) in [("local₁", 6), ("local₂", 9), ("other₁", 17), ("other₂", 20)]
            {
                assert!(r.gaps.iter().all(|g| g.name != name || g.row == row));
            }
            assert!(gap(r, "z", 11) && !gap(r, "t", 11));
        }
        "which_number" => {
            assert!(gap(r, "x", 10) && gap(r, "n", 10));
            assert!(gap(r, "k", 15));
        }
        "afterwards" => {
            assert!(gap(r, "z", 5) && !gap(r, "z", 8) && gap(r, "z", 9));
            assert!(gap(r, "z", 17));
        }
        "tagged" => {
            assert!(rv.inventory().iter().all(|e| e.drawn));
            assert!(rv.notes().is_empty());
            assert!(gap(r, "input", 11) && !gap(r, "input", 12));
            assert!(gap(r, "input", 15) && !gap(r, "input", 19));
            assert!(gap(r, "picked", 7) && !gap(r, "x", 7) && !gap(r, "y", 7));
        }
        "two_positions" => {
            assert!(gap(r, "card", 10) && gap(r, "text", 13));
            assert!(!gap(r, "name", 14) && !gap(r, "text", 14));
        }
        "two_sources" => {
            for who in ["heading", "line"] {
                assert!(gap(r, who, 12) && !gap(r, who, 13));
            }
            assert!(gap(r, "month", 13) && !gap(r, "month", 14));
        }
        "next_count" => {
            assert!(!gap(r, "total", 10) && gap(r, "total", 11));
            assert!(!gap(r, "current", 9) && gap(r, "current", 10));
            assert!(gap(r, "next", 10) && !gap(r, "next", 11));
        }
        "old_label" => {
            assert!(gap(r, "label", 8) && !gap(r, "label", 9));
        }
        "first_item" => {
            assert!(gap(r, "name", 11) && !gap(r, "name", 12));
            assert!(gap(r, "words", 12));
        }
        "copied_number" => {
            assert!(gap(r, "number", 8) && gap(r, "values", 8) && gap(r, "i", 8));
        }
        "text_range" => {
            assert!(gap(r, "word", 12) && !gap(r, "word", 13));
            assert!(gap(r, "start", 13) && gap(r, "end", 13));
        }
        "all_the_text" => {
            assert!(gap(r, "word", 10) && !gap(r, "word", 11));
        }
        "update_count" => {
            assert!(!gap(r, "count", 9) && gap(r, "count", 10));
            assert!(gap(r, "c", 10) && !gap(r, "c", 11));
            assert!(!gap(r, "total", 16) && gap(r, "total", 17));
            assert!(gap(r, "q", 17) && !gap(r, "q", 18));
            assert!(!gap(r, "size", 23) && gap(r, "size", 24));
            assert!(gap(r, "view", 24) && !gap(r, "view", 25));
        }
        "first_number" => {
            assert!(!gap(r, "pair", 13) && gap(r, "pair", 14));
            assert!(gap(r, "left", 14) && !gap(r, "left", 15));
        }
        "replace_label" => {
            assert!(gap(r, "r", 9) && !gap(r, "r", 10));
            assert!(!gap(r, "text", 10) && gap(r, "text", 11));
            assert!(gap(r, "next", 11) && !gap(r, "next", 12));
        }
        "unused_id" => {
            assert!(gap(r, "s", 9) && gap(r, "s", 14));
            assert!(gap(r, "p", 14) && !gap(r, "p", 15));
        }
        "choose_reference" => {
            assert!(gap(r, "result", 14) && gap(r, "result", 15));
            assert!(!gap(r, "result", 16));
            assert!(gap(r, "b", 15) && !gap(r, "b", 16));
        }
        "returned_bound" => {
            assert!(gap(r, "text", 8) && gap(r, "text", 9));
            assert!(!gap(r, "text", 10));
            assert!(gap(r, "a", 9) && !gap(r, "a", 10));
        }
        "trimmed" => {
            assert!(gap(r, "word", 6) && !gap(r, "word", 7));
            assert!(gap(r, "line", 6) && !gap(r, "line", 7));
        }
        "length" => {
            assert!(gap(r, "s", 9) && !gap(r, "s", 10));
            assert!(gap(r, "n", 10));
        }
        "trim_receivers" => {
            assert!(gap(r, "view", 13) && !gap(r, "view", 14));
        }
        "other_trim" => {
            assert!(!gap(r, "book", 13) && gap(r, "title", 13));
        }
        "grouped_inputs" => {
            assert!(gap(r, "page", 10) && !gap(r, "page", 11));
            assert!(gap(r, "copy", 18) && !gap(r, "copy", 19));
        }
        "grouped_title" => {
            assert!(gap(r, "title", 17) && !gap(r, "title", 18));
        }
        "grouped_calls" => {
            assert!(gap(r, "view", 15));
            assert!(!gap(r, "view", 16) && !gap(r, "view", 17));
            assert!(!gap(r, "r", 22) && gap(r, "r", 26));
            assert!(!r
                .gaps
                .iter()
                .any(|g| g.name == "r" && matches!(g.row, 21 | 27)));
        }
        "grouped_clone" => {
            assert!(gap(r, "text", 7) && !gap(r, "text", 8));
        }
        "two_changes" => {
            for name in ["r", "q"] {
                assert!(gap(r, name, 12));
                assert!(!gap(r, name, 13));
            }
            assert!(gap(r, "copy", 19) && !gap(r, "copy", 20));
        }
        "during_push" => {
            assert!(gap(r, "first", 10) && !gap(r, "first", 12));
            assert!(gap(r, "left", 20) && !gap(r, "left", 22));
            assert!(gap(r, "right", 24));
        }
        "choose_then_borrow" => {
            assert!(gap(r, "line", 20) && !gap(r, "line", 21));
        }
        "braces" => {
            assert!(gap(r, "right", 7) && !gap(r, "x", 10));
            assert!(gap(r, "c", 36));
            assert!(!r.gaps.iter().any(|g| g.row == 35));
        }
        "branch_positions" => {
            assert!(gap(r, "u", 5) && gap(r, "x", 11));
            assert!(gap(r, "s", 18) && !gap(r, "s", 21) && gap(r, "a", 21));
            for row in [26, 27, 35, 36] {
                assert!(!gap(r, "x", row));
            }
        }
        "messages" => {
            assert!(gap(r, "text", 4) && !gap(r, "text", 9));
            assert!(!gap(r, "s", 4) && gap(r, "s", 9) && gap(r, "s", 12));
            assert!(gap(r, "line", 21) && gap(r, "line", 22));
        }
        "order_of_arms" => {
            assert!(gap(r, "a", 11));
            assert!(!gap(r, "x", 11) && !gap(r, "y", 11));
            assert!(!gap(r, "a", 12));
        }
        "remaining" => {
            assert!(gap(r, "s", 8) && !gap(r, "s", 9));
            assert!(!gap(r, "s", 16) && !gap(r, "t", 16));
            assert!(gap(r, "s", 21) && gap(r, "s", 22));
        }
        "destinations" => {
            assert!(gap(r, "s", 11) && !gap(r, "s", 12));
            assert!(!gap(r, "x", 11) && !gap(r, "y", 11));
            assert!(!gap(r, "x", 20) && gap(r, "x", 21));
        }
        "numbers_and_letters" => {
            assert!(!gap(r, "s", 9));
            assert!(!gap(r, "s", 18) && !gap(r, "t", 18));
            assert!(!gap(r, "s", 26));
        }
        "within" => {
            assert!(!gap(r, "x", 13) && !gap(r, "x", 21));
        }
        "computed" => {
            assert!(!gap(r, "a", 10) && !gap(r, "b", 10));
            assert!(gap(r, "h", 16) && !gap(r, "t", 16));
            assert!(!gap(r, "s", 23) && !gap(r, "t", 23));
        }
        "eight" => {
            assert!(!gap(r, "s", 14));
        }
        "only_a_place" => {
            assert!(gap(r, "p", 6) && gap(r, "p", 12) && gap(r, "p", 23));
        }
        "one_reservation" => {
            assert!(gap(r, "first", 7) && !gap(r, "copy", 10));
            assert!(gap(r, "first", 17) && !gap(r, "copy", 20));
        }
        "detached" => {
            for after in [9, 10, 22] {
                assert!(gap(r, "s", after) && !gap(r, "old", after));
            }
            assert!(!r.gaps.iter().any(|g| g.row == 21));
        }
        "which_write" => {
            assert!(gap(r, "old", 6) && !gap(r, "old", 9));
            assert!(gap(r, "old", 17) && !gap(r, "old", 20));
            assert!(gap(r, "old", 25) && gap(r, "copy", 25));
            assert!(!gap(r, "old", 28) && !gap(r, "copy", 28));
        }
        "passing_it_on" => {
            // The extra braces put a reborrow in temporary storage.
            assert!(gap(r, "r", 9) && gap(r, "r", 14));
            assert!(!gap(r, "n", 20) && gap(r, "n", 22));
            assert!(!gap(r, "u", 29) && gap(r, "u", 31));
            assert!(!gap(r, "n", 40) && gap(r, "n", 41));
        }
        "after_the_ring" => {
            assert!(!gap(r, "price", 13));
            for row in [8, 18, 25, 32] {
                assert!(gap(r, "price", row));
            }
        }
        "separate_functions" => {
            assert!(gap(r, "p", 5) && gap(r, "p", 32));
        }
        "call_and_test" => {
            assert!(gap(r, "s", 7) && !gap(r, "s", 9));
            assert!(gap(r, "r", 16) && !gap(r, "r", 19));
        }
        "join_and_store" => {
            assert!(gap(r, "r", 8) && !gap(r, "r", 11));
            assert!(gap(r, "r", 20) && !gap(r, "r", 23));
        }
        "grouped_number" => {
            assert!(gap(r, "page", 14) && gap(r, "n", 22));
        }
        "when_to_drop" => {
            assert!(!gap(r, "s", 8) && gap(r, "book", 9) && !gap(r, "s", 22));
        }
        "old_address" => {
            assert!(gap(r, "old", 4) && !gap(r, "old", 11));
            assert!(gap(r, "old", 21) && !gap(r, "old", 24));
        }
        "ink_on_arms" => {
            assert!(gap(r, "book", 9) && !gap(r, "book", 13));
            assert!(gap(r, "book", 18) && !gap(r, "book", 20));
        }
        "waiting_for_let" => {
            assert!(gap(r, "book", 12) && !gap(r, "book", 13));
            assert!(!gap(r, "book", 21) && gap(r, "book", 24));
        }
        "a_reserved_borrow" => {
            assert!(gap(r, "old", 6) && !gap(r, "old", 10) && gap(r, "v", 10));
            assert!(rv.timeline_panel_string().contains(
                "push borrows v mutably for the call. That borrow ends when push returns."
            ));
        }
        "keeping_the_test" => {
            assert!(!r.gaps.iter().any(|g| g.name == "side"));
            assert!(gap(r, "page", 15) && !gap(r, "old", 26));
        }
        "one_join" => {
            assert!(gap(r, "n", 8) && gap(r, "c", 16));
        }
        "join_twice" => {
            assert!(gap(r, "n", 12));
        }
        "eight_values" => {
            assert!(gap(r, "n", 13));
        }
        "short_calculation" => {
            assert!(gap(r, "n", 4) && gap(r, "m", 4) && gap(r, "n", 8));
        }
        "no_new_value" => {
            assert!(gap(r, "s", 6) && !gap(r, "s", 8) && !gap(r, "s", 9));
        }
        "only_a_test" => {
            assert!(r.gaps.is_empty());
            assert_eq!(
                rv.timeline_panel_string()
                    .matches(r#"data-rv-drop="true""#)
                    .count(),
                3
            );
        }
        "middle_choice" => {
            assert!(gap(r, "n", 10) && gap(r, "n", 20));
        }
        "shared_height" => {
            assert!(gap(r, "s", 14) && !gap(r, "s", 15));
        }
        "just_a_name" => {
            assert!(!gap(r, "n", 5) && !gap(r, "n", 8) && !gap(r, "s", 8));
            assert!(gap(r, "n", 15) && !gap(r, "s", 15));
        }
        "already_gone" => {
            for row in [5, 6, 12, 15] {
                assert!(!gap(r, "s", row));
            }
            assert!(gap(r, "s", 18) && gap(r, "s", 19));
            assert!(rv
                .timeline_panel_string()
                .contains("This pattern doesn’t read s."));
        }
        "still_needed" => {
            for (row, can) in [
                (5, false),
                (6, true),
                (11, false),
                (12, false),
                (13, true),
                (14, true),
            ] {
                let s = r
                    .gaps
                    .iter()
                    .find(|g| g.name == "s" && g.row == row)
                    .unwrap();
                assert!(s.full);
                assert_eq!(s.exclusive, can);
            }
        }
        "give_it_a_value" => {
            assert!(
                !gap(r, "s", 5)
                    && !gap(r, "s", 7)
                    && gap(r, "s", 9)
                    && gap(r, "s", 11)
                    && gap(r, "s", 14)
            );
        }
        "once_more" => {
            assert!(!gap(r, "s", 7) && !gap(r, "s", 9) && gap(r, "s", 10) && gap(r, "s", 12));
        }
        "the_only_arm" => {
            assert!(gap(r, "n", 11) && !gap(r, "s", 11) && !gap(r, "t", 11));
        }
        "another_name" => {
            for name in ["r", "q", "s"] {
                assert!(gap(r, name, 7) && gap(r, name, 12) && !gap(r, name, 13));
            }
            for row in 7..=12 {
                let s = r
                    .gaps
                    .iter()
                    .find(|g| g.name == "s" && g.row == row)
                    .unwrap();
                assert_eq!(s.exclusive, matches!(row, 9 | 11 | 12));
            }
        }
        "through_a_group" => {
            assert!(gap(r, "a", 8) && !gap(r, "a", 9) && gap(r, "b", 11) && gap(r, "b", 12));
        }
        "only_the_name" => {
            use rustviz_lib::Notice::*;
            assert_eq!(
                rv.inventory()
                    .iter()
                    .filter_map(|x| x.notice.as_ref())
                    .collect::<Vec<_>>(),
                [&WildSubject, &IfWildcard, &WildValue]
            );
            assert!(!gap(r, "s", 19));
        }
        "mention" => {
            assert!(!gap(r, "s", 5) && !gap(r, "s", 29));
            assert!(rv.inventory()[2].drawn);
            assert!(!gap(r, "n", 9) && !gap(r, "n", 10) && !gap(r, "s", 10));
            assert!(r.gaps.iter().all(|g| g.row < 12 || g.row > 26));
        }
        "causes" => {
            assert!(!gap(r, "s", 11) && !gap(r, "s", 20) && !gap(r, "s", 29));
            assert!(gap(r, "s", 18));
        }
        "frontiers" => {
            assert!(gap(r, "x", 7));
            assert!(!gap(r, "x", 9) && !gap(r, "x", 10));
            assert!(!gap(r, "x", 16) && gap(r, "y", 16));
            assert!(gap(r, "x", 18) && !gap(r, "y", 18));
            assert!(!gap(r, "x", 19) && !gap(r, "y", 19));
            assert!(gap(r, "t", 26) && !gap(r, "y", 26));
            assert!(gap(r, "x", 28) && gap(r, "y", 28));
        }
        "perhaps" => {
            assert!(gap(r, "s", 5));
            assert!(!gap(r, "s", 6));
            assert!(!gap(r, "s", 7));
            assert!(!gap(r, "s", 12));
        }
        "successive" => {
            assert!(gap(r, "s", 4));
            for row in 5..=8 {
                assert!(!gap(r, "s", row));
            }
            assert!(gap(r, "t", 5) && !gap(r, "t", 6));
            assert!(gap(r, "u", 6) && !gap(r, "u", 7));
        }
        "inside" => {
            assert!(gap(r, "x", 8));
            assert!(!gap(r, "y", 9));
            assert!(!gap(r, "x", 11) && !gap(r, "y", 11));
            assert!(gap(r, "s", 18) && !gap(r, "s", 20));
        }
        "refill" => {
            assert!(!gap(r, "s", 8) && gap(r, "s", 7));
            assert!(gap(r, "s", 18));
            assert!(!gap(r, "s", 25) && gap(r, "s", 26));
        }
        "groups" => {
            assert_eq!(rv.author_warnings().len(), 11);
            assert!(gap(r, "x", 9));
            assert!(!gap(r, "s", 23));
            assert!(gap(r, "x", 28));
            assert!(gap(r, "q", 39));
            assert!(!r
                .gaps
                .iter()
                .any(|g| matches!(g.name.as_str(), "old" | "both" | "trash" | "i")));
        }
        "neighbors" => {
            assert_eq!(rv.author_warnings().len(), 1);
            assert_eq!(rv.author_warnings()[0].0, 7);
            assert!(gap(r, "s", 12));
            assert!(!gap(r, "s", 14));
            assert!(!r.gaps.iter().any(|g| g.row == 13), "inside a comment");
            assert_eq!(rv.notes().len(), 1);
            assert!(rv.notes()[0].ends_with("one line: `busy`."));
            assert!(rv.code_panel_string().contains("flow"));
            assert!(rv
                .code_panel_string()
                .contains("Lines 3 to 5 not shown: `hidden`."));
        }
        "order" => {
            let src = include_str!("../../rustviz-plugin/steps/4/order.rs");
            let left = src.find("a; a = b").unwrap() + 2;
            let right = src.find("b; b = t").unwrap() + 2;
            for (name, expected) in [
                ("a", [false, true]),
                ("b", [true, false]),
                ("t", [true, true]),
            ] {
                let edits = r
                    .gaps
                    .iter()
                    .filter(|g| g.name == name && g.row == 4)
                    .filter_map(|g| Some((g.inline?, g.full)))
                    .collect::<Vec<_>>();
                assert_eq!(edits, [(left, expected[0]), (right, expected[1])]);
            }
            assert!(!gap(r, "t", 4));
            assert!(gap(r, "a", 4) && gap(r, "b", 4));
        }
        _ => {}
    }
}

#[test]
fn moves_and_omissions_reach_the_library() {
    let examples = [
        (
            "options",
            include_str!("../../rustviz-plugin/steps/142/options.rs"),
            (18, 0, 12),
        ),
        (
            "signals",
            include_str!("../../rustviz-plugin/steps/142/signals.rs"),
            (26, 0, 0),
        ),
        (
            "postage",
            include_str!("../../rustviz-plugin/steps/142/postage.rs"),
            (24, 0, 0),
        ),
        (
            "thresholds",
            include_str!("../../rustviz-plugin/steps/142/thresholds.rs"),
            (5, 0, 9),
        ),
        (
            "outstanding",
            include_str!("../../rustviz-plugin/steps/142/outstanding.rs"),
            (9, 0, 0),
        ),
        (
            "folds",
            include_str!("../../rustviz-plugin/steps/142/folds.rs"),
            (11, 0, 0),
        ),
        (
            "angles",
            include_str!("../../rustviz-plugin/steps/142/angles.rs"),
            (15, 0, 1),
        ),
        (
            "surround",
            include_str!("../../rustviz-plugin/steps/142/surround.rs"),
            (23, 0, 0),
        ),
        (
            "ranges",
            include_str!("../../rustviz-plugin/steps/141/ranges.rs"),
            (30, 0, 2),
        ),
        (
            "intervals",
            include_str!("../../rustviz-plugin/steps/141/intervals.rs"),
            (22, 0, 1),
        ),
        (
            "indexed",
            include_str!("../../rustviz-plugin/steps/141/indexed.rs"),
            (20, 0, 3),
        ),
        (
            "edges",
            include_str!("../../rustviz-plugin/steps/141/edges.rs"),
            (21, 0, 9),
        ),
        (
            "lineage",
            include_str!("../../rustviz-plugin/steps/140/lineage.rs"),
            (24, 0, 1),
        ),
        (
            "seals",
            include_str!("../../rustviz-plugin/steps/140/seals.rs"),
            (23, 0, 2),
        ),
        (
            "packs",
            include_str!("../../rustviz-plugin/steps/140/packs.rs"),
            (24, 0, 3),
        ),
        (
            "handles",
            include_str!("../../rustviz-plugin/steps/140/handles.rs"),
            (21, 0, 3),
        ),
        (
            "layers",
            include_str!("../../rustviz-plugin/steps/140/layers.rs"),
            (24, 0, 3),
        ),
        (
            "covers",
            include_str!("../../rustviz-plugin/steps/140/covers.rs"),
            (14, 0, 0),
        ),
        (
            "from_calls",
            include_str!("../../rustviz-plugin/steps/139/from_calls.rs"),
            (18, 0, 0),
        ),
        (
            "from_constructors",
            include_str!("../../rustviz-plugin/steps/139/from_constructors.rs"),
            (16, 0, 1),
        ),
        (
            "other_issue",
            include_str!("../../rustviz-plugin/steps/139/other_issue.rs"),
            (7, 0, 0),
        ),
        (
            "by_address",
            include_str!("../../rustviz-plugin/steps/137/by_address.rs"),
            (23, 0, 0),
        ),
        (
            "coupled",
            include_str!("../../rustviz-plugin/steps/137/coupled.rs"),
            (9, 0, 0),
        ),
        (
            "successive_demands",
            include_str!("../../rustviz-plugin/steps/136/successive_demands.rs"),
            (7, 0, 0),
        ),
        (
            "shorter",
            include_str!("../../rustviz-plugin/steps/135/shorter.rs"),
            (7, 0, 0),
        ),
        (
            "enum_data",
            include_str!("../../rustviz-plugin/steps/134/enum_data.rs"),
            (1, 0, 0),
        ),
        (
            "pointed_test",
            include_str!("../../rustviz-plugin/steps/133/pointed_test.rs"),
            (9, 0, 0),
        ),
        (
            "starred",
            include_str!("../../rustviz-plugin/steps/132/starred.rs"),
            (9, 0, 0),
        ),
        (
            "inspect_option",
            include_str!("../../rustviz-plugin/steps/131/inspect_option.rs"),
            (7, 0, 0),
        ),
        (
            "reached",
            include_str!("../../rustviz-plugin/steps/131/reached.rs"),
            (7, 0, 0),
        ),
        (
            "scrutinize",
            include_str!("../../rustviz-plugin/steps/131/scrutinize.rs"),
            (7, 0, 0),
        ),
        (
            "beside",
            include_str!("../../rustviz-plugin/steps/130/beside.rs"),
            (6, 0, 0),
        ),
        (
            "borrowed_titles",
            include_str!("../../rustviz-plugin/steps/130/borrowed_titles.rs"),
            (8, 0, 0),
        ),
        (
            "waiting_arms",
            include_str!("../../rustviz-plugin/steps/130/waiting_arms.rs"),
            (6, 0, 0),
        ),
        (
            "envelopes",
            include_str!("../../rustviz-plugin/steps/113/envelopes.rs"),
            (8, 0, 0),
        ),
        (
            "tariff",
            include_str!("../../rustviz-plugin/steps/113/tariff.rs"),
            (9, 0, 0),
        ),
        (
            "postcards",
            include_str!("../../rustviz-plugin/steps/113/postcards.rs"),
            (7, 0, 0),
        ),
        (
            "subtests",
            include_str!("../../rustviz-plugin/steps/113/subtests.rs"),
            (1, 0, 2),
        ),
        (
            "outcomes",
            include_str!("../../rustviz-plugin/steps/112/outcomes.rs"),
            (5, 0, 1),
        ),
        (
            "arms",
            include_str!("../../rustviz-plugin/steps/111/arms.rs"),
            (11, 0, 0),
        ),
        (
            "catalogue",
            include_str!("../../rustviz-plugin/steps/110/catalogue.rs"),
            (12, 0, 0),
        ),
        (
            "return_a_book",
            include_str!("../../rustviz-plugin/steps/90/return_a_book.rs"),
            (2, 0, 0),
        ),
        (
            "two_moves",
            include_str!("../../rustviz-plugin/steps/90/two_moves.rs"),
            (4, 0, 0),
        ),
        (
            "borrow_a_book",
            include_str!("../../rustviz-plugin/steps/90/borrow_a_book.rs"),
            (2, 0, 0),
        ),
        (
            "close_the_library",
            include_str!("../../rustviz-plugin/steps/90/close_the_library.rs"),
            (3, 0, 0),
        ),
        (
            "one_helper",
            include_str!("../../rustviz-plugin/steps/90/one_helper.rs"),
            (2, 1, 0),
        ),
        (
            "braces",
            include_str!("../../rustviz-plugin/steps/21/braces.rs"),
            (6, 0, 0),
        ),
        (
            "branch_positions",
            include_str!("../../rustviz-plugin/steps/21/positions.rs"),
            (6, 0, 0),
        ),
        (
            "parallel_calls",
            include_str!("../../rustviz-plugin/steps/21/parallel_calls.rs"),
            (2, 0, 0),
        ),
        (
            "read_again",
            include_str!("../../rustviz-plugin/steps/27/read_again.rs"),
            (3, 0, 0),
        ),
        (
            "pair_of_names",
            include_str!("../../rustviz-plugin/steps/27/pair_of_names.rs"),
            (3, 0, 0),
        ),
        (
            "arm_entrances",
            include_str!("../../rustviz-plugin/steps/27/arm_entrances.rs"),
            (4, 0, 0),
        ),
        (
            "middle_way",
            include_str!("../../rustviz-plugin/steps/27/middle_way.rs"),
            (2, 0, 0),
        ),
        (
            "one_of_three",
            include_str!("../../rustviz-plugin/steps/27/one_of_three.rs"),
            (2, 0, 0),
        ),
        (
            "two_tests",
            include_str!("../../rustviz-plugin/steps/27/two_tests.rs"),
            (4, 0, 0),
        ),
        (
            "reborrow",
            include_str!("../../rustviz-plugin/steps/27/reborrow.rs"),
            (4, 0, 0),
        ),
        (
            "borrow_test",
            include_str!("../../rustviz-plugin/steps/27/borrow_test.rs"),
            (4, 0, 0),
        ),
        (
            "branch_same_owner",
            include_str!("../../rustviz-plugin/steps/27/same_owner.rs"),
            (4, 0, 0),
        ),
        (
            "borrow_local",
            include_str!("../../rustviz-plugin/steps/27/borrow_local.rs"),
            (4, 0, 0),
        ),
        (
            "still_checked",
            include_str!("../../rustviz-plugin/steps/27/still_checked.rs"),
            (4, 0, 0),
        ),
        (
            "more_choices",
            include_str!("../../rustviz-plugin/steps/27/more_choices.rs"),
            (3, 0, 0),
        ),
        (
            "on_skip",
            include_str!("../../rustviz-plugin/steps/26/on_skip.rs"),
            (2, 0, 0),
        ),
        (
            "same_reader",
            include_str!("../../rustviz-plugin/steps/26/same_reader.rs"),
            (3, 0, 0),
        ),
        (
            "left_first",
            include_str!("../../rustviz-plugin/steps/26/left_first.rs"),
            (3, 0, 0),
        ),
        (
            "another_borrow",
            include_str!("../../rustviz-plugin/steps/26/another_borrow.rs"),
            (2, 0, 0),
        ),
        (
            "changed",
            include_str!("../../rustviz-plugin/steps/26/changed.rs"),
            (2, 0, 0),
        ),
        (
            "two_reasons",
            include_str!("../../rustviz-plugin/steps/26/two_reasons.rs"),
            (3, 0, 0),
        ),
        (
            "different_lines",
            include_str!("../../rustviz-plugin/steps/26/different_lines.rs"),
            (3, 0, 0),
        ),
        (
            "supply_limits",
            include_str!("../../rustviz-plugin/steps/26/supply_limits.rs"),
            (4, 0, 0),
        ),
        (
            "replace_a_value",
            include_str!("../../rustviz-plugin/steps/29/replace_a_value.rs"),
            (1, 0, 0),
        ),
        (
            "close_a_local",
            include_str!("../../rustviz-plugin/steps/29/close_a_local.rs"),
            (1, 0, 0),
        ),
        (
            "first_store",
            include_str!("../../rustviz-plugin/steps/29/first_store.rs"),
            (3, 0, 0),
        ),
        (
            "first_receipt",
            include_str!("../../rustviz-plugin/steps/29/first_receipt.rs"),
            (2, 0, 0),
        ),
        (
            "vacant_again",
            include_str!("../../rustviz-plugin/steps/29/vacant_again.rs"),
            (2, 0, 0),
        ),
        (
            "may_have_one",
            include_str!("../../rustviz-plugin/steps/29/may_have_one.rs"),
            (2, 0, 0),
        ),
        (
            "matched_value",
            include_str!("../../rustviz-plugin/steps/29/matched_value.rs"),
            (2, 0, 0),
        ),
        (
            "replace_number",
            include_str!("../../rustviz-plugin/steps/29/replace_number.rs"),
            (2, 0, 0),
        ),
        (
            "earlier_choice",
            include_str!("../../rustviz-plugin/steps/29/earlier_choice.rs"),
            (1, 0, 0),
        ),
        (
            "change_in_arm",
            include_str!("../../rustviz-plugin/steps/29/change_in_arm.rs"),
            (3, 0, 0),
        ),
        (
            "after_show",
            include_str!("../../rustviz-plugin/steps/29/after_show.rs"),
            (2, 0, 0),
        ),
        (
            "which_calls",
            include_str!("../../rustviz-plugin/steps/30/which_calls.rs"),
            (6, 0, 1),
        ),
        (
            "take_a_choice",
            include_str!("../../rustviz-plugin/steps/30/take_a_choice.rs"),
            (3, 0, 0),
        ),
        (
            "two_arguments",
            include_str!("../../rustviz-plugin/steps/30/two_arguments.rs"),
            (2, 0, 0),
        ),
        (
            "refill_argument",
            include_str!("../../rustviz-plugin/steps/30/refill_argument.rs"),
            (2, 0, 0),
        ),
        (
            "earlier_input",
            include_str!("../../rustviz-plugin/steps/30/earlier_input.rs"),
            (3, 0, 0),
        ),
        (
            "argument_then_drop",
            include_str!("../../rustviz-plugin/steps/30/argument_then_drop.rs"),
            (2, 0, 0),
        ),
        (
            "literal_input",
            include_str!("../../rustviz-plugin/steps/30/literal_input.rs"),
            (3, 0, 0),
        ),
        (
            "return_argument",
            include_str!("../../rustviz-plugin/steps/30/return_argument.rs"),
            (3, 0, 0),
        ),
        (
            "maker_input",
            include_str!("../../rustviz-plugin/steps/30/maker_input.rs"),
            (3, 0, 0),
        ),
        (
            "borrow_in_input",
            include_str!("../../rustviz-plugin/steps/30/borrow_in_input.rs"),
            (3, 0, 0),
        ),
        (
            "one_row_arguments",
            include_str!("../../rustviz-plugin/steps/30/one_row_arguments.rs"),
            (3, 0, 0),
        ),
        (
            "nested_choice_arguments",
            include_str!("../../rustviz-plugin/steps/30/nested_choice_arguments.rs"),
            (3, 0, 0),
        ),
        (
            "missing_book",
            include_str!("../../rustviz-plugin/steps/30/missing_book.rs"),
            (2, 0, 0),
        ),
        (
            "kept_value",
            include_str!("../../rustviz-plugin/steps/29/kept_value.rs"),
            (4, 0, 0),
        ),
        (
            "last_on_a_leg",
            include_str!("../../rustviz-plugin/steps/29/last_on_a_leg.rs"),
            (3, 0, 0),
        ),
        (
            "one_verb",
            include_str!("../../rustviz-plugin/steps/29/one_verb.rs"),
            (3, 0, 0),
        ),
        (
            "may_change",
            include_str!("../../rustviz-plugin/steps/29/may_change.rs"),
            (4, 0, 0),
        ),
        (
            "where_q_came_from",
            include_str!("../../rustviz-plugin/steps/29/where_q_came_from.rs"),
            (3, 0, 0),
        ),
        (
            "waiting_copy",
            include_str!("../../rustviz-plugin/steps/29/waiting_copy.rs"),
            (2, 0, 0),
        ),
        (
            "after_the_block",
            include_str!("../../rustviz-plugin/steps/29/after_the_block.rs"),
            (3, 0, 0),
        ),
        (
            "two_places",
            include_str!("../../rustviz-plugin/steps/29/two_places.rs"),
            (4, 0, 0),
        ),
        (
            "when_s_changes",
            include_str!("../../rustviz-plugin/steps/29/when_s_changes.rs"),
            (4, 0, 0),
        ),
        (
            "with_a_field",
            include_str!("../../rustviz-plugin/steps/29/with_a_field.rs"),
            (4, 0, 0),
        ),
        (
            "a_column_for_the_result",
            include_str!("../../rustviz-plugin/steps/29/a_column_for_the_result.rs"),
            (3, 0, 0),
        ),
        (
            "starts_empty",
            include_str!("../../rustviz-plugin/steps/29/starts_empty.rs"),
            (2, 0, 0),
        ),
        (
            "flip",
            include_str!("../../rustviz-plugin/steps/29/flip.rs"),
            (3, 0, 0),
        ),
        (
            "count_again",
            include_str!("../../rustviz-plugin/steps/29/count_again.rs"),
            (2, 0, 0),
        ),
        (
            "ticket_back",
            include_str!("../../rustviz-plugin/steps/29/ticket_back.rs"),
            (2, 0, 0),
        ),
        (
            "two_rows",
            include_str!("../../rustviz-plugin/steps/29/two_rows.rs"),
            (2, 0, 0),
        ),
        (
            "until_its_turn",
            include_str!("../../rustviz-plugin/steps/29/until_its_turn.rs"),
            (3, 0, 0),
        ),
        (
            "two_waiting",
            include_str!("../../rustviz-plugin/steps/29/two_waiting.rs"),
            (3, 0, 0),
        ),
        (
            "after_s_moves",
            include_str!("../../rustviz-plugin/steps/29/after_s_moves.rs"),
            (2, 0, 0),
        ),
        (
            "which_assignment",
            include_str!("../../rustviz-plugin/steps/29/which_assignment.rs"),
            (2, 0, 0),
        ),
        (
            "in_an_argument",
            include_str!("../../rustviz-plugin/steps/29/in_an_argument.rs"),
            (6, 0, 0),
        ),
        (
            "only_a_place",
            include_str!("../../rustviz-plugin/steps/36/only_a_place.rs"),
            (4, 0, 0),
        ),
        (
            "one_reservation",
            include_str!("../../rustviz-plugin/steps/36/one_reservation.rs"),
            (3, 0, 0),
        ),
        (
            "detached",
            include_str!("../../rustviz-plugin/steps/36/detached.rs"),
            (3, 0, 0),
        ),
        (
            "which_write",
            include_str!("../../rustviz-plugin/steps/36/which_write.rs"),
            (4, 0, 0),
        ),
        (
            "passing_it_on",
            include_str!("../../rustviz-plugin/steps/36/passing_it_on.rs"),
            (6, 0, 0),
        ),
        (
            "after_both",
            include_str!("../../rustviz-plugin/steps/67/after_both.rs"),
            (3, 0, 0),
        ),
        (
            "both_choices",
            include_str!("../../rustviz-plugin/steps/67/both_choices.rs"),
            (4, 0, 0),
        ),
        (
            "alternative_loss",
            include_str!("../../rustviz-plugin/steps/67/alternative_loss.rs"),
            (3, 0, 0),
        ),
        (
            "another_choice",
            include_str!("../../rustviz-plugin/steps/67/another_choice.rs"),
            (3, 0, 0),
        ),
        (
            "carried_out",
            include_str!("../../rustviz-plugin/steps/67/carried_out.rs"),
            (3, 0, 0),
        ),
        (
            "on_entry",
            include_str!("../../rustviz-plugin/steps/67/on_entry.rs"),
            (3, 0, 0),
        ),
        (
            "paying_visits",
            include_str!("../../rustviz-plugin/steps/67/paying_visits.rs"),
            (4, 0, 0),
        ),
        (
            "retiring_base",
            include_str!("../../rustviz-plugin/steps/67/retiring_base.rs"),
            (3, 0, 0),
        ),
        (
            "tail_mention",
            include_str!("../../rustviz-plugin/steps/67/tail_mention.rs"),
            (3, 0, 0),
        ),
        (
            "the_other_arm",
            include_str!("../../rustviz-plugin/steps/67/the_other_arm.rs"),
            (2, 0, 0),
        ),
        (
            "two_directions",
            include_str!("../../rustviz-plugin/steps/67/two_directions.rs"),
            (2, 0, 0),
        ),
        (
            "two_strings",
            include_str!("../../rustviz-plugin/steps/67/two_strings.rs"),
            (2, 0, 0),
        ),
        (
            "which_address",
            include_str!("../../rustviz-plugin/steps/67/which_address.rs"),
            (3, 0, 0),
        ),
        (
            "entrances",
            include_str!("../../rustviz-plugin/steps/68/entrances.rs"),
            (5, 0, 0),
        ),
        (
            "at_the_switch",
            include_str!("../../rustviz-plugin/steps/68/at_the_switch.rs"),
            (2, 0, 0),
        ),
        (
            "at_the_desk",
            include_str!("../../rustviz-plugin/steps/68/at_the_desk.rs"),
            (1, 0, 0),
        ),
        (
            "the_middle_arm",
            include_str!("../../rustviz-plugin/steps/68/the_middle_arm.rs"),
            (1, 0, 0),
        ),
        (
            "longer",
            include_str!("../../rustviz-plugin/steps/68/longer.rs"),
            (2, 0, 0),
        ),
        (
            "changed_base",
            include_str!("../../rustviz-plugin/steps/68/changed_base.rs"),
            (4, 0, 0),
        ),
        (
            "two_intervals",
            include_str!("../../rustviz-plugin/steps/68/two_intervals.rs"),
            (3, 0, 0),
        ),
        (
            "caller_lifetime",
            include_str!("../../rustviz-plugin/steps/68/caller_lifetime.rs"),
            (5, 0, 0),
        ),
        (
            "renewed",
            include_str!("../../rustviz-plugin/steps/68/renewed.rs"),
            (4, 0, 0),
        ),
        (
            "teams",
            include_str!("../../rustviz-plugin/steps/68/teams.rs"),
            (1, 0, 0),
        ),
        (
            "several_ends",
            include_str!("../../rustviz-plugin/steps/68/several_ends.rs"),
            (5, 0, 0),
        ),
        (
            "same_end",
            include_str!("../../rustviz-plugin/steps/68/same_end.rs"),
            (4, 0, 0),
        ),
        (
            "shared_obstacle",
            include_str!("../../rustviz-plugin/steps/68/shared_obstacle.rs"),
            (3, 0, 0),
        ),
        (
            "still_points",
            include_str!("../../rustviz-plugin/steps/68/still_points.rs"),
            (2, 0, 0),
        ),
        (
            "separate_needs",
            include_str!("../../rustviz-plugin/steps/68/separate_needs.rs"),
            (6, 0, 0),
        ),
        (
            "repeated_borrow",
            include_str!("../../rustviz-plugin/steps/68/repeated_borrow.rs"),
            (5, 0, 0),
        ),
        (
            "direct_order",
            include_str!("../../rustviz-plugin/steps/68/direct_order.rs"),
            (3, 0, 0),
        ),
        (
            "reserving",
            include_str!("../../rustviz-plugin/steps/68/reserving.rs"),
            (5, 0, 0),
        ),
        (
            "on_leaving",
            include_str!("../../rustviz-plugin/steps/68/on_leaving.rs"),
            (7, 0, 0),
        ),
        (
            "closing",
            include_str!("../../rustviz-plugin/steps/68/closing.rs"),
            (11, 0, 0),
        ),
        (
            "objections",
            include_str!("../../rustviz-plugin/steps/68/objections.rs"),
            (6, 0, 0),
        ),
        (
            "competing",
            include_str!("../../rustviz-plugin/steps/68/competing.rs"),
            (5, 0, 0),
        ),
        (
            "same_line",
            include_str!("../../rustviz-plugin/steps/68/same_line.rs"),
            (4, 0, 0),
        ),
        (
            "old_title",
            include_str!("../../rustviz-plugin/steps/68/old_title.rs"),
            (2, 0, 0),
        ),
        (
            "new_pen",
            include_str!("../../rustviz-plugin/steps/68/new_pen.rs"),
            (1, 0, 0),
        ),
        (
            "two_names",
            include_str!("../../rustviz-plugin/steps/68/two_names.rs"),
            (2, 0, 0),
        ),
        (
            "two_calls",
            include_str!("../../rustviz-plugin/steps/68/two_calls.rs"),
            (2, 0, 0),
        ),
        (
            "base_ends",
            include_str!("../../rustviz-plugin/steps/70/base_ends.rs"),
            (5, 0, 0),
        ),
        (
            "block_pointer",
            include_str!("../../rustviz-plugin/steps/70/block_pointer.rs"),
            (5, 0, 0),
        ),
        (
            "mentioned_pointer",
            include_str!("../../rustviz-plugin/steps/70/mentioned_pointer.rs"),
            (5, 0, 0),
        ),
        (
            "more_pointers",
            include_str!("../../rustviz-plugin/steps/70/more_pointers.rs"),
            (6, 0, 0),
        ),
        (
            "one_arm_only",
            include_str!("../../rustviz-plugin/steps/70/one_arm_only.rs"),
            (6, 0, 0),
        ),
        (
            "pointer_choice",
            include_str!("../../rustviz-plugin/steps/70/pointer_choice.rs"),
            (5, 0, 0),
        ),
        (
            "projected_test",
            include_str!("../../rustviz-plugin/steps/70/projected_test.rs"),
            (5, 0, 0),
        ),
        (
            "targets",
            include_str!("../../rustviz-plugin/steps/70/targets.rs"),
            (5, 0, 0),
        ),
        (
            "after_the_ring",
            include_str!("../../rustviz-plugin/steps/38/after_the_ring.rs"),
            (5, 0, 0),
        ),
        (
            "read_aloud",
            include_str!("../../rustviz-plugin/steps/42/read_aloud.rs"),
            (1, 0, 0),
        ),
        (
            "two_letters",
            include_str!("../../rustviz-plugin/steps/42/two_letters.rs"),
            (4, 0, 0),
        ),
        (
            "print_twice",
            include_str!("../../rustviz-plugin/steps/42/print_twice.rs"),
            (3, 0, 0),
        ),
        (
            "print_a_list",
            include_str!("../../rustviz-plugin/steps/42/print_a_list.rs"),
            (4, 0, 0),
        ),
        (
            "print_on_arrival",
            include_str!("../../rustviz-plugin/steps/42/print_on_arrival.rs"),
            (4, 0, 0),
        ),
        (
            "variant_list",
            include_str!("../../rustviz-plugin/steps/54/variant_list.rs"),
            (1, 0, 4),
        ),
        (
            "whole_test",
            include_str!("../../rustviz-plugin/steps/53/whole_test.rs"),
            (2, 0, 5),
        ),
        (
            "zero_times",
            include_str!("../../rustviz-plugin/steps/50/zero_times.rs"),
            (1, 0, 3),
        ),
        (
            "conditions",
            include_str!("../../rustviz-plugin/steps/50/conditions.rs"),
            (3, 0, 4),
        ),
        (
            "print_length",
            include_str!("../../rustviz-plugin/steps/50/print_length.rs"),
            (3, 0, 1),
        ),
        (
            "one_call",
            include_str!("../../rustviz-plugin/steps/49/one_call.rs"),
            (6, 0, 0),
        ),
        (
            "call_positions",
            include_str!("../../rustviz-plugin/steps/49/call_positions.rs"),
            (5, 0, 3),
        ),
        (
            "used_by",
            include_str!("../../rustviz-plugin/steps/49/used_by.rs"),
            (2, 0, 3),
        ),
        (
            "early",
            include_str!("../../rustviz-plugin/steps/48/early.rs"),
            (3, 0, 3),
        ),
        (
            "arm",
            include_str!("../../rustviz-plugin/steps/48/arm.rs"),
            (4, 0, 4),
        ),
        (
            "which_line",
            include_str!("../../rustviz-plugin/steps/47/which_line.rs"),
            (4, 0, 0),
        ),
        (
            "one_item",
            include_str!("../../rustviz-plugin/steps/46/one_item.rs"),
            (1, 0, 0),
        ),
        (
            "which_bag",
            include_str!("../../rustviz-plugin/steps/46/which_bag.rs"),
            (5, 0, 0),
        ),
        (
            "nothing",
            include_str!("../../rustviz-plugin/steps/46/nothing.rs"),
            (2, 0, 0),
        ),
        (
            "unkept",
            include_str!("../../rustviz-plugin/steps/45/unkept.rs"),
            (2, 0, 0),
        ),
        (
            "the_semicolon",
            include_str!("../../rustviz-plugin/steps/45/the_semicolon.rs"),
            (5, 0, 0),
        ),
        (
            "turned_around",
            include_str!("../../rustviz-plugin/steps/44/turned_around.rs"),
            (3, 0, 0),
        ),
        (
            "which_test",
            include_str!("../../rustviz-plugin/steps/44/which_test.rs"),
            (6, 0, 0),
        ),
        (
            "one_visit",
            include_str!("../../rustviz-plugin/steps/43/one_visit.rs"),
            (3, 0, 0),
        ),
        (
            "two_forks",
            include_str!("../../rustviz-plugin/steps/41/two_forks.rs"),
            (1, 0, 0),
        ),
        (
            "first_write",
            include_str!("../../rustviz-plugin/steps/41/first_write.rs"),
            (4, 0, 0),
        ),
        (
            "separate_functions",
            include_str!("../../rustviz-plugin/steps/36/separate_functions.rs"),
            (8, 0, 0),
        ),
        (
            "call_and_test",
            include_str!("../../rustviz-plugin/steps/35/call_and_test.rs"),
            (4, 0, 0),
        ),
        (
            "join_and_store",
            include_str!("../../rustviz-plugin/steps/35/join_and_store.rs"),
            (2, 0, 0),
        ),
        (
            "grouped_number",
            include_str!("../../rustviz-plugin/steps/35/grouped_number.rs"),
            (3, 0, 0),
        ),
        (
            "when_to_drop",
            include_str!("../../rustviz-plugin/steps/35/when_to_drop.rs"),
            (4, 0, 0),
        ),
        (
            "old_address",
            include_str!("../../rustviz-plugin/steps/35/old_address.rs"),
            (2, 0, 0),
        ),
        (
            "ink_on_arms",
            include_str!("../../rustviz-plugin/steps/35/ink_on_arms.rs"),
            (4, 0, 0),
        ),
        (
            "waiting_for_let",
            include_str!("../../rustviz-plugin/steps/35/waiting_for_let.rs"),
            (3, 0, 0),
        ),
        (
            "a_reserved_borrow",
            include_str!("../../rustviz-plugin/steps/35/a_reserved_borrow.rs"),
            (2, 0, 0),
        ),
        (
            "keeping_the_test",
            include_str!("../../rustviz-plugin/steps/35/keeping_the_test.rs"),
            (5, 0, 0),
        ),
        (
            "one_join",
            include_str!("../../rustviz-plugin/steps/34/one_join.rs"),
            (2, 0, 0),
        ),
        (
            "join_twice",
            include_str!("../../rustviz-plugin/steps/34/join_twice.rs"),
            (1, 0, 0),
        ),
        (
            "eight_values",
            include_str!("../../rustviz-plugin/steps/34/eight_values.rs"),
            (1, 0, 0),
        ),
        (
            "short_calculation",
            include_str!("../../rustviz-plugin/steps/34/short_calculation.rs"),
            (2, 0, 0),
        ),
        (
            "no_new_value",
            include_str!("../../rustviz-plugin/steps/34/no_new_value.rs"),
            (2, 0, 0),
        ),
        (
            "only_a_test",
            include_str!("../../rustviz-plugin/steps/34/only_a_test.rs"),
            (4, 0, 0),
        ),
        (
            "middle_choice",
            include_str!("../../rustviz-plugin/steps/34/middle_choice.rs"),
            (2, 0, 0),
        ),
        (
            "shared_height",
            include_str!("../../rustviz-plugin/steps/34/shared_height.rs"),
            (3, 0, 0),
        ),
        (
            "just_a_name",
            include_str!("../../rustviz-plugin/steps/33/just_a_name.rs"),
            (3, 0, 0),
        ),
        (
            "already_gone",
            include_str!("../../rustviz-plugin/steps/33/already_gone.rs"),
            (4, 0, 0),
        ),
        (
            "still_needed",
            include_str!("../../rustviz-plugin/steps/33/still_needed.rs"),
            (3, 0, 0),
        ),
        (
            "give_it_a_value",
            include_str!("../../rustviz-plugin/steps/33/give_it_a_value.rs"),
            (2, 0, 0),
        ),
        (
            "once_more",
            include_str!("../../rustviz-plugin/steps/33/once_more.rs"),
            (2, 0, 0),
        ),
        (
            "the_only_arm",
            include_str!("../../rustviz-plugin/steps/33/the_only_arm.rs"),
            (3, 0, 0),
        ),
        (
            "another_name",
            include_str!("../../rustviz-plugin/steps/33/another_name.rs"),
            (3, 0, 0),
        ),
        (
            "through_a_group",
            include_str!("../../rustviz-plugin/steps/33/through_a_group.rs"),
            (2, 0, 0),
        ),
        (
            "only_the_name",
            include_str!("../../rustviz-plugin/steps/33/only_the_name.rs"),
            (2, 0, 3),
        ),
        (
            "two_endings",
            include_str!("../../rustviz-plugin/steps/32/two_endings.rs"),
            (3, 0, 0),
        ),
        (
            "one_ending",
            include_str!("../../rustviz-plugin/steps/32/one_ending.rs"),
            (3, 0, 0),
        ),
        (
            "no_other_name",
            include_str!("../../rustviz-plugin/steps/32/no_other_name.rs"),
            (3, 0, 0),
        ),
        (
            "before_the_next_arm",
            include_str!("../../rustviz-plugin/steps/32/before_the_next_arm.rs"),
            (3, 0, 0),
        ),
        (
            "earlier_in_a_tail",
            include_str!("../../rustviz-plugin/steps/32/earlier_in_a_tail.rs"),
            (3, 0, 0),
        ),
        (
            "the_borrow_ends_first",
            include_str!("../../rustviz-plugin/steps/32/the_borrow_ends_first.rs"),
            (3, 0, 0),
        ),
        (
            "read_a_new_value",
            include_str!("../../rustviz-plugin/steps/32/read_a_new_value.rs"),
            (3, 0, 0),
        ),
        (
            "first_test",
            include_str!("../../rustviz-plugin/steps/32/first_test.rs"),
            (3, 0, 0),
        ),
        (
            "which_value",
            include_str!("../../rustviz-plugin/steps/32/which_value.rs"),
            (3, 0, 0),
        ),
        (
            "next_drop",
            include_str!("../../rustviz-plugin/steps/32/next_drop.rs"),
            (2, 0, 0),
        ),
        (
            "just_the_variant",
            include_str!("../../rustviz-plugin/steps/32/just_the_variant.rs"),
            (4, 0, 0),
        ),
        (
            "binding_in_the_arm",
            include_str!("../../rustviz-plugin/steps/32/binding_in_the_arm.rs"),
            (6, 0, 0),
        ),
        (
            "branch_temporaries",
            include_str!("../../rustviz-plugin/steps/32/two_temporaries.rs"),
            (2, 0, 0),
        ),
        (
            "grouped_match",
            include_str!("../../rustviz-plugin/steps/32/grouped_match.rs"),
            (2, 0, 0),
        ),
        (
            "first_pointer",
            include_str!("../../rustviz-plugin/steps/31/first_pointer.rs"),
            (2, 0, 0),
        ),
        (
            "one_or_two_writes",
            include_str!("../../rustviz-plugin/steps/31/one_or_two_writes.rs"),
            (3, 0, 0),
        ),
        (
            "common_address",
            include_str!("../../rustviz-plugin/steps/31/common_address.rs"),
            (2, 0, 0),
        ),
        (
            "spend_the_other",
            include_str!("../../rustviz-plugin/steps/31/spend_the_other.rs"),
            (3, 0, 0),
        ),
        (
            "twice_the_same",
            include_str!("../../rustviz-plugin/steps/31/twice_the_same.rs"),
            (3, 0, 0),
        ),
        (
            "spelling_the_owner",
            include_str!("../../rustviz-plugin/steps/31/spelling_the_owner.rs"),
            (3, 0, 0),
        ),
        (
            "previous_address",
            include_str!("../../rustviz-plugin/steps/31/previous_address.rs"),
            (4, 0, 0),
        ),
        (
            "either_owner",
            include_str!("../../rustviz-plugin/steps/28/either_owner.rs"),
            (2, 0, 0),
        ),
        (
            "other_owner",
            include_str!("../../rustviz-plugin/steps/28/other_owner.rs"),
            (3, 0, 0),
        ),
        (
            "same_address",
            include_str!("../../rustviz-plugin/steps/28/same_address.rs"),
            (3, 0, 0),
        ),
        (
            "picked_address",
            include_str!("../../rustviz-plugin/steps/28/picked_address.rs"),
            (3, 0, 0),
        ),
        (
            "owners_in_order",
            include_str!("../../rustviz-plugin/steps/28/owners_in_order.rs"),
            (3, 0, 0),
        ),
        (
            "fresh_only",
            include_str!("../../rustviz-plugin/steps/28/fresh_only.rs"),
            (4, 0, 0),
        ),
        (
            "at_match",
            include_str!("../../rustviz-plugin/steps/28/at_match.rs"),
            (4, 0, 0),
        ),
        (
            "fresh_if_let",
            include_str!("../../rustviz-plugin/steps/28/fresh_if_let.rs"),
            (3, 0, 0),
        ),
        (
            "opposite_arms",
            include_str!("../../rustviz-plugin/steps/28/opposite_arms.rs"),
            (3, 0, 0),
        ),
        (
            "call_on_one",
            include_str!("../../rustviz-plugin/steps/25/call_on_one.rs"),
            (4, 0, 0),
        ),
        (
            "call_before_choice",
            include_str!("../../rustviz-plugin/steps/25/call_before_choice.rs"),
            (5, 0, 0),
        ),
        (
            "wait_in_arm",
            include_str!("../../rustviz-plugin/steps/25/wait_in_arm.rs"),
            (4, 0, 0),
        ),
        (
            "reserved_in_arm",
            include_str!("../../rustviz-plugin/steps/25/reserved_in_arm.rs"),
            (2, 0, 0),
        ),
        (
            "borrow_result",
            include_str!("../../rustviz-plugin/steps/25/borrow_result.rs"),
            (3, 0, 0),
        ),
        (
            "shared_again",
            include_str!("../../rustviz-plugin/steps/25/shared_again.rs"),
            (4, 0, 0),
        ),
        (
            "later_uses",
            include_str!("../../rustviz-plugin/steps/25/later_uses.rs"),
            (5, 0, 0),
        ),
        (
            "unit_methods",
            include_str!("../../rustviz-plugin/steps/25/unit_methods.rs"),
            (5, 0, 0),
        ),
        (
            "short_cases",
            include_str!("../../rustviz-plugin/steps/25/short_cases.rs"),
            (6, 0, 0),
        ),
        (
            "is_none",
            include_str!("../../rustviz-plugin/steps/24/is_none.rs"),
            (3, 0, 0),
        ),
        (
            "if_value",
            include_str!("../../rustviz-plugin/steps/24/if_value.rs"),
            (2, 0, 0),
        ),
        (
            "if_chain",
            include_str!("../../rustviz-plugin/steps/24/if_chain.rs"),
            (3, 0, 0),
        ),
        (
            "if_subject",
            include_str!("../../rustviz-plugin/steps/24/if_subject.rs"),
            (3, 0, 0),
        ),
        (
            "if_bits",
            include_str!("../../rustviz-plugin/steps/24/if_bits.rs"),
            (4, 0, 0),
        ),
        (
            "if_boundaries",
            include_str!("../../rustviz-plugin/steps/24/if_boundaries.rs"),
            (4, 0, 2),
        ),
        (
            "reach",
            include_str!("../../rustviz-plugin/steps/24/reach.rs"),
            (1, 0, 0),
        ),
        (
            "anchors",
            include_str!("../../rustviz-plugin/steps/24/anchors.rs"),
            (2, 0, 1),
        ),
        (
            "redirect",
            include_str!("../../rustviz-plugin/steps/24/redirect.rs"),
            (5, 0, 0),
        ),
        (
            "choose_one",
            include_str!("../../rustviz-plugin/steps/23/choose_one.rs"),
            (2, 0, 0),
        ),
        (
            "every_arm",
            include_str!("../../rustviz-plugin/steps/23/every_arm.rs"),
            (4, 0, 0),
        ),
        (
            "to_caller",
            include_str!("../../rustviz-plugin/steps/23/to_caller.rs"),
            (4, 0, 0),
        ),
        (
            "arm_ends",
            include_str!("../../rustviz-plugin/steps/23/arm_ends.rs"),
            (3, 0, 0),
        ),
        (
            "which_number",
            include_str!("../../rustviz-plugin/steps/23/which_number.rs"),
            (5, 0, 0),
        ),
        (
            "smaller_choice",
            include_str!("../../rustviz-plugin/steps/23/smaller_choice.rs"),
            (3, 0, 0),
        ),
        (
            "afterwards",
            include_str!("../../rustviz-plugin/steps/23/afterwards.rs"),
            (3, 0, 0),
        ),
        (
            "tagged",
            include_str!("../../rustviz-plugin/steps/23/tagged.rs"),
            (4, 0, 0),
        ),
        (
            "messages",
            include_str!("../../rustviz-plugin/steps/22/messages.rs"),
            (3, 0, 0),
        ),
        (
            "order_of_arms",
            include_str!("../../rustviz-plugin/steps/22/order_of_arms.rs"),
            (3, 0, 0),
        ),
        (
            "remaining",
            include_str!("../../rustviz-plugin/steps/22/remaining.rs"),
            (4, 0, 0),
        ),
        (
            "destinations",
            include_str!("../../rustviz-plugin/steps/22/destinations.rs"),
            (4, 0, 0),
        ),
        (
            "numbers_and_letters",
            include_str!("../../rustviz-plugin/steps/22/numbers_and_letters.rs"),
            (4, 0, 0),
        ),
        (
            "within",
            include_str!("../../rustviz-plugin/steps/22/within.rs"),
            (4, 0, 0),
        ),
        (
            "computed",
            include_str!("../../rustviz-plugin/steps/22/computed.rs"),
            (5, 0, 0),
        ),
        (
            "eight",
            include_str!("../../rustviz-plugin/steps/22/eight.rs"),
            (2, 0, 0),
        ),
        (
            "mention",
            include_str!("../../rustviz-plugin/steps/22/mention.rs"),
            (4, 0, 2),
        ),
        (
            "causes",
            include_str!("../../rustviz-plugin/steps/21/causes.rs"),
            (4, 0, 0),
        ),
        (
            "frontiers",
            include_str!("../../rustviz-plugin/steps/21/frontiers.rs"),
            (5, 0, 0),
        ),
        (
            "perhaps",
            include_str!("../../rustviz-plugin/steps/21/perhaps.rs"),
            (3, 0, 0),
        ),
        (
            "successive",
            include_str!("../../rustviz-plugin/steps/21/successive.rs"),
            (2, 0, 0),
        ),
        (
            "inside",
            include_str!("../../rustviz-plugin/steps/21/inside.rs"),
            (3, 0, 0),
        ),
        (
            "refill",
            include_str!("../../rustviz-plugin/steps/21/refill.rs"),
            (4, 0, 0),
        ),
        (
            "tests",
            include_str!("../../rustviz-plugin/steps/21/tests.rs"),
            (7, 0, 0),
        ),
        (
            "limits",
            include_str!("../../rustviz-plugin/steps/21/limits.rs"),
            (2, 0, 2),
        ),
        (
            "a_comment_on_its_helper",
            include_str!("../../rustviz-plugin/steps/92/a_comment_on_its_helper.rs"),
            (2, 1, 0),
        ),
        (
            "two_titles",
            include_str!("../../rustviz-plugin/steps/92/two_titles.rs"),
            (2, 0, 0),
        ),
        (
            "borrow_a_ticket",
            include_str!("../../rustviz-plugin/steps/92/borrow_a_ticket.rs"),
            (2, 3, 0),
        ),
        (
            "comments_and_strings",
            include_str!("../../rustviz-plugin/steps/92/comments_and_strings.rs"),
            (1, 1, 0),
        ),
        (
            "groups",
            include_str!("../../rustviz-plugin/steps/15/groups.rs"),
            (18, 0, 0),
        ),
        (
            "authors",
            include_str!("../../rustviz-plugin/steps/1/authors.rs"),
            (7, 3, 1),
        ),
        (
            "gaps",
            include_str!("../../rustviz-plugin/steps/2/gaps.rs"),
            (2, 0, 0),
        ),
        (
            "unit",
            include_str!("../../rustviz-plugin/steps/3/unit.rs"),
            (2, 0, 0),
        ),
        (
            "order",
            include_str!("../../rustviz-plugin/steps/4/order.rs"),
            (8, 0, 0),
        ),
        (
            "notice_names",
            include_str!("../../rustviz-plugin/steps/15/notice_names.rs"),
            (5, 2, 6),
        ),
        (
            "homonyms",
            include_str!("../../rustviz-plugin/steps/111/homonyms.rs"),
            (1, 2, 10),
        ),
        (
            "neighbors",
            include_str!("../../rustviz-plugin/steps/4/neighbors.rs"),
            (4, 1, 1),
        ),
        (
            "numbers",
            include_str!("../../rustviz-plugin/steps/7/numbers.rs"),
            (3, 0, 0),
        ),
        (
            "inference",
            include_str!("../../rustviz-plugin/steps/7/inference.rs"),
            (3, 0, 0),
        ),
        (
            "arithmetic",
            include_str!("../../rustviz-plugin/steps/9/arithmetic.rs"),
            (4, 0, 0),
        ),
        (
            "assignments",
            include_str!("../../rustviz-plugin/steps/9/assignments.rs"),
            (3, 0, 1),
        ),
        (
            "comparisons",
            include_str!("../../rustviz-plugin/steps/9/comparisons.rs"),
            (2, 0, 5),
        ),
        (
            "contributions",
            include_str!("../../rustviz-plugin/steps/9/contributions.rs"),
            (7, 0, 1),
        ),
        (
            "names",
            include_str!("../../rustviz-plugin/steps/8/names.rs"),
            (3, 0, 0),
        ),
        (
            "tails",
            include_str!("../../rustviz-plugin/steps/8/tails.rs"),
            (2, 0, 2),
        ),
        (
            "operands",
            include_str!("../../rustviz-plugin/steps/8/operands.rs"),
            (7, 0, 0),
        ),
        (
            "end",
            include_str!("../../rustviz-plugin/steps/8/end.rs"),
            (3, 0, 2),
        ),
        (
            "copies",
            include_str!("../../rustviz-plugin/steps/10/copies.rs"),
            (5, 0, 0),
        ),
        (
            "expiry",
            include_str!("../../rustviz-plugin/steps/10/expiry.rs"),
            (6, 0, 0),
        ),
        (
            "inputs",
            include_str!("../../rustviz-plugin/steps/10/inputs.rs"),
            (5, 0, 0),
        ),
        (
            "hidden",
            include_str!("../../rustviz-plugin/steps/10/hidden.rs"),
            (2, 0, 0),
        ),
        (
            "arguments",
            include_str!("../../rustviz-plugin/steps/11/arguments.rs"),
            (4, 0, 0),
        ),
        (
            "holders",
            include_str!("../../rustviz-plugin/steps/11/holders.rs"),
            (10, 0, 0),
        ),
        (
            "methods",
            include_str!("../../rustviz-plugin/steps/11/methods.rs"),
            (7, 0, 0),
        ),
        (
            "returns",
            include_str!("../../rustviz-plugin/steps/11/returns.rs"),
            (9, 0, 0),
        ),
        (
            "printing",
            include_str!("../../rustviz-plugin/steps/12/printing.rs"),
            (3, 0, 0),
        ),
        (
            "formatting",
            include_str!("../../rustviz-plugin/steps/12/formatting.rs"),
            (4, 0, 2),
        ),
        (
            "templates",
            include_str!("../../rustviz-plugin/steps/12/templates.rs"),
            (3, 0, 1),
        ),
        (
            "borrowed",
            include_str!("../../rustviz-plugin/steps/12/borrowed.rs"),
            (4, 0, 0),
        ),
        (
            "tickets",
            include_str!("../../rustviz-plugin/steps/13/tickets.rs"),
            (4, 0, 0),
        ),
        (
            "parcels",
            include_str!("../../rustviz-plugin/steps/13/parcels.rs"),
            (5, 0, 0),
        ),
        (
            "shelves",
            include_str!("../../rustviz-plugin/steps/13/shelves.rs"),
            (6, 0, 0),
        ),
        (
            "whole_limits",
            include_str!("../../rustviz-plugin/steps/13/whole_limits.rs"),
            (5, 0, 10),
        ),
        (
            "constants",
            include_str!("../../rustviz-plugin/steps/14/constants.rs"),
            (5, 0, 0),
        ),
        (
            "lines",
            include_str!("../../rustviz-plugin/steps/15/lines.rs"),
            (6, 0, 0),
        ),
        (
            "joins",
            include_str!("../../rustviz-plugin/steps/15/joins.rs"),
            (23, 0, 0),
        ),
        (
            "stops",
            include_str!("../../rustviz-plugin/steps/15/stops.rs"),
            (8, 0, 0),
        ),
        (
            "parentheses",
            include_str!("../../rustviz-plugin/steps/15/parentheses.rs"),
            (4, 0, 0),
        ),
        (
            "page_order",
            include_str!("../../rustviz-plugin/steps/15/page_order.rs"),
            (2, 0, 0),
        ),
        (
            "field_words",
            include_str!("../../rustviz-plugin/steps/15/field_words.rs"),
            (5, 0, 0),
        ),
        (
            "fields",
            include_str!("../../rustviz-plugin/steps/14/fields.rs"),
            (5, 0, 0),
        ),
        (
            "variants",
            include_str!("../../rustviz-plugin/steps/14/variants.rs"),
            (6, 0, 0),
        ),
        (
            "replace_whole",
            include_str!("../../rustviz-plugin/steps/14/replace_whole.rs"),
            (5, 0, 1),
        ),
        (
            "ingredients",
            include_str!("../../rustviz-plugin/steps/14/ingredients.rs"),
            (5, 0, 1),
        ),
        (
            "waiting",
            include_str!("../../rustviz-plugin/steps/14/waiting.rs"),
            (6, 0, 0),
        ),
        (
            "empty_vectors",
            include_str!("../../rustviz-plugin/steps/15/empty_vectors.rs"),
            (6, 0, 0),
        ),
        (
            "empty_arguments",
            include_str!("../../rustviz-plugin/steps/15/empty_arguments.rs"),
            (6, 0, 0),
        ),
        (
            "print_whole",
            include_str!("../../rustviz-plugin/steps/15/print_whole.rs"),
            (5, 0, 0),
        ),
        (
            "raw_names",
            include_str!("../../rustviz-plugin/steps/15/raw_names.rs"),
            (2, 0, 0),
        ),
        (
            "boundaries",
            include_str!("../../rustviz-plugin/steps/15/boundaries.rs"),
            (5, 0, 0),
        ),
        (
            "notices",
            include_str!("../../rustviz-plugin/steps/15/notices.rs"),
            (6, 0, 4),
        ),
        (
            "last_pointer",
            include_str!("../../rustviz-plugin/steps/19/last_pointer.rs"),
            (3, 0, 0),
        ),
        (
            "pointer_calls",
            include_str!("../../rustviz-plugin/steps/19/which_calls.rs"),
            (5, 0, 2),
        ),
        (
            "which_vec",
            include_str!("../../rustviz-plugin/steps/15/which_vec.rs"),
            (3, 0, 3),
        ),
        (
            "change",
            include_str!("../../rustviz-plugin/steps/16/change.rs"),
            (7, 0, 0),
        ),
        (
            "loan_groups",
            include_str!("../../rustviz-plugin/steps/17/loan_groups.rs"),
            (4, 0, 0),
        ),
        (
            "last_input",
            include_str!("../../rustviz-plugin/steps/16/last_input.rs"),
            (5, 0, 0),
        ),
        (
            "unit_tails",
            include_str!("../../rustviz-plugin/steps/16/unit_tails.rs"),
            (5, 0, 0),
        ),
        (
            "reservations",
            include_str!("../../rustviz-plugin/steps/16/reservations.rs"),
            (7, 0, 0),
        ),
        (
            "contents",
            include_str!("../../rustviz-plugin/steps/16/contents.rs"),
            (6, 0, 1),
        ),
        (
            "permissions",
            include_str!("../../rustviz-plugin/steps/16/permissions.rs"),
            (7, 0, 0),
        ),
        (
            "reasons",
            include_str!("../../rustviz-plugin/steps/16/reasons.rs"),
            (4, 0, 3),
        ),
        (
            "handoff",
            include_str!("../../rustviz-plugin/steps/17/handoff.rs"),
            (5, 0, 0),
        ),
        (
            "breaks",
            include_str!("../../rustviz-plugin/steps/17/breaks.rs"),
            (6, 0, 0),
        ),
        (
            "keepers",
            include_str!("../../rustviz-plugin/steps/17/keepers.rs"),
            (7, 0, 0),
        ),
        (
            "surviving",
            include_str!("../../rustviz-plugin/steps/17/surviving.rs"),
            (7, 0, 0),
        ),
        (
            "last_loan",
            include_str!("../../rustviz-plugin/steps/17/last_loan.rs"),
            (6, 0, 0),
        ),
        (
            "updates",
            include_str!("../../rustviz-plugin/steps/17/updates.rs"),
            (4, 0, 0),
        ),
        (
            "obstacles",
            include_str!("../../rustviz-plugin/steps/17/obstacles.rs"),
            (5, 0, 0),
        ),
        (
            "pointer_through",
            include_str!("../../rustviz-plugin/steps/18/through.rs"),
            (5, 0, 0),
        ),
        (
            "stars",
            include_str!("../../rustviz-plugin/steps/18/stars.rs"),
            (6, 0, 0),
        ),
        (
            "sequence",
            include_str!("../../rustviz-plugin/steps/18/sequence.rs"),
            (6, 0, 0),
        ),
        (
            "filling",
            include_str!("../../rustviz-plugin/steps/18/filling.rs"),
            (6, 0, 0),
        ),
        (
            "copy_out",
            include_str!("../../rustviz-plugin/steps/18/copy_out.rs"),
            (7, 0, 0),
        ),
        (
            "last_write",
            include_str!("../../rustviz-plugin/steps/18/last_write.rs"),
            (9, 0, 0),
        ),
        (
            "last_write_in_each_arm",
            include_str!("../../rustviz-plugin/steps/91/last_write_in_each_arm.rs"),
            (4, 0, 0),
        ),
        (
            "after_a_move",
            include_str!("../../rustviz-plugin/steps/71/after_a_move.rs"),
            (2, 0, 0),
        ),
        (
            "a_ticket",
            include_str!("../../rustviz-plugin/steps/71/a_ticket.rs"),
            (2, 0, 0),
        ),
        (
            "another_value",
            include_str!("../../rustviz-plugin/steps/71/another_value.rs"),
            (6, 0, 0),
        ),
        (
            "lost_input",
            include_str!("../../rustviz-plugin/steps/71/lost_input.rs"),
            (3, 0, 3),
        ),
        (
            "reassigned_ref",
            include_str!("../../rustviz-plugin/steps/71/reassigned_ref.rs"),
            (2, 0, 1),
        ),
        (
            "reassigned_scope",
            include_str!("../../rustviz-plugin/steps/71/reassigned_scope.rs"),
            (5, 0, 5),
        ),
        (
            "two_returns",
            include_str!("../../rustviz-plugin/steps/71/two_returns.rs"),
            (6, 0, 0),
        ),
        (
            "first_kept",
            include_str!("../../rustviz-plugin/steps/69/first_kept.rs"),
            (4, 0, 0),
        ),
        (
            "connected",
            include_str!("../../rustviz-plugin/steps/69/connected.rs"),
            (2, 0, 0),
        ),
        (
            "same_return",
            include_str!("../../rustviz-plugin/steps/69/same_return.rs"),
            (4, 0, 0),
        ),
        (
            "paired_inputs",
            include_str!("../../rustviz-plugin/steps/69/two_inputs.rs"),
            (9, 0, 0),
        ),
        (
            "whole_initializer",
            include_str!("../../rustviz-plugin/steps/69/whole_initializer.rs"),
            (6, 0, 0),
        ),
        (
            "another_arm",
            include_str!("../../rustviz-plugin/steps/69/another_arm.rs"),
            (4, 0, 0),
        ),
        (
            "which_input_borrow",
            include_str!("../../rustviz-plugin/steps/69/which_borrow.rs"),
            (3, 0, 0),
        ),
        (
            "two_acts",
            include_str!("../../rustviz-plugin/steps/69/two_acts.rs"),
            (3, 0, 0),
        ),
        (
            "later_receipt",
            include_str!("../../rustviz-plugin/steps/69/later_receipt.rs"),
            (4, 0, 0),
        ),
        (
            "replace_a_book",
            include_str!("../../rustviz-plugin/steps/94/replace_a_book.rs"),
            (1, 0, 0),
        ),
        (
            "replace_a_title",
            include_str!("../../rustviz-plugin/steps/93/replace_a_title.rs"),
            (5, 0, 0),
        ),
        (
            "borrow_ends_after_the_write",
            include_str!("../../rustviz-plugin/steps/91/borrow_ends_after_the_write.rs"),
            (3, 0, 0),
        ),
        (
            "store_tracks",
            include_str!("../../rustviz-plugin/steps/18/store_tracks.rs"),
            (3, 0, 0),
        ),
        (
            "final_return",
            include_str!("../../rustviz-plugin/steps/18/final_return.rs"),
            (9, 0, 0),
        ),
        (
            "same_place",
            include_str!("../../rustviz-plugin/steps/19/same_place.rs"),
            (6, 0, 0),
        ),
        (
            "receivers",
            include_str!("../../rustviz-plugin/steps/19/receivers.rs"),
            (8, 0, 0),
        ),
        (
            "compare",
            include_str!("../../rustviz-plugin/steps/18/compare.rs"),
            (7, 0, 0),
        ),
        (
            "borrowed_place",
            include_str!("../../rustviz-plugin/steps/19/borrowed_place.rs"),
            (8, 0, 0),
        ),
        (
            "speak",
            include_str!("../../rustviz-plugin/steps/19/speak.rs"),
            (6, 0, 0),
        ),
        (
            "handoffs",
            include_str!("../../rustviz-plugin/steps/19/handoffs.rs"),
            (5, 0, 0),
        ),
        (
            "activation",
            include_str!("../../rustviz-plugin/steps/19/activation.rs"),
            (6, 0, 0),
        ),
        (
            "earlier",
            include_str!("../../rustviz-plugin/steps/19/earlier.rs"),
            (7, 0, 0),
        ),
        (
            "pointer_braces",
            include_str!("../../rustviz-plugin/steps/19/braces.rs"),
            (6, 0, 0),
        ),
        (
            "lines_key",
            include_str!("../../rustviz-plugin/steps/4/key.rs"),
            (1, 0, 0),
        ),
        (
            "ending_key",
            include_str!("../../rustviz-plugin/steps/15/key.rs"),
            (5, 0, 0),
        ),
        (
            "call_ends",
            include_str!("../../rustviz-plugin/steps/19/call_ends.rs"),
            (5, 0, 0),
        ),
        (
            "swap",
            include_str!("../../rustviz-plugin/steps/19/swap.rs"),
            (6, 0, 0),
        ),
        (
            "strokes",
            include_str!("../../rustviz-plugin/steps/19/strokes.rs"),
            (11, 0, 0),
        ),
        (
            "one_statement",
            include_str!("../../rustviz-plugin/steps/19/one_statement.rs"),
            (8, 0, 0),
        ),
        (
            "past_storage",
            include_str!("../../rustviz-plugin/steps/19/last_use.rs"),
            (5, 0, 0),
        ),
        (
            "clear",
            include_str!("../../rustviz-plugin/steps/methods/clear.rs"),
            (3, 0, 0),
        ),
        (
            "editing",
            include_str!("../../rustviz-plugin/steps/methods/editing.rs"),
            (6, 0, 0),
        ),
        (
            "waiting_methods",
            include_str!("../../rustviz-plugin/steps/methods/waiting_methods.rs"),
            (6, 0, 0),
        ),
        (
            "pop",
            include_str!("../../rustviz-plugin/steps/methods/pop.rs"),
            (8, 0, 0),
        ),
        (
            "resolution",
            include_str!("../../rustviz-plugin/steps/methods/resolution.rs"),
            (4, 0, 3),
        ),
        (
            "interfaces",
            include_str!("../../rustviz-plugin/steps/methods/interfaces.rs"),
            (7, 0, 1),
        ),
        (
            "method_limits",
            include_str!("../../rustviz-plugin/steps/methods/method_limits.rs"),
            (10, 0, 7),
        ),
        (
            "taking",
            include_str!("../../rustviz-plugin/steps/everyday/taking.rs"),
            (6, 0, 0),
        ),
        (
            "by_value",
            include_str!("../../rustviz-plugin/steps/everyday/by_value.rs"),
            (2, 0, 7),
        ),
        (
            "measure",
            include_str!("../../rustviz-plugin/steps/everyday/measure.rs"),
            (4, 0, 0),
        ),
        (
            "printing_calls",
            include_str!("../../rustviz-plugin/steps/everyday/printing_calls.rs"),
            (9, 0, 0),
        ),
        (
            "print_limits",
            include_str!("../../rustviz-plugin/steps/everyday/print_limits.rs"),
            (3, 0, 7),
        ),
        (
            "field_prints",
            include_str!("../../rustviz-plugin/steps/60/field_prints.rs"),
            (5, 0, 0),
        ),
        (
            "field_inputs",
            include_str!("../../rustviz-plugin/steps/60/field_inputs.rs"),
            (7, 0, 0),
        ),
        (
            "field_limits",
            include_str!("../../rustviz-plugin/steps/60/field_limits.rs"),
            (14, 0, 4),
        ),
        (
            "through_account",
            include_str!("../../rustviz-plugin/steps/73/account.rs"),
            (6, 0, 0),
        ),
        (
            "through_routes",
            include_str!("../../rustviz-plugin/steps/73/routes.rs"),
            (6, 0, 0),
        ),
        (
            "through_inspecting",
            include_str!("../../rustviz-plugin/steps/73/inspecting.rs"),
            (6, 0, 0),
        ),
        (
            "through_queues",
            include_str!("../../rustviz-plugin/steps/73/queues.rs"),
            (7, 0, 0),
        ),
        (
            "through_scores",
            include_str!("../../rustviz-plugin/steps/73/scores.rs"),
            (6, 0, 0),
        ),
        (
            "through_remaining",
            include_str!("../../rustviz-plugin/steps/73/remaining.rs"),
            (3, 0, 0),
        ),
        (
            "through_handing_on",
            include_str!("../../rustviz-plugin/steps/73/handing_on.rs"),
            (4, 0, 0),
        ),
        (
            "through_subjects",
            include_str!("../../rustviz-plugin/steps/73/subjects.rs"),
            (4, 0, 0),
        ),
        (
            "through_receiving",
            include_str!("../../rustviz-plugin/steps/73/receiving.rs"),
            (7, 0, 3),
        ),
        (
            "through_field_routes",
            include_str!("../../rustviz-plugin/steps/73/field_routes.rs"),
            (5, 0, 7),
        ),
        (
            "positions_parcel",
            include_str!("../../rustviz-plugin/steps/positions/parcel.rs"),
            (7, 0, 0),
        ),
        (
            "positions_corners",
            include_str!("../../rustviz-plugin/steps/positions/corners.rs"),
            (8, 0, 0),
        ),
        (
            "positions_labels_by_number",
            include_str!("../../rustviz-plugin/steps/positions/labels_by_number.rs"),
            (7, 0, 0),
        ),
        (
            "positions_numbers_owed",
            include_str!("../../rustviz-plugin/steps/positions/numbers_owed.rs"),
            (5, 0, 0),
        ),
        (
            "positions_number_limits",
            include_str!("../../rustviz-plugin/steps/positions/number_limits.rs"),
            (2, 0, 3),
        ),
        (
            "paths_atlas",
            include_str!("../../rustviz-plugin/steps/74/atlas.rs"),
            (9, 0, 0),
        ),
        (
            "paths_labels",
            include_str!("../../rustviz-plugin/steps/74/labels.rs"),
            (5, 0, 0),
        ),
        (
            "paths_outside",
            include_str!("../../rustviz-plugin/steps/74/outside_path.rs"),
            (3, 0, 4),
        ),
        (
            "paths_post",
            include_str!("../../rustviz-plugin/steps/74/post.rs"),
            (7, 0, 0),
        ),
        (
            "paths_district",
            include_str!("../../rustviz-plugin/steps/74/district.rs"),
            (6, 0, 0),
        ),
        (
            "paths_prefix",
            include_str!("../../rustviz-plugin/steps/74/prefix.rs"),
            (6, 0, 0),
        ),
        (
            "paths_refill",
            include_str!("../../rustviz-plugin/steps/74/refill.rs"),
            (7, 0, 0),
        ),
        (
            "contacts",
            include_str!("../../rustviz-plugin/steps/72/contacts.rs"),
            (5, 0, 0),
        ),
        (
            "field_calls",
            include_str!("../../rustviz-plugin/steps/72/field_calls.rs"),
            (9, 0, 0),
        ),
        (
            "side_by_side",
            include_str!("../../rustviz-plugin/steps/72/side_by_side.rs"),
            (9, 0, 0),
        ),
        (
            "stores_mail",
            include_str!("../../rustviz-plugin/steps/71/mail.rs"),
            (16, 0, 0),
        ),
        (
            "stores_destinations",
            include_str!("../../rustviz-plugin/steps/71/destinations.rs"),
            (17, 0, 0),
        ),
        (
            "stores_birthday",
            include_str!("../../rustviz-plugin/steps/71/birthday.rs"),
            (10, 0, 0),
        ),
        (
            "stores_versions",
            include_str!("../../rustviz-plugin/steps/71/versions.rs"),
            (12, 0, 1),
        ),
        (
            "stores_limits",
            include_str!("../../rustviz-plugin/steps/71/limits.rs"),
            (2, 0, 2),
        ),
        (
            "parts_letters",
            include_str!("../../rustviz-plugin/steps/61/letters.rs"),
            (8, 0, 0),
        ),
        (
            "parts_people",
            include_str!("../../rustviz-plugin/steps/61/people.rs"),
            (10, 0, 0),
        ),
        (
            "parts_records",
            include_str!("../../rustviz-plugin/steps/61/records.rs"),
            (10, 0, 0),
        ),
        (
            "parts_evaluating",
            include_str!("../../rustviz-plugin/steps/61/evaluating.rs"),
            (16, 0, 2),
        ),
        (
            "parts_operands",
            include_str!("../../rustviz-plugin/steps/61/operands.rs"),
            (22, 0, 0),
        ),
        (
            "tokens",
            include_str!("../../rustviz-plugin/steps/4/tokens.rs"),
            (3, 0, 0),
        ),
        (
            "longest",
            include_str!("../../rustviz-plugin/steps/30/longest.rs"),
            (3, 0, 0),
        ),
        (
            "positions",
            include_str!("../../rustviz-plugin/steps/30/positions.rs"),
            (5, 0, 0),
        ),
        (
            "forward",
            include_str!("../../rustviz-plugin/steps/30/forward.rs"),
            (6, 0, 0),
        ),
        (
            "last_use",
            include_str!("../../rustviz-plugin/steps/30/last_use.rs"),
            (3, 0, 0),
        ),
        (
            "direction",
            include_str!("../../rustviz-plugin/steps/31/direction.rs"),
            (3, 0, 0),
        ),
        (
            "through",
            include_str!("../../rustviz-plugin/steps/31/through.rs"),
            (3, 0, 0),
        ),
        (
            "permanent",
            include_str!("../../rustviz-plugin/steps/31/permanent.rs"),
            (4, 0, 0),
        ),
        (
            "promises",
            include_str!("../../rustviz-plugin/steps/31/promises.rs"),
            (5, 0, 0),
        ),
        (
            "two_inputs",
            include_str!("../../rustviz-plugin/steps/32/two_inputs.rs"),
            (2, 0, 0),
        ),
        (
            "slice",
            include_str!("../../rustviz-plugin/steps/32/slice.rs"),
            (2, 0, 0),
        ),
        (
            "slice_argument",
            include_str!("../../rustviz-plugin/steps/32/slice_argument.rs"),
            (3, 0, 0),
        ),
        (
            "namesake",
            include_str!("../../rustviz-plugin/steps/32/namesake.rs"),
            (2, 0, 0),
        ),
        (
            "factory",
            include_str!("../../rustviz-plugin/steps/33/factory.rs"),
            (4, 0, 0),
        ),
        (
            "spellings",
            include_str!("../../rustviz-plugin/steps/33/spellings.rs"),
            (4, 0, 0),
        ),
        (
            "picker",
            include_str!("../../rustviz-plugin/steps/33/picker.rs"),
            (2, 0, 0),
        ),
        (
            "own_box",
            include_str!("../../rustviz-plugin/steps/33/own_box.rs"),
            (2, 0, 0),
        ),
        (
            "coerced_inputs",
            include_str!("../../rustviz-plugin/steps/34/coerced_inputs.rs"),
            (2, 0, 0),
        ),
        (
            "first",
            include_str!("../../rustviz-plugin/steps/34/first.rs"),
            (4, 0, 0),
        ),
        (
            "after_call",
            include_str!("../../rustviz-plugin/steps/34/after_call.rs"),
            (3, 0, 0),
        ),
        (
            "str_return",
            include_str!("../../rustviz-plugin/steps/34/str_return.rs"),
            (5, 0, 0),
        ),
        (
            "literals",
            include_str!("../../rustviz-plugin/steps/35/literals.rs"),
            (4, 0, 0),
        ),
        (
            "first_or_second",
            include_str!("../../rustviz-plugin/steps/35/first_or_second.rs"),
            (2, 0, 0),
        ),
        (
            "static_bounds",
            include_str!("../../rustviz-plugin/steps/35/static_bounds.rs"),
            (5, 0, 0),
        ),
        (
            "ground_bounds",
            include_str!("../../rustviz-plugin/steps/35/ground_bounds.rs"),
            (4, 0, 0),
        ),
        (
            "two_changes",
            include_str!("../../rustviz-plugin/steps/36/two_changes.rs"),
            (4, 0, 0),
        ),
        (
            "during_push",
            include_str!("../../rustviz-plugin/steps/36/during_push.rs"),
            (4, 0, 0),
        ),
        (
            "choose_then_borrow",
            include_str!("../../rustviz-plugin/steps/36/choose_then_borrow.rs"),
            (4, 0, 0),
        ),
        (
            "separate",
            include_str!("../../rustviz-plugin/steps/36/separate.rs"),
            (4, 0, 3),
        ),
        (
            "unused_copies",
            include_str!("../../rustviz-plugin/steps/37/unused_copies.rs"),
            (3, 0, 0),
        ),
        (
            "unused_ends",
            include_str!("../../rustviz-plugin/steps/37/unused_ends.rs"),
            (3, 0, 0),
        ),
        (
            "unused_signs",
            include_str!("../../rustviz-plugin/steps/37/unused_signs.rs"),
            (4, 0, 0),
        ),
        (
            "unused_inputs",
            include_str!("../../rustviz-plugin/steps/37/unused_inputs.rs"),
            (4, 0, 0),
        ),
        (
            "saved_string",
            include_str!("../../rustviz-plugin/steps/38/saved_string.rs"),
            (3, 0, 0),
        ),
        (
            "written_slice",
            include_str!("../../rustviz-plugin/steps/38/written_slice.rs"),
            (3, 0, 0),
        ),
        (
            "slice_origins",
            include_str!("../../rustviz-plugin/steps/38/slice_origins.rs"),
            (3, 0, 0),
        ),
        (
            "slice_forward",
            include_str!("../../rustviz-plugin/steps/38/slice_forward.rs"),
            (3, 0, 0),
        ),
        (
            "elided_receiver",
            include_str!("../../rustviz-plugin/steps/39/elided_receiver.rs"),
            (4, 0, 0),
        ),
        (
            "impl_lifetime",
            include_str!("../../rustviz-plugin/steps/39/impl_lifetime.rs"),
            (4, 0, 0),
        ),
        (
            "receiver_paths",
            include_str!("../../rustviz-plugin/steps/39/receiver_paths.rs"),
            (4, 0, 0),
        ),
        (
            "receiver_bounds",
            include_str!("../../rustviz-plugin/steps/39/receiver_bounds.rs"),
            (2, 0, 0),
        ),
        (
            "operand_sites",
            include_str!("../../rustviz-plugin/steps/40/operand_sites.rs"),
            (4, 0, 0),
        ),
        (
            "several_routes",
            include_str!("../../rustviz-plugin/steps/40/several_routes.rs"),
            (3, 0, 0),
        ),
        (
            "first_loss",
            include_str!("../../rustviz-plugin/steps/40/first_loss.rs"),
            (2, 0, 0),
        ),
        (
            "tied_inputs",
            include_str!("../../rustviz-plugin/steps/40/tied_inputs.rs"),
            (4, 0, 0),
        ),
        (
            "named_fields",
            include_str!("../../rustviz-plugin/steps/41/named_fields.rs"),
            (3, 0, 0),
        ),
        (
            "saved_field",
            include_str!("../../rustviz-plugin/steps/41/saved_field.rs"),
            (2, 0, 0),
        ),
        (
            "spelled_field",
            include_str!("../../rustviz-plugin/steps/41/spelled_field.rs"),
            (2, 0, 0),
        ),
        (
            "field_bound",
            include_str!("../../rustviz-plugin/steps/41/field_bound.rs"),
            (2, 0, 0),
        ),
        (
            "duplicate",
            include_str!("../../rustviz-plugin/steps/42/duplicate.rs"),
            (1, 0, 0),
        ),
        (
            "fresh_source",
            include_str!("../../rustviz-plugin/steps/42/fresh_source.rs"),
            (1, 0, 0),
        ),
        (
            "two_temporaries",
            include_str!("../../rustviz-plugin/steps/42/two_temporaries.rs"),
            (1, 0, 0),
        ),
        (
            "scoped_clone",
            include_str!("../../rustviz-plugin/steps/42/scoped_clone.rs"),
            (1, 0, 0),
        ),
        (
            "waiting_method",
            include_str!("../../rustviz-plugin/steps/43/waiting_method.rs"),
            (2, 0, 0),
        ),
        (
            "book_methods",
            include_str!("../../rustviz-plugin/steps/43/book_methods.rs"),
            (2, 0, 2),
        ),
        (
            "typed_methods",
            include_str!("../../rustviz-plugin/steps/43/typed_methods.rs"),
            (3, 0, 1),
        ),
        (
            "two_holders",
            include_str!("../../rustviz-plugin/steps/44/two_holders.rs"),
            (4, 0, 0),
        ),
        (
            "waiting_pair",
            include_str!("../../rustviz-plugin/steps/44/waiting_pair.rs"),
            (3, 0, 0),
        ),
        (
            "two_views",
            include_str!("../../rustviz-plugin/steps/44/two_views.rs"),
            (2, 0, 0),
        ),
        (
            "holder_result",
            include_str!("../../rustviz-plugin/steps/44/holder_result.rs"),
            (2, 0, 0),
        ),
        (
            "change_order",
            include_str!("../../rustviz-plugin/steps/45/change_order.rs"),
            (3, 0, 0),
        ),
        (
            "kept_slice",
            include_str!("../../rustviz-plugin/steps/45/kept_slice.rs"),
            (2, 0, 0),
        ),
        (
            "second_view",
            include_str!("../../rustviz-plugin/steps/45/second_view.rs"),
            (3, 0, 0),
        ),
        (
            "closed_pair",
            include_str!("../../rustviz-plugin/steps/45/closed_pair.rs"),
            (2, 0, 0),
        ),
        (
            "split_assignment",
            include_str!("../../rustviz-plugin/steps/46/split_assignment.rs"),
            (2, 0, 0),
        ),
        (
            "split_inputs",
            include_str!("../../rustviz-plugin/steps/46/split_inputs.rs"),
            (2, 0, 0),
        ),
        (
            "old_reference",
            include_str!("../../rustviz-plugin/steps/46/old_reference.rs"),
            (2, 0, 0),
        ),
        (
            "same_number",
            include_str!("../../rustviz-plugin/steps/47/same_number.rs"),
            (5, 0, 0),
        ),
        (
            "same_owner",
            include_str!("../../rustviz-plugin/steps/47/same_owner.rs"),
            (5, 0, 0),
        ),
        (
            "same_getter",
            include_str!("../../rustviz-plugin/steps/47/same_getter.rs"),
            (3, 0, 0),
        ),
        (
            "same_slice",
            include_str!("../../rustviz-plugin/steps/47/same_slice.rs"),
            (4, 0, 0),
        ),
        (
            "ready",
            include_str!("../../rustviz-plugin/steps/48/ready.rs"),
            (2, 0, 0),
        ),
        (
            "same_row",
            include_str!("../../rustviz-plugin/steps/48/same_row.rs"),
            (2, 0, 0),
        ),
        (
            "ready_values",
            include_str!("../../rustviz-plugin/steps/48/ready_values.rs"),
            (2, 0, 0),
        ),
        (
            "last_reference",
            include_str!("../../rustviz-plugin/steps/49/last_reference.rs"),
            (4, 0, 0),
        ),
        (
            "last_field",
            include_str!("../../rustviz-plugin/steps/49/last_field.rs"),
            (3, 0, 0),
        ),
        (
            "last_owner",
            include_str!("../../rustviz-plugin/steps/49/last_owner.rs"),
            (3, 0, 0),
        ),
        (
            "earlier_return",
            include_str!("../../rustviz-plugin/steps/49/earlier_return.rs"),
            (1, 0, 3),
        ),
        (
            "book_name",
            include_str!("../../rustviz-plugin/steps/50/book_name.rs"),
            (3, 0, 0),
        ),
        (
            "title_slice",
            include_str!("../../rustviz-plugin/steps/50/title_slice.rs"),
            (2, 0, 0),
        ),
        (
            "saved_name",
            include_str!("../../rustviz-plugin/steps/50/saved_name.rs"),
            (2, 0, 0),
        ),
        (
            "choice_name",
            include_str!("../../rustviz-plugin/steps/50/choice_name.rs"),
            (2, 0, 0),
        ),
        (
            "choose_reference",
            include_str!("../../rustviz-plugin/steps/53/choose_reference.rs"),
            (2, 0, 0),
        ),
        (
            "larger_number",
            include_str!("../../rustviz-plugin/steps/53/larger_number.rs"),
            (4, 0, 0),
        ),
        (
            "three_inputs",
            include_str!("../../rustviz-plugin/steps/53/three_inputs.rs"),
            (2, 0, 0),
        ),
        (
            "returned_bound",
            include_str!("../../rustviz-plugin/steps/53/returned_bound.rs"),
            (3, 0, 0),
        ),
        (
            "second_title",
            include_str!("../../rustviz-plugin/steps/57/second_title.rs"),
            (2, 0, 0),
        ),
        (
            "other_title",
            include_str!("../../rustviz-plugin/steps/57/other_title.rs"),
            (2, 0, 0),
        ),
        (
            "pair_number",
            include_str!("../../rustviz-plugin/steps/57/pair_number.rs"),
            (2, 0, 0),
        ),
        (
            "last_flag",
            include_str!("../../rustviz-plugin/steps/57/last_flag.rs"),
            (2, 0, 0),
        ),
        (
            "two_readers",
            include_str!("../../rustviz-plugin/steps/62/two_readers.rs"),
            (1, 0, 0),
        ),
        (
            "write_through",
            include_str!("../../rustviz-plugin/steps/62/write_through.rs"),
            (2, 0, 0),
        ),
        (
            "keep_first",
            include_str!("../../rustviz-plugin/steps/62/keep_first.rs"),
            (1, 0, 0),
        ),
        (
            "choose_title",
            include_str!("../../rustviz-plugin/steps/62/choose_title.rs"),
            (1, 0, 0),
        ),
        (
            "first_bytes",
            include_str!("../../rustviz-plugin/steps/64/first_bytes.rs"),
            (2, 0, 0),
        ),
        (
            "from_byte",
            include_str!("../../rustviz-plugin/steps/64/from_byte.rs"),
            (2, 0, 0),
        ),
        (
            "arm_prefix",
            include_str!("../../rustviz-plugin/steps/64/arm_prefix.rs"),
            (1, 0, 0),
        ),
        (
            "arm_argument",
            include_str!("../../rustviz-plugin/steps/64/arm_argument.rs"),
            (2, 0, 0),
        ),
        (
            "print_pointer",
            include_str!("../../rustviz-plugin/steps/64/print_pointer.rs"),
            (2, 0, 0),
        ),
        (
            "which_borrow",
            include_str!("../../rustviz-plugin/steps/64/which_borrow.rs"),
            (2, 0, 0),
        ),
        (
            "two_halves",
            include_str!("../../rustviz-plugin/steps/64/two_halves.rs"),
            (1, 0, 0),
        ),
        (
            "slice_again",
            include_str!("../../rustviz-plugin/steps/64/slice_again.rs"),
            (2, 0, 0),
        ),
        (
            "before_dot",
            include_str!("../../rustviz-plugin/steps/75/before_dot.rs"),
            (1, 0, 3),
        ),
        (
            "in_a_field",
            include_str!("../../rustviz-plugin/steps/75/in_a_field.rs"),
            (1, 0, 3),
        ),
        (
            "through_a_star",
            include_str!("../../rustviz-plugin/steps/75/through_a_star.rs"),
            (3, 0, 0),
        ),
        (
            "before_brackets",
            include_str!("../../rustviz-plugin/steps/75/before_brackets.rs"),
            (1, 0, 2),
        ),
        (
            "common_input",
            include_str!("../../rustviz-plugin/steps/75/common_input.rs"),
            (2, 0, 0),
        ),
        (
            "pass_on",
            include_str!("../../rustviz-plugin/steps/75/pass_on.rs"),
            (4, 0, 0),
        ),
        (
            "saved_title",
            include_str!("../../rustviz-plugin/steps/75/saved_title.rs"),
            (4, 0, 0),
        ),
        (
            "which_result",
            include_str!("../../rustviz-plugin/steps/75/which_result.rs"),
            (2, 0, 0),
        ),
        (
            "item_then_push",
            include_str!("../../rustviz-plugin/steps/76/item_then_push.rs"),
            (3, 0, 0),
        ),
        (
            "part_of_text",
            include_str!("../../rustviz-plugin/steps/76/part_of_text.rs"),
            (3, 0, 0),
        ),
        (
            "without_spaces",
            include_str!("../../rustviz-plugin/steps/76/without_spaces.rs"),
            (3, 0, 0),
        ),
        (
            "through_a_name",
            include_str!("../../rustviz-plugin/steps/76/through_a_name.rs"),
            (3, 0, 0),
        ),
        (
            "pick_an_item",
            include_str!("../../rustviz-plugin/steps/76/pick_an_item.rs"),
            (2, 0, 0),
        ),
        (
            "two_positions_in_a_row",
            include_str!("../../rustviz-plugin/steps/76/two_positions_in_a_row.rs"),
            (1, 0, 0),
        ),
        (
            "read_a_range",
            include_str!("../../rustviz-plugin/steps/76/read_a_range.rs"),
            (4, 0, 0),
        ),
        (
            "copy_the_number",
            include_str!("../../rustviz-plugin/steps/76/copy_the_number.rs"),
            (2, 0, 0),
        ),
        (
            "bytes_in_a_slice",
            include_str!("../../rustviz-plugin/steps/76/bytes_in_a_slice.rs"),
            (2, 0, 0),
        ),
        (
            "trim_a_slice",
            include_str!("../../rustviz-plugin/steps/76/trim_a_slice.rs"),
            (3, 0, 0),
        ),
        (
            "a_slice_in_one_arm",
            include_str!("../../rustviz-plugin/steps/76/a_slice_in_one_arm.rs"),
            (2, 0, 0),
        ),
        (
            "start_with_a_slice",
            include_str!("../../rustviz-plugin/steps/76/start_with_a_slice.rs"),
            (3, 0, 0),
        ),
        (
            "borrow_the_entry",
            include_str!("../../rustviz-plugin/steps/76/borrow_the_entry.rs"),
            (2, 0, 0),
        ),
        (
            "send_a_range",
            include_str!("../../rustviz-plugin/steps/76/send_a_range.rs"),
            (2, 0, 0),
        ),
        (
            "whole_or_trimmed",
            include_str!("../../rustviz-plugin/steps/76/whole_or_trimmed.rs"),
            (3, 0, 0),
        ),
        (
            "one_or_two",
            include_str!("../../rustviz-plugin/steps/77/one_or_two.rs"),
            (2, 0, 0),
        ),
        (
            "two_views_of_a_line",
            include_str!("../../rustviz-plugin/steps/77/two_views_of_a_line.rs"),
            (1, 0, 0),
        ),
        (
            "incoming_number",
            include_str!("../../rustviz-plugin/steps/77/incoming_number.rs"),
            (4, 0, 0),
        ),
        (
            "swapped_titles",
            include_str!("../../rustviz-plugin/steps/77/swapped_titles.rs"),
            (2, 0, 0),
        ),
        (
            "fill_number",
            include_str!("../../rustviz-plugin/steps/78/fill_number.rs"),
            (3, 0, 0),
        ),
        (
            "replace_title",
            include_str!("../../rustviz-plugin/steps/78/replace_title.rs"),
            (2, 0, 0),
        ),
        (
            "which_target",
            include_str!("../../rustviz-plugin/steps/78/which_target.rs"),
            (2, 0, 0),
        ),
        (
            "after_slot",
            include_str!("../../rustviz-plugin/steps/79/after_slot.rs"),
            (4, 0, 0),
        ),
        (
            "copied_at_index",
            include_str!("../../rustviz-plugin/steps/79/copied_at_index.rs"),
            (1, 0, 0),
        ),
        (
            "keeping_both",
            include_str!("../../rustviz-plugin/steps/79/keeping_both.rs"),
            (2, 0, 0),
        ),
        (
            "dues",
            include_str!("../../rustviz-plugin/steps/80/dues.rs"),
            (1, 0, 0),
        ),
        (
            "new_total",
            include_str!("../../rustviz-plugin/steps/80/new_total.rs"),
            (2, 0, 0),
        ),
        (
            "change_pencil",
            include_str!("../../rustviz-plugin/steps/80/change_pencil.rs"),
            (2, 0, 0),
        ),
        (
            "read_a_number",
            include_str!("../../rustviz-plugin/steps/83/read_a_number.rs"),
            (3, 0, 0),
        ),
        (
            "read_a_page",
            include_str!("../../rustviz-plugin/steps/83/read_a_page.rs"),
            (3, 0, 0),
        ),
        (
            "give_a_point",
            include_str!("../../rustviz-plugin/steps/83/give_a_point.rs"),
            (2, 0, 0),
        ),
        (
            "add_a_word",
            include_str!("../../rustviz-plugin/steps/84/add_a_word.rs"),
            (1, 0, 0),
        ),
        (
            "read_both",
            include_str!("../../rustviz-plugin/steps/84/read_both.rs"),
            (2, 0, 0),
        ),
        (
            "two_pages",
            include_str!("../../rustviz-plugin/steps/84/two_pages.rs"),
            (2, 0, 0),
        ),
        (
            "which_names",
            include_str!("../../rustviz-plugin/steps/85/which_names.rs"),
            (3, 0, 0),
        ),
        (
            "three_titles",
            include_str!("../../rustviz-plugin/steps/85/three_titles.rs"),
            (2, 0, 0),
        ),
        (
            "lost_inputs",
            include_str!("../../rustviz-plugin/steps/85/lost_inputs.rs"),
            (2, 0, 0),
        ),
        (
            "printed_or_blank",
            include_str!("../../rustviz-plugin/steps/85/printed_or_blank.rs"),
            (4, 0, 0),
        ),
        (
            "trim_or_keep",
            include_str!("../../rustviz-plugin/steps/86/trim_or_keep.rs"),
            (2, 0, 0),
        ),
        (
            "the_last_line",
            include_str!("../../rustviz-plugin/steps/86/the_last_line.rs"),
            (2, 0, 0),
        ),
        (
            "label_or_none",
            include_str!("../../rustviz-plugin/steps/86/label_or_none.rs"),
            (3, 0, 0),
        ),
        (
            "saved_text",
            include_str!("../../rustviz-plugin/steps/86/saved_text.rs"),
            (3, 0, 0),
        ),
        (
            "pick_text",
            include_str!("../../rustviz-plugin/steps/87/pick_text.rs"),
            (3, 0, 0),
        ),
        (
            "an_ending",
            include_str!("../../rustviz-plugin/steps/87/an_ending.rs"),
            (2, 0, 0),
        ),
        (
            "first_two",
            include_str!("../../rustviz-plugin/steps/87/first_two.rs"),
            (2, 0, 0),
        ),
        (
            "a_short_label",
            include_str!("../../rustviz-plugin/steps/87/a_short_label.rs"),
            (2, 0, 0),
        ),
        (
            "higher_score",
            include_str!("../../rustviz-plugin/steps/88/higher_score.rs"),
            (2, 0, 0),
        ),
        (
            "select_score",
            include_str!("../../rustviz-plugin/steps/88/select_score.rs"),
            (2, 0, 0),
        ),
        (
            "the_last_point",
            include_str!("../../rustviz-plugin/steps/89/the_last_point.rs"),
            (2, 0, 0),
        ),
        (
            "same_lifetime",
            include_str!("../../rustviz-plugin/steps/89/same_lifetime.rs"),
            (3, 0, 0),
        ),
        (
            "overtime",
            include_str!("../../rustviz-plugin/steps/89/overtime.rs"),
            (3, 0, 0),
        ),
        (
            "third_player",
            include_str!("../../rustviz-plugin/steps/89/third_player.rs"),
            (3, 0, 0),
        ),
        (
            "say_name",
            include_str!("../../rustviz-plugin/steps/95/say_name.rs"),
            (3, 0, 0),
        ),
        (
            "say_page",
            include_str!("../../rustviz-plugin/steps/95/say_page.rs"),
            (3, 0, 0),
        ),
        (
            "first_word",
            include_str!("../../rustviz-plugin/steps/95/first_word.rs"),
            (4, 0, 0),
        ),
        (
            "say_word",
            include_str!("../../rustviz-plugin/steps/95/say_word.rs"),
            (2, 0, 0),
        ),
        (
            "say_number",
            include_str!("../../rustviz-plugin/steps/96/say_number.rs"),
            (3, 0, 0),
        ),
        (
            "add_name",
            include_str!("../../rustviz-plugin/steps/96/add_name.rs"),
            (1, 0, 0),
        ),
        (
            "say_part",
            include_str!("../../rustviz-plugin/steps/96/say_part.rs"),
            (3, 0, 0),
        ),
        (
            "choice_first",
            include_str!("../../rustviz-plugin/steps/97/choice_first.rs"),
            (2, 0, 0),
        ),
        (
            "choice_last",
            include_str!("../../rustviz-plugin/steps/97/choice_last.rs"),
            (2, 0, 0),
        ),
        (
            "first_input",
            include_str!("../../rustviz-plugin/steps/98/first_input.rs"),
            (2, 0, 0),
        ),
        (
            "unused_view",
            include_str!("../../rustviz-plugin/steps/98/unused_view.rs"),
            (3, 0, 0),
        ),
        (
            "last_index",
            include_str!("../../rustviz-plugin/steps/99/last_index.rs"),
            (2, 0, 0),
        ),
        (
            "last_bound",
            include_str!("../../rustviz-plugin/steps/99/last_bound.rs"),
            (2, 0, 0),
        ),
        (
            "same_receiver",
            include_str!("../../rustviz-plugin/steps/99/same_receiver.rs"),
            (1, 0, 1),
        ),
        (
            "which_word",
            include_str!("../../rustviz-plugin/steps/100/which_word.rs"),
            (1, 0, 0),
        ),
        (
            "nested_number",
            include_str!("../../rustviz-plugin/steps/100/nested_number.rs"),
            (2, 0, 0),
        ),
        (
            "after_push",
            include_str!("../../rustviz-plugin/steps/101/after_push.rs"),
            (2, 0, 0),
        ),
        (
            "before_print",
            include_str!("../../rustviz-plugin/steps/101/before_print.rs"),
            (2, 0, 0),
        ),
        (
            "other_arm",
            include_str!("../../rustviz-plugin/steps/104/other_arm.rs"),
            (3, 0, 0),
        ),
        (
            "inner_name",
            include_str!("../../rustviz-plugin/steps/104/inner_name.rs"),
            (3, 0, 0),
        ),
        (
            "at_entry",
            include_str!("../../rustviz-plugin/steps/105/at_entry.rs"),
            (4, 0, 0),
        ),
        (
            "method_inputs",
            include_str!("../../rustviz-plugin/steps/106/method_inputs.rs"),
            (7, 0, 0),
        ),
        (
            "back_to_owner",
            include_str!("../../rustviz-plugin/steps/107/back_to_owner.rs"),
            (4, 0, 0),
        ),
        (
            "after_skip",
            include_str!("../../rustviz-plugin/steps/108/after_skip.rs"),
            (4, 0, 0),
        ),
        (
            "already_saved",
            include_str!("../../rustviz-plugin/steps/109/already_saved.rs"),
            (7, 0, 0),
        ),
        (
            "from_pointer",
            include_str!("../../rustviz-plugin/steps/110/from_pointer.rs"),
            (5, 0, 0),
        ),
        (
            "push_after_choice",
            include_str!("../../rustviz-plugin/steps/111/push_after_choice.rs"),
            (7, 0, 0),
        ),
        (
            "at_generation",
            include_str!("../../rustviz-plugin/steps/112/at_generation.rs"),
            (5, 0, 0),
        ),
        (
            "two_borrows",
            include_str!("../../rustviz-plugin/steps/113/two_borrows.rs"),
            (2, 0, 0),
        ),
        (
            "literal_arm",
            include_str!("../../rustviz-plugin/steps/113/literal_arm.rs"),
            (2, 0, 0),
        ),
        (
            "saved_number",
            include_str!("../../rustviz-plugin/steps/114/saved_number.rs"),
            (2, 0, 0),
        ),
        (
            "receiver",
            include_str!("../../rustviz-plugin/steps/115/receiver.rs"),
            (5, 0, 0),
        ),
        (
            "before_the_split",
            include_str!("../../rustviz-plugin/steps/117/before_the_split.rs"),
            (5, 0, 0),
        ),
        (
            "which_variant",
            include_str!("../../rustviz-plugin/steps/117/which_variant.rs"),
            (4, 0, 0),
        ),
        (
            "test_inputs",
            include_str!("../../rustviz-plugin/steps/117/test_inputs.rs"),
            (9, 0, 0),
        ),
        (
            "reading_twice",
            include_str!("../../rustviz-plugin/steps/117/reading_twice.rs"),
            (6, 0, 0),
        ),
        (
            "after_the_supply",
            include_str!("../../rustviz-plugin/steps/116/after_the_supply.rs"),
            (2, 0, 0),
        ),
        (
            "return_then_drop",
            include_str!("../../rustviz-plugin/steps/116/return_then_drop.rs"),
            (5, 0, 0),
        ),
        (
            "chosen_index",
            include_str!("../../rustviz-plugin/steps/65/chosen_index.rs"),
            (1, 0, 1),
        ),
        (
            "choosing_start",
            include_str!("../../rustviz-plugin/steps/65/choosing_start.rs"),
            (1, 0, 1),
        ),
        (
            "choosing_end",
            include_str!("../../rustviz-plugin/steps/65/choosing_end.rs"),
            (1, 0, 1),
        ),
        (
            "two_limits",
            include_str!("../../rustviz-plugin/steps/65/two_limits.rs"),
            (1, 0, 2),
        ),
        (
            "a_score",
            include_str!("../../rustviz-plugin/steps/65/a_score.rs"),
            (2, 0, 0),
        ),
        (
            "saved_reader",
            include_str!("../../rustviz-plugin/steps/65/saved_reader.rs"),
            (2, 0, 0),
        ),
        (
            "first_copy",
            include_str!("../../rustviz-plugin/steps/65/first_copy.rs"),
            (1, 0, 0),
        ),
        (
            "maybe_read",
            include_str!("../../rustviz-plugin/steps/65/maybe_read.rs"),
            (2, 0, 0),
        ),
        (
            "optional_print",
            include_str!("../../rustviz-plugin/steps/63/optional_print.rs"),
            (3, 0, 0),
        ),
        (
            "one_heading",
            include_str!("../../rustviz-plugin/steps/63/one_heading.rs"),
            (2, 0, 0),
        ),
        (
            "after_change",
            include_str!("../../rustviz-plugin/steps/63/after_change.rs"),
            (5, 0, 0),
        ),
        (
            "fixed_caption",
            include_str!("../../rustviz-plugin/steps/63/fixed_caption.rs"),
            (2, 0, 0),
        ),
        (
            "two_positions",
            include_str!("../../rustviz-plugin/steps/56/two_positions.rs"),
            (2, 0, 0),
        ),
        (
            "two_sources",
            include_str!("../../rustviz-plugin/steps/56/two_sources.rs"),
            (2, 0, 0),
        ),
        (
            "next_count",
            include_str!("../../rustviz-plugin/steps/56/next_count.rs"),
            (2, 0, 0),
        ),
        (
            "old_label",
            include_str!("../../rustviz-plugin/steps/56/old_label.rs"),
            (2, 0, 0),
        ),
        (
            "first_item",
            include_str!("../../rustviz-plugin/steps/55/first_item.rs"),
            (2, 0, 0),
        ),
        (
            "text_range",
            include_str!("../../rustviz-plugin/steps/55/text_range.rs"),
            (2, 0, 0),
        ),
        (
            "copied_number",
            include_str!("../../rustviz-plugin/steps/55/copied_number.rs"),
            (1, 0, 0),
        ),
        (
            "all_the_text",
            include_str!("../../rustviz-plugin/steps/55/all_the_text.rs"),
            (2, 0, 0),
        ),
        (
            "update_count",
            include_str!("../../rustviz-plugin/steps/54/update_count.rs"),
            (4, 0, 0),
        ),
        (
            "first_number",
            include_str!("../../rustviz-plugin/steps/54/first_number.rs"),
            (1, 0, 1),
        ),
        (
            "replace_label",
            include_str!("../../rustviz-plugin/steps/54/replace_label.rs"),
            (2, 0, 0),
        ),
        (
            "unused_id",
            include_str!("../../rustviz-plugin/steps/54/unused_id.rs"),
            (3, 0, 0),
        ),
        (
            "trimmed",
            include_str!("../../rustviz-plugin/steps/52/trimmed.rs"),
            (1, 0, 0),
        ),
        (
            "length",
            include_str!("../../rustviz-plugin/steps/52/length.rs"),
            (2, 0, 0),
        ),
        (
            "trim_receivers",
            include_str!("../../rustviz-plugin/steps/52/trim_receivers.rs"),
            (4, 0, 0),
        ),
        (
            "other_trim",
            include_str!("../../rustviz-plugin/steps/52/other_trim.rs"),
            (2, 0, 0),
        ),
        (
            "grouped_inputs",
            include_str!("../../rustviz-plugin/steps/51/grouped_inputs.rs"),
            (3, 0, 0),
        ),
        (
            "grouped_title",
            include_str!("../../rustviz-plugin/steps/51/grouped_title.rs"),
            (2, 0, 0),
        ),
        (
            "grouped_calls",
            include_str!("../../rustviz-plugin/steps/51/grouped_calls.rs"),
            (4, 0, 0),
        ),
        (
            "grouped_clone",
            include_str!("../../rustviz-plugin/steps/51/grouped_clone.rs"),
            (1, 0, 0),
        ),
    ]
    .map(|(name, src, counts)| (name.to_owned(), src.to_owned(), counts));
    // An accounting assertion selects its source by this label.
    let mut labels = std::collections::BTreeSet::new();
    for (label, ..) in &examples {
        assert!(labels.insert(label), "ambiguous control {label}");
    }
    common::run("controls", &examples, "RV_JOBS", accounting);
}

// Change only when an operand finishes. Both panels in a pair
// have the same height. The links, words, dots, arrows and joints
// of either timeline agree with one another, even after the swap.
#[test]
fn the_receipt_must_belong_to_this_program() {
    for (signature, body) in [
        (
            "copy_back(mut price: i32)",
            "let view = &price;\n    price = (\n        *view",
        ),
        (
            "add_pages(mut pages: i32)",
            "let r = &mut pages;\n    *r += (\n        1",
        ),
        (
            "rename(mut book: String)",
            "book = String::from(\n        \"Rust\"",
        ),
        (
            "edition(new: bool)",
            "let book; if new { let year = 2024; }\n    book = (\n        String::from(\"Rust\")",
        ),
        (
            "title(new: bool, next: String)",
            "let book; if new { let year = 2024; }\n    book = (\n        next",
        ),
        ("discard()", "String::from(\n        \"Rust\""),
    ] {
        let program = |close| format!("fn {signature} {{\n    {body}\n{close}\n    ;\n}}\n");
        // A link to ')' still finds ')' on the other page.
        // Only one of the two belongs to the expression.
        let first = program("    )\n//  )");
        let last = program("//  )\n    )");
        let a = common::plugin::render(&first).unwrap();
        let b = common::plugin::render(&last).unwrap();
        assert_eq!(a.height(), b.height());
        for (src, page, other) in [(&first, &a, &b), (&last, &b, &a)] {
            assert_eq!(page::verify(src, page, false).drawn, 1);
            let swapped = other.timeline_panel_string();
            assert!(
                std::panic::catch_unwind(|| page::verify_timeline(src, page, &swapped, false))
                    .is_err(),
                "{signature}"
            );
        }
    }
}

#[test]
fn one_required_input_can_have_two_first_conflicts() {
    let source = include_str!("../../rustviz-plugin/steps/63/after_change.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 5);
    let timeline = page.timeline_panel_string();
    // On lines 29 and 30, one call of counter, then two triples.
    // Both cite score and its loan. Only the action differs.
    let links = "[1,2,3,4,5,3,4,6]";
    assert_eq!(timeline.matches(links).count(), 2);
    for altered in [
        "[1,2,4,3,4,5,3,4,6]",     // the loan also listed as another input
        "[1,2,3,4,5,3,4,6,3,4,5]", // the same conflict twice
    ] {
        let changed = timeline.replace(links, altered);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err(),
            "{altered}"
        );
    }

    // Remove the update and renumber the remaining links. Every
    // range is still used, but the sentence names two actions.
    let changed = timeline
        .replace(
            "[[24,12,19]],[[23,13,18]],[[24,25,30]],[[27,8,13]],[[29,16,21]]",
            "[[24,12,19]],[[23,13,18]],[[24,25,30]],[[29,16,21]]",
        )
        .replace(links, "[1,2,3,4,5]");
    assert_ne!(changed, timeline);
    assert!(
        std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false)).is_err()
    );

    let source = include_str!("../../rustviz-plugin/steps/89/same_lifetime.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 3);
    // The other two inputs precede the triple for a.
    let timeline = page.timeline_panel_string();
    let changed = timeline
        .replacen(
            "[[8,30,31]],[[8,38,39]],[[7,14,15]]",
            "[[8,30,31]],[[7,14,15]]",
            1,
        )
        .replacen("[1,2,3,4,5,6,7]", "[1,2,3,4,5,6]", 1);
    assert_ne!(changed, timeline);
    assert!(
        std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false)).is_err()
    );
}

#[test]
fn the_formatter_uses_the_named_reference() {
    let source = include_str!("../../rustviz-plugin/steps/69/same_return.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 4);
    let timeline = page.timeline_panel_string();
    let changed = timeline.replace("used to format p and r", "used to format q and r");
    assert_ne!(changed, timeline);
    assert!(
        std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false)).is_err()
    );
}

#[test]
fn the_same_two_visits_distinguish_a_move_from_a_replacement() {
    for (source, count, old, new) in [
        (
            include_str!("../../rustviz-plugin/steps/71/another_value.rs"),
            6,
            "s moved on L7 and may not have a new value, so you can’t use s. Otherwise,",
            "s may have moved on L7, so you can’t use s. Otherwise,",
        ),
        (
            include_str!("../../rustviz-plugin/steps/28/other_owner.rs"),
            3,
            "a may have moved on L9, so you can’t use a. Otherwise,",
            "a moved on L9 and may not have a new value, so you can’t use a. Otherwise,",
        ),
    ] {
        let page = common::plugin::render(source).unwrap();
        assert_eq!(page::verify(source, &page, false).drawn, count);
        let timeline = page.timeline_panel_string();
        // Change the title and the text of its item together.
        assert_eq!(timeline.matches(old).count(), 2);
        let changed = timeline.replace(old, new);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err()
        );
    }
}

#[test]
fn an_argument_number_is_a_source_coordinate() {
    let source = include_str!("../../rustviz-plugin/steps/69/two_inputs.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 9);
    let timeline = page.timeline_panel_string();
    for (from, to) in [
        ("used for argument 1", "used for argument 2"),
        ("arguments 1 and 4", "arguments 1 and 3"),
        ("used for argument 2", "used for argument 1"),
        ("argument 2 until", "argument 1 until"),
    ] {
        let changed = timeline.replace(from, to);
        assert_ne!(changed, timeline);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err()
        );
    }
}

#[test]
fn a_separate_call_end_keeps_the_return_to_its_owner() {
    let source = include_str!("../../rustviz-plugin/steps/107/back_to_owner.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 4);
    let timeline = page.timeline_panel_string();
    let doc = roxmltree::Document::parse(&timeline).unwrap();
    for owner in ["a", "b", "v"] {
        let arrow = doc
            .descendants()
            .find(|m| {
                m.attribute("data-rv-event") == Some("end_borrow")
                    && m.attribute("data-rv-to-label") == Some(owner)
            })
            .unwrap();
        let mut changed = timeline.to_string();
        changed.replace_range(arrow.range(), "");
        roxmltree::Document::parse(&changed).unwrap();
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err()
        );
    }
}

#[test]
fn the_receiver_is_outside_the_parentheses() {
    let source = include_str!("../../rustviz-plugin/steps/106/method_inputs.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 7);
    let timeline = page.timeline_panel_string();
    for (from, to) in [
        ("as its receiver", "for argument 1"),
        ("for its argument", "as its receiver"),
        ("used for the argument", "used for argument 2"),
        ("used for argument 2", "used for argument 3"),
        ("for argument 3 until", "for argument 2 until"),
    ] {
        let changed = timeline.replace(from, to);
        assert_ne!(changed, timeline);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err()
        );
    }
}

#[test]
fn the_result_and_the_binding_need_the_same_input() {
    let source = include_str!("../../rustviz-plugin/steps/139/from_calls.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 18);
    let timeline = page.timeline_panel_string();
    // Each of these links still reaches the final ) of get().
    for (from, to) in [
        ("[[24,25,26]],[[24,16,17]]", "[[18,29,30]],[[24,16,17]]"),
        ("[[24,21,24]],[[24,25,26]]", "[[24,21,24]],[[18,29,30]]"),
        ("[[18,29,30]],[[18,20,21]]", "[[24,25,26]],[[18,20,21]]"),
    ] {
        let changed = timeline.replace(from, to);
        assert_ne!(changed, timeline);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err()
        );
    }
}

#[test]
fn the_date_and_the_underlined_operand_must_agree() {
    let source = include_str!("../../rustviz-plugin/steps/69/whole_initializer.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 6);
    let timeline = page.timeline_panel_string();
    // Both these links reach a real closing delimiter.
    // Leave the sentence and the date of the contact unchanged.
    for (from, to) in [("[[6,4,5]]", "[[4,4,5]]"), ("[[46,8,9]]", "[[21,4,5]]")] {
        let changed = timeline.replace(from, to);
        assert_ne!(changed, timeline);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &changed, false))
                .is_err()
        );
    }
}

#[test]
fn two_matching_texts_still_need_the_right_visits() {
    let source = include_str!("../../rustviz-plugin/steps/69/first_kept.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 4);
    let timeline = page.timeline_panel_string();
    for (from, to) in [
        ("b may have been borrowed immutably on L8. Using first would make that borrow",
        "Using first would make the immutable borrow of b on L8"),
        ("b may have been borrowed mutably by the call on L23. Using first would make that borrow conflict with that call",
        "Using first would make that borrow conflict with the call on L23"),
    ] {
        assert!(timeline.matches(from).count() >= 2);
        let altered = timeline.replace(from,to);
        assert!(std::panic::catch_unwind(|| page::verify_timeline(source, &page, &altered, false)).is_err());
    }
}

#[test]
fn the_other_arm_has_its_own_audience() {
    let source = include_str!("../../rustviz-plugin/steps/69/another_arm.rs");
    let page = common::plugin::render(source).unwrap();
    assert_eq!(page::verify(source, &page, false).drawn, 4);
    let timeline = page.timeline_panel_string();
    for (from, to) in [
        (
            "in another arm, where a may move on L41",
            "in the other branch, where a may move on L41",
        ),
        (
            "in another arm, where a may move on L41",
            "in another arm, where a moves on L41",
        ),
        (
            "Using r here could also keep that borrow alive",
            "Using r here would also keep that borrow alive",
        ),
        (
            "in the other branch, where a is reassigned on L18",
            "in the other branch, where a may be reassigned on L18",
        ),
    ] {
        assert!(timeline.matches(from).count() >= 2);
        let altered = timeline.replace(from, to);
        assert!(
            std::panic::catch_unwind(|| page::verify_timeline(source, &page, &altered, false))
                .is_err()
        );
    }
}

#[test]
fn inline_edits_after_hidden_helpers_use_the_original_bytes() {
    let source = "#!/usr/bin/env rust-script\n\
                  fn r#type() {} // rustviz: hide\n\
                  fn cafe\u{301}() {} // rustviz: hide\n\
                  fn read(mut book: String) { r#type(); café(); let next = book; }\n";
    let rv = common::plugin::render(source).unwrap();
    let r = page::verify(source, &rv, common::enabled("RV3_ORACLE"));
    assert_eq!((r.author, r.drawn), (2, 1));
    assert!(rv
        .code_panel_string()
        .contains("Lines 2 to 3 not shown: `r#type`, `<tspan>cafe\u{301}</tspan>`."));
    assert!(rv.author_warnings().is_empty());
    let cuts: Vec<_> = r
        .gaps
        .iter()
        .filter(|g| g.name == "book" && g.full && g.exclusive)
        .filter_map(|g| g.inline)
        .collect();
    let calls: Vec<_> = source.match_indices("();").map(|(at, _)| at + 3).collect();
    assert_eq!(cuts, calls);
}

#[test]
fn normalized_file_has_the_same_links_and_inventory() {
    let bytes = include_str!("../../rustviz-plugin/steps/4/tokens.rs");
    let lf = page::normalized(bytes);
    let crlf = format!("\u{feff}{}", lf.replace('\n', "\r\n"));
    let a = common::plugin::render(&lf).unwrap();
    let b = common::plugin::render(&crlf).unwrap();
    page::verify(&lf, &a, false);
    page::verify(&crlf, &b, false);
    assert_eq!(a.inventory(), b.inventory());
    assert_eq!(a.notes(), b.notes());
    assert!(a.code_panel_string() == b.code_panel_string());
    assert!(a.timeline_panel_string() == b.timeline_panel_string());
}
