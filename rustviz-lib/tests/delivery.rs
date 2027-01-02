//! A few positive and negative controls, independent of the wider corpus.
//! In CI both plain and mutable uses are compiled at every offered gap.
mod common;

use common::page::{self, Report};
use rustviz_lib::Rustviz;

fn gap(r: &Report, name: &str, row: usize) -> bool {
    r.gaps
        .iter()
        .find(|g| g.name == name && g.row == row)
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
            assert!(!r.gaps.iter().any(|g| g.row == 23 || g.row == 36));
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
                    .find(|g| g.name == name && g.row == row)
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
                    .find(|g| g.name == "x" && g.row == row)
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
        "braces" => {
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
        "through" => {
            assert!(!gap(r, "x", 5) && gap(r, "r", 5));
            assert!(gap(r, "x", 6) && gap(r, "r", 6));
            assert!(rv
                .timeline_panel_string()
                .contains("y moves into x through r. The old value of x is dropped first."));
        }
        "sequence" => {
            assert!(!gap(r, "r", 5) && gap(r, "q", 5));
            assert!(!gap(r, "x", 6) && gap(r, "r", 6) && gap(r, "q", 6));
            assert!(gap(r, "x", 7) && gap(r, "r", 7) && !gap(r, "q", 7));
            assert!(!gap(r, "r", 8));
            assert!(rv
                .timeline_panel_string()
                .contains("so you can’t use old until you assign it a new value."));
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
        "which_calls" => {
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
            use rustviz_lib::{
                MethodLimit::NoSelf,
                Notice::{BlockAssignment, Method, Outside},
            };
            assert_eq!(
                rows,
                [
                    &Method(NoSelf),
                    &Outside,
                    &Outside,
                    &Outside,
                    &BlockAssignment
                ]
            );
            assert_eq!(rv.notes().len(), 3);
        }
        "notices" => {
            use rustviz_lib::Notice::{BlockAssignment, If, Match, Outside};
            let reasons: Vec<_> = rv
                .inventory()
                .iter()
                .filter_map(|f| f.notice.as_ref())
                .collect();
            assert_eq!(
                reasons,
                [
                    &If,
                    &If,
                    &Match,
                    &BlockAssignment,
                    &BlockAssignment,
                    &Outside,
                    &Outside
                ]
            );
            assert_eq!(rv.notes().len(), 4);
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
            assert_eq!(rv.notes().len(), 2);
            assert!(rv.notes()[0].ends_with("an `if`: `flow`."));
            assert!(rv.code_panel_string().contains("hidden"));
        }
        "order" => {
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
            "groups",
            include_str!("../../rustviz-plugin/steps/15/groups.rs"),
            (18, 0, 0),
        ),
        (
            "authors",
            include_str!("../../rustviz-plugin/steps/1/authors.rs"),
            (4, 7, 0),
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
            (1, 2, 10),
        ),
        (
            "neighbors",
            include_str!("../../rustviz-plugin/steps/4/neighbors.rs"),
            (3, 1, 2),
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
            (3, 0, 2),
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
            (4, 0, 11),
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
            (2, 0, 7),
        ),
        (
            "last_pointer",
            include_str!("../../rustviz-plugin/steps/19/last_pointer.rs"),
            (3, 0, 0),
        ),
        (
            "which_calls",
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
            (5, 0, 2),
        ),
        (
            "permissions",
            include_str!("../../rustviz-plugin/steps/16/permissions.rs"),
            (7, 0, 0),
        ),
        (
            "reasons",
            include_str!("../../rustviz-plugin/steps/16/reasons.rs"),
            (2, 0, 5),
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
            "through",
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
            "braces",
            include_str!("../../rustviz-plugin/steps/19/braces.rs"),
            (6, 0, 0),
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
            "one_statement",
            include_str!("../../rustviz-plugin/steps/19/one_statement.rs"),
            (8, 0, 0),
        ),
        (
            "last_use",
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
            (5, 0, 12),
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
            (13, 0, 5),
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
            (6, 0, 4),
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
    ]
    .map(|(name, src, counts)| (name.to_owned(), src.to_owned(), counts));
    // An accounting assertion selects its source by this label.
    let mut labels = std::collections::BTreeSet::new();
    for (label, ..) in &examples {
        assert!(labels.insert(label), "ambiguous control {label}");
    }
    common::run("controls", &examples, "RV_JOBS", accounting);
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
