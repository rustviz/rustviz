//! Change only the stated certainty, position or mode. Every
//! occurrence and every link in the companion column is unchanged.
use super::positions::check_marks;

#[test]
fn use_and_owner_have_separate_certainty() {
    check_marks("87/the_next_use", &[
        ("back", "8", "b",
            "r may be used on L9 in the next iteration or on L12 after the loop, so b stays borrowed here.",
            "r may be used on L9 in the next iteration, so b stays borrowed here."),
        ("back", "17", "book", "r is used on L18", "r may be used on L18"),
        ("back", "24", "book", "r may be used on L26", "r is used on L26"),
        ("back", "33", "next", "r is used on L33 at the next test", "r may be used on L33 in the next iteration"),
        ("back", "59", "second", "second may stay borrowed", "second stays borrowed"),
        ("back", "70", "second", "second stays borrowed", "second may stay borrowed"),
        ("back", "81", "book", "or q may be used", "and q is used"),
    ]);
}

#[test]
fn a_later_use_need_not_move_the_book() {
    check_marks(
        "87/the_next_use",
        &[
            (
                "line",
                "39",
                "book",
                "the next iteration would move it again",
                "the next iteration would read it",
            ),
            (
                "line",
                "46",
                "book",
                "L45 would move it again in the next iteration",
                "L46 would move it again in the next iteration",
            ),
            (
                "line",
                "53",
                "book",
                "L52 needs book in the next iteration",
                "L52 would move it again in the next iteration",
            ),
        ],
    );
}

#[test]
fn a_line_can_hold_two_different_uses() {
    check_marks(
        "87/same_line",
        &[
            (
                "back",
                "6",
                "book",
                "r is used on L7",
                "r may be used on L7",
            ),
            (
                "back",
                "13",
                "book",
                "at the next test and may be used on L13 in the next iteration",
                "at the next test",
            ),
            (
                "back",
                "18",
                "first",
                "r may be used on L22",
                "r is used on L22",
            ),
            (
                "back",
                "29",
                "book",
                "r is used on L30",
                "r is used on L30 or L31",
            ),
            (
                "back",
                "36",
                "book",
                "and may be used on L40",
                "and is used on L40",
            ),
        ],
    );
}

#[test]
fn name_the_test_by_line() {
    check_marks(
        "86/where_the_use_is",
        &[
            (
                "line",
                "61",
                "ticket",
                "L62 needs ticket",
                "check(ticket) on L62 needs it",
            ),
            (
                "line",
                "63",
                "ticket",
                "L62 would move it again at the next test",
                "L62 would move it again in the next iteration",
            ),
        ],
    );
}
