//! Programs 561 to 640 of the old tests' list.
//!
//! Each entry's comment says what is true in the program, about the point of
//! the old tests of `corpus.rs`. The texts asked for are only the names and the
//! Rust words that every right sentence about the mark needs.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // Each function gives its parameter to the caller inside the value it returns:
    // a tuple, a Vec or an array in Some or Ok. A constructor receives nothing.
    Program {
        id: "ctor_returned_literal_1185",
        must_contain: &[("s@L5:dot", "move"), ("s@L8:dot", "move"), ("s@L11:dot", "move"), ("s@L14:dot", "move"), ("t@L14:dot", "move"), ("s@L17:dot", "move")],
        must_not_contain: &[("s@L8:dot", "moves to Some"), ("s@L17:dot", "to Ok"), ("s@L8:dot", "is dropped")],
        lines: &[Usable("s", 4, 5), Unusable("s", 5, 6), Unusable("s", 8, 9), Unusable("t", 14, 15), Usable("_a", 20, 25), Notch("_a", 25)],
        ..PROGRAM
    },
    // `match Some(f)` builds a temporary Option, and f moves into it for certain,
    // so f can't be used after the match head. h moves on to y, which is dropped
    // on L24, and nothing is left to drop for h. n is an i32 and is only copied.
    Program {
        id: "ctor_scrutinee_807",
        must_contain: &[("f@L15:dot", "move"), ("h@L22:dot", "move"), ("g@L41:dot", "move"), ("w@L55:dot", "move"), ("a@L61:dot", "move"), ("b@L68:dot", "move")],
        must_not_contain: &[("f@L15:dot", "moves to Some"), ("h@L25:dot", "Its resource is dropped"), ("n@L68:dot", "moves")],
        lines: &[Usable("f", 14, 15), Unusable("f", 15, 19), Unusable("h", 22, 25), Unusable("g", 41, 45), Unusable("b", 68, 72), Usable("n", 68, 72), NoNotch("h", 25), NoNotch("g", 45)],
        ..PROGRAM
    },
    // The mutable reference in head moves into cur. On each pass n borrows from
    // *cur, n.val changes through n, and cur gets a reference to n.next, which it
    // keeps for the next pass. No node is moved or dropped.
    Program {
        id: "cursor_as_deref_mut_2023",
        must_contain: &[("head@L4:dot", "move"), ("n.next@L7:dot", "borrow")],
        must_not_contain: &[("n@L6:dot", "moves"), ("cur@L7:dot", "is dropped"), ("cur@L9:dot", "is dropped")],
        lines: &[Usable("head", 3, 4), Unusable("head", 4, 9), Usable("n", 5, 6), Unusable("n.next", 7, 8)],
        ..PROGRAM
    },
    // The mutable reference in head moves into cur, which then walks the list: it
    // gets `&mut n.next` on each pass. No node is moved or dropped.
    Program {
        id: "cursor_as_mut_2023",
        must_contain: &[("head@L9:dot", "move")],
        must_not_contain: &[("cur@L10:dot", "is dropped"), ("n@L10:dot", "is dropped"), ("cur@L11:dot", "is dropped")],
        lines: &[Usable("head", 8, 9), Unusable("head", 9, 11), Usable("cur", 9, 10)],
        ..PROGRAM
    },
    // head is lent mutably to the walk through cur, which is over when the loop
    // ends. map_or takes head by value on L11, so nothing is left of it to drop.
    Program {
        id: "cursor_as_mut_main_2023",
        must_contain: &[("head@L6:dot", " mutabl"), ("head@L11:dot", "move"), ("n@L8:dot", "n")],
        must_not_contain: &[("head@L11:dot", "copied"), ("head@L13:dot", "Its resource is dropped"), ("n@L8:dot", "moves")],
        lines: &[Unusable("head", 6, 7), Usable("head", 10, 11), Unusable("head", 11, 13), Usable("total", 11, 13), NoNotch("head", 13)],
        ..PROGRAM
    },
    // list is an immutable reference, so cur gets a copy of it. On L9 cur gets a
    // reference to the List in next's Box. Nothing is moved, changed or dropped.
    Program {
        id: "cursor_cons_ref_2023",
        must_contain: &[("list>cur@L6:arrow", "cur")],
        must_not_contain: &[("list@L6:dot", "moves"), ("cur@L9:dot", "is dropped"), ("next@L9:dot", "moves")],
        lines: &[Usable("list", 4, 6), Usable("cur", 6, 7), Usable("next", 7, 9), Usable("n", 5, 12)],
        ..PROGRAM
    },
    // The iterator holds a copy of head, an immutable reference: head isn't moved
    // and nothing is borrowed mutably. v is an immutable reference on each pass.
    Program {
        id: "cursor_for_list_iter_2023",
        must_contain: &[("v@L16:dot", "v")],
        must_not_contain: &[("head@L16:dot", "moves"), ("head@L16:dot", " mutabl"), ("v@L17:dot", "moves")],
        lines: &[ReadOnly("v", 16, 17), Usable("sum", 15, 20), Usable("n", 8, 10), ReadOnly("head", 14, 16)],
        ..PROGRAM
    },
    // head moves into cur. n.val is an i32 and is copied into last on L10. On L11
    // cur gets a mutable reference to n.next and keeps it for the next pass.
    Program {
        id: "cursor_loop_match_2023",
        must_contain: &[("head@L5:dot", "move"), ("n@L11:dot", "borrow")],
        must_not_contain: &[("n@L10:dot", "moves"), ("cur@L11:dot", "is dropped"), ("last@L10:dot", "dropped")],
        lines: &[Usable("head", 4, 5), Unusable("head", 5, 17), Usable("last", 6, 17), Usable("n", 9, 11)],
        ..PROGRAM
    },
    // l borrows from n.leaf only inside the `if let`: n.leaf can be used again
    // after L9, and n.next is lent to cur on L11. No leaf or node is moved.
    Program {
        id: "cursor_nested_option_box_2023",
        must_contain: &[("head@L6:dot", "move"), ("n@L8:dot", "borrow"), ("n@L11:dot", "borrow")],
        must_not_contain: &[("l@L9:dot", "moves"), ("cur@L11:dot", "is dropped"), ("n@L11:dot", "n moves")],
        lines: &[Unusable("head", 6, 13), Usable("n", 7, 8), Usable("l", 8, 9), Usable("n", 10, 11)],
        ..PROGRAM
    },
    // take leaves None in head, which stays usable. On each pass the Box in cur
    // moves into n, cur gets a new value while it holds none, and n is dropped at
    // the end of the pass. After the loop cur holds nothing that needs a drop.
    Program {
        id: "cursor_take_2023",
        must_contain: &[("head@L6:dot", "borrow"), ("cur@L7:dot", "mov"), ("n@L10:dot", "dropped")],
        must_not_contain: &[("head@L6:dot", "head moves"), ("cur@L9:dot", "The old one is dropped"), ("cur@L12:dot", "Its resource is dropped")],
        lines: &[Usable("head", 4, 12), Usable("total", 5, 12), Usable("n", 7, 9), Unusable("cur", 8, 9), Notch("n", 10), NoNotch("cur", 12)],
        ..PROGRAM
    },
    // moved is dropped by drop on L5, whatever assert! finds in flag, and is not
    // dropped again at the end. flag is only read.
    Program {
        id: "shapes/cxrt1_f3_assert",
        must_contain: &[("moved@L5:dot", "drop")],
        must_not_contain: &[("moved@L8:dot", "Its resource is dropped"), ("flag@L6:dot", "moves")],
        lines: &[Usable("moved", 4, 5), Unusable("moved", 5, 8), Usable("flag", 3, 8), NoNotch("moved", 8)],
        ..PROGRAM
    },
    // push gets a mutable borrow of the first String behind writable. cell is only
    // borrowed on L9, and moves into into_inner on L10.
    Program {
        id: "shapes/cxrt1_f4_guard_reference",
        must_contain: &[("writable@L5:dot", "borrow"), ("cell@L9:dot", "borrow"), ("cell@L10:dot", "move")],
        must_not_contain: &[("writable@L5:dot", ".1"), ("cell@L9:dot", "cell moves"), ("cell@L11:dot", "Its resource is dropped")],
        lines: &[Usable("writable", 4, 5), Usable("cell", 8, 10), Unusable("cell", 10, 11), NoNotch("cell", 11)],
        ..PROGRAM
    },
    // by_ref only borrows iter, so the `for` loop can take what is left of it.
    // Each word is dropped at the end of its pass. joined goes to the caller.
    Program {
        id: "shapes/cxrt1_p22_iter_by_ref",
        must_contain: &[("values@L4:dot", "move"), ("iter@L5:dot", "borrow"), ("iter@L7:dot", "move"), ("word@L8:dot", "borrow"), ("prefix@L10:dot", "move"), ("joined@L12:dot", "move")],
        must_not_contain: &[("iter@L5:dot", "iter moves"), ("word@L8:dot", "word moves"), ("joined@L13:dot", "Its resource is dropped")],
        lines: &[Unusable("values", 4, 13), Usable("iter", 4, 7), Unusable("iter", 7, 13), Usable("word", 7, 9), Notch("word", 9), Usable("joined", 6, 12), Unusable("prefix", 10, 13), Unusable("joined", 12, 13)],
        ..PROGRAM
    },
    // s and s2 move into p. `if false` never returns, so the pattern on L14 runs
    // and moves p.a into s5. p.b stays in p and is dropped with it.
    Program {
        id: "edition2024/d462_runtime_store_control",
        must_contain: &[("s@L12:dot", "move"), ("s2@L12:dot", "move"), ("p.a@L14:dot", "s5"), ("p.b@L15:dot", "dropped")],
        must_not_contain: &[("s@L12:dot", "copied"), ("p.b@L14:dot", "moves"), ("p.a@L15:dot", "String is dropped")],
        lines: &[Unusable("s", 12, 15), Unusable("s2", 12, 15), Usable("p", 12, 14), Unusable("p.a", 14, 15), Usable("p.b", 14, 15), Notch("s5", 15)],
        ..PROGRAM
    },
    // v.len() only borrows v; show gets the number it returns, not v. make gives
    // its String to s. v and s are dropped at the end of main.
    Program {
        id: "d46_statement_homes",
        must_contain: &[("v@L27:dot", "borrow"), ("s@L29:dot", "borrow"), ("v@L31:dot", "dropped"), ("s@L31:dot", "dropped")],
        must_not_contain: &[("v@L27:dot", "moves"), ("n@L12:dot", "moves"), ("n@L13:dot", "dropped")],
        lines: &[Usable("v", 25, 31), Usable("s", 28, 31), Usable("n", 11, 13), Notch("v", 31), Notch("s", 31)],
        ..PROGRAM
    },
    // s moves only on the path through L11 and t only in the 0 arm, so neither can
    // be used after its branches. The String in opt moves into x. c is only read.
    Program {
        id: "dashed_arm_hover",
        must_contain: &[("s@L11:dot", "move"), ("s@L14:dot", "borrow"), ("t@L21:dot", "move"), ("t@L25:dot", "borrow"), ("opt@L29:dot", "mov")],
        must_not_contain: &[("s@L14:dot", "moves"), ("t@L25:dot", "moves"), ("c@L9:dot", "moves")],
        lines: &[Usable("s", 7, 9), Unusable("s", 16, 32), Usable("t", 16, 18), Unusable("t", 28, 32), Usable("c", 8, 32), Usable("n", 17, 32), Usable("x", 29, 31), Unusable("opt", 31, 32)],
        ..PROGRAM
    },
    // The `if let` pattern always matches, so a moves into binding and on into
    // value, and its `else` never runs. The compiler checks the `else` all the
    // same: value and saved can't be used after the branches.
    Program {
        id: "dead_else_1873",
        must_contain: &[("a@L5:dot", "move"), ("input@L17:dot", "move"), ("binding@L6:dot", "move")],
        must_not_contain: &[("a@L13:dot", "Its resource is dropped"), ("value@L6:dot", "dropped"), ("a@L5:dot", "to drop")],
        lines: &[Usable("a", 3, 5), Unusable("a", 5, 13), Usable("value", 6, 7), Unusable("value", 11, 13), Unusable("input", 17, 19), Unusable("saved", 17, 19)],
        ..PROGRAM
    },
    // The `else` branches on L13, L23, L35 and L45 never run: g, r, s2 and h keep
    // their values, and are dropped at the end. The compiler checks them all the
    // same, so s2 can't be used after the branches. On L56 the `else` can run.
    Program {
        id: "edition2024/dead_else_987",
        note: "g and r are drawn as usable between the never-running else and the end of the function; `&g` after L14 and `&r` after L24 are E0382.",
        must_contain: &[("f@L10:dot", "move"), ("s1@L33:dot", "move"), ("k@L56:dot", "move")],
        must_not_contain: &[("g@L13:dot", "moves"), ("s2@L35:dot", "moves"), ("h@L45:dot", "dropped")],
        lines: &[Unusable("f", 10, 15), Unusable("s1", 33, 38), Unusable("s2", 36, 38), Usable("y", 36, 38), Usable("h", 41, 48), Notch("h", 48), Unusable("o", 57, 58), Unusable("k", 57, 58)],
        known_wrong_lines: &[Unusable("g", 14, 15), Unusable("r", 24, 25)],
        ..PROGRAM
    },
    // On the paths of L14, L22, L29 and L35 the reference to s8 isn't used again,
    // so s8 can be changed there although the other path still reads it through
    // the reference. L35 drops the old String. s8 is never moved.
    Program {
        id: "dead_loan_call_write_1452",
        must_contain: &[("s8@L12:dot", "immutabl"), ("s8@L14:dot", "borrow"), ("s8@L22:dot", "borrow"), ("s8@L35:dot", "drop"), ("s8@L40:dot", "dropped")],
        must_not_contain: &[("s8@L14:dot", "moves"), ("s8@L22:dot", "s8 moves"), ("r8@L16:dot", "moves")],
        lines: &[ReadOnly("s8", 12, 13), Usable("s8", 14, 15), Usable("s8", 17, 20), ReadOnly("s8", 20, 21), ReadOnly("s8", 33, 34), Usable("s8", 38, 40), Notch("s8", 40), Usable("n", 11, 40)],
        ..PROGRAM
    },
    // r7, r8 and r9 aren't used on the paths that borrow o7, s8 and s9 mutably, so
    // their borrows are over there. a and b move into p and q.
    Program {
        id: "dead_loan_note_row_1443",
        must_contain: &[("o7@L15:dot", "borrow"), ("o7@L17:dot", "borrow"), ("o7@L20:dot", "borrow"), ("s8@L34:dot", "borrow"), ("s9@L50:dot", " mutabl"), ("a@L45:dot", "move"), ("b@L45:dot", "move")],
        must_not_contain: &[("r7@L19:dot", "moves"), ("o7@L20:dot", "o7 moves"), ("s8@L34:dot", "moves")],
        lines: &[ReadOnly("s8", 32, 33), Usable("s8", 38, 40), Usable("s9", 54, 56), Unusable("a", 45, 56), Unusable("b", 45, 56), Usable("p", 45, 56), Notch("q", 56)],
        ..PROGRAM
    },
];
