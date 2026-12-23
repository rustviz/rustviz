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
    // Each branch of L11 and L38 lends to the same reference, and the lender can't
    // be used until that reference's last use. On L28 q holds nothing yet, so p.n
    // can change. On L54 x can change because z gets a new reference on L55.
    Program {
        id: "dead_loan_note_sibling_branch_1153",
        must_contain: &[("s@L12:dot", "borrow"), ("s@L14:dot", "borrow"), ("t@L39:dot", "borrow"), ("t@L41:dot", "borrow"), ("x@L51:dot", "immutabl"), ("y@L55:dot", "borrow")],
        must_not_contain: &[("s@L12:dot", "moves"), ("p.n@L28:dot", "dropped"), ("x@L54:dot", "dropped")],
        lines: &[Usable("s", 8, 11), Unusable("s", 15, 16), ReadOnly("p", 30, 31), Unusable("t", 43, 44), ReadOnly("x", 56, 57), ReadOnly("y", 56, 57), Usable("x", 57, 58), Usable("p", 31, 32)],
        ..PROGRAM
    },
    // Each write is allowed because the reference that borrowed the value gets a
    // new one before it is used again, or, in returns, isn't used on that path.
    // After the branches both lenders stay borrowed until the last use.
    Program {
        id: "dead_loan_write_796",
        must_contain: &[("x@L16:dot", "immutabl"), ("y@L19:dot", "borrow"), ("b@L30:dot", "borrow"), ("e@L45:dot", "borrow"), ("k@L59:dot", "borrow"), ("t@L75:dot", "borrow"), ("w@L77:dot", "borrow"), ("h@L85:dot", "immutabl")],
        must_not_contain: &[("x@L18:dot", "dropped"), ("v@L76:dot", "moves"), ("m@L58:dot", "moves")],
        lines: &[ReadOnly("x", 20, 21), ReadOnly("y", 20, 21), Usable("x", 21, 22), Unusable("m", 61, 62), Unusable("k", 61, 62), Usable("m", 62, 63), ReadOnly("w", 78, 79), Usable("h", 87, 88), ReadOnly("h", 90, 91)],
        ..PROGRAM
    },
    // On the path of L13 c isn't used again, so x can change there. a can change on
    // L29 on every path: r's last use is on L28.
    Program {
        id: "dead_loan_write_near_796",
        must_contain: &[("x@L11:dot", "immutabl"), ("b@L26:dot", "borrow"), ("a@L28:dot", "a"), ("x@L15:dot", "ends")],
        must_not_contain: &[("x@L13:dot", "dropped"), ("a@L29:dot", "only on the other"), ("x@L13:dot", "moves")],
        lines: &[ReadOnly("x", 11, 12), Usable("x", 16, 18), ReadOnly("a", 27, 28), Usable("a", 28, 31), ReadOnly("b", 27, 28)],
        ..PROGRAM
    },
    // (The page leaves three lines out, so its L15 is `consume(s)` in the innermost
    // `if`.) s moves on two of the four paths and is only borrowed on the others,
    // so it can't be used after the branches.
    Program {
        id: "deep_nested_if",
        must_contain: &[("s@L15:dot", "move"), ("s@L17:dot", "borrow"), ("s@L20:dot", "borrow"), ("s@L23:dot", "move"), ("s@L25:dot", "drop")],
        must_not_contain: &[("s@L17:dot", "moves"), ("s@L20:dot", "moves"), ("c1@L12:dot", "moves")],
        lines: &[Usable("s", 8, 12), Unusable("s", 24, 25), Usable("c1", 9, 25), Usable("c2", 10, 12), Usable("c3", 11, 12)],
        ..PROGRAM
    },
    // `let x;` gives x no value; `x = 5` is its first one. x is an i32, so `y = x`
    // copies it and x stays usable. Nothing is dropped.
    Program {
        id: "deferred_init_copy",
        must_contain: &[("x@L9:dot", "to y")],
        must_not_contain: &[("x@L9:dot", "moves"), ("x@L7:dot", "dropped"), ("x@L11:dot", "dropped")],
        lines: &[Usable("x", 7, 11), Usable("y", 9, 11), NoNotch("x", 11)],
        ..PROGRAM
    },
    // Each branch gives s its first value, so nothing is dropped there. s can be
    // used after the branches, and its String is dropped at the end.
    Program {
        id: "deferred_init_if_else",
        must_contain: &[("s@L9:dot", "String"), ("s@L11:dot", "String"), ("s@L13:dot", "borrow"), ("s@L14:dot", "dropped")],
        must_not_contain: &[("s@L9:dot", "dropped"), ("s@L11:dot", "dropped"), ("s@L13:dot", "moves")],
        lines: &[Usable("s", 12, 14), NoNotch("s", 9), NoNotch("s", 11), Notch("s", 14), Usable("c", 6, 14)],
        ..PROGRAM
    },
    // The body of a loop may not run, so s, t and n may have no value after it. On
    // L23 an old String of t is dropped only if there is one. n is an i32.
    Program {
        id: "deferred_init_loop",
        must_contain: &[("s@L11:dot", "String"), ("s@L32:dot", "drop"), ("t@L23:dot", "drop"), ("t@L32:dot", "dropped")],
        must_not_contain: &[("t@L23:dot", "The old one is dropped"), ("n@L28:dot", "dropped"), ("n@L32:dot", "dropped")],
        lines: &[Usable("s", 11, 13), Unusable("s", 13, 31), Unusable("t", 22, 23), Usable("t", 23, 32), Unusable("n", 30, 31), Notch("t", 32)],
        ..PROGRAM
    },
    // The `break` on L13 leaves the loop before s has a value, so s may have none
    // after it. t always has one after its loop: its `break` comes after L26.
    Program {
        id: "deferred_init_loop_break",
        must_contain: &[("s@L18:dot", "String"), ("s@L31:dot", "dropped"), ("t@L26:dot", "String"), ("t@L31:dot", "dropped")],
        must_not_contain: &[("s@L18:dot", "The old one is dropped"), ("t@L26:dot", "dropped"), ("t@L30:dot", "moves")],
        lines: &[Unusable("s", 17, 18), Usable("s", 18, 31), Usable("t", 29, 31), Notch("s", 31), Notch("t", 31), Usable("m", 21, 31)],
        ..PROGRAM
    },
    // Each arm gives s its first value, so nothing is dropped there. s can be used
    // after the match, and its String is dropped at the end.
    Program {
        id: "deferred_init_match",
        must_contain: &[("s@L8:dot", "String"), ("s@L11:dot", "String"), ("s@L14:dot", "String"), ("s@L18:dot", "dropped")],
        must_not_contain: &[("s@L8:dot", "dropped"), ("s@L11:dot", "dropped"), ("s@L14:dot", "dropped")],
        lines: &[Usable("s", 16, 18), Notch("s", 18), NoNotch("s", 11), Usable("n", 4, 18)],
        ..PROGRAM
    },
    // s has a value on L16 only if c was true, so an old String is dropped there
    // only then. t has one at the end only if the 0 arm ran. n is an i32.
    Program {
        id: "deferred_init_maybe",
        must_contain: &[("s@L16:dot", "drop"), ("s@L35:dot", "dropped"), ("t@L30:dot", "String"), ("t@L35:dot", "drop")],
        must_not_contain: &[("s@L16:dot", "The old one is dropped"), ("n@L24:dot", "dropped"), ("n@L35:dot", "dropped")],
        lines: &[Unusable("s", 15, 16), Usable("s", 16, 29), Usable("s", 33, 35), Unusable("n", 23, 24), Usable("n", 24, 35), Unusable("t", 33, 35), Usable("k", 27, 35), Notch("s", 35)],
        ..PROGRAM
    },
    // A loop or an `if` may have given each variable a value before the branches,
    // and the branches may give it a new one: an old String is dropped only if
    // there is one. After L72 and L88 the variable surely has a value.
    Program {
        id: "deferred_init_maybe_held_1036",
        must_contain: &[("s@L21:dot", "drop"), ("t@L32:dot", "drop"), ("u@L48:dot", "drop"), ("v@L60:dot", "drop"), ("w@L72:dot", "drop"), ("w@L74:dot", "dropped"), ("q@L90:dot", "dropped")],
        must_not_contain: &[("s@L17:dot", "The old one is dropped"), ("w@L72:dot", "The old one is dropped")],
        lines: &[Unusable("s", 15, 16), Unusable("s", 20, 21), Unusable("t", 31, 32), Unusable("u", 47, 48), Unusable("v", 59, 60), Unusable("w", 71, 72), Usable("w", 72, 74), Usable("q", 88, 90), Notch("w", 74), Notch("q", 90)],
        ..PROGRAM
    },
    // s gets a value only when c is true, so it can't be used after the branches,
    // and its String is dropped at the end only then. s is never moved.
    Program {
        id: "deferred_init_one_branch",
        must_contain: &[("s@L10:dot", "String"), ("s@L11:dot", "borrow"), ("s@L15:dot", "drop")],
        must_not_contain: &[("s@L10:dot", "dropped"), ("s@L15:dot", "moved"), ("c@L9:dot", "moves")],
        absent_marks: &["unused@"],
        lines: &[Usable("s", 10, 12), Unusable("s", 14, 15), Usable("c", 6, 15), NoNotch("s", 10)],
        ..PROGRAM
    },
    // `let s;` gives s no value. L7 gives it its first one, so nothing is dropped
    // there. The String is dropped at the end.
    Program {
        id: "deferred_init_string",
        must_contain: &[("s@L7:dot", "String"), ("s@L8:dot", "borrow"), ("s@L9:dot", "dropped")],
        must_not_contain: &[("s@L7:dot", "dropped"), ("s@L8:dot", "moves")],
        lines: &[Usable("s", 7, 9), NoNotch("s", 7), Notch("s", 9)],
        ..PROGRAM
    },
    // s is moved into drop in the only branch that gives it a value, so nothing is
    // left to drop at the end. t is dropped at the end only if the 1 arm ran.
    Program {
        id: "deferred_init_then_moved",
        must_contain: &[("s@L11:dot", "move"), ("t@L21:dot", "move"), ("t@L25:dot", "borrow"), ("t@L30:dot", "drop")],
        must_not_contain: &[("s@L30:dot", "String is dropped"), ("s@L30:dot", "resource is dropped"), ("t@L25:dot", "moves")],
        lines: &[Usable("s", 10, 11), Unusable("s", 14, 30), Unusable("t", 28, 30), NoNotch("s", 30), Usable("k", 16, 30)],
        ..PROGRAM
    },
    // L9, L17 and L19 give s and t their first values, so nothing is dropped
    // there. L11 and L22 drop the old Strings.
    Program {
        id: "deferred_init_then_reassign",
        must_contain: &[("s@L11:dot", "drop"), ("t@L22:dot", "drop"), ("s@L24:dot", "dropped"), ("t@L24:dot", "dropped")],
        must_not_contain: &[("s@L9:dot", "dropped"), ("t@L17:dot", "dropped"), ("t@L19:dot", "dropped")],
        lines: &[Usable("s", 9, 24), Usable("t", 20, 24), NoNotch("s", 9), Notch("s", 11), Notch("t", 22), Notch("s", 24), Notch("t", 24)],
        ..PROGRAM
    },
    // s has a value on L14 only if a was true. L15 and L18 drop an old String only
    // if there is one. From L18 on s surely has a value.
    Program {
        id: "deferred_init_two_ifs",
        must_contain: &[("s@L15:dot", "drop"), ("s@L18:dot", "drop"), ("s@L20:dot", "dropped")],
        must_not_contain: &[("s@L11:dot", "dropped"), ("s@L15:dot", "The old one is dropped"), ("s@L18:dot", "The old one is dropped")],
        lines: &[Unusable("s", 13, 14), Unusable("s", 17, 18), Usable("s", 18, 20), Notch("s", 20), Usable("a", 7, 20)],
        ..PROGRAM
    },
    // `*r = y` and `*r = *w` copy 5 into x through r. x is lent mutably to r until
    // r's last use on L8. y is only borrowed and copied. Nothing is dropped.
    Program {
        id: "deref_assign_copy",
        must_contain: &[("x@L5:dot", " mutabl"), ("y@L6:dot", "to *r"), ("x@L8:dot", "ends")],
        must_not_contain: &[("y@L6:dot", "moves"), ("r@L6:dot", "dropped"), ("x@L10:dot", "dropped")],
        lines: &[Usable("x", 2, 5), Unusable("x", 5, 8), Usable("x", 8, 10), Usable("r", 5, 8), ReadOnly("y", 4, 7), ReadOnly("w", 4, 7)],
        ..PROGRAM
    },
    // `*r = y` copies y, an i32. t, u and q2 move into *ra, *b and *rq, so they
    // can't be used after that. Nothing needs a drop when a Q is replaced.
    Program {
        id: "deref_assign_wording",
        must_contain: &[("y@L15:dot", "to *r"), ("t@L25:dot", "move"), ("u@L28:dot", "move"), ("q2@L32:dot", "move"), ("x@L21:dot", "ends")],
        must_not_contain: &[("y@L15:dot", "moves"), ("t@L25:dot", "copied"), ("rq@L32:dot", "dropped")],
        lines: &[Unusable("x", 14, 21), Usable("x", 21, 34), Unusable("a", 24, 25), Usable("a", 25, 34), Unusable("t", 25, 34), Unusable("u", 28, 34), Unusable("q", 31, 32), Unusable("q2", 32, 34), Usable("b", 26, 34)],
        ..PROGRAM
    },
    // y is lent mutably to x until x's last use on L5. `*x = 8` changes y, and z
    // gets a copy of it. Nothing is moved or dropped.
    Program {
        id: "deref_basic",
        must_contain: &[("y@L3:dot", " mutabl"), ("y@L5:dot", "ends")],
        must_not_contain: &[("x@L5:dot", "moves"), ("x@L4:dot", "dropped"), ("y@L6:dot", "dropped")],
        lines: &[Usable("y", 2, 3), Unusable("y", 3, 5), Usable("y", 5, 6), Usable("x", 3, 5), Usable("z", 5, 6)],
        ..PROGRAM
    },
    // `&s` where a &str is wanted, and `&v` where a slice is wanted, borrow s and
    // v. Each stays borrowed until the last use of what holds the borrow.
    Program {
        id: "deref_coercion_holders",
        must_contain: &[("s@L12:dot", "borrow"), ("v@L12:dot", "borrow"), ("s@L13:dot", "ends"), ("v@L13:dot", "ends"), ("s@L19:dot", "ends"), ("s@L26:dot", "ends"), ("v@L26:dot", "ends"), ("s@L32:dot", "ends")],
        must_not_contain: &[("s@L12:dot", "moves"), ("v@L25:dot", " mutabl"), ("v@L13:dot", "dropped")],
        lines: &[ReadOnly("s", 12, 13), ReadOnly("v", 12, 13), ReadOnly("s", 18, 19), ReadOnly("s", 25, 26), ReadOnly("v", 25, 26), Unusable("s", 31, 32), Usable("s", 32, 34)],
        ..PROGRAM
    },
    // Each pattern copies numbers out of what the reference or the Box points to.
    // Nothing is moved: t, p, w and bx all stay usable.
    Program {
        id: "deref_destructure_886",
        must_contain: &[("t@L13:dot", "immutabl"), ("p@L20:dot", "immutabl"), ("w@L23:dot", "immutabl"), ("bx@L28:dot", "dropped"), ("rp.x>x@L21:arrow", "to x"), ("rp.y>y@L21:arrow", "to y"), ("rw.0>m@L24:arrow", "to m")],
        must_not_contain: &[("r@L14:dot", "moves"), ("rp@L21:dot", "moves"), ("bx@L26:dot", "bx moves")],
        lines: &[ReadOnly("t", 13, 18), Usable("t", 18, 28), Usable("p", 21, 28), Usable("bx", 25, 28), Usable("c", 14, 28), Usable("whole", 18, 28), Usable("g", 26, 28), Notch("bx", 28), NoNotch("t", 28)],
        ..PROGRAM
    },
    // last_mut and entry only borrow v and map. k moves into entry, so it can't be
    // used after L8. v and map are dropped at the end.
    Program {
        id: "deref_method_result_assign",
        must_contain: &[("v@L5:dot", "borrow"), ("map@L8:dot", "borrow"), ("k@L8:dot", "move"), ("v@L10:dot", "dropped"), ("map@L10:dot", "dropped")],
        must_not_contain: &[("v@L5:dot", "moves"), ("map@L8:dot", "map moves"), ("k@L10:dot", "Its resource is dropped")],
        lines: &[Usable("v", 4, 10), Usable("map", 6, 10), Unusable("k", 8, 10), NoNotch("k", 10), Notch("map", 10)],
        ..PROGRAM
    },
    // `*r = s` moves s into the caller's String and drops the old one. In main q
    // lends s mutably until L33. Replacing an i32 or a Q drops nothing, and
    // `*r += "x"` replaces nothing.
    Program {
        id: "deref_write_drops_old",
        must_contain: &[("s@L14:dot", "move"), ("a@L27:dot", "borrow"), ("k@L29:dot", "borrow"), ("s@L32:dot", " mutabl"), ("s@L33:dot", "ends"), ("q2@L39:dot", "move")],
        must_not_contain: &[("n@L18:dot", "dropped"), ("rq@L39:dot", "dropped"), ("r@L22:dot", "moves")],
        lines: &[Unusable("s", 14, 15), Unusable("s", 32, 33), Usable("s", 33, 41), Usable("a", 26, 41), Usable("b", 34, 41), Usable("k", 28, 41), Unusable("q2", 39, 41)],
        ..PROGRAM
    },
    // x borrows v mutably until its last use on L4, and the loop over iter_mut
    // until L9. Between and after these v can be used. v is never moved.
    Program {
        id: "deref_write_ends_borrow",
        must_contain: &[("v@L3:dot", "borrow"), ("v@L4:dot", "ends"), ("v@L6:dot", "borrow"), ("v@L11:dot", "dropped")],
        must_not_contain: &[("v@L3:dot", "moves"), ("v@L6:dot", "v moves"), ("y@L8:dot", "moves")],
        lines: &[Unusable("v", 3, 4), Usable("v", 4, 6), Unusable("v", 6, 9), Usable("v", 9, 11), Usable("x", 3, 4), Usable("y", 7, 8), Notch("v", 11)],
        ..PROGRAM
    },
    // println! and area only borrow rect1. The functions that `derive` writes have
    // no line of their own in the program, so their parameters f and other aren't
    // drawn.
    Program {
        id: "derive_debug",
        must_contain: &[("rect1@L23:dot", "borrow"), ("rect1@L24:dot", "borrow")],
        must_not_contain: &[("rect1@L24:dot", "moves"), ("self@L11:dot", " mutabl"), ("rect1@L25:dot", "dropped")],
        absent_marks: &["f@", "other@"],
        lines: &[Usable("rect1", 22, 25), ReadOnly("self", 10, 11), ReadOnly("self", 16, 17), NoNotch("rect1", 25)],
        ..PROGRAM
    },
    // a gets the first String of each tuple, and the others are dropped with the
    // temporary. s moves into the tuple. On L38 the old String of a is dropped.
    Program {
        id: "destructure_assign_literal_temp_1387",
        must_contain: &[("s@L25:dot", "move"), ("a@L38:dot", "drop"), ("a@L20:dot", "dropped"), ("a@L50:dot", "dropped")],
        must_not_contain: &[("s@L27:dot", "Its resource is dropped"), ("a@L38:dot", "a moves")],
        lines: &[Usable("a", 18, 20), Unusable("s", 25, 27), Usable("a", 25, 27), Usable("a", 36, 40), Usable("a", 48, 50), Notch("a", 38), NoNotch("s", 27)],
        ..PROGRAM
    },
    // L18 and L24 move each value on, so nothing is dropped there. On L21 s moves
    // into a, whose old String is dropped, and t moves into a temporary that is
    // dropped at the end of the statement.
    Program {
        id: "destructure_assign_parts",
        must_contain: &[("a@L18:dot", "move"), ("b@L18:dot", "move"), ("c@L18:dot", "move"), ("s@L21:dot", "move"), ("t@L21:dot", "move"), ("a@L21:dot", "drop"), ("p@L24:dot", "move"), ("q@L24:dot", "move")],
        must_not_contain: &[("a@L18:dot", "The old one is dropped"), ("p@L24:dot", "The old one is dropped"), ("t@L29:dot", "Its resource is dropped")],
        lines: &[Usable("a", 15, 29), Usable("c", 17, 29), Unusable("s", 21, 29), Unusable("t", 21, 29), Usable("q", 23, 29), NoNotch("a", 18), Notch("a", 21), NoNotch("t", 29)],
        ..PROGRAM
    },
    // Each pattern moves the named parts out of the struct or tuple; what `..` or
    // `_` leaves stays there, and the i32 in w.1 is copied. In in_arm the parts of
    // r move only if the branch runs.
    Program {
        id: "destructure_assign_parts_1412",
        must_contain: &[("p.a@L24:dot", "move"), ("p.b@L24:dot", "move"), ("s@L24:dot", "drop"), ("q.a@L32:dot", "move"), ("tp.1@L40:dot", "move"), ("w.0@L49:dot", "move"), ("w.1@L49:dot", "cop"), ("r.a@L59:dot", "move"), ("hold.n@L73:dot", "move"), ("bb@L72:dot", "borrow")],
        must_not_contain: &[("p@L26:dot", "Its resource is dropped"), ("w.1@L49:dot", "moves"), ("q.b@L32:dot", "moves")],
        lines: &[Unusable("p.a", 24, 26), Usable("q.b", 32, 34), Usable("tp.0", 40, 42), Unusable("tp.1", 40, 42), Unusable("r", 60, 62), Usable("aa", 73, 75), ReadOnly("bb", 73, 74), Usable("s", 20, 26)],
        ..PROGRAM
    },
    // L22 and L23 take one String each out of a temporary and drop the rest with
    // it. Every new value of m and n drops the old one. m and n never move.
    Program {
        id: "destructure_assign_temporary_leftover",
        must_contain: &[("m@L22:dot", "drop"), ("n@L23:dot", "drop"), ("m@L25:dot", "drop"), ("n@L25:dot", "drop"), ("m@L27:dot", "dropped"), ("n@L27:dot", "dropped")],
        must_not_contain: &[("m@L22:dot", "m moves"), ("n@L23:dot", "n moves")],
        lines: &[Usable("m", 20, 27), Usable("n", 21, 27), Notch("m", 22), Notch("n", 23), Notch("m", 25), Notch("n", 27)],
        ..PROGRAM
    },
    // Only one of the two variables is lent when the program runs, but both stay
    // borrowed until the last use of the reference that may point to either. After
    // that both can be used.
    Program {
        id: "destructure_cond_struct_1471",
        must_contain: &[("m1@L14:dot", "borrow"), ("m2@L14:dot", "borrow"), ("n1@L27:dot", "borrow"), ("n2@L27:dot", "borrow"), ("t1@L38:dot", " mutabl"), ("a1@L50:dot", "borrow"), ("a2@L51:dot", "borrow"), ("i1@L64:dot", "borrow"), ("f2@L76:dot", "borrow")],
        must_not_contain: &[("m1@L14:dot", "moves"), ("n1@L27:dot", " mutabl"), ("m2@L14:dot", "dropped")],
        lines: &[Unusable("m1", 15, 16), Unusable("m2", 15, 16), Usable("m1", 18, 20), Usable("m2", 18, 20), ReadOnly("n1", 28, 29), ReadOnly("n2", 28, 29), Unusable("t1", 39, 40), Unusable("a1", 52, 54), Usable("a1", 54, 57), Unusable("i2", 65, 66), Unusable("f1", 77, 78), Usable("f2", 78, 80)],
        ..PROGRAM
    },
    // A swap or rotation moves every value on, so nothing is dropped. After L21 m1
    // points to w and m2 to u, and both stay borrowed until m2's last use on L23.
    Program {
        id: "destructure_cycle_1343",
        must_contain: &[("a@L11:dot", "move"), ("b@L11:dot", "move"), ("c@L13:dot", "move"), ("p@L16:dot", "move"), ("m1@L21:dot", "move"), ("m2@L21:dot", "move"), ("u@L23:dot", "ends"), ("w@L23:dot", "ends")],
        must_not_contain: &[("a@L11:dot", "The old one is dropped"), ("c@L13:dot", "previous resource"), ("p@L16:dot", "The old one is dropped")],
        lines: &[Usable("a", 9, 25), Usable("b", 10, 25), Unusable("u", 19, 23), Unusable("w", 20, 23), Usable("u", 23, 25), Usable("m1", 19, 22), Usable("m2", 20, 23), NoNotch("a", 11), NoNotch("p", 16)],
        ..PROGRAM
    },
    // s moves only when the `break` with s runs, and t or u only when the block
    // ends with it. x then gets a new String and its old one is dropped. n and m
    // are numbers.
    Program {
        id: "destructuring_assign_block_1253",
        must_contain: &[("s@L14:dot", "move"), ("t@L16:dot", "move"), ("x@L17:dot", "drop"), ("s@L28:dot", "move"), ("t@L30:dot", "move"), ("s@L54:dot", "move"), ("t@L57:dot", "move"), ("u@L59:dot", "move")],
        must_not_contain: &[("n@L17:dot", "dropped"), ("m@L31:dot", "dropped"), ("c@L13:dot", "moves")],
        lines: &[Unusable("s", 17, 19), Unusable("t", 17, 19), Usable("x", 10, 13), Usable("x", 17, 19), Usable("m", 31, 33), Unusable("s", 43, 45), Unusable("u", 60, 62), Usable("n", 60, 62)],
        ..PROGRAM
    },
    // s, t and u each move only on the path that names them, so none can be used
    // after the branches. x and y get new Strings, and their old ones are dropped.
    Program {
        id: "destructuring_assign_branches_1253",
        must_contain: &[("s@L9:dot", "move"), ("t@L9:dot", "move"), ("x@L9:dot", "drop"), ("s@L19:dot", "move"), ("t@L20:dot", "move"), ("u@L21:dot", "move"), ("x@L22:dot", "drop"), ("s@L30:dot", "move"), ("t@L30:dot", "move"), ("y@L30:dot", "drop")],
        must_not_contain: &[("n@L9:dot", "dropped"), ("n@L22:dot", "dropped"), ("k@L18:dot", "moves")],
        lines: &[Unusable("s", 9, 11), Unusable("t", 9, 11), Usable("x", 9, 11), Unusable("s", 22, 24), Unusable("u", 22, 24), Unusable("t", 30, 32), Usable("y", 29, 32), Usable("n", 17, 24)],
        ..PROGRAM
    },
    // s moves if the loop ends on L11 and t if it ends on L13. u surely moves. x
    // and y get new Strings, and their old ones are dropped. m is a number.
    Program {
        id: "destructuring_assign_loop_1253",
        must_contain: &[("s@L11:dot", "move"), ("t@L13:dot", "move"), ("x@L14:dot", "drop"), ("u@L22:dot", "move"), ("y@L23:dot", "drop")],
        must_not_contain: &[("u@L25:dot", "Its resource is dropped"), ("m@L23:dot", "dropped"), ("n@L14:dot", "dropped")],
        lines: &[Unusable("s", 14, 16), Unusable("t", 14, 16), Usable("x", 14, 16), Unusable("u", 22, 25), Usable("y", 23, 25), NoNotch("u", 25), Usable("m", 20, 25)],
        ..PROGRAM
    },
    // The branch with `return` never reaches the line after the `if`: s and t are
    // dropped at the `return`. On the other path t is dropped by drop on L11, and
    // s at the end.
    Program {
        id: "diverging_branch_stops",
        must_contain: &[("t@L8:dot", "borrow"), ("s@L9:dot", "dropped"), ("t@L9:dot", "dropped"), ("t@L11:dot", "drop"), ("s@L13:dot", "borrow"), ("s@L14:dot", "dropped")],
        must_not_contain: &[("t@L14:dot", "Its resource is dropped"), ("t@L8:dot", "moves"), ("s@L13:dot", "moves")],
        lines: &[Usable("t", 6, 7), Unusable("t", 12, 14), Usable("s", 12, 14), Notch("s", 9), Notch("t", 9), NoNotch("t", 14)],
        ..PROGRAM
    },
    // fail never returns, so only the 0 arm gives s a value and reaches L14. s owns
    // that String there and drops it at the end.
    Program {
        id: "diverging_call_arm",
        must_contain: &[("s@L14:dot", "borrow"), ("s@L15:dot", "dropped")],
        must_not_contain: &[("s@L14:dot", "moves"), ("n@L10:dot", "moves"), ("n@L15:dot", "dropped")],
        lines: &[Unusable("s", 11, 13), Usable("s", 13, 15), Usable("n", 9, 15), Notch("s", 15), SameLane("s", 14, 15)],
        ..PROGRAM
    },
    // w borrows s mutably. When c is true w moves into moved, which keeps s
    // borrowed; otherwise the borrow is over before exit. guard borrows text, and
    // may still read it when it is dropped.
    Program {
        id: "diverging_field_holder_1884",
        must_contain: &[("s@L13:dot", "borrow"), ("w@L15:dot", "move"), ("s@L17:dot", "ends"), ("text@L31:dot", "borrow"), ("text@L38:dot", "borrow")],
        must_not_contain: &[("w@L15:dot", "copied"), ("s@L15:dot", "ends"), ("text@L31:dot", " mutabl")],
        lines: &[Unusable("s", 13, 14), Usable("s", 17, 18), Usable("moved", 15, 16), Unusable("w", 15, 16), ReadOnly("text", 31, 32), ReadOnly("text", 38, 39)],
        ..PROGRAM
    },
    // len, push and plain borrow the String or slice at the end of the two
    // references, not the references themselves. g stays lent to m until mm's last
    // use on L61, and a to x until L64.
    Program {
        id: "double_deref_receiver_952",
        must_contain: &[("self@L11:dot", "borrow"), ("r@L20:dot", "borrow"), ("q@L24:dot", "borrow"), ("a@L52:dot", "immutabl"), ("g@L57:dot", " mutabl"), ("m@L58:dot", "borrow"), ("g@L61:dot", "ends"), ("a@L64:dot", "ends"), ("nums@L64:dot", "ends")],
        must_not_contain: &[("r@L16:dot", "moves"), ("m@L61:dot", "moves"), ("r@L16:dot", " mutabl")],
        lines: &[ReadOnly("a", 52, 64), ReadOnly("x", 54, 55), Unusable("g", 57, 61), Usable("g", 61, 65), Usable("m", 57, 60), Unusable("m", 60, 61), ReadOnly("nums", 63, 64), Usable("a", 64, 65)],
        ..PROGRAM
    },
    // downgrade takes a mutable borrow and gives back an immutable reference: s
    // can't even be read while that reference is used. Each borrow is over before
    // the lender is used again, also when that is on the same line.
    Program {
        id: "downgrade_ends_1414",
        must_contain: &[("s@L26:dot", " mutabl"), ("s@L27:dot", "ends"), ("s@L33:dot", "ends"), ("s@L39:dot", "ends"), ("s@L45:dot", "ends"), ("s@L50:dot", "immutabl"), ("s@L52:dot", " mutabl"), ("s@L53:dot", "ends"), ("s3@L76:dot", " mutabl"), ("s3@L77:dot", "ends"), ("o@L93:dot", " mutabl"), ("o@L94:dot", "ends")],
        must_not_contain: &[("s@L26:dot", "moves"), ("s@L26:dot", "immutabl"), ("s@L44:dot", "immutabl")],
        lines: &[Unusable("s", 26, 27), Usable("s", 27, 28), Unusable("s", 32, 33), Unusable("s", 44, 45), ReadOnly("s", 50, 51), Usable("s", 56, 58), Usable("s3", 82, 84), Usable("o", 99, 101), Usable("s2", 63, 66)],
        ..PROGRAM
    },
    // What the call returns comes from the mutable borrow of s that r holds, so s
    // can't be used until the last use of it. The call takes no new borrow of s.
    Program {
        id: "downgrade_through_call_1510",
        must_contain: &[("s@L24:dot", " mutabl"), ("s@L26:dot", "ends"), ("s@L31:dot", " mutabl"), ("s@L33:dot", "ends"), ("s@L41:dot", "ends"), ("s@L50:dot", "ends"), ("s@L58:dot", "ends")],
        must_not_contain: &[("s@L24:dot", "immutabl"), ("s@L31:dot", "immutabl"), ("s@L42:dot", "immutabl")],
        absent_marks: &["s>r2@L25:arrow", "s>r3@L57:arrow", "s>h@L32:arrow"],
        lines: &[Unusable("s", 24, 26), Unusable("s", 31, 33), Unusable("s", 38, 41), Usable("s", 41, 43), Unusable("s", 47, 50), Unusable("s", 56, 58), Usable("s", 58, 60), ReadOnly("r", 38, 41)],
        ..PROGRAM
    },
    // The Vec or the Option keeps the reference it is given, and with it the
    // mutable borrow. The lender can't be used until the holder's last use.
    Program {
        id: "downgraded_ref_into_holder_1570",
        must_contain: &[("s@L13:dot", " mutabl"), ("s@L15:dot", "ends"), ("s1@L23:dot", "ends"), ("s2@L30:dot", "ends"), ("s3@L36:dot", " mutabl"), ("s3@L38:dot", "ends"), ("s4@L45:dot", "ends"), ("s5@L53:dot", "ends")],
        must_not_contain: &[("s@L13:dot", "immutabl"), ("s4@L43:dot", "immutabl"), ("s@L13:dot", "moves")],
        lines: &[Unusable("s", 13, 15), Unusable("s1", 21, 23), Unusable("s2", 28, 30), Unusable("s3", 36, 38), Unusable("s4", 43, 45), Unusable("s5", 51, 53), Usable("s", 15, 16), Usable("s5", 53, 54)],
        ..PROGRAM
    },
    // m's borrow of s2 is over after L13, and r3 isn't used, so its borrow is over
    // at once. r is a copy of r0, an immutable reference, but s can't be used until
    // r0's last use. v moves into the loop when it is empty.
    Program {
        id: "downgraded_ref_unused_end_1571",
        must_contain: &[("s2@L13:dot", "ends"), ("s2@L14:dot", " mutabl"), ("s2@L17:dot", "ends"), ("s@L23:dot", " mutabl"), ("v@L25:dot", "move"), ("s@L28:dot", "ends")],
        must_not_contain: &[("r0@L26:dot", "moves"), ("s2@L14:dot", "moves"), ("s2@L14:dot", "immutabl")],
        lines: &[Unusable("s2", 11, 12), Usable("s2", 14, 15), Usable("s2", 18, 19), Unusable("s", 23, 24), Unusable("s", 25, 26), Usable("s", 28, 29), Unusable("v", 28, 29)],
        ..PROGRAM
    },
    // On this one line s gets a String, lends it to show, and is dropped at the end
    // of the block.
    Program {
        id: "drop_and_call_one_dot",
        must_contain: &[("s@L7:dot", "borrow"), ("s@L7:dot", "dropped"), ("s@L7:dot", "String")],
        must_not_contain: &[("s@L7:dot", "moves"), ("s@L7:dot", " mutabl")],
        lines: &[Notch("s", 7)],
        ..PROGRAM
    },
    // x is dropped by drop if consume is true, so the write to x on L19, L30, L45
    // and L59 drops an old String only if x still has one. s on L68 has a String
    // only if c is true. Each part that was moved out isn't dropped again.
    Program {
        id: "drop_exit_sites_1904",
        must_contain: &[("x@L16:dot", "drop"), ("replacement@L19:dot", "move"), ("x@L19:dot", "drop"), ("x@L30:dot", "drop"), ("x@L45:dot", "drop"), ("x@L59:dot", "drop"), ("s@L68:dot", "drop"), ("s@L90:dot", "drop"), ("p.b@L107:dot", "dropped"), ("p.taken@L118:dot", "drop")],
        must_not_contain: &[("x@L19:dot", "The old one is dropped"), ("p.taken@L119:dot", "String is dropped"), ("w@L89:dot", "w moves")],
        lines: &[Unusable("x", 17, 19), Usable("x", 19, 20), Unusable("x", 28, 30), Unusable("x", 41, 42), Unusable("x", 44, 45), Unusable("s", 67, 68), Unusable("s", 75, 76), Usable("s", 76, 78), Unusable("w.e", 89, 91), Unusable("p.taken", 118, 119), NoNotch("p", 119)],
        ..PROGRAM
    },
    // The String in maybe moves out only when maybe is Some and take is true, so
    // maybe can't be used after the match, and what it still holds is dropped at the
    // end or at the `?`. In known_some the String surely moves or never was there.
    Program {
        id: "drop_flag_payload_1904",
        must_contain: &[("value@L3:dot", "drop"), ("maybe@L6:dot", "drop"), ("maybe@L9:dot", "mov"), ("value@L10:dot", "drop"), ("maybe@L18:dot", "drop"), ("maybe@L20:dot", "drop")],
        must_not_contain: &[("maybe@L11:dot", "Its resource is dropped"), ("take@L3:dot", "moves"), ("result@L18:dot", "moves")],
        lines: &[Unusable("maybe", 5, 6), Unusable("maybe", 9, 11), Unusable("maybe", 17, 20), Usable("take", 5, 6), Usable("result", 13, 20), Usable("value", 9, 10), NoNotch("maybe", 11)],
        ..PROGRAM
    },
    // (The page leaves the helper out, so its L7 is `drop(p.a)`.) p.a is dropped on
    // L7. exit on L8 ends the program and drops nothing, so p.b never is.
    Program {
        id: "drop_hidden_exit_1904",
        must_contain: &[("p.a@L7:dot", "drop")],
        must_not_contain: &[("p@L8:dot", "dropped"), ("p@L8:dot", "moves"), ("p@L7:dot", "p.b moves")],
        lines: &[Usable("p.a", 6, 7), Unusable("p.a", 7, 8), NoNotch("p", 8)],
        ..PROGRAM
    },
    // s is dropped by drop on L16 if consume is true, and L18 drops an old String
    // only otherwise. p.taken moves out on both paths of struct_scope_end, and gets
    // a new Guard on one. p.kept is never moved.
    Program {
        id: "drop_paths_1904",
        must_contain: &[("s@L16:dot", "drop"), ("s@L18:dot", "drop"), ("p.taken@L29:dot", "drop"), ("p.taken@L32:dot", "drop"), ("p.kept@L34:dot", "dropped"), ("p.kept@L41:dot", "dropped"), ("p.taken@L43:dot", "drop"), ("p@L44:dot", "dropped")],
        must_not_contain: &[("s@L18:dot", "The old one is dropped"), ("p.taken@L30:dot", "The old one is dropped"), ("p.taken@L43:dot", "The old one is dropped")],
        lines: &[Unusable("s", 17, 18), Usable("s", 18, 19), Unusable("p.taken", 33, 34), Unusable("p.taken", 39, 41), Unusable("p.taken", 42, 43), Usable("p.taken", 43, 44), Usable("p.kept", 27, 34), Usable("p.kept", 36, 44)],
        ..PROGRAM
    },
    // L15 gives h a new Holder. The old one is dropped, which may still read first,
    // and then first's borrow is over. second stays borrowed until h is dropped.
    Program {
        id: "drop_reads_replaced_reference",
        must_contain: &[("first@L14:dot", "borrow"), ("first@L15:dot", "ends"), ("second@L15:dot", "borrow"), ("h@L15:dot", "drop"), ("h@L17:dot", "dropped"), ("second@L17:dot", "ends")],
        must_not_contain: &[("first@L14:dot", "moves"), ("first@L14:dot", "ends"), ("second@L15:dot", "ends")],
        lines: &[ReadOnly("first", 14, 15), Usable("first", 15, 17), ReadOnly("second", 15, 17), Notch("h", 15), Notch("h", 17), Usable("h", 14, 17)],
        ..PROGRAM
    },
    // dd borrows gd, the reference itself, and dw borrows gw2. What they point to
    // stays borrowed as well, until the last use of dd and dw.
    Program {
        id: "dyn_unsize_ref_var_947",
        must_contain: &[("k@L10:dot", "immutabl"), ("gd@L11:dot", "borrow"), ("gd@L12:dot", "end"), ("k@L12:dot", "ends"), ("gw2@L18:dot", "borrow"), ("w@L19:dot", "ends"), ("gw2@L19:dot", "end"), ("k2@L26:dot", "borrow")],
        must_not_contain: &[("gd@L11:dot", "moves"), ("gw2@L18:dot", "moves"), ("gd@L11:dot", " mutabl")],
        lines: &[ReadOnly("k", 10, 12), Usable("k", 12, 13), ReadOnly("gd", 11, 12), Unusable("w", 17, 19), Unusable("gw2", 18, 19), Usable("w", 19, 20), ReadOnly("k2", 26, 27)],
        ..PROGRAM
    },
    // keys holds string slices of the Strings in lines, so lines stays borrowed
    // until keys's last use on L9. A slice gets into keys at push, not at
    // split_once.
    Program {
        id: "e2_if_let_split_once",
        must_contain: &[("lines@L4:dot", "immutabl"), ("keys@L6:dot", "borrow"), ("lines@L9:dot", "ends"), ("lines@L10:dot", "dropped")],
        must_not_contain: &[("line@L5:dot", "moves"), ("lines@L4:dot", "moves"), ("lines@L4:dot", " mutabl")],
        absent_marks: &["line>keys@L5:arrow"],
        lines: &[ReadOnly("lines", 4, 9), Usable("lines", 9, 10), Usable("keys", 3, 10), Notch("lines", 10), Notch("keys", 10)],
        ..PROGRAM
    },
    // Each `return` gives one part to the caller, and the other parts are dropped
    // there, also behind a Box and in the loop. At the end of the function only
    // what is still there is dropped.
    Program {
        id: "early_return_field_1141",
        must_contain: &[("p.name@L9:dot", "move"), ("p.bio@L9:dot", "dropped"), ("p.bio@L10:dot", "move"), ("p.name@L11:dot", "dropped"), ("q.bio@L16:dot", "dropped"), ("t.1@L24:dot", "dropped"), ("o.inner.tag@L30:dot", "dropped"), ("o.note@L30:dot", "dropped"), ("w.bio@L36:dot", "dropped"), ("e.bio@L43:dot", "dropped"), ("b.bio@L50:dot", "dropped"), ("l.bio@L64:dot", "dropped")],
        must_not_contain: &[("o.note@L30:dot", "moves"), ("w.bio@L36:dot", "moves"), ("p.name@L11:dot", "moves")],
        lines: &[Unusable("p.bio", 10, 11), Usable("p.name", 10, 11), Usable("w", 36, 38), Usable("t.0", 25, 26), Usable("e", 44, 46), Usable("r", 65, 67), Notch("r", 67), Unusable("o.note", 31, 32)],
        ..PROGRAM
    },
    // A borrow of a field of an element, or of a field in the Box, borrows people
    // or b until the reference's last use. push and grow borrow for the call only.
    Program {
        id: "element_box_field_borrow_1176",
        must_contain: &[("people@L5:dot", " mutabl"), ("people@L6:dot", "ends"), ("people@L7:dot", " mutabl"), ("people@L8:dot", "immutabl"), ("people@L9:dot", "ends"), ("b>a@L13:arrow", " mutabl"), ("b@L14:dot", "ends"), ("v@L19:dot", " mutabl"), ("v@L20:dot", "ends")],
        must_not_contain: &[("people@L5:dot", "immutabl"), ("people@L10:dot", "people moves"), ("b@L16:dot", "b moves")],
        lines: &[Unusable("people", 5, 6), Usable("people", 6, 8), ReadOnly("people", 8, 9), Usable("people", 9, 22), Unusable("b", 13, 14), Usable("b", 14, 22), Unusable("v", 19, 20), Usable("v", 20, 22)],
        ..PROGRAM
    },
    // A write to an element changes the Vec or the array in place, which stays
    // usable. a holds numbers, so nothing is dropped there.
    Program {
        id: "element_write_in_arm",
        must_contain: &[("v@L10:dot", " mutabl"), ("v@L12:dot", " mutabl"), ("w@L21:dot", " mutabl"), ("w@L23:dot", " mutabl"), ("u@L29:dot", " mutabl"), ("v@L34:dot", "dropped"), ("w@L34:dot", "dropped")],
        must_not_contain: &[("a@L16:dot", "dropped"), ("v@L10:dot", "dropped"), ("w@L21:dot", "w is dropped")],
        lines: &[Usable("v", 13, 34), Usable("a", 14, 34), Usable("w", 24, 34), Usable("u", 32, 34), Usable("c", 8, 34), Notch("w", 34), NoNotch("a", 34)],
        ..PROGRAM
    },
    // s moves in the first and the last branch and is only borrowed in the middle
    // one, so it can't be used after the chain. The second `if` belongs to the
    // first one's `else`.
    Program {
        id: "else_if_chain",
        must_contain: &[("s@L10:dot", "move"), ("s@L12:dot", "borrow"), ("s@L14:dot", "move"), ("s@L16:dot", "drop")],
        must_not_contain: &[("s@L12:dot", "moves"), ("n@L11:dot", "moves"), ("s@L16:dot", "Its resource is dropped.")],
        lines: &[Usable("s", 8, 9), Unusable("s", 15, 16), Usable("n", 7, 16), OtherLane("s", 10, 12), OtherLane("s", 12, 14), OtherLane("s", 10, 14)],
        ..PROGRAM
    },
    // Every other branch returns and drops s there. Only the branch that moved s
    // goes on, so nothing is dropped at the end, and s can't be used there.
    Program {
        id: "else_if_chain_diverges",
        must_contain: &[("s@L8:dot", "move"), ("s@L9:dot", "borrow"), ("s@L10:dot", "dropped"), ("s@L12:dot", "dropped"), ("s@L21:dot", "move"), ("s@L24:dot", "dropped"), ("s@L25:dot", "dropped")],
        must_not_contain: &[("s@L15:dot", "Its resource is dropped"), ("s@L29:dot", "Its resource is dropped"), ("s@L15:dot", "dropped here only")],
        lines: &[Unusable("s", 13, 15), Unusable("s", 27, 29), NoNotch("s", 15), NoNotch("s", 29), Notch("s", 10), Notch("s", 12), Notch("s", 24), Usable("n", 18, 29)],
        ..PROGRAM
    },
    // r's last use is in the condition `look(r)`, so e stays borrowed on the way to
    // it. On a path that skips the condition the borrow is over at the branch.
    Program {
        id: "else_if_condition_row_1380",
        must_contain: &[("e@L9:dot", "immutabl"), ("e@L10:dot", "ends"), ("e@L11:dot", "ends"), ("r@L11:dot", "borrow"), ("e@L19:dot", "ends"), ("e@L20:dot", "ends"), ("e@L30:dot", "ends"), ("e@L40:dot", "ends"), ("e@L43:dot", "ends")],
        must_not_contain: &[("r@L11:dot", "moves"), ("e@L15:dot", "dropped"), ("e@L9:dot", " mutabl")],
        lines: &[ReadOnly("e", 9, 10), ReadOnly("r", 10, 11), Usable("e", 13, 15), Usable("e", 22, 24), Usable("e", 32, 34), ReadOnly("e", 38, 39), Usable("e", 43, 45)],
        ..PROGRAM
    },
    // In each function but the last, the reference isn't used after the branches,
    // so its borrow of e is over on every path before the join. In still_live it
    // is used on L95. The i32 in o is copied.
    Program {
        id: "edition2024/else_if_ended_borrow_join_1326",
        must_contain: &[("e@L12:dot", " mutabl"), ("e@L13:dot", "ends"), ("o>x@L15:arrow", "x"), ("e@L27:dot", "ends"), ("e@L30:dot", "ends"), ("e@L32:dot", "ends"), ("e@L41:dot", "ends"), ("e@L59:dot", "ends"), ("e@L61:dot", "ends"), ("e@L72:dot", "ends"), ("e@L76:dot", "ends"), ("e@L95:dot", "ends")],
        must_not_contain: &[("o@L15:dot", "moves"), ("e@L40:dot", " mutabl"), ("e@L95:dot", "moves")],
        lines: &[Unusable("e", 12, 13), Usable("e", 19, 21), Usable("e", 33, 35), ReadOnly("e", 40, 41), Usable("e", 47, 49), Usable("e", 64, 66), Usable("e", 79, 81), Unusable("e", 87, 95), Usable("e", 95, 96)],
        ..PROGRAM
    },
    // The second holder gets a copy of the first one's reference, so the lender
    // stays borrowed until the second holder's last use. After the branches the
    // borrow is over on every path.
    Program {
        id: "else_if_holder_copy_1421",
        must_contain: &[("s@L12:dot", "borrow"), ("s@L15:dot", "ends"), ("s@L16:dot", "ends"), ("t@L26:dot", "ends"), ("u@L37:dot", "ends"), ("v@L46:dot", "ends"), ("v@L47:dot", "ends")],
        must_not_contain: &[("s@L12:dot", "moves"), ("h.r@L15:dot", "moves"), ("g.r@L25:dot", "moves")],
        lines: &[ReadOnly("s", 12, 13), ReadOnly("s", 14, 15), Usable("s", 17, 18), ReadOnly("t", 25, 26), Usable("t", 28, 29), Usable("v", 47, 48), Usable("h2", 15, 16), Usable("u", 39, 40)],
        ..PROGRAM
    },
    // After the first chain x, y and z may each be borrowed by c. A String that
    // moves in some branches can't be used after the chain. In returns only the
    // path that moves s on L99 reaches the end.
    Program {
        id: "else_if_join_1294",
        must_contain: &[("x@L17:dot", "immutabl"), ("y@L19:dot", "borrow"), ("z@L21:dot", "borrow"), ("s@L41:dot", "move"), ("s@L48:dot", "move"), ("a@L60:dot", "move"), ("b@L62:dot", "move"), ("c@L64:dot", "move"), ("s@L73:dot", "move"), ("s@L93:dot", "move"), ("s@L97:dot", "dropped"), ("v@L80:dot", "move")],
        must_not_contain: &[("s@L39:dot", "moves"), ("s@L100:dot", "Its resource is dropped"), ("x@L28:dot", "dropped")],
        lines: &[ReadOnly("x", 24, 27), ReadOnly("y", 24, 27), ReadOnly("z", 24, 27), Usable("x", 27, 28), Unusable("s", 42, 44), ReadOnly("t", 42, 43), Unusable("s", 53, 54), Unusable("a", 65, 67), Unusable("c", 65, 67), Usable("x", 65, 67), Unusable("s", 76, 77), Usable("s", 88, 89)],
        ..PROGRAM
    },
    // x and y are copies of the numbers inside a and b, and each exists only in its
    // own branch. Nothing is moved or dropped.
    Program {
        id: "else_if_let_binding",
        must_contain: &[("a>x@L4:arrow", "x"), ("b>y@L6:arrow", "y")],
        must_not_contain: &[("a@L4:dot", "moves"), ("b@L6:dot", "moves"), ("y@L8:dot", "dropped")],
        lines: &[Usable("a", 2, 9), Usable("b", 3, 9), Usable("x", 4, 5), Usable("y", 6, 8), NoNotch("y", 8)],
        ..PROGRAM
    },
];
