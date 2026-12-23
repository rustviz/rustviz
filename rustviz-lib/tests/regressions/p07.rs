//! Programs 481 to 560 of the old tests' list.
//!
//! Each entry's comment says what is true in the program, about the point of
//! the old tests. A `known_wrong` text is followed by what the
//! figure should say instead.

use crate::common::facts::{Fact::*, How::*};
use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // s moves to t for certain. t moves to u only when the `if` runs, so t
    // can't be used after it, and u is dropped at the end of the block. (The
    // tabs of the code panel have their own test in page_basics.rs.)
    Program {
        id: "code_panel_tabs_1160",
        says: &[("t@L7:dot", Anything)],
        denies: &[("s@L10:dot", Drops("s"))],
        lines: &[Usable("s", 4, 5), Unusable("s", 5, 10), Usable("t", 5, 6), Usable("u", 7, 9), Notch("u", 9), NoNotch("s", 10)],
        ..PROGRAM
    },
    // `let s: &mut String = &mut gm` borrows gm mutably until s's last use on
    // L12, and c stays borrowed until gm's last use on L13. In `add(&mut gn)`
    // gn is borrowed only for the call.
    Program {
        id: "coerced_reborrow_arrow_926",
        says: &[
            ("gm@L11:dot", Anything),
            ("gm@L12:dot", Ends("gm", Either)),
            ("c@L13:dot", Ends("c", Either)),
            ("gn@L20:dot", Borrows("gn", Either)),
        ],
        denies: &[("gm@L11:dot", Ends("gm", Either)), ("c@L12:dot", Ends("c", Either))],
        lines: &[Unusable("gm", 11, 12), Usable("gm", 12, 13), Unusable("c", 10, 13), Usable("gn", 20, 21), Unusable("d", 19, 21), Unusable("ge", 28, 29), Usable("ge", 29, 30), Unusable("e", 27, 30)],
        ..PROGRAM
    },
    // `&gx1` where a `&String` is wanted copies the way to c1, not gx1: gx1
    // is used on this line only, and c1 stays borrowed until s1's last use.
    // Each branch of L51 borrows one of c6 and d6. gx8 is given a new
    // reference on L69, and c8 stays borrowed through s8.
    Program {
        id: "coerced_reborrow_end_1369",
        says: &[
            ("c1@L14:dot", Ends("c1", Either)),
            ("c2@L21:dot", Ends("c2", Either)),
            ("c5@L43:dot", Ends("c5", Either)),
            ("c7@L60:dot", Ends("c7", Either)),
            ("c8@L70:dot", Ends("c8", Either)),
            ("gx8@L69:dot", Anything),
        ],
        denies: &[("c1@L13:dot", Ends("c1", Either)), ("c8@L69:dot", Ends("c8", Either)), ("c1@L14:dot", Drops("c1"))],
        lines: &[ReadOnly("c1", 12, 14), ReadOnly("c2", 19, 21), ReadOnly("c3", 26, 29), ReadOnly("c4", 34, 36), ReadOnly("c5", 41, 43), ReadOnly("c7", 57, 60), ReadOnly("c8", 67, 70), ReadOnly("d8", 69, 70), Usable("s1", 13, 14), Usable("s8", 68, 70)],
        ..PROGRAM
    },
    // words holds string slices of text, and refs a reference to s: both
    // lenders stay borrowed until the println! on L7, which is the last use.
    Program {
        id: "collect_push_borrows",
        lines: &[ReadOnly("text", 3, 7), ReadOnly("s", 6, 7), Usable("words", 3, 7), Usable("refs", 6, 7), Notch("text", 8), Notch("s", 8), Notch("words", 8), Notch("refs", 8)],
        ..PROGRAM
    },
    // Each collection is dropped at the end of main with what it holds. gone
    // was moved into drop on L17. The old Vec of again is dropped on L19,
    // where again gets a new one. An Option of an i32 has nothing to drop.
    Program {
        id: "collection_drop_holds",
        says: &[
            ("gone@L17:dot", Drops("gone")),
            ("again@L19:dot", Drops("again")),
            ("words@L23:dot", Drops("words")),
            ("maybe@L23:dot", Drops("maybe")),
            ("boxed@L23:dot", Drops("boxed")),
        ],
        denies: &[("gone@L23:dot", Drops("gone")), ("maybe_num@L23:dot", Drops("maybe_num"))],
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
        says: &[("o>map_or@L15:arrow", Anything), ("v@L11:dot", Drops("v")), ("m@L11:dot", Drops("m")), ("names@L33:dot", Drops("names"))],
        denies: &[("o@L16:dot", Drops("o")), ("n@L27:dot", Drops("n")), ("x@L27:dot", Drops("x"))],
        absent_marks: &["xs@L26:dot"],
        lines: &[Notch("v", 11), Notch("o", 11), Notch("m", 11), NoNotch("o", 16), Notch("v", 16), Notch("m", 16), Notch("w", 23), Notch("w", 27), Notch("names", 35), Usable("m", 9, 10)],
        // Right: "... n now has a new value, the sum of its old one and len's result."
        ..PROGRAM
    },
    // words and maybe each move in one branch only: neither can be used after
    // its `if`, and each is dropped at the end only when it wasn't moved.
    Program {
        id: "collection_drop_holds_flag",
        says: &[("words@L7:dot", Anything), ("maybe@L10:dot", Drops("maybe"))],
        denies: &[("words@L12:dot", Drops("words")), ("maybe@L12:dot", Drops("maybe"))],
        lines: &[Usable("words", 4, 6), Unusable("words", 8, 12), Usable("maybe", 5, 9), Unusable("maybe", 11, 12), NoNotch("words", 12), NoNotch("maybe", 12)],
        ..PROGRAM
    },
    // `==`, `<` and `!=` on Strings and on a struct only borrow their operands
    // for the comparison: nothing moves, and all of them can be used after it.
    Program {
        id: "comparison_operand_borrows",
        says: &[
            ("a@L11:dot", Borrows("a", Either)),
            ("b@L12:dot", Borrows("b", Either)),
            ("a@L13:dot", Borrows("a", Either)),
            ("p@L16:dot", Borrows("p", Either)),
            ("p.name@L17:dot", Borrows("p.name", Either)),
        ],
        lines: &[Usable("a", 9, 22), Usable("b", 10, 22), Usable("p", 14, 22), Usable("q", 15, 22), Notch("a", 22), Notch("p", 22)],
        ..PROGRAM
    },
    // `<`, `+`, `==` and `>=` on i32s only read them. Only the call copies t.
    Program {
        id: "comparison_reads",
        says: &[("t>take@L9:arrow", Anything)],
        denies: &[("t@L6:dot", Borrows("t", Either)), ("lim@L8:dot", Borrows("lim", Either))],
        lines: &[Usable("t", 4, 13), Usable("lim", 5, 13), NoNotch("t", 13)],
        ..PROGRAM
    },
    // `x == y` compares through the references and `*x < *y` moves no String.
    // `e && l` reads l only when e is true. r's borrow of a ends on L14, its
    // last use; `&b` borrows b for the comparison only.
    Program {
        id: "comparison_ref_operands",
        says: &[("a@L14:dot", Ends("a", Either)), ("b@L14:dot", Borrows("b", Either))],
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
        says: &[("n@L6:dot", Anything), ("s@L22:dot", Anything), ("t@L22:dot", Anything), ("s@L25:dot", Ends("s", Either))],
        denies: &[("s@L22:dot", Drops("s"))],
        lines: &[Usable("acc", 15, 29), Usable("x", 14, 29), Usable("s", 20, 24), Unusable("s", 24, 25), Usable("s", 25, 29), Usable("t", 21, 29), NoNotch("s", 22), Notch("s", 29), Notch("t", 29)],
        // Right: "acc now has a new value, the sum of acc and x."
        ..PROGRAM
    },
    // The Option holds the branch's r. Where Some matches, both Strings are
    // free after x's last use; where None matches, already at the match. y5
    // keeps them borrowed until the loop ends. x isn't `mut`: it can't get
    // another reference.
    Program {
        id: "cond_holder_local_ref_1475",
        says: &[("s1@L18:dot", Anything), ("s2@L30:dot", Anything), ("s1@L87:dot", Anything)],
        denies: &[("s1@L18:dot", Moves("s1", ""))],
        lines: &[Unusable("s1", 11, 13), Unusable("s1", 16, 18), Unusable("s2", 16, 18), Usable("s1", 19, 20), Usable("s2", 19, 20), Usable("s1", 31, 32), Usable("s1", 47, 48), ReadOnly("s1", 64, 66), ReadOnly("s2", 64, 66), Solid("s1", 67, 68), Unusable("s1", 84, 86), Usable("s1", 87, 88), Usable("s2", 87, 88)],
        ..PROGRAM
    },
    // Each arm puts a reference to one of the two Strings into the Option, and
    // `Some(r)` moves it to r. Both Strings are free after r's last use, and
    // also where None matches.
    Program {
        id: "cond_holder_moved_1464",
        says: &[("m1@L11:dot", Anything), ("m2@L12:dot", Anything), ("m1@L15:dot", Anything), ("km>r@L14:arrow", Moves("km", ""))],
        denies: &[("m1@L15:dot", Moves("m1", "")), ("m1@L12:dot", Borrows("m1", Either)), ("r@L15:dot", Drops("r"))],
        lines: &[Unusable("m1", 13, 15), Unusable("m2", 13, 15), Usable("m1", 16, 19), Usable("m2", 16, 19), Unusable("m1", 23, 25), Usable("m1", 26, 29), Unusable("m2", 33, 35), Usable("m2", 36, 37)],
        ..PROGRAM
    },
    // A borrow last used in the condition is over before either branch runs:
    // both can use and change the lender.
    Program {
        id: "cond_last_use_ends_borrow_1409",
        says: &[
            ("s@L9:dot", Ends("s", Either)),
            ("s@L19:dot", Ends("s", Either)),
            ("s@L28:dot", Ends("s", Either)),
            ("v@L47:dot", Ends("v", Either)),
            ("o@L57:dot", Ends("o", Either)),
            ("s@L69:dot", Ends("s", Either)),
            ("s@L76:dot", Ends("s", Either)),
        ],
        lines: &[ReadOnly("s", 8, 9), Solid("s", 9, 10), Usable("s", 11, 12), Unusable("s", 18, 19), Usable("s", 20, 21), Solid("s", 28, 29), Solid("s", 37, 38), ReadOnly("v", 46, 47), Solid("v", 47, 48), Unusable("o", 56, 57), Solid("o", 57, 58), Usable("o", 59, 62), Unusable("s", 69, 71), Notch("o", 58)],
        ..PROGRAM
    },
    // The closure borrows s, and s is free again after the call `f()`. Only
    // the else branch moves s, so s can't be used after the `if` and is
    // dropped at the end only when the closure's branch ran.
    Program {
        id: "cond_with_closure",
        says: &[("s>f@L10:arrow", Anything), ("s>consume@L13:arrow", Moves("s", ""))],
        denies: &[("f@L12:dot", Drops("f")), ("s@L15:dot", Drops("s"))],
        lines: &[ReadOnly("s", 10, 11), Usable("s", 11, 12), Unusable("s", 13, 15), NoNotch("s", 15), NoNotch("f", 12)],
        ..PROGRAM
    },
    // Each pass lends s to show and gets it back; the else branch moves s. So
    // s is dropped at the end only when the loop's branch ran.
    Program {
        id: "cond_with_for_loop",
        says: &[("s@L11:dot", Anything), ("s>consume@L14:arrow", Moves("s", ""))],
        denies: &[("s@L16:dot", Drops("s"))],
        lines: &[Usable("s", 8, 13), Unusable("s", 14, 16), NoNotch("s", 16)],
        ..PROGRAM
    },
    // The `move` closure takes s and drops it at the end of the if branch.
    // The else branch moves s into consume. Nothing is left of s at the end.
    Program {
        id: "cond_with_move_closure",
        says: &[("s>f@L9:arrow", Moves("s", "")), ("s>consume@L12:arrow", Moves("s", "")), ("f@L11:dot", Drops("f"))],
        denies: &[("s@L14:dot", Drops("s"))],
        lines: &[Usable("s", 7, 8), Unusable("s", 9, 11), Unusable("s", 12, 14), Notch("f", 11), NoNotch("s", 14)],
        ..PROGRAM
    },
    // Each branch moves one String into the literal, or into the tuple passed
    // to the call. After the branches neither can be used, and at the end only
    // the one that wasn't moved is dropped.
    Program {
        id: "conditional_literal_ctor_part_1267",
        says: &[("f@L18:dot", Anything), ("g@L18:dot", Anything), ("h@L23:dot", Anything), ("k@L29:dot", Anything)],
        denies: &[("d@L14:dot", Drops("d")), ("k@L31:dot", Drops("k"))],
        lines: &[Usable("d", 11, 13), Unusable("d", 13, 14), Unusable("e", 13, 14), Unusable("f", 18, 19), Unusable("h", 23, 24), Unusable("j", 29, 31), NoNotch("d", 14), NoNotch("k", 31), Notch("_t.0", 14), Notch("_w.s", 19), Notch("v", 31)],
        ..PROGRAM
    },
    // d moves in one branch and e in the other; f moves in every case. So f is
    // gone for certain, and d and e are each dropped only when not moved.
    Program {
        id: "conditional_literal_part_1256",
        denies: &[("d@L11:dot", Drops("d")), ("f@L22:dot", Drops("f"))],
        lines: &[Unusable("d", 10, 11), Unusable("e", 15, 16), Unusable("f", 21, 22), Unusable("f", 37, 38), Unusable("d", 43, 45), NoNotch("d", 11), NoNotch("f", 22), Notch("_t.0", 11), Notch("_w.s", 16), Notch("x", 28), Notch("y", 45), Notch("_g", 45)],
        ..PROGRAM
    },
    // The outer Box moves into the Cons that list owns, and list moves to _l:
    // only _l has something to drop. The constructors are no functions that
    // hold or borrow anything.
    Program {
        id: "cons_list_nested",
        says: &[("list@L9:dot", Anything)],
        denies: &[("list@L11:dot", Drops("list"))],
        absent_marks: &["Cons>list@", "list>Cons@"],
        lines: &[Usable("list", 9, 10), Unusable("list", 10, 11), Notch("_l", 11), NoNotch("list", 11)],
        ..PROGRAM
    },
    // The same with the variants written out as `List::Cons`: `list` owns the
    // Cons, moves to _l, and only _l has something to drop.
    Program {
        id: "cons_list_qualified_nested",
        denies: &[("list@L9:dot", Drops("list"))],
        absent_marks: &["List::Cons>list@", "list>List::Cons@"],
        lines: &[Usable("list", 7, 8), Unusable("list", 8, 9), Notch("_l", 9), NoNotch("list", 9)],
        ..PROGRAM
    },
    // The pattern moves the Box out of list, and `list = *rest` moves the List
    // out of the Box: only the empty Box is left to free at the end of a pass.
    // The loop ends on Nil, which has nothing to drop.
    Program {
        id: "cons_list_while_let_2018",
        says: &[("x@L6:dot", Anything), ("rest>list@L8:arrow", Moves("rest", ""))],
        denies: &[("rest@L9:dot", Drops("rest")), ("list@L10:dot", Drops("list"))],
        lines: &[Usable("list", 5, 6), Unusable("list", 6, 8), Usable("rest", 6, 8), NoNotch("list", 10), Usable("x", 6, 9)],
        ..PROGRAM
    },
    // `cur = next` gives cur a reference to the List in next's Box; no List
    // moves. l stays borrowed only for the calls. s is changed by `+=`.
    Program {
        id: "cons_walks_2026",
        says: &[
            ("list>cur@L9:arrow", Anything),
            ("list>cur@L18:arrow", Anything),
            ("next>cur@L12:arrow", Anything),
            ("l@L30:dot", Anything),
            ("l@L31:dot", Anything),
            ("s>caller@L25:arrow", Anything),
        ],
        denies: &[
            ("list>cur@L18:arrow", Moves("list", "")),
            ("cur@L22:dot", Drops("cur")),
            ("next@L13:dot", Drops("next")),
            ("list@L14:dot", Drops("list")),
        ],
        lines: &[Unusable("list", 9, 14), Usable("cur", 9, 10), Usable("cur", 18, 20), Usable("l", 29, 32), Notch("l", 32), NoNotch("list", 14)],
        ..PROGRAM
    },
    // `let x = N` gives x a copy of the constant's value. A constant is no
    // variable: it has no column, and nothing moves out of it.
    Program {
        id: "const_basic",
        says: &[("x@L9:dot", Anything), ("x>y@L10:arrow", Anything)],
        denies: &[("x>y@L10:arrow", Moves("x", ""))],
        absent_marks: &["N@", "N>x@"],
        lines: &[Usable("x", 9, 11), NoNotch("x", 12), NoNotch("y", 12)],
        ..PROGRAM
    },
    // The range isn't empty and the body ends in a `break`: s moves into drop
    // in the only pass. rustc doesn't count passes, so s can't be used after
    // the loop.
    Program {
        id: "const_range_loop_enters",
        says: &[("s>drop@L6:arrow", Anything), ("s@L6:dot", Drops("s"))],
        denies: &[("s@L9:dot", Drops("s"))],
        lines: &[Usable("s", 4, 5), Unusable("s", 8, 9), NoNotch("s", 9)],
        ..PROGRAM
    },
    // The first loop makes and drops a t in each pass. The second runs its
    // body once, because of the `break`, and moves s.
    Program {
        id: "const_range_loop_enters_second",
        says: &[("t@L8:dot", Drops("t")), ("s@L10:dot", Drops("s"))],
        denies: &[("s@L13:dot", Drops("s")), ("i@L8:dot", Drops("i"))],
        lines: &[Usable("s", 4, 9), Unusable("s", 12, 13), Usable("t", 6, 8), Notch("t", 8), NoNotch("s", 13), NoNotch("i", 8)],
        ..PROGRAM
    },
    // Each use of a constant makes a new value: a constant has no column. The
    // static is there for the whole program and is never dropped; g copies the
    // reference in it. v owns an empty Vec of its own.
    Program {
        id: "const_static_read",
        says: &[("n@L13:dot", Anything), ("g@L17:dot", Anything), ("v@L18:dot", Anything)],
        absent_marks: &["LIMIT@", "EMPTY@", "GREETING@L20", "LIMIT>", "EMPTY>"],
        lines: &[Usable("g", 17, 19), Usable("v", 18, 20), Notch("v", 20), NoNotch("g", 20), NoNotch("n", 20)],
        ..PROGRAM
    },
    // Each variant holds the u32 that number returns, or a constant. `One(n)`
    // copies n, and the pattern copies it again. All of these are Copy: after
    // `let _ = (one, ..)` nothing has moved. (Article: a One, a Unit, an
    // Onerous, an Ok.)
    Program {
        id: "constructor_articles_1950",
        says: &[("one@L7:dot", Anything), ("n@L19:dot", Anything)],
        lines: &[Usable("one", 7, 13), Usable("onerous", 9, 13), Usable("n", 17, 21), Usable("direct", 18, 21), NoNotch("one", 13)],
        ..PROGRAM
    },
    // x, y and n are copied into the values that are built; s, t2 and v move
    // into them and can't be used again. `Holder { r: &k, n }` borrows k until
    // h.r's last use on L27.
    Program {
        id: "constructor_provenance_st2",
        says: &[
            ("s@L16:dot", Anything),
            ("t2@L19:dot", Anything),
            ("k@L21:dot", Anything),
            ("v@L24:dot", Anything),
            ("n>big.2@L25:arrow", Anything),
        ],
        denies: &[("n>big.2@L25:arrow", Moves("n", ""))],
        lines: &[Unusable("s", 16, 29), Unusable("t2", 19, 29), Unusable("v", 24, 29), ReadOnly("k", 21, 27), Usable("x", 12, 29), Usable("n", 17, 29), Usable("k", 27, 29), Unusable("o", 28, 29), Notch("k", 29), NoNotch("s", 29)],
        ..PROGRAM
    },
    // `?` on a ControlFlow returns early on Break, and gives back the value in
    // Continue. ControlFlow<()> is Copy, so o stays usable; the one with a
    // String moves. The local s is dropped on either way out.
    Program {
        id: "control_flow_try_1607",
        says: &[("s@L5:dot", Drops("s")), ("s@L7:dot", Drops("s")), ("input@L10:dot", Anything), ("value@L11:dot", Drops("value"))],
        denies: &[("input@L13:dot", Drops("input"))],
        lines: &[Usable("o", 3, 6), Unusable("input", 10, 13), Usable("value", 10, 11), Unusable("value", 11, 13), Notch("s", 7), NoNotch("value", 13)],
        ..PROGRAM
    },
    // h, c2 and g2 hold copies of a reference and move into drop, which ends
    // only their part: the lender stays borrowed as long as r, c or g may be
    // used in a later pass, or later on. Nothing of the String is dropped.
    Program {
        id: "copied_ref_field_end_1568",
        says: &[
            ("h@L20:dot", Drops("h")),
            ("c2@L31:dot", Drops("c2")),
            ("g2@L56:dot", Drops("g2")),
            ("c.r>c2.r@L30:arrow", Anything),
            ("s1@L33:dot", Anything),
            ("p@L39:dot", Anything),
        ],
        denies: &[
            ("s@L20:dot", Ends("s", Either)),
            ("s@L19:dot", Ends("s", Either)),
            ("e@L56:dot", Ends("e", Either)),
            ("s1@L31:dot", Ends("s1", Either)),
            ("k@L41:dot", Drops("k")),
            ("c2.r@L31:dot", Ends("c2.r", Either)),
        ],
        absent_marks: &["k.r@L42:"],
        lines: &[ReadOnly("s", 16, 17), Unusable("h", 20, 21), Unusable("c2", 31, 32), Unusable("g2", 56, 57), ReadOnly("s1", 28, 29), ReadOnly("e", 50, 52), Notch("s", 24), Notch("s1", 35), Notch("e", 60), NoNotch("h", 21), NoNotch("c2", 32), Usable("h.r", 19, 20), Unusable("h.r", 20, 21), Unusable("c2.r", 31, 32), Unusable("g2.r", 56, 57)],
        ..PROGRAM
    },
    // y is a u32: returning it copies it to the caller, and no String or other
    // resource moves.
    Program {
        id: "copy2Caller",
        says: &[("x@L2:dot", Anything), ("y>caller@L8:arrow", Anything)],
        denies: &[("y@L8:dot", Moves("y", "")), ("y>caller@L8:arrow", Moves("y", ""))],
        lines: &[Usable("y", 7, 8), NoNotch("y", 9), NoNotch("x", 3)],
        ..PROGRAM
    },
    // The pattern or the `?` takes the value out of the Option or Result that
    // the call returned: t, m, n and d get only the number inside. w gets a
    // reference to the last element, so words stays borrowed until w's last
    // use. Of pair's tuple the String moves to s and the number to n.
    Program {
        id: "copy_arrow_partial_result",
        note: "\"matching None then Some\" is the desugared test: only the Some that checked_mul returns is matched",
        says: &[("v@L19:dot", Anything), ("m@L24:dot", Anything), ("words@L29:dot", Ends("words", Either)), ("s@L33:dot", Anything)],
        lines: &[Usable("v", 18, 19), Usable("v", 22, 36), ReadOnly("words", 28, 29), Usable("words", 30, 36), Usable("s", 33, 36), Notch("s", 36), Notch("v", 36), NoNotch("n", 36)],
        // Right: "When checked_mul returns Some, m now holds a copy of the number in it."
        ..PROGRAM
    },
    // Each of these lines gives a place of a Copy type a new value; the old
    // one needs no drop. z and m are copied and stay usable.
    Program {
        id: "copy_field_assign",
        says: &[("p.x@L11:dot", Anything), ("p.y@L13:dot", Anything), ("m>n@L17:arrow", Anything)],
        denies: &[("p.x@L11:dot", Drops("p.x")), ("n@L17:dot", Moves("n", "")), ("m>n@L17:arrow", Moves("m", "")), ("b@L19:dot", Drops("b"))],
        lines: &[Usable("z", 12, 22), Usable("m", 16, 22), Usable("n", 14, 22), Usable("p.x", 11, 22), NoNotch("n", 17), NoNotch("b", 22), NoNotch("p.x", 22)],
        ..PROGRAM
    },
    // A local ends where the function is left: at the `return`, `break` or
    // `continue` of its own way. Only s is dropped there; a number has nothing
    // to drop. process::exit never returns, so q's scope doesn't end.
    Program {
        id: "copy_local_exit_scope_1348",
        says: &[
            ("x>m@L39:arrow", Anything),
            ("n@L9:dot", Scope("n")),
            ("s@L9:dot", Drops("s")),
            ("n@L17:dot", Scope("n")),
            ("k@L28:dot", Scope("k")),
            ("x>n@L35:arrow", Anything),
        ],
        denies: &[("x@L42:dot", Drops("x")), ("n@L9:dot", Drops("n")), ("v@L43:dot", Drops("v"))],
        absent_marks: &["n@L10:dot", "n@L18:dot", "k@L29:dot", "q@L59:dot", "q@L57:dot"],
        lines: &[Notch("s", 9), Notch("s", 17), NoNotch("n", 9), Unusable("v", 33, 43), NoNotch("v", 43), ReadOnly("k", 26, 27), NoNotch("x", 42)],
        ..PROGRAM
    },
    // `read(n)` gets a copy, so n goes on; `n += 1` changes n itself.
    Program {
        id: "copy_owner_tooltip",
        says: &[("n>read@L12:arrow", Anything), ("n@L13:dot", Anything)],
        denies: &[("n@L12:dot", Moves("n", "")), ("n>read@L12:arrow", Moves("n", "")), ("n@L15:dot", Drops("n"))],
        lines: &[Usable("n", 10, 15), NoNotch("n", 15)],
        ..PROGRAM
    },
    // c and a hold their own copies of the caller's values. s owns the String
    // the caller moved in, and drops it at the end of take.
    Program {
        id: "copy_param_wording",
        says: &[("c@L3:dot", Anything), ("s@L6:dot", Anything), ("a>unwrap_or@L4:arrow", Anything), ("s@L8:dot", Drops("s"))],
        denies: &[("c@L3:dot", Moves("c", "")), ("a@L5:dot", Drops("a"))],
        lines: &[Usable("c", 3, 4), Usable("a", 3, 4), Usable("s", 6, 7), Notch("s", 8), NoNotch("a", 5)],
        ..PROGRAM
    },
    // e, f, g, h, x and sl point to a part. The Vec or String is borrowed as a
    // whole through an index, but of the struct p only the field is. Every
    // borrow ends at the reference's last use.
    Program {
        id: "copy_part_borrow_value_1233",
        says: &[
            ("v@L8:dot", Anything),
            ("v@L9:dot", Ends("v", Either)),
            ("v@L11:dot", Ends("v", Either)),
            ("p.age@L14:dot", Anything),
            ("p.name@L16:dot", Ends("p.name", Either)),
            ("w@L19:dot", Ends("w", Either)),
            ("s@L22:dot", Ends("s", Either)),
        ],
        denies: &[("p.name@L13:dot", Borrows("p.name", Either)), ("p.age@L15:dot", Borrows("p.age", Either)), ("e@L9:dot", Drops("e"))],
        lines: &[Unusable("v", 8, 9), ReadOnly("v", 10, 11), Unusable("p.age", 13, 14), ReadOnly("p.name", 15, 16), Usable("p.age", 15, 23), ReadOnly("w", 18, 19), ReadOnly("s", 21, 22), Notch("v", 23), Notch("w", 23), NoNotch("p.age", 23)],
        ..PROGRAM
    },
    // Numbers and bools are copied, into a call and back out of it.
    Program {
        id: "copy_return_param",
        says: &[
            ("x>caller@L3:arrow", Anything),
            ("big>caller@L8:arrow", Anything),
            ("a>add_one@L13:arrow", Anything),
            ("b>is_big@L14:arrow", Anything),
        ],
        denies: &[
            ("x@L3:dot", Moves("x", "")),
            ("big@L8:dot", Moves("big", "")),
            ("a>add_one@L13:arrow", Moves("a", "")),
            ("b>is_big@L14:arrow", Moves("b", "")),
        ],
        lines: &[Usable("a", 12, 16), Usable("b", 13, 16), Usable("x", 1, 3), NoNotch("x", 4), NoNotch("a", 16)],
        ..PROGRAM
    },
    // A number just goes out of scope. The String in d.data and in take's pair
    // is dropped; c and main's pair were moved as a whole, so nothing of them
    // is left to drop.
    Program {
        id: "copy_scope_end_uniform",
        says: &[("pair@L17:dot", Anything), ("x@L19:dot", Scope("x"))],
        denies: &[("x@L19:dot", Drops("x")), ("d.n@L19:dot", Drops("d.n")), ("c@L19:dot", Drops("c"))],
        lines: &[Unusable("c", 15, 19), Unusable("pair", 17, 19), Usable("d.data", 15, 19), Notch("d.data", 19), Notch("pair.0", 10), NoNotch("x", 19), NoNotch("d.n", 19)],
        ..PROGRAM
    },
    // `let n = m` copies the number. r and r2 hold the same shared borrow of
    // m: both can be read, and it ends at the println!, their last use. w
    // changes k; the closure f borrows k until its call. P is Copy, so p stays
    // usable after `let q = p`.
    Program {
        id: "copy_value_wording",
        says: &[
            ("m>n@L10:arrow", Anything),
            ("m@L13:dot", Ends("m", Either)),
            ("k@L16:dot", Ends("k", Either)),
            ("k@L18:dot", Ends("k", Either)),
            ("p>q@L20:arrow", Anything),
        ],
        denies: &[
            ("m@L10:dot", Moves("m", "")),
            ("m>n@L10:arrow", Moves("m", "")),
            ("p@L20:dot", Moves("p", "")),
            ("p>q@L20:arrow", Moves("p", "")),
            ("m@L12:dot", Ends("m", Either)),
        ],
        lines: &[ReadOnly("m", 11, 13), Usable("r", 11, 13), Usable("r2", 12, 13), Unusable("k", 15, 16), ReadOnly("k", 17, 18), Usable("k", 18, 22), Usable("p", 19, 22), NoNotch("m", 22), NoNotch("p", 22)],
        ..PROGRAM
    },
    // `..old` copies the bool only: the text is a new String, so old keeps its
    // own and both are dropped. `*slot = ..` and `xs[0] = ..` drop the old
    // String and put a new one in its place. `*alias = &mut other` changes
    // what item points to: `*item += 1` adds to other, not to values.
    Program {
        id: "copy_write_contract_1966",
        says: &[
            ("old.flag>new.flag@L8:arrow", Anything),
            ("r@L11:dot", Anything),
            ("slot@L15:dot", Anything),
            ("text@L15:dot", Anything),
            ("values@L18:dot", Ends("values", Either)),
            ("alias@L27:dot", Anything),
            ("other@L28:dot", Anything),
        ],
        denies: &[
            ("old.text@L8:dot", Moves("old.text", "")),
            ("r@L11:dot", Drops("r")),
            ("values@L28:dot", Ends("values", Either)),
            ("old.flag>new.flag@L8:arrow", Moves("old.flag", "")),
        ],
        lines: &[Usable("old.text", 7, 20), Usable("old.flag", 7, 20), Notch("old.text", 20), Notch("new.text", 20), Unusable("count", 10, 12), Usable("count", 12, 20), Unusable("text", 14, 15), Usable("text", 15, 20), Unusable("values", 17, 18), Usable("values", 18, 20), Unusable("values", 25, 28), Unusable("other", 27, 28), Usable("values", 29, 32), Usable("other", 29, 32), NoNotch("other", 32)],
        ..PROGRAM
    },
    // Both loops lend v: it can be read during them and is free after each.
    // `use_x(x)` gets the reference that x holds; x itself isn't borrowed.
    // `t = &s` borrows s for one pass at a time.
    Program {
        id: "shapes/cr_n19_oneline_loop",
        says: &[("v@L8:dot", Anything), ("s@L7:dot", Ends("s", Either)), ("v@L9:dot", Ends("v", Either))],
        denies: &[("x@L9:dot", Drops("x"))],
        lines: &[Usable("v", 5, 7), Usable("v", 7, 8), ReadOnly("v", 8, 9), Usable("v", 9, 10), Usable("s", 6, 10), Usable("x", 8, 9), Notch("v", 10), Notch("s", 10)],
        ..PROGRAM
    },
    // `&mut x as *mut i32` borrows x only on this line: the raw pointer holds
    // no borrow, and x can be used afterwards. The write through p changes x;
    // `&*q` reads s through the pointer.
    Program {
        id: "shapes/cr_p13_unsafe",
        says: &[
            ("x@L5:dot", Borrows("x", Either)),
            ("p@L5:dot", Anything),
            ("p@L6:dot", Anything),
            ("s@L8:dot", Borrows("s", Either)),
            ("q@L8:dot", Anything),
        ],
        denies: &[("x@L6:dot", Borrows("x", Either))],
        lines: &[Usable("x", 4, 11), Usable("s", 7, 11), Usable("p", 5, 11), Notch("s", 11), NoNotch("x", 11), NoNotch("p", 11), NoNotch("q", 11)],
        ..PROGRAM
    },
    // The closure captures nothing and moves into catch_unwind. Its own
    // String is dropped when it returns; the outer one lives until the end of
    // main.
    Program {
        id: "shapes/cr_utf8_u24",
        note: "L7 has the test: it is `len() > 10` that is false on the way to L8",
        says: &[
            ("std::panic::catch_unwind>r@L9:arrow", Anything),
            ("téééééééééééééééééééééééé@L9:dot", Drops("téééééééééééééééééééééééé")),
            ("séééééééééééééééééééééééé@L11:dot", Drops("séééééééééééééééééééééééé")),
        ],
        denies: &[("séééééééééééééééééééééééé@L9:dot", Drops("séééééééééééééééééééééééé"))],
        lines: &[Usable("séééééééééééééééééééééééé", 4, 11), Usable("téééééééééééééééééééééééé", 6, 8), Notch("séééééééééééééééééééééééé", 11), Notch("téééééééééééééééééééééééé", 9), Notch("r", 11)],
        ..PROGRAM
    },
    // The guard only borrows the String inside o. s gets it by a move, in one
    // of the two Some arms; after a guard that fails, o is still whole. After
    // the match nothing is left in o.
    Program {
        id: "crfix2_guard_payload_len",
        says: &[("s>r@L8:arrow", Anything), ("s>r@L9:arrow", Anything), ("o@L9:dot", Anything), ("r@L13:dot", Drops("r"))],
        denies: &[("o@L13:dot", Drops("o"))],
        lines: &[Usable("o", 6, 7), Unusable("o", 11, 13), Usable("r", 11, 13), NoNotch("o", 13), Notch("r", 13)],
        ..PROGRAM
    },
    // The iterator that iter returned borrows v, up to the end of `sum` on
    // L10; the call iter itself is over before. first points to v's first
    // element, so v is borrowed again until the println!.
    Program {
        id: "crfix2_iter_chain_holder",
        says: &[("v@L10:dot", Ends("v", Either)), ("v@L13:dot", Ends("v", Either)), ("sum>total@L10:arrow", Anything)],
        denies: &[("v@L7:dot", Ends("v", Either)), ("v@L8:dot", Ends("v", Either))],
        lines: &[ReadOnly("v", 7, 10), Usable("v", 10, 11), ReadOnly("v", 12, 13), Usable("total", 10, 13), Usable("first", 12, 13), Notch("v", 14)],
        ..PROGRAM
    },
    // `&s` as a raw pointer borrows s on L7 only. `(&*p).len()` borrows what p
    // points to; p itself isn't borrowed.
    Program {
        id: "crfix2_rawptr_len",
        says: &[("s@L7:dot", Borrows("s", Either)), ("p@L7:dot", Anything), ("p@L8:dot", Anything)],
        denies: &[("s@L8:dot", Ends("s", Either))],
        lines: &[Usable("s", 6, 9), Usable("p", 7, 9), Notch("s", 9), NoNotch("p", 9)],
        ..PROGRAM
    },
    // `[&s; 3]` puts three copies of one reference into arr, and `arr[0] = &t`
    // replaces the first. rustc doesn't tell the places of an array apart, so
    // s and t both stay borrowed until arr's last use on L8.
    Program {
        id: "crfix2_repeat_array_slot",
        says: &[("s@L6:dot", Anything), ("t@L7:dot", Anything), ("s@L8:dot", Ends("s", Either)), ("t@L8:dot", Ends("t", Either))],
        denies: &[("s@L7:dot", Ends("s", Either)), ("arr@L7:dot", Drops("arr"))],
        lines: &[ReadOnly("s", 6, 8), ReadOnly("t", 7, 8), Usable("arr", 6, 8), Notch("s", 9), Notch("t", 9), NoNotch("arr", 9)],
        ..PROGRAM
    },
    // The second s, x and t are new variables that shadow the first. `s + "b"`
    // moves the first s; `(t, x)` moves the first t and copies x. The println!
    // borrows the second ones.
    Program {
        id: "crfix2_shadow_clone",
        says: &[("s@L6:dot", Anything), ("s₂@L6:dot", Anything), ("s₂@L8:dot", Anything), ("t@L8:dot", Anything)],
        denies: &[("s@L9:dot", Borrows("s", Either)), ("t@L9:dot", Borrows("t", Either)), ("s@L10:dot", Drops("s"))],
        lines: &[Usable("s", 5, 6), Unusable("s", 6, 10), Notch("s₂", 10), NoNotch("s", 10), NoNotch("t", 10), Notch("t₂.0", 10)],
        ..PROGRAM
    },
    // The names are swapped, not the Strings: the new b gets the old a's
    // String, and the new a the old b's. The println! borrows the new ones.
    Program {
        id: "crfix2_shadow_swap",
        says: &[("b₂@L8:dot", Anything), ("a₂@L9:dot", Anything), ("b₂@L9:dot", Anything)],
        denies: &[("a@L9:dot", Borrows("a", Either)), ("b@L9:dot", Borrows("b", Either)), ("a@L10:dot", Drops("a"))],
        lines: &[Usable("a", 6, 8), Unusable("a", 8, 10), Unusable("b", 8, 10), Notch("a₂", 10), Notch("b₂", 10), NoNotch("a", 10), NoNotch("b", 10)],
        ..PROGRAM
    },
    // z and q are the last element, p the one before it, and _mid the slice
    // between the first and the last. All are references into the caller's
    // slice: nothing moves out of it.
    Program {
        id: "crfix2_slice_from_end",
        says: &[
            ("v>z@L6:arrow", Anything),
            ("v>_mid@L6:arrow", Anything),
            ("v>p@L10:arrow", Anything),
            ("v>q@L10:arrow", Anything),
            ("v@L16:dot", Borrows("v", Either)),
        ],
        denies: &[("v>z@L6:arrow", Moves("v", "")), ("z@L7:dot", Drops("z"))],
        lines: &[Usable("v", 15, 17), Notch("v", 17), NoNotch("v", 8), NoNotch("v", 13), NoNotch("z", 8)],
        ..PROGRAM
    },
    // `match s.as_str()` compares with the literal and then needs the borrow
    // no more: s moves to t inside the arm. So s can't be used after the match,
    // and is dropped at the end only in the other case.
    Program {
        id: "crfix2_strlit_arm",
        note: "nobody wrote a call of eq: the match compares w with the literal",
        says: &[("s@L15:dot", Anything), ("t@L15:dot", Drops("t")), ("w@L5:dot", Anything)],
        denies: &[("s@L19:dot", Drops("s"))],
        lines: &[Usable("s", 13, 14), Unusable("s", 17, 19), Usable("n", 17, 19), Notch("t", 15), NoNotch("s", 19), NoNotch("w", 10)],
        // Right: "... The immutable reborrow through w ends when the comparison with \"hi\" finishes."
        ..PROGRAM
    },
    // The comparison borrows s for itself, and the arm that runs borrows s for
    // r: one of the two `&s`, until r's last use on L5.
    Program {
        id: "crfix2_strlit_arm_ref",
        note: "nobody wrote a call of eq: the match compares with the literal",
        says: &[("s>r@L4:arrow", Anything), ("s@L5:dot", Anything), ("r@L5:dot", Ends("r", Either))],
        denies: &[("s@L5:dot", Moves("s", "")), ("r@L6:dot", Drops("r"))],
        lines: &[Usable("s", 3, 4), ReadOnly("s", 4, 5), Usable("s", 5, 6), Usable("r", 4, 5), Notch("s", 6), NoNotch("r", 6)],
        // Right: "The immutable borrow of s ends when the comparison with \"a\" finishes."
        ..PROGRAM
    },
    // `v[0].clone()` reads v before push changes it; what push gets is the
    // clone, so the element stays in v.
    Program {
        id: "crfix2_twophase_index",
        says: &[("v@L5:dot", Anything), ("v@L5:call", Anything)],
        lines: &[Usable("v", 4, 5), Usable("v", 5, 7), Notch("v", 7)],
        ..PROGRAM
    },
    // `v.len()` is read first, then insert changes v. Between L5 and the call
    // v can be read, but not changed.
    Program {
        id: "crfix2_twophase_multirow",
        says: &[("v@L8:dot", Anything), ("v@L6:call", Anything)],
        denies: &[("v@L5:dot", NoUse("v")), ("v@L6:call", Borrows("v", Mutable))],
        lines: &[Usable("v", 4, 5), Usable("v", 8, 10), Notch("v", 10)],
        ..PROGRAM
    },
    // `v.push(v.len())`: len reads v before push changes it, and through r the
    // same with *r. push(1) reads nothing first.
    Program {
        id: "crfix2_twophase_push_len",
        says: &[
            ("v@L12:dot", Anything),
            ("v@L12:call", Anything),
            ("r@L14:dot", Anything),
            ("v@L14:dot", Ends("v", Either)),
            ("u@L17:dot", Anything),
        ],
        lines: &[Usable("v", 11, 13), Unusable("v", 13, 14), Usable("v", 14, 19), Usable("u", 16, 19), Notch("v", 19), Notch("u", 19)],
        ..PROGRAM
    },
    // _0 and _1 are variables like any others. _1 borrows _0 until len on L7,
    // and `_1.len()` reads the String through _1, it doesn't borrow _1.
    Program {
        id: "crfix2_underscore_names",
        says: &[("_0>_1@L6:arrow", Anything), ("_0@L7:dot", Ends("_0", Either)), ("_1@L7:dot", Anything)],
        denies: &[("_0@L6:dot", Ends("_0", Either))],
        lines: &[ReadOnly("_0", 6, 7), Usable("_0", 7, 8), Usable("_1", 6, 7), Notch("_0", 8), NoNotch("_1", 8)],
        ..PROGRAM
    },
    // s.value is compared only when y.len() < 10, and moves to v only when
    // both tests hold. s.from moves nowhere (`let _ =` doesn't take it), so it
    // is dropped for certain at the end.
    Program {
        id: "crfix3_cond_and_legs",
        says: &[("z@L7:dot", Ends("z", Either)), ("v@L7:dot", Scope("v"))],
        denies: &[("s.value@L9:dot", Drops("s.value")), ("s.from@L8:dot", Moves("s.from", "")), ("s.from@L7:dot", Borrows("s.from", Either))],
        lines: &[ReadOnly("z", 5, 7), Usable("z", 7, 9), Usable("s.from", 6, 9), Unusable("s.value", 7, 9), Notch("s.from", 9), NoNotch("s.value", 9), Notch("z", 9)],
        ..PROGRAM
    },
    // The String moves to s in the first arm only when its guard holds;
    // otherwise the second arm gets it. With None nothing moves, and nothing
    // is left to drop either.
    Program {
        id: "crfix3_guard_arm_label",
        says: &[("s>r@L6:arrow", Anything), ("s>+@L7:arrow", Anything), ("r@L11:dot", Drops("r"))],
        denies: &[("o@L11:dot", Drops("o"))],
        lines: &[Usable("o", 4, 5), Unusable("o", 9, 11), Usable("r", 9, 11), NoNotch("o", 11), Notch("r", 11)],
        ..PROGRAM
    },
    // The pattern copies the number and moves the Box out of list. Where it
    // doesn't match, list is Nil and has nothing to drop. There is no `else`.
    Program {
        id: "crfix3_if_let_no_else_label",
        says: &[("x@L8:dot", Anything), ("rest@L8:dot", Anything), ("rest@L10:dot", Drops("rest"))],
        denies: &[("list@L12:dot", Drops("list")), ("rest@L11:dot", Drops("rest"))],
        lines: &[Usable("list", 7, 8), Unusable("list", 11, 12), Unusable("rest", 10, 11), NoNotch("list", 12), NoNotch("rest", 11)],
        ..PROGRAM
    },
    // The `break` leaves the block with s untouched; otherwise s moves to t,
    // which is dropped at the block's end. So s can't be used after the block,
    // and is dropped at the end only when it wasn't moved.
    Program {
        id: "crfix3_if_no_else_label",
        says: &[("s>t@L10:arrow", Anything), ("t@L12:dot", Drops("t")), ("s@L8:dot", Borrows("s", Either))],
        denies: &[("s@L14:dot", Drops("s"))],
        lines: &[Usable("s", 5, 6), Unusable("s", 12, 14), Usable("t", 10, 11), Notch("t", 12), NoNotch("s", 14)],
        ..PROGRAM
    },
    // `&v` and `[0]` on the next line are one expression: first points to an
    // element, and v is borrowed until first's last use on L8.
    Program {
        id: "crfix3_index_borrow_two_lines",
        says: &[("v>first@L7:arrow", Anything), ("v@L8:dot", Ends("v", Either))],
        denies: &[("v@L7:dot", Ends("v", Either)), ("v@L6:dot", Ends("v", Either))],
        absent_marks: &["v>first@L6:arrow"],
        lines: &[Usable("v", 5, 6), ReadOnly("v", 7, 8), Usable("v", 8, 9), Usable("first", 7, 8), Notch("v", 9), NoNotch("first", 9)],
        ..PROGRAM
    },
    // `continue 'rows` and `break 'rows` leave both loops' bodies: j, row and i
    // end there, and row's String is dropped. Where the inner loop runs to its
    // end, row moves into out instead.
    Program {
        id: "crfix3_labeled_continue_break",
        says: &[("row@L12:dot", Anything)],
        denies: &[("row@L13:dot", Drops("row")), ("i@L9:dot", Drops("i")), ("row@L11:dot", Drops("row"))],
        lines: &[NoNotch("row", 13), NoNotch("i", 13), Unusable("row", 12, 13), Usable("row", 7, 8), Usable("out", 5, 6), Notch("out", 15)],
        ..PROGRAM
    },
    // The pattern `Some(s)` over three lines moves the String to s, which is
    // dropped at the end of its arm. With None nothing moves.
    Program {
        id: "crfix3_multiline_pattern_label",
        says: &[("o>s@L7:arrow", Anything), ("s@L8:dot", Drops("s"))],
        denies: &[("o@L11:dot", Drops("o"))],
        lines: &[Usable("o", 4, 5), Unusable("o", 7, 8), Unusable("o", 10, 11), Notch("s", 8), NoNotch("o", 11)],
        ..PROGRAM
    },
    // Rc::clone makes a second Rc of the same String; dropping s drops that Rc
    // only, and outer's stays usable. The s of c is a plain String.
    Program {
        id: "crfix3_rc_drop_note_clone_sibling",
        says: &[("s@L8:dot", Drops("s")), ("s@L10:dot", Drops("s")), ("o@L11:dot", Drops("o"))],
        denies: &[("outer@L9:dot", Drops("outer"))],
        lines: &[Notch("s", 7), Notch("s", 8), Notch("s", 10), Notch("o", 11), NoNotch("outer", 9), Usable("outer", 6, 7)],
        ..PROGRAM
    },
    // Each branch makes an Rc of its own, and drops it at the branch's end.
    Program {
        id: "crfix3_rc_drop_note_sibling",
        lines: &[Notch("s", 6), Notch("s", 7), NoNotch("cond", 8)],
        ..PROGRAM
    },
    // `return S { a: s }` moves s into the returned struct, once. Where the
    // `if` doesn't run, s is dropped at the end of f.
    Program {
        id: "crfix3_return_struct_field_move",
        says: &[("s>caller@L7:arrow", Anything), ("s@L7:dot", Anything), ("s@L10:dot", Drops("s"))],
        denies: &[("s@L7:dot", Drops("s"))],
        lines: &[Usable("s", 5, 6), Usable("s", 8, 9), NoNotch("s", 7), Notch("s", 10), Arrow("s", "caller", 7)],
        ..PROGRAM
    },
    // g is a guard: its drop ends the borrow of c, and c keeps its String. Each
    // arm drops its own g once, the loop's body one g in each pass.
    Program {
        id: "crfix3_scope_end_refcell_arms",
        says: &[("g@L13:dot", Drops("g")), ("c@L10:dot", Ends("c", Either)), ("c@L13:dot", Ends("c", Either))],
        denies: &[("c@L9:dot", Ends("c", Either))],
        lines: &[ReadOnly("c", 8, 9), ReadOnly("c", 11, 12), Usable("c", 13, 15), Notch("g", 10), Notch("g", 13), Notch("g", 14), Notch("c", 15)],
        ..PROGRAM
    },
    // The block's g is dropped once, the loop's g at the end of each pass.
    Program {
        id: "crfix3_scope_end_same_name_loop",
        says: &[("g@L9:dot", Drops("g")), ("g@L13:dot", Drops("g"))],
        lines: &[Usable("g", 7, 9), Usable("g", 11, 13), Notch("g", 9), Notch("g", 13)],
        ..PROGRAM
    },
    // What the call makes goes into the Err or Some that is returned; it isn't
    // the return value itself. `Some(make());` keeps nothing: the String is
    // dropped on its own line.
    Program {
        id: "ctor_call_result_783",
        says: &[("make>caller@L17:arrow", Anything), ("(temporary)@L25:dot", Drops("(temporary)")), ("_w@L33:dot", Drops("_w"))],
        absent_marks: &["Some>", "Err>", "Ok>"],
        lines: &[Notch("(temporary)", 25), Notch("_w", 33), Notch("_b", 33), NoNotch("x", 10)],
        ..PROGRAM
    },
    // _x, _y and _p hold a Some or an Ok with the number that the call gave,
    // not the number itself. `h()` only borrows the closure.
    Program {
        id: "ctor_call_value_1183",
        says: &[("one>_x@L5:arrow", Anything), ("closure h>_y@L7:arrow", Anything), ("h@L7:dot", Anything)],
        denies: &[("h@L7:dot", Moves("h", ""))],
        absent_marks: &["Some>", "Ok>"],
        lines: &[Usable("h", 6, 10), Usable("_x", 5, 10), NoNotch("_x", 10), NoNotch("_y", 10), NoNotch("_p", 10)],
        ..PROGRAM
    },
    // The Option (or tuple, or struct) gets a reference to a or to b, in one
    // branch each. Both stay borrowed until its last use, for rustc doesn't
    // know which branch ran. x in L46 is the only holder left of the `&mut`.
    Program {
        id: "ctor_cond_assign_holder_1470",
        says: &[("a@L17:dot", Anything), ("b@L17:dot", Anything), ("a@L45:dot", Anything), ("a@L71:dot", Anything), ("x@L47:dot", Anything)],
        denies: &[("a@L69:dot", Ends("a", Either)), ("a@L17:dot", Moves("a", ""))],
        lines: &[ReadOnly("a", 16, 17), ReadOnly("b", 16, 17), Usable("a", 17, 18), ReadOnly("b", 26, 27), Unusable("a", 45, 47), Unusable("b", 45, 47), Usable("a", 48, 50), ReadOnly("d", 57, 58), Usable("a", 60, 61), ReadOnly("a", 80, 81), ReadOnly("a", 88, 89), ReadOnly("b", 98, 99), ReadOnly("b", 106, 107), ReadOnly("a", 116, 117), Usable("a", 117, 118)],
        ..PROGRAM
    },
    // k, km and kr each hold a reference to one of two Strings, and both stay
    // borrowed until the last use. Of r1 and r2 each is read in one branch; the
    // borrows of s and u go on in kr.
    Program {
        id: "ctor_cond_holder_1457",
        says: &[("s@L10:dot", Anything), ("m1@L17:dot", Anything), ("m2@L21:dot", Anything), ("s@L28:dot", Anything)],
        denies: &[("s@L10:dot", Moves("s", "")), ("km@L22:dot", Drops("km"))],
        lines: &[ReadOnly("s", 9, 10), ReadOnly("u", 9, 10), Usable("s", 10, 16), Unusable("m1", 19, 21), Unusable("m2", 19, 21), Usable("m1", 22, 29), ReadOnly("s", 25, 28), ReadOnly("u", 26, 28)],
        ..PROGRAM
    },
    // The Option holds the reference from the branch's own r, and has no value
    // before the `if` or `match` is done. Both Strings stay borrowed until the
    // Option's last use; the `&mut` in yu too.
    Program {
        id: "ctor_cond_ref_value_1472",
        says: &[
            ("s1>r@L15:arrow", Anything),
            ("s1@L21:dot", Anything),
            ("s2@L30:dot", Anything),
            ("ym@L46:dot", Anything),
            ("s1@L55:dot", Anything),
            ("s1@L94:dot", Anything),
        ],
        denies: &[
            ("s1@L17:dot", Ends("s1", Either)),
            ("s2@L20:dot", Ends("s2", Either)),
            ("s1@L57:dot", Ends("s1", Either)),
            ("s1@L90:dot", Ends("s1", Either)),
            ("r@L17:dot", Drops("r")),
        ],
        lines: &[ReadOnly("s1", 20, 21), ReadOnly("s2", 20, 21), Usable("s1", 21, 22), Unusable("s1", 60, 61), Unusable("s2", 60, 61), Usable("s1", 61, 63), ReadOnly("s1", 77, 78), ReadOnly("s2", 93, 94), Unusable("ym", 39, 40)],
        ..PROGRAM
    },
    // `let W(y) = W(g)` moves g's String to y. What the pattern leaves out (b
    // and d) is dropped with the rest of the value at the end of its line.
    // wrap takes m, and v gets the String out of what it returns.
    Program {
        id: "ctor_let_950",
        says: &[
            ("g@L16:dot", Anything),
            ("y@L16:dot", Anything),
            ("b@L21:dot", Anything),
            ("(temporary)@L21:dot", Drops("(temporary)")),
            ("m>wrap@L48:arrow", Anything),
            ("v@L48:dot", Anything),
            ("p@L22:dot", Drops("p")),
        ],
        denies: &[("b@L23:dot", Drops("b"))],
        absent_marks: &["W>", "W2>", "g>W@", "a>W2@"],
        lines: &[Unusable("g", 16, 18), Unusable("a", 21, 23), Unusable("b", 21, 23), Unusable("d", 26, 28), Unusable("m", 48, 50), Usable("y", 16, 17), Unusable("y", 17, 18), Notch("(temporary)", 21), Notch("(temporary)", 26), NoNotch("g", 18), NoNotch("b", 23)],
        ..PROGRAM
    },
    // b, c and d each hold a reference to s, w's moves on into c, and p's comes
    // from pick. s stays borrowed until d's last use on L43. m, m2 and w move
    // into an Option and can't be used again.
    Program {
        id: "ctor_literals_768",
        says: &[
            ("s@L29:dot", Anything),
            ("w@L31:dot", Anything),
            ("m@L35:dot", Anything),
            ("m2@L37:dot", Anything),
            ("s@L43:dot", Ends("s", Either)),
            ("c@L41:dot", Anything),
            ("wrapped@L44:dot", Drops("wrapped")),
        ],
        denies: &[("a@L14:dot", Ends("a", Either)), ("m@L44:dot", Drops("m"))],
        absent_marks: &["Some>", "Ok>", "Err>", "None>", "m>Some@"],
        lines: &[ReadOnly("s", 29, 43), Usable("s", 43, 44), Unusable("w", 31, 44), Unusable("m", 35, 44), Unusable("m2", 37, 44), Unusable("c", 41, 44), Usable("b", 29, 41), Notch("s", 44), Notch("moved", 44), Notch("wrapped", 44), NoNotch("m", 44), NoNotch("o", 44)],
        ..PROGRAM
    },
    // A variant or tuple struct written with its values is a value, not a
    // call. `a + &b` moves a and borrows b. The second value of o drops the
    // String of the first. pt is Copy.
    Program {
        id: "ctor_not_actor_873",
        note: "`0` is the field's name in Wrapper(..), it reads like a number",
        says: &[
            ("a@L21:dot", Anything),
            ("b@L21:dot", Borrows("b", Either)),
            ("o@L23:dot", Drops("o")),
            ("s@L26:dot", Anything),
            ("pt.0>px@L31:arrow", Anything),
            ("t.0@L33:dot", Anything),
        ],
        denies: &[("y@L18:dot", Drops("y")), ("pt.0>px@L31:arrow", Moves("pt.0", "")), ("n@L33:dot", Drops("n")), ("s@L33:dot", Drops("s"))],
        absent_marks: &["Fruit::Banana>", "Pair::Two>", "Some>", "None>", "Marker>", "Wrapper>"],
        lines: &[Unusable("a", 21, 33), Usable("b", 20, 33), Unusable("s", 26, 33), Usable("pt", 30, 33), Notch("o", 23), Notch("o", 33), Notch("t.0", 33), NoNotch("n", 33), NoNotch("pt.0", 33), NoNotch("p", 33)],
        // Right: "t now owns a Wrapper. Its field t.0 owns the String that format! made."
        ..PROGRAM
    },
    // Every number is copied: z into the Apples, and out of them, the Options
    // and the Pair again. The matched values stay whole, and nothing is
    // dropped.
    Program {
        id: "ctor_payload_copy_866",
        note: "\"matching Some then Apple\" joins the let-else of L29 to the match of L31; only `f is an Apple` matters",
        says: &[
            ("z@L20:dot", Anything),
            ("x@L26:dot", Anything),
            ("w@L29:dot", Anything),
            ("n@L32:dot", Anything),
            ("a@L37:dot", Anything),
            ("b@L37:dot", Anything),
            ("k@L39:dot", Anything),
        ],
        denies: &[("z@L20:dot", Moves("z", "")), ("w>read@L30:arrow", Moves("w", ""))],
        absent_marks: &["Some>", "Fruit::Banana>", "Pair::Two>"],
        lines: &[Usable("z", 19, 42), Usable("f", 20, 42), Usable("y", 22, 42), Usable("opt", 25, 42), NoNotch("f", 42), NoNotch("y", 42), NoNotch("opt", 42)],
        // Right: "When f is an Apple, n now holds a copy of the number in it."
        ..PROGRAM
    },
    // `q = Some(r)` copies the reference: z stays borrowed until q's last use.
    // `t = Some(&b)` replaces the reference to a, so a can be changed on L16
    // while b is borrowed until L17.
    Program {
        id: "ctor_ref_assign_875",
        says: &[("z@L8:dot", Ends("z", Either)), ("a@L16:dot", Anything), ("b@L15:dot", Anything)],
        denies: &[("z@L7:dot", Ends("z", Either)), ("b@L16:dot", Ends("b", Either)), ("t@L15:dot", Drops("t"))],
        lines: &[ReadOnly("z", 5, 8), Usable("z", 8, 18), ReadOnly("a", 13, 14), Solid("a", 14, 18), ReadOnly("b", 15, 17), Usable("b", 17, 18), Notch("a", 18), Notch("z", 18), NoNotch("t", 18)],
        ..PROGRAM
    },
    // The reference to an element is done, but the loop still goes over grid:
    // the borrow ends where the loops end, not at the element's last use.
    Program {
        id: "break_loop_keeps_loan",
        absent_marks: &["value>grid", "line>grid", "value>line"],
        ..PROGRAM
    },
    // v[1] is copied into the call, and v[0] into the pair: the arrow stands
    // for the copy, not for the loan the indexing takes.
    Program {
        id: "element_copied_on",
        note: "the arrow still tells the loan of the indexing",
        owed: &[("v@L26:arrow", Copies("v", "show")), ("v>pair.0@L28:arrow", Copies("v", "pair.0"))],
        lines: &[Usable("v", 25, 32)],
        ..PROGRAM
    },
    // What a field behind a reference holds can be read until the reference
    // points to something else, also where the new target isn't used yet.
    Program {
        id: "field_until_new_target",
        lines: &[Usable("longest.title", 7, 13), Usable("best.title", 21, 26)],
        absent_marks: &["longest.title@L9:dot", "best.title@L23:dot"],
        ..PROGRAM
    },
    // The &mut is given to the caller anew after the scopes end: seat's line
    // ends on the row of the brace all the same.
    Program {
        id: "scope_end_given_anew",
        lines: &[Usable("seat", 7, 9)],
        absent_marks: &["seat@L8-8"],
        ..PROGRAM
    },
    // The closure gives its String to ok_or_else; the `?` leaves the function.
    // Each has an arrow, and the one of the `?` is the function's.
    Program {
        id: "try_beside_closure",
        says: &[("String::from>caller@L2:arrow", Anything), ("return>caller@L2:arrow", Anything), ("return>caller@L3:arrow:return#2", Anything)],
        must_contain: &[("return>caller@L2:arrow", "The caller gets a Result")],
        ..PROGRAM
    },
    // Both loops have a variable `row`, and share its column. On the way of
    // the `continue` the first one isn't used again: its line ends, and
    // doesn't wait for the second one's value.
    Program {
        id: "continue_outer",
        lines: &[Usable("row", 12, 14)],
        absent_marks: &["row@L6", "row@L11"],
        ..PROGRAM
    },
];
