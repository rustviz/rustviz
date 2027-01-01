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
                    &Match,
                    &BlockAssignment,
                    &BlockAssignment,
                    &Outside,
                    &Outside
                ]
            );
            assert_eq!(rv.notes().len(), 4);
        }
        "braces" => {
            assert!(gap(r, "right", 7) && !gap(r, "x", 10));
            assert!(gap(r, "c", 36));
            assert!(!r.gaps.iter().any(|g| g.row == 35));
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
        "mention" => {
            assert!(!gap(r, "s", 5) && !gap(r, "s", 29));
            assert!(r.gaps.iter().all(|g| g.row < 8 || g.row > 26));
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
        "neighbors" => {
            assert!(gap(r, "s", 12));
            assert!(!gap(r, "s", 14));
            assert!(!r.gaps.iter().any(|g| g.row == 13), "inside a comment");
            assert_eq!(rv.notes().len(), 1);
            assert!(rv.notes()[0].ends_with("one line: `busy`."));
            assert!(rv.code_panel_string().contains("flow"));
            assert!(!rv.code_panel_string().contains("hidden"));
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
            (3, 0, 3),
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
            "authors",
            include_str!("../../rustviz-plugin/steps/1/authors.rs"),
            (3, 8, 0),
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
            "neighbors",
            include_str!("../../rustviz-plugin/steps/4/neighbors.rs"),
            (3, 2, 1),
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
            (5, 0, 2),
        ),
        (
            "returns",
            include_str!("../../rustviz-plugin/steps/11/returns.rs"),
            (8, 0, 0),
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
            (3, 0, 12),
        ),
        (
            "constants",
            include_str!("../../rustviz-plugin/steps/14/constants.rs"),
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
            "waiting_method",
            include_str!("../../rustviz-plugin/steps/43/waiting_method.rs"),
            (2, 0, 0),
        ),
        (
            "book_methods",
            include_str!("../../rustviz-plugin/steps/43/book_methods.rs"),
            (1, 0, 3),
        ),
        (
            "typed_methods",
            include_str!("../../rustviz-plugin/steps/43/typed_methods.rs"),
            (1, 0, 3),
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
            (3, 0, 4),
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
            "coerced_inputs",
            include_str!("../../rustviz-plugin/steps/34/coerced_inputs.rs"),
            (1, 0, 1),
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
            "two_inputs",
            include_str!("../../rustviz-plugin/steps/32/two_inputs.rs"),
            (1, 0, 1),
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
            "longest",
            include_str!("../../rustviz-plugin/steps/30/longest.rs"),
            (2, 0, 1),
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
            (3, 0, 6),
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
            "tokens",
            include_str!("../../rustviz-plugin/steps/4/tokens.rs"),
            (3, 0, 0),
        ),
    ]
    .map(|(name, src, counts)| (name.to_owned(), src.to_owned(), counts));
    // The name selects the extra assertions made about each page.
    let mut names = std::collections::BTreeSet::new();
    for (name, _, _) in &examples {
        assert!(names.insert(name), "duplicate control {name}");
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
