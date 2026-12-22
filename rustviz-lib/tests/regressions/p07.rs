//! Programs 481 to 560 of the old tests' list.
//!
//! Each entry's comment says what is true in the program, about the point of
//! the old tests of `corpus.rs`. A `known_wrong` text is followed by what the
//! figure should say instead.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // s moves to t for certain. t moves to u only when the `if` runs, so t
    // can't be used after it, and u is dropped at the end of the block. (The
    // tabs of the code panel have their own test in corpus.rs.)
    Program {
        id: "code_panel_tabs_1160",
        must_contain: &[("s@L5:dot", "moves to t"), ("t@L7:dot", "t")],
        must_not_contain: &[("s@L10:dot", "Its resource is dropped"), ("t@L6:dot", "moves")],
        lines: &[Usable("s", 4, 5), Unusable("s", 5, 10), Usable("t", 5, 6), Usable("u", 7, 9), Notch("u", 9), NoNotch("s", 10)],
        ..PROGRAM
    },
    // `let s: &mut String = &mut gm` borrows gm mutably until s's last use on
    // L12, and c stays borrowed until gm's last use on L13. In `add(&mut gn)`
    // gn is borrowed only for the call.
    Program {
        id: "coerced_reborrow_arrow_926",
        must_contain: &[("gm@L11:dot", "gm"), ("gm@L12:dot", "ends"), ("c@L13:dot", "ends"), ("gn@L20:dot", "borrow")],
        must_not_contain: &[("gm@L11:dot", "ends"), ("s@L11:dot", "moves"), ("c@L12:dot", "ends")],
        lines: &[Unusable("gm", 11, 12), Usable("gm", 12, 13), Unusable("c", 10, 13), Usable("gn", 20, 21), Unusable("d", 19, 21), Unusable("ge", 28, 29), Usable("ge", 29, 30), Unusable("e", 27, 30)],
        ..PROGRAM
    },
    // `&gx1` where a `&String` is wanted copies the way to c1, not gx1: gx1
    // is used on this line only, and c1 stays borrowed until s1's last use.
    // Each branch of L51 borrows one of c6 and d6. gx8 is given a new
    // reference on L69, and c8 stays borrowed through s8.
    Program {
        id: "coerced_reborrow_end_1369",
        must_contain: &[("c1@L14:dot", "ends"), ("c2@L21:dot", "ends"), ("c5@L43:dot", "ends"), ("c7@L60:dot", "ends"), ("c8@L70:dot", "ends"), ("gx8@L69:dot", "d8")],
        must_not_contain: &[("c1@L13:dot", "ends"), ("c8@L69:dot", "ends"), ("c1@L14:dot", "c1 is dropped"), ("gx6>s6@L51:arrow", "d6")],
        lines: &[ReadOnly("c1", 12, 14), ReadOnly("c2", 19, 21), ReadOnly("c3", 26, 29), ReadOnly("c4", 34, 36), ReadOnly("c5", 41, 43), ReadOnly("c7", 57, 60), ReadOnly("c8", 67, 70), ReadOnly("d8", 69, 70), Usable("s1", 13, 14), Usable("s8", 68, 70)],
        ..PROGRAM
    },
    // words holds string slices of text, and refs a reference to s: both
    // lenders stay borrowed until the println! on L7, which is the last use.
    Program {
        id: "collect_push_borrows",
        must_not_contain: &[("s@L6:dot", "ends when push returns"), ("s@L6:dot", "moves"), ("text@L3:dot", "moves")],
        lines: &[ReadOnly("text", 3, 7), ReadOnly("s", 6, 7), Usable("words", 3, 7), Usable("refs", 6, 7), Notch("text", 8), Notch("s", 8), Notch("words", 8), Notch("refs", 8)],
        ..PROGRAM
    },
    // Each collection is dropped at the end of main with what it holds. gone
    // was moved into drop on L17. The old Vec of again is dropped on L19,
    // where again gets a new one. An Option of an i32 has nothing to drop.
    Program {
        id: "collection_drop_holds",
        must_contain: &[("gone@L17:dot", "drop"), ("again@L19:dot", "drop"), ("words@L23:dot", "dropped"), ("maybe@L23:dot", "dropped"), ("boxed@L23:dot", "dropped")],
        must_not_contain: &[("gone@L23:dot", "Its resource is dropped"), ("maybe_num@L23:dot", "Its resource is dropped")],
        lines: &[Usable("gone", 16, 17), Unusable("gone", 17, 23), Notch("again", 19), Notch("again", 23), Notch("queue", 23), Notch("nums", 23), NoNotch("gone", 23), NoNotch("maybe_num", 23)],
        ..PROGRAM
    },
    // The early return drops v, o and m on its own line. In the last arm o
    // moves into map_or on L15, so only v and m are left to drop on L16. w is
    // made and dropped in each pass, also where the loop breaks. names is
    // dropped where `?` returns, and at the end.
    Program {
        id: "collection_drop_holds_exit",
        note: "`+=` changes n, it doesn't begin to hold a value there",
        must_contain: &[("o>map_or@L15:arrow", "o"), ("v@L11:dot", "dropped"), ("m@L11:dot", "dropped"), ("names@L33:dot", "dropped")],
        must_not_contain: &[("o@L16:dot", "Its resource is dropped"), ("n@L27:dot", "dropped"), ("x@L27:dot", "dropped")],
        lines: &[Notch("v", 11), Notch("o", 11), Notch("m", 11), NoNotch("o", 16), Notch("v", 16), Notch("m", 16), Notch("w", 23), Notch("w", 27), Notch("names", 33), Notch("names", 35), Usable("m", 9, 10)],
        // Right: "... n now has a new value, the sum of its old one and len's result."
        known_wrong: &[("n@L25:dot", "n now holds a usize.")],
        ..PROGRAM
    },
    // words and maybe each move in one branch only: neither can be used after
    // its `if`, and each is dropped at the end only when it wasn't moved.
    Program {
        id: "collection_drop_holds_flag",
        must_contain: &[("words@L7:dot", "take"), ("maybe@L10:dot", "drop")],
        must_not_contain: &[("words@L12:dot", "Its resource is dropped"), ("maybe@L12:dot", "Its resource is dropped")],
        lines: &[Usable("words", 4, 6), Unusable("words", 8, 12), Usable("maybe", 5, 9), Unusable("maybe", 11, 12), NoNotch("words", 12), NoNotch("maybe", 12)],
        ..PROGRAM
    },
    // `==`, `<` and `!=` on Strings and on a struct only borrow their operands
    // for the comparison: nothing moves, and all of them can be used after it.
    Program {
        id: "comparison_operand_borrows",
        must_contain: &[("a@L11:dot", "borrow"), ("b@L12:dot", "borrow"), ("a@L13:dot", "borrow"), ("p@L16:dot", "borrow"), ("p.name@L17:dot", "borrow")],
        must_not_contain: &[("a@L11:dot", "moves"), ("a@L11:dot", "eq"), ("a@L12:dot", "copie"), ("p.name@L17:dot", "moves"), ("p@L17:dot", "p ")],
        lines: &[Usable("a", 9, 22), Usable("b", 10, 22), Usable("p", 14, 22), Usable("q", 15, 22), Notch("a", 22), Notch("p", 22)],
        ..PROGRAM
    },
    // `<`, `+`, `==` and `>=` on i32s only read them. Only the call copies t.
    Program {
        id: "comparison_reads",
        must_contain: &[("t>take@L9:arrow", "cop")],
        must_not_contain: &[("t@L6:dot", "borrow"), ("t@L7:dot", "moves"), ("t@L9:dot", "moves"), ("lim@L8:dot", "borrow")],
        lines: &[Usable("t", 4, 13), Usable("lim", 5, 13), NoNotch("t", 13)],
        ..PROGRAM
    },
    // `x == y` compares through the references and `*x < *y` moves no String.
    // `e && l` reads l only when e is true. r's borrow of a ends on L14, its
    // last use; `&b` borrows b for the comparison only.
    Program {
        id: "comparison_ref_operands",
        must_contain: &[("l>caller@L7:arrow", "When e is true"), ("a@L14:dot", "ends"), ("b@L14:dot", "borrow")],
        must_not_contain: &[("x@L6:dot", "moves"), ("x@L6:dot", "copies"), ("b@L14:dot", "moves"), ("a@L15:dot", "through r")],
        lines: &[ReadOnly("a", 13, 14), Usable("a", 14, 17), Usable("b", 12, 17), Notch("a", 17), Notch("b", 17)],
        ..PROGRAM
    },
    // `acc += x` on i32s reads both and changes acc. `s += &t` borrows s
    // mutably and t immutably for the operation: s keeps its String, nothing
    // is dropped and t stays usable. `*r += "c"` changes s through r, `*n +=
    // by` the caller's i32, `v[0] += k` an element of the caller's Vec.
    Program {
        id: "compound_assign",
        note: "`+=` changes acc, it doesn't begin to hold a value there",
        must_contain: &[("n@L6:dot", "*n"), ("s@L22:dot", "mutabl"), ("t@L22:dot", "immutabl"), ("a.total@L18:dot", "changes a.total"), ("s@L25:dot", "ends")],
        must_not_contain: &[("s@L22:dot", "drops"), ("s@L22:dot", "new value"), ("t@L22:dot", "moves"), ("n@L6:dot", "copy of by"), ("x@L16:dot", "moves"), ("r@L25:dot", "new value")],
        lines: &[Usable("acc", 15, 29), Usable("x", 14, 29), Usable("s", 20, 24), Unusable("s", 24, 25), Usable("s", 25, 29), Usable("t", 21, 29), NoNotch("s", 22), Notch("s", 29), Notch("t", 29)],
        // Right: "acc now has a new value, the sum of acc and x."
        known_wrong: &[("acc@L16:dot", "acc now holds an i32.")],
        ..PROGRAM
    },
    // The Option holds the branch's r. Where Some matches, both Strings are
    // free after x's last use; where None matches, already at the match. y5
    // keeps them borrowed until the loop ends. x isn't `mut`: it can't get
    // another reference.
    Program {
        id: "cond_holder_local_ref_1475",
        must_contain: &[("s1@L18:dot", "s1"), ("s2@L30:dot", "s2"), ("s1@L87:dot", "s1")],
        must_not_contain: &[("s1@L17:dot", "ends"), ("s2@L29:dot", "ends"), ("x@L18:dot", "new reference"), ("s1@L18:dot", "moved"), ("y1@L10:dot", "borrows s2")],
        lines: &[Unusable("s1", 11, 13), Unusable("s1", 16, 18), Unusable("s2", 16, 18), Usable("s1", 19, 20), Usable("s2", 19, 20), Usable("s1", 31, 32), Usable("s1", 47, 48), ReadOnly("s1", 64, 66), ReadOnly("s2", 64, 66), Solid("s1", 67, 68), Unusable("s1", 84, 86), Usable("s1", 87, 88), Usable("s2", 87, 88)],
        ..PROGRAM
    },
    // Each arm puts a reference to one of the two Strings into the Option, and
    // `Some(r)` moves it to r. Both Strings are free after r's last use, and
    // also where None matches.
    Program {
        id: "cond_holder_moved_1464",
        must_contain: &[("m1@L11:dot", "mutabl"), ("m2@L12:dot", "mutabl"), ("m1@L15:dot", "m1"), ("km>r@L14:arrow", "move")],
        must_not_contain: &[("m1@L14:dot", "ends"), ("m1@L15:dot", "moved"), ("m1@L12:dot", "borrow"), ("r@L15:dot", "dropped")],
        lines: &[Unusable("m1", 13, 15), Unusable("m2", 13, 15), Usable("m1", 16, 19), Usable("m2", 16, 19), Unusable("m1", 23, 25), Usable("m1", 26, 29), Unusable("m2", 33, 35), Usable("m2", 36, 37)],
        ..PROGRAM
    },
    // A borrow last used in the condition is over before either branch runs:
    // both can use and change the lender.
    Program {
        id: "cond_last_use_ends_borrow_1409",
        must_contain: &[("s@L9:dot", "ends"), ("s@L19:dot", "ends"), ("s@L28:dot", "ends"), ("v@L47:dot", "ends"), ("o@L57:dot", "ends"), ("s@L69:dot", "ends"), ("s@L76:dot", "ends")],
        must_not_contain: &[("s@L10:dot", "through r"), ("s@L12:dot", "through r"), ("v@L48:dot", "through it"), ("o@L60:dot", "through m")],
        lines: &[ReadOnly("s", 8, 9), Solid("s", 9, 10), Usable("s", 11, 12), Unusable("s", 18, 19), Usable("s", 20, 21), Solid("s", 28, 29), Solid("s", 37, 38), ReadOnly("v", 46, 47), Solid("v", 47, 48), Unusable("o", 56, 57), Solid("o", 57, 58), Usable("o", 59, 62), Unusable("s", 69, 71), Notch("o", 58)],
        ..PROGRAM
    },
    // The closure borrows s, and s is free again after the call `f()`. Only
    // the else branch moves s, so s can't be used after the `if` and is
    // dropped at the end only when the closure's branch ran.
    Program {
        id: "cond_with_closure",
        must_contain: &[("s>f@L10:arrow", "immutabl"), ("s>consume@L13:arrow", "move")],
        must_not_contain: &[("s@L10:dot", "moves"), ("f@L12:dot", "dropped"), ("s@L15:dot", "Its resource is dropped")],
        lines: &[ReadOnly("s", 10, 11), Usable("s", 11, 12), Unusable("s", 13, 15), NoNotch("s", 15), NoNotch("f", 12)],
        ..PROGRAM
    },
    // Each pass lends s to show and gets it back; the else branch moves s. So
    // s is dropped at the end only when the loop's branch ran.
    Program {
        id: "cond_with_for_loop",
        must_contain: &[("s@L11:dot", "immutabl"), ("s>consume@L14:arrow", "move")],
        must_not_contain: &[("s@L11:dot", "moves"), ("s@L16:dot", "Its resource is dropped"), ("s@L11:dot", "on the next pass")],
        lines: &[Usable("s", 8, 13), Unusable("s", 14, 16), NoNotch("s", 16)],
        ..PROGRAM
    },
    // The `move` closure takes s and drops it at the end of the if branch.
    // The else branch moves s into consume. Nothing is left of s at the end.
    Program {
        id: "cond_with_move_closure",
        must_contain: &[("s>f@L9:arrow", "move"), ("s>consume@L12:arrow", "move"), ("f@L11:dot", "dropped")],
        must_not_contain: &[("s@L9:dot", "f borrows"), ("s@L13:dot", "may have"), ("s@L14:dot", "dropped")],
        lines: &[Usable("s", 7, 8), Unusable("s", 9, 11), Unusable("s", 12, 14), Notch("f", 11), NoNotch("s", 14)],
        ..PROGRAM
    },
    // Each branch moves one String into the literal, or into the tuple passed
    // to the call. After the branches neither can be used, and at the end only
    // the one that wasn't moved is dropped.
    Program {
        id: "conditional_literal_ctor_part_1267",
        must_contain: &[("d@L13:dot", "When c is true"), ("f@L18:dot", "Some"), ("g@L18:dot", "None"), ("h@L23:dot", "take"), ("k@L29:dot", "push")],
        must_not_contain: &[("d@L14:dot", "Its resource is dropped"), ("h@L23:dot", "moves to take"), ("k@L31:dot", "Its resource is dropped")],
        lines: &[Usable("d", 11, 13), Unusable("d", 13, 14), Unusable("e", 13, 14), Unusable("f", 18, 19), Unusable("h", 23, 24), Unusable("j", 29, 31), NoNotch("d", 14), NoNotch("k", 31), Notch("_t.0", 14), Notch("_w.s", 19), Notch("v", 31)],
        ..PROGRAM
    },
    // d moves in one branch and e in the other; f moves in every case. So f is
    // gone for certain, and d and e are each dropped only when not moved.
    Program {
        id: "conditional_literal_part_1256",
        must_contain: &[("d@L10:dot", "When c is true"), ("f@L21:dot", "f moves to _p.b")],
        must_not_contain: &[("d@L11:dot", "Its resource is dropped"), ("f@L21:dot", "may have"), ("f@L22:dot", "Its resource is dropped"), ("f@L43:dot", "may have")],
        lines: &[Unusable("d", 10, 11), Unusable("e", 15, 16), Unusable("f", 21, 22), Unusable("f", 37, 38), Unusable("d", 43, 45), NoNotch("d", 11), NoNotch("f", 22), Notch("_t.0", 11), Notch("_w.s", 16), Notch("x", 28), Notch("y", 45), Notch("_g", 45)],
        ..PROGRAM
    },
    // The outer Box moves into the Cons that list owns, and list moves to _l:
    // only _l has something to drop. The constructors are no functions that
    // hold or borrow anything.
    Program {
        id: "cons_list_nested",
        must_contain: &[("list@L10:dot", "moves to _l"), ("list@L9:dot", "list now")],
        must_not_contain: &[("list@L11:dot", "Its resource is dropped")],
        absent_marks: &["Cons>list@", "list>Cons@"],
        lines: &[Usable("list", 9, 10), Unusable("list", 10, 11), Notch("_l", 11), NoNotch("list", 11)],
        ..PROGRAM
    },
];
