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
        must_not_contain: &[("o@L16:dot", "Its resource is dropped"), ("n@L27:dot", "dropped"), ("x@L27:dot", "dropped"), ("xs@L20:dot", "xs moves")],
        absent_marks: &["xs@L26:dot"],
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
        must_not_contain: &[("s1@L17:dot", "ends"), ("s2@L29:dot", "ends"), ("x@L18:dot", "new reference"), ("s1@L18:dot", "moved"), ("y1@L10:dot", "borrows s2"), ("r@L27:dot", "s2 moves")],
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
    // The same with the variants written out as `List::Cons`: `list` owns the
    // Cons, moves to _l, and only _l has something to drop.
    Program {
        id: "cons_list_qualified_nested",
        must_contain: &[("list@L8:dot", "moves to _l")],
        must_not_contain: &[("list@L9:dot", "Its resource is dropped")],
        absent_marks: &["List::Cons>list@", "list>List::Cons@"],
        lines: &[Usable("list", 7, 8), Unusable("list", 8, 9), Notch("_l", 9), NoNotch("list", 9)],
        ..PROGRAM
    },
    // The pattern moves the Box out of list, and `list = *rest` moves the List
    // out of the Box: only the empty Box is left to free at the end of a pass.
    // The loop ends on Nil, which has nothing to drop.
    Program {
        id: "cons_list_while_let_2018",
        must_contain: &[("x@L6:dot", "cop"), ("rest@L6:dot", "move"), ("rest>list@L8:arrow", "move")],
        must_not_contain: &[("rest@L9:dot", "Its resource is dropped"), ("list@L10:dot", "Its resource is dropped"), ("list@L8:dot", "copied")],
        lines: &[Usable("list", 5, 6), Unusable("list", 6, 8), Usable("rest", 6, 8), NoNotch("list", 10), Usable("x", 6, 9)],
        ..PROGRAM
    },
    // `cur = next` gives cur a reference to the List in next's Box; no List
    // moves. l stays borrowed only for the calls. s is changed by `+=`.
    Program {
        id: "cons_walks_2026",
        must_contain: &[("list>cur@L9:arrow", "list"), ("list>cur@L18:arrow", "list"), ("next>cur@L12:arrow", "cur"), ("l@L30:dot", "mutabl"), ("l@L31:dot", "immutabl"), ("s>caller@L25:arrow", "s")],
        must_not_contain: &[("list>cur@L9:arrow", "Copy"), ("list>cur@L18:arrow", "Move"), ("cur@L22:dot", "dropped"), ("next@L13:dot", "dropped"), ("list@L14:dot", "dropped"), ("cur@L12:dot", "List moves")],
        lines: &[Unusable("list", 9, 14), Usable("cur", 9, 10), Usable("cur", 18, 20), Usable("l", 29, 32), Notch("l", 32), NoNotch("list", 14)],
        ..PROGRAM
    },
    // `let x = N` gives x a copy of the constant's value. A constant is no
    // variable: it has no column, and nothing moves out of it.
    Program {
        id: "const_basic",
        must_contain: &[("x@L9:dot", "x"), ("x>y@L10:arrow", "x")],
        must_not_contain: &[("x@L9:dot", "moves"), ("x@L10:dot", "moves"), ("x>y@L10:arrow", "Move")],
        absent_marks: &["N@", "N>x@"],
        lines: &[Usable("x", 9, 11), NoNotch("x", 12), NoNotch("y", 12)],
        ..PROGRAM
    },
    // The range isn't empty and the body ends in a `break`: s moves into drop
    // in the only pass. rustc doesn't count passes, so s can't be used after
    // the loop.
    Program {
        id: "const_range_loop_enters",
        must_contain: &[("s>drop@L6:arrow", "s"), ("s@L6:dot", "drop")],
        must_not_contain: &[("s@L6:dot", "on the next pass"), ("s@L9:dot", "Its resource is dropped")],
        lines: &[Usable("s", 4, 5), Unusable("s", 8, 9), NoNotch("s", 9)],
        ..PROGRAM
    },
    // The first loop makes and drops a t in each pass. The second runs its
    // body once, because of the `break`, and moves s.
    Program {
        id: "const_range_loop_enters_second",
        must_contain: &[("t@L8:dot", "dropped"), ("s@L10:dot", "drop")],
        must_not_contain: &[("s@L13:dot", "Its resource is dropped"), ("i@L8:dot", "dropped")],
        lines: &[Usable("s", 4, 9), Unusable("s", 12, 13), Usable("t", 6, 8), Notch("t", 8), NoNotch("s", 13), NoNotch("i", 8)],
        ..PROGRAM
    },
    // Each use of a constant makes a new value: a constant has no column. The
    // static is there for the whole program and is never dropped; g copies the
    // reference in it. v owns an empty Vec of its own.
    Program {
        id: "const_static_read",
        must_contain: &[("n@L13:dot", "n"), ("g@L17:dot", "g"), ("v@L18:dot", "Vec")],
        must_not_contain: &[("k@L16:dot", "moves"), ("v@L18:dot", "copy of EMPTY"), ("g@L17:dot", "constant")],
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
        must_contain: &[("one@L7:dot", "one now"), ("onerous@L9:dot", "onerous now"), ("n@L19:dot", "n")],
        must_not_contain: &[("one@L7:dot", "an One"), ("unit@L8:dot", "an Unit"), ("onerous@L9:dot", "a Onerous"), ("ok@L10:dot", "a Ok"), ("direct@L18:dot", "an One"), ("n@L19:dot", "moves"), ("one@L12:dot", "moves")],
        lines: &[Usable("one", 7, 13), Usable("onerous", 9, 13), Usable("n", 17, 21), Usable("direct", 18, 21), NoNotch("one", 13)],
        ..PROGRAM
    },
    // x, y and n are copied into the values that are built; s, t2 and v move
    // into them and can't be used again. `Holder { r: &k, n }` borrows k until
    // h.r's last use on L27.
    Program {
        id: "constructor_provenance_st2",
        must_contain: &[("s@L16:dot", "s"), ("t2@L19:dot", "t2"), ("k@L21:dot", "k"), ("v@L24:dot", "v"), ("n>big.2@L25:arrow", "n")],
        must_not_contain: &[("n@L19:dot", "moves"), ("x@L14:dot", "moves"), ("k@L21:dot", "moves"), ("k@L21:dot", "cop"), ("n@L26:dot", "moves"), ("n>big.2@L25:arrow", "Move"), ("r@L32:dot", "tuple"), ("vv@L45:dot", "returned by vec!")],
        lines: &[Unusable("s", 16, 29), Unusable("t2", 19, 29), Unusable("v", 24, 29), ReadOnly("k", 21, 27), Usable("x", 12, 29), Usable("n", 17, 29), Usable("k", 27, 29), Unusable("o", 28, 29), Notch("k", 29), NoNotch("s", 29)],
        ..PROGRAM
    },
    // `?` on a ControlFlow returns early on Break, and gives back the value in
    // Continue. ControlFlow<()> is Copy, so o stays usable; the one with a
    // String moves. The local s is dropped on either way out.
    Program {
        id: "control_flow_try_1607",
        must_contain: &[("s@L5:dot", "dropped"), ("s@L7:dot", "dropped"), ("input@L10:dot", "input"), ("value@L11:dot", "drop")],
        must_not_contain: &[("o@L5:dot", "Err"), ("o@L5:dot", "None"), ("input@L10:dot", "Err"), ("input@L10:dot", "None"), ("o@L5:dot", "moves"), ("input@L13:dot", "Its resource is dropped")],
        lines: &[Usable("o", 3, 6), Unusable("input", 10, 13), Usable("value", 10, 11), Unusable("value", 11, 13), Notch("s", 5), Notch("s", 7), NoNotch("value", 13)],
        ..PROGRAM
    },
    // h, c2 and g2 hold copies of a reference and move into drop, which ends
    // only their part: the lender stays borrowed as long as r, c or g may be
    // used in a later pass, or later on. Nothing of the String is dropped.
    Program {
        id: "copied_ref_field_end_1568",
        must_contain: &[("h@L20:dot", "drop"), ("c2@L31:dot", "drop"), ("g2@L56:dot", "drop"), ("c.r>c2.r@L30:arrow", "c.r"), ("s1@L33:dot", "s1"), ("p@L39:dot", "p")],
        must_not_contain: &[("s@L20:dot", "ends"), ("s@L19:dot", "ends"), ("e@L56:dot", "ends"), ("s1@L31:dot", "ends"), ("k@L41:dot", "dropped"), ("c2.r@L31:dot", "ends"), ("k.r@L39:dot", "a mutable reference")],
        absent_marks: &["k.r@L42:"],
        lines: &[ReadOnly("s", 16, 17), Unusable("h", 20, 21), Unusable("c2", 31, 32), Unusable("g2", 56, 57), ReadOnly("s1", 28, 29), ReadOnly("e", 50, 52), Notch("s", 24), Notch("s1", 35), Notch("e", 60), NoNotch("h", 21), NoNotch("c2", 32), Usable("h.r", 19, 20), Unusable("h.r", 20, 21), Unusable("c2.r", 31, 32), Unusable("g2.r", 56, 57)],
        ..PROGRAM
    },
    // y is a u32: returning it copies it to the caller, and no String or other
    // resource moves.
    Program {
        id: "copy2Caller",
        must_contain: &[("x@L2:dot", "x"), ("y>caller@L8:arrow", "cop")],
        must_not_contain: &[("y@L8:dot", "move"), ("y>caller@L8:arrow", "move"), ("y@L8:dot", "resource")],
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
        must_contain: &[("v@L19:dot", "pop"), ("m@L24:dot", "checked_mul"), ("words@L29:dot", "ends"), ("s@L33:dot", "String")],
        must_not_contain: &[("t@L19:dot", "t receives the value returned by pop"), ("m@L24:dot", "m receives the value returned by checked_mul"), ("n@L33:dot", "copied from s"), ("words@L28:dot", "ends"), ("s@L33:dot", "copied")],
        lines: &[Usable("v", 18, 19), Usable("v", 22, 36), ReadOnly("words", 28, 29), Usable("words", 30, 36), Usable("s", 33, 36), Notch("s", 36), Notch("v", 36), NoNotch("n", 36)],
        // Right: "When checked_mul returns Some, m now holds a copy of the number in it."
        known_wrong: &[("m@L24:dot", "When matching None then Some, ")],
        ..PROGRAM
    },
    // Each of these lines gives a place of a Copy type a new value; the old
    // one needs no drop. z and m are copied and stay usable.
    Program {
        id: "copy_field_assign",
        must_contain: &[("p.x@L11:dot", "p.x"), ("p.y@L13:dot", "p.y"), ("m>n@L17:arrow", "m")],
        must_not_contain: &[("p.x@L11:dot", "drop"), ("p.y@L13:dot", "moves"), ("n@L17:dot", "move"), ("m@L17:dot", "moves"), ("m>n@L17:arrow", "Move"), ("b@L18:dot", "own"), ("b@L19:dot", "drop")],
        lines: &[Usable("z", 12, 22), Usable("m", 16, 22), Usable("n", 14, 22), Usable("p.x", 11, 22), NoNotch("n", 17), NoNotch("b", 22), NoNotch("p.x", 22)],
        ..PROGRAM
    },
    // A local ends where the function is left: at the `return`, `break` or
    // `continue` of its own way. Only s is dropped there; a number has nothing
    // to drop. process::exit never returns, so q's scope doesn't end.
    Program {
        id: "copy_local_exit_scope_1348",
        must_contain: &[("n@L9:dot", "n goes out of scope"), ("s@L9:dot", "dropped"), ("n@L17:dot", "n goes out of scope"), ("k@L28:dot", "k goes out of scope"), ("x>n@L35:arrow", "cop")],
        must_not_contain: &[("x@L42:dot", "dropped"), ("n@L9:dot", "dropped"), ("v@L43:dot", "Its resource is dropped"), ("q@L57:dot", "out of scope")],
        absent_marks: &["n@L10:dot", "n@L18:dot", "k@L29:dot", "q@L59:dot", "q@L57:dot"],
        lines: &[Notch("s", 9), Notch("s", 17), NoNotch("n", 9), Unusable("v", 33, 43), NoNotch("v", 43), ReadOnly("k", 26, 27), NoNotch("x", 42)],
        ..PROGRAM
    },
    // `read(n)` gets a copy, so n goes on; `n += 1` changes n itself.
    Program {
        id: "copy_owner_tooltip",
        must_contain: &[("n>read@L12:arrow", "cop"), ("n@L13:dot", "n")],
        must_not_contain: &[("n@L12:dot", "move"), ("n@L13:dot", "own"), ("n>read@L12:arrow", "move"), ("n@L15:dot", "dropped")],
        lines: &[Usable("n", 10, 15), NoNotch("n", 15)],
        ..PROGRAM
    },
    // c and a hold their own copies of the caller's values. s owns the String
    // the caller moved in, and drops it at the end of take.
    Program {
        id: "copy_param_wording",
        must_contain: &[("c@L3:dot", "caller"), ("s@L6:dot", "caller"), ("a>unwrap_or@L4:arrow", "cop"), ("s@L8:dot", "dropped")],
        must_not_contain: &[("c@L3:dot", "move"), ("a@L4:dot", "moves"), ("s@L6:dot", "copy"), ("c@L3:dot", "own"), ("a@L5:dot", "dropped")],
        lines: &[Usable("c", 3, 4), Usable("a", 3, 4), Usable("s", 6, 7), Notch("s", 8), NoNotch("a", 5)],
        ..PROGRAM
    },
    // e, f, g, h, x and sl point to a part. The Vec or String is borrowed as a
    // whole through an index, but of the struct p only the field is. Every
    // borrow ends at the reference's last use.
    Program {
        id: "copy_part_borrow_value_1233",
        must_contain: &[("v@L8:dot", "mutabl"), ("v@L9:dot", "ends"), ("v@L11:dot", "ends"), ("p.age@L14:dot", "p.age"), ("p.name@L16:dot", "ends"), ("w@L19:dot", "ends"), ("s@L22:dot", "ends")],
        must_not_contain: &[("e@L8:dot", "String"), ("v@L8:dot", "moves"), ("p.name@L13:dot", "borrow"), ("p.age@L15:dot", "borrow"), ("e@L9:dot", "dropped")],
        lines: &[Unusable("v", 8, 9), ReadOnly("v", 10, 11), Unusable("p.age", 13, 14), ReadOnly("p.name", 15, 16), Usable("p.age", 15, 23), ReadOnly("w", 18, 19), ReadOnly("s", 21, 22), Notch("v", 23), Notch("w", 23), NoNotch("p.age", 23)],
        ..PROGRAM
    },
    // Numbers and bools are copied, into a call and back out of it.
    Program {
        id: "copy_return_param",
        must_contain: &[("x>caller@L3:arrow", "cop"), ("big>caller@L8:arrow", "cop"), ("a>add_one@L13:arrow", "a"), ("b>is_big@L14:arrow", "b")],
        must_not_contain: &[("x@L3:dot", "move"), ("big@L8:dot", "move"), ("a@L13:dot", "moves"), ("a>add_one@L13:arrow", "Move"), ("b>is_big@L14:arrow", "Move"), ("x@L3:dot", "resource"), ("b@L13:dot", "moves")],
        lines: &[Usable("a", 12, 16), Usable("b", 13, 16), Usable("x", 1, 3), NoNotch("x", 4), NoNotch("a", 16)],
        ..PROGRAM
    },
    // A number just goes out of scope. The String in d.data and in take's pair
    // is dropped; c and main's pair were moved as a whole, so nothing of them
    // is left to drop.
    Program {
        id: "copy_scope_end_uniform",
        must_contain: &[("c@L15:dot", "moves to d"), ("pair@L17:dot", "take"), ("x@L19:dot", "x goes out of scope"), ("d.n@L19:dot", "d.n goes out of scope")],
        must_not_contain: &[("x@L19:dot", "dropped"), ("d.n@L19:dot", "dropped"), ("d.data@L15:dot", "cop"), ("c@L19:dot", "Its resource is dropped")],
        lines: &[Unusable("c", 15, 19), Unusable("pair", 17, 19), Usable("d.data", 15, 19), Notch("d.data", 19), Notch("pair.0", 10), NoNotch("x", 19), NoNotch("d.n", 19)],
        ..PROGRAM
    },
    // `let n = m` copies the number. r and r2 hold the same shared borrow of
    // m: both can be read, and it ends at the println!, their last use. w
    // changes k; the closure f borrows k until its call. P is Copy, so p stays
    // usable after `let q = p`.
    Program {
        id: "copy_value_wording",
        must_contain: &[("m>n@L10:arrow", "m"), ("m@L13:dot", "ends"), ("k@L16:dot", "ends"), ("k@L18:dot", "ends"), ("p>q@L20:arrow", "p")],
        must_not_contain: &[("m@L10:dot", "move"), ("m>n@L10:arrow", "Move"), ("p@L20:dot", "move"), ("p>q@L20:arrow", "Move"), ("r@L12:dot", "moves"), ("m@L12:dot", "ends")],
        lines: &[ReadOnly("m", 11, 13), Usable("r", 11, 13), Usable("r2", 12, 13), Unusable("k", 15, 16), ReadOnly("k", 17, 18), Usable("k", 18, 22), Usable("p", 19, 22), NoNotch("m", 22), NoNotch("p", 22)],
        ..PROGRAM
    },
    // `..old` copies the bool only: the text is a new String, so old keeps its
    // own and both are dropped. `*slot = ..` and `xs[0] = ..` drop the old
    // String and put a new one in its place. `*alias = &mut other` changes
    // what item points to: `*item += 1` adds to other, not to values.
    Program {
        id: "copy_write_contract_1966",
        must_contain: &[("old.flag>new.flag@L8:arrow", "old.flag"), ("r@L11:dot", "r"), ("slot@L15:dot", "slot"), ("text@L15:dot", "text"), ("values@L18:dot", "ends"), ("alias@L27:dot", "*alias"), ("other@L28:dot", "other")],
        must_not_contain: &[("old.text@L8:dot", "move"), ("r@L11:dot", "drop"), ("item@L28:dot", "values"), ("alias@L27:dot", "values"), ("values@L28:dot", "new value"), ("values@L28:dot", "ends"), ("old.flag>new.flag@L8:arrow", "Move")],
        lines: &[Usable("old.text", 7, 20), Usable("old.flag", 7, 20), Notch("old.text", 20), Notch("new.text", 20), Unusable("count", 10, 12), Usable("count", 12, 20), Unusable("text", 14, 15), Usable("text", 15, 20), Unusable("values", 17, 18), Usable("values", 18, 20), Unusable("values", 25, 28), Unusable("other", 27, 28), Usable("values", 29, 32), Usable("other", 29, 32), NoNotch("other", 32)],
        ..PROGRAM
    },
    // Both loops lend v: it can be read during them and is free after each.
    // `use_x(x)` gets the reference that x holds; x itself isn't borrowed.
    // `t = &s` borrows s for one pass at a time.
    Program {
        id: "shapes/cr_n19_oneline_loop",
        must_contain: &[("v@L8:dot", "v"), ("s@L7:dot", "ends"), ("v@L9:dot", "ends")],
        must_not_contain: &[("x@L9:dot", "borrow of x"), ("v@L7:dot", "moves"), ("s@L7:dot", "moves"), ("v@L8:dot", "borrow of v ends"), ("x@L9:dot", "dropped")],
        lines: &[Usable("v", 5, 7), Usable("v", 7, 8), ReadOnly("v", 8, 9), Usable("v", 9, 10), Usable("s", 6, 10), Usable("x", 8, 9), Notch("v", 10), Notch("s", 10)],
        ..PROGRAM
    },
    // `&mut x as *mut i32` borrows x only on this line: the raw pointer holds
    // no borrow, and x can be used afterwards. The write through p changes x;
    // `&*q` reads s through the pointer.
    Program {
        id: "shapes/cr_p13_unsafe",
        must_contain: &[("x@L5:dot", "borrow"), ("p@L5:dot", "p now"), ("p@L6:dot", "p"), ("s@L8:dot", "borrow"), ("q@L8:dot", "q now")],
        must_not_contain: &[("p@L5:dot", "holds a mutable reference"), ("x@L6:dot", "borrow"), ("q@L9:dot", "borrow of q ")],
        lines: &[Usable("x", 4, 11), Usable("s", 7, 11), Usable("p", 5, 11), Notch("s", 11), NoNotch("x", 11), NoNotch("p", 11), NoNotch("q", 11)],
        ..PROGRAM
    },
    // The closure captures nothing and moves into catch_unwind. Its own
    // String is dropped when it returns; the outer one lives until the end of
    // main.
    Program {
        id: "shapes/cr_utf8_u24",
        note: "L7 has the test: it is `len() > 10` that is false on the way to L8",
        must_contain: &[("std::panic::catch_unwind>r@L9:arrow", "r"), ("téééééééééééééééééééééééé@L9:dot", "dropped"), ("séééééééééééééééééééééééé@L11:dot", "dropped")],
        must_not_contain: &[("séééééééééééééééééééééééé@L5:dot", "captur"), ("séééééééééééééééééééééééé@L9:dot", "dropped")],
        lines: &[Usable("séééééééééééééééééééééééé", 4, 11), Usable("téééééééééééééééééééééééé", 6, 8), Notch("séééééééééééééééééééééééé", 11), Notch("téééééééééééééééééééééééé", 9), Notch("r", 11)],
        // Right: "When its length isn't over 10, téé… goes out of scope. Its resource is dropped."
        known_wrong: &[("téééééééééééééééééééééééé@L9:dot", "When the comparison is false, ")],
        ..PROGRAM
    },
    // The guard only borrows the String inside o. s gets it by a move, in one
    // of the two Some arms; after a guard that fails, o is still whole. After
    // the match nothing is left in o.
    Program {
        id: "crfix2_guard_payload_len",
        must_contain: &[("s>r@L8:arrow", "s"), ("s>r@L9:arrow", "s"), ("o@L9:dot", "o"), ("r@L13:dot", "dropped")],
        must_not_contain: &[("o@L8:dot", "o is passed to len"), ("o@L7:dot", "moves"), ("s@L8:dot", "s goes out of scope. Its resource"), ("o@L13:dot", "Its resource is dropped")],
        lines: &[Usable("o", 6, 7), Unusable("o", 11, 13), Usable("r", 11, 13), NoNotch("o", 13), Notch("r", 13)],
        ..PROGRAM
    },
    // The iterator that iter returned borrows v, up to the end of `sum` on
    // L10; the call iter itself is over before. first points to v's first
    // element, so v is borrowed again until the println!.
    Program {
        id: "crfix2_iter_chain_holder",
        must_contain: &[("v@L10:dot", "ends"), ("v@L13:dot", "ends"), ("sum>total@L10:arrow", "total")],
        must_not_contain: &[("v@L7:dot", "ends"), ("v@L8:dot", "ends"), ("v@L10:dot", "iter returns"), ("v@L12:dot", "moves"), ("v@L7-10:line", "through iter")],
        lines: &[ReadOnly("v", 7, 10), Usable("v", 10, 11), ReadOnly("v", 12, 13), Usable("total", 10, 13), Usable("first", 12, 13), Notch("v", 14)],
        ..PROGRAM
    },
    // `&s` as a raw pointer borrows s on L7 only. `(&*p).len()` borrows what p
    // points to; p itself isn't borrowed.
    Program {
        id: "crfix2_rawptr_len",
        must_contain: &[("s@L7:dot", "borrow"), ("p@L7:dot", "p now"), ("p@L8:dot", "*p")],
        must_not_contain: &[("p@L8:dot", "borrow of p "), ("p@L8:dot", "borrows p"), ("s@L8:dot", "ends"), ("p@L7:dot", "holds an immutable reference")],
        lines: &[Usable("s", 6, 9), Usable("p", 7, 9), Notch("s", 9), NoNotch("p", 9)],
        ..PROGRAM
    },
    // `[&s; 3]` puts three copies of one reference into arr, and `arr[0] = &t`
    // replaces the first. rustc doesn't tell the places of an array apart, so
    // s and t both stay borrowed until arr's last use on L8.
    Program {
        id: "crfix2_repeat_array_slot",
        must_contain: &[("s@L6:dot", "s"), ("t@L7:dot", "t"), ("s@L8:dot", "ends"), ("t@L8:dot", "ends")],
        must_not_contain: &[("s@L7:dot", "ends"), ("t@L7:dot", "arr[_]"), ("arr@L7:dot", "arr[_]"), ("arr@L7:dot", "drop"), ("t@L7:dot", "moves")],
        lines: &[ReadOnly("s", 6, 8), ReadOnly("t", 7, 8), Usable("arr", 6, 8), Notch("s", 9), Notch("t", 9), NoNotch("arr", 9)],
        ..PROGRAM
    },
    // The second s, x and t are new variables that shadow the first. `s + "b"`
    // moves the first s; `(t, x)` moves the first t and copies x. The println!
    // borrows the second ones.
    Program {
        id: "crfix2_shadow_clone",
        must_contain: &[("s@L6:dot", "+"), ("s₂@L6:dot", "s"), ("s₂@L8:dot", "clone"), ("t@L8:dot", "t")],
        must_not_contain: &[("s₂@L8:dot", "moves"), ("x₂@L8:dot", "moves"), ("s@L9:dot", "borrow"), ("t@L9:dot", "borrow"), ("s@L10:dot", "Its resource is dropped")],
        lines: &[Usable("s", 5, 6), Unusable("s", 6, 10), Notch("s₂", 10), NoNotch("s", 10), NoNotch("t", 10), Notch("t₂.0", 10)],
        ..PROGRAM
    },
    // The names are swapped, not the Strings: the new b gets the old a's
    // String, and the new a the old b's. The println! borrows the new ones.
    Program {
        id: "crfix2_shadow_swap",
        must_contain: &[("b₂@L8:dot", "b"), ("a₂@L9:dot", "a"), ("b₂@L9:dot", "b"), ("a₂@L10:dot", "dropped")],
        must_not_contain: &[("a@L9:dot", "borrow"), ("b@L9:dot", "borrow"), ("a@L10:dot", "Its resource is dropped"), ("a₂@L8:dot", "moved from a.")],
        lines: &[Usable("a", 6, 8), Unusable("a", 8, 10), Unusable("b", 8, 10), Notch("a₂", 10), Notch("b₂", 10), NoNotch("a", 10), NoNotch("b", 10)],
        ..PROGRAM
    },
    // z and q are the last element, p the one before it, and _mid the slice
    // between the first and the last. All are references into the caller's
    // slice: nothing moves out of it.
    Program {
        id: "crfix2_slice_from_end",
        must_contain: &[("v>z@L6:arrow", "z"), ("v>_mid@L6:arrow", "_mid"), ("v>p@L10:arrow", "p"), ("v>q@L10:arrow", "q"), ("v@L16:dot", "borrow")],
        must_not_contain: &[("v>z@L6:arrow", "element 1 from the end"), ("v>q@L10:arrow", "element 1 from the end"), ("v>z@L6:arrow", "move"), ("v@L16:dot", "moves"), ("z@L7:dot", "dropped")],
        lines: &[Usable("v", 15, 17), Notch("v", 17), NoNotch("v", 8), NoNotch("v", 13), NoNotch("z", 8)],
        ..PROGRAM
    },
    // `match s.as_str()` compares with the literal and then needs the borrow
    // no more: s moves to t inside the arm. So s can't be used after the match,
    // and is dropped at the end only in the other case.
    Program {
        id: "crfix2_strlit_arm",
        note: "nobody wrote a call of eq: the match compares w with the literal",
        must_contain: &[("s@L15:dot", "t"), ("t@L15:dot", "dropped"), ("w@L5:dot", "caller")],
        must_not_contain: &[("s@L14:dot", "moves"), ("s@L19:dot", "Its resource is dropped"), ("w@L7:dot", "moves")],
        lines: &[Usable("s", 13, 14), Unusable("s", 17, 19), Usable("n", 17, 19), Notch("t", 15), NoNotch("s", 19), NoNotch("w", 10)],
        // Right: "... The immutable reborrow through w ends when the comparison with \"hi\" finishes."
        known_wrong: &[("w@L7:dot", "ends when eq returns.")],
        ..PROGRAM
    },
    // The comparison borrows s for itself, and the arm that runs borrows s for
    // r: one of the two `&s`, until r's last use on L5.
    Program {
        id: "crfix2_strlit_arm_ref",
        note: "nobody wrote a call of eq: the match compares with the literal",
        must_contain: &[("s>r@L4:arrow", "r"), ("s@L5:dot", "s"), ("r@L5:dot", "ends")],
        must_not_contain: &[("s@L4:dot", "moves"), ("s@L5:dot", "moved"), ("r@L6:dot", "dropped")],
        lines: &[Usable("s", 3, 4), ReadOnly("s", 4, 5), Usable("s", 5, 6), Usable("r", 4, 5), Notch("s", 6), NoNotch("r", 6)],
        // Right: "The immutable borrow of s ends when the comparison with \"a\" finishes."
        known_wrong: &[("s@L4:dot", "ends when eq returns.")],
        ..PROGRAM
    },
    // `v[0].clone()` reads v before push changes it; what push gets is the
    // clone, so the element stays in v.
    Program {
        id: "crfix2_twophase_index",
        must_contain: &[("v@L5:dot", "clone"), ("v@L5:call", "push")],
        must_not_contain: &[("v@L5:dot", "v[0] moves"), ("v@L5:dot", "v moves")],
        lines: &[Usable("v", 4, 5), Usable("v", 5, 7), Notch("v", 7)],
        ..PROGRAM
    },
    // `v.len()` is read first, then insert changes v. Between L5 and the call
    // v can be read, but not changed.
    Program {
        id: "crfix2_twophase_multirow",
        must_contain: &[("v@L8:dot", "v"), ("v@L6:call", "len")],
        must_not_contain: &[("v@L5:dot", "can't use v"), ("v@L6:call", "borrows v mutably"), ("v@L8:dot", "moves")],
        lines: &[Usable("v", 4, 5), ReadOnly("v", 5, 8), Usable("v", 8, 10), Notch("v", 10)],
        ..PROGRAM
    },
    // `v.push(v.len())`: len reads v before push changes it, and through r the
    // same with *r. push(1) reads nothing first.
    Program {
        id: "crfix2_twophase_push_len",
        must_contain: &[("v@L12:dot", "len"), ("v@L12:call", "push"), ("r@L14:dot", "len"), ("v@L14:dot", "ends"), ("u@L17:dot", "push")],
        must_not_contain: &[("v@L12:dot", "until len returns"), ("r@L14:dot", "borrow of r "), ("u@L17:dot", "reserve"), ("v@L12:dot", "v moves")],
        lines: &[Usable("v", 11, 13), Unusable("v", 13, 14), Usable("v", 14, 19), Usable("u", 16, 19), Notch("v", 19), Notch("u", 19)],
        ..PROGRAM
    },
    // _0 and _1 are variables like any others. _1 borrows _0 until len on L7,
    // and `_1.len()` reads the String through _1, it doesn't borrow _1.
    Program {
        id: "crfix2_underscore_names",
        must_contain: &[("_0>_1@L6:arrow", "_1"), ("_0@L7:dot", "ends"), ("_1@L7:dot", "_1")],
        must_not_contain: &[("_0@L6:dot", "moves"), ("_1@L7:dot", "borrow of _1 "), ("_0@L6:dot", "ends")],
        lines: &[ReadOnly("_0", 6, 7), Usable("_0", 7, 8), Usable("_1", 6, 7), Notch("_0", 8), NoNotch("_1", 8)],
        ..PROGRAM
    },
    // s.value is compared only when y.len() < 10, and moves to v only when
    // both tests hold. s.from moves nowhere (`let _ =` doesn't take it), so it
    // is dropped for certain at the end.
    Program {
        id: "crfix3_cond_and_legs",
        must_contain: &[("s.value@L7:dot", "When y.len() < 10"), ("z@L7:dot", "ends"), ("v@L7:dot", "v goes out of scope")],
        must_not_contain: &[("s.value@L9:dot", "Its resource is dropped"), ("s.from@L8:dot", "move"), ("s.from@L7:dot", "borrow")],
        lines: &[ReadOnly("z", 5, 7), Usable("z", 7, 9), Usable("s.from", 6, 9), Unusable("s.value", 7, 9), Notch("s.from", 9), NoNotch("s.value", 9), Notch("z", 9)],
        ..PROGRAM
    },
    // The String moves to s in the first arm only when its guard holds;
    // otherwise the second arm gets it. With None nothing moves, and nothing
    // is left to drop either.
    Program {
        id: "crfix3_guard_arm_label",
        must_contain: &[("s>r@L6:arrow", "s"), ("s>+@L7:arrow", "s"), ("r@L11:dot", "dropped")],
        must_not_contain: &[("o@L5:dot", "moves"), ("o@L11:dot", "Its resource is dropped"), ("s>r@L7:arrow", "s")],
        lines: &[Usable("o", 4, 5), Unusable("o", 9, 11), Usable("r", 9, 11), NoNotch("o", 11), Notch("r", 11)],
        ..PROGRAM
    },
    // The pattern copies the number and moves the Box out of list. Where it
    // doesn't match, list is Nil and has nothing to drop. There is no `else`.
    Program {
        id: "crfix3_if_let_no_else_label",
        must_contain: &[("x@L8:dot", "cop"), ("rest@L8:dot", "rest"), ("rest@L10:dot", "drop")],
        must_not_contain: &[("list@L8:dot", "else"), ("list@L11:dot", "else"), ("list@L12:dot", "Its resource is dropped"), ("list@L8:dot", "false"), ("rest@L11:dot", "Its resource is dropped")],
        lines: &[Usable("list", 7, 8), Unusable("list", 11, 12), Unusable("rest", 10, 11), NoNotch("list", 12), NoNotch("rest", 11)],
        ..PROGRAM
    },
    // The `break` leaves the block with s untouched; otherwise s moves to t,
    // which is dropped at the block's end. So s can't be used after the block,
    // and is dropped at the end only when it wasn't moved.
    Program {
        id: "crfix3_if_no_else_label",
        must_contain: &[("s>t@L10:arrow", "s"), ("t@L12:dot", "dropped"), ("s@L8:dot", "borrow")],
        must_not_contain: &[("s@L10:dot", "else"), ("s@L14:dot", "Its resource is dropped"), ("s@L8:dot", "moves")],
        lines: &[Usable("s", 5, 6), Unusable("s", 12, 14), Usable("t", 10, 11), Notch("t", 12), NoNotch("s", 14)],
        ..PROGRAM
    },
    // `&v` and `[0]` on the next line are one expression: first points to an
    // element, and v is borrowed until first's last use on L8.
    Program {
        id: "crfix3_index_borrow_two_lines",
        must_contain: &[("v>first@L7:arrow", "first"), ("v@L8:dot", "ends")],
        must_not_contain: &[("v@L7:dot", "v [0]"), ("v@L7:dot", "moves"), ("v@L7:dot", "ends"), ("v@L6:dot", "ends")],
        absent_marks: &["v>first@L6:arrow"],
        lines: &[Usable("v", 5, 6), ReadOnly("v", 7, 8), Usable("v", 8, 9), Usable("first", 7, 8), Notch("v", 9), NoNotch("first", 9)],
        ..PROGRAM
    },
    // `continue 'rows` and `break 'rows` leave both loops' bodies: j, row and i
    // end there, and row's String is dropped. Where the inner loop runs to its
    // end, row moves into out instead.
    Program {
        id: "crfix3_labeled_continue_break",
        must_contain: &[("row@L12:dot", "push")],
        must_not_contain: &[("row@L13:dot", "Its resource is dropped"), ("i@L9:dot", "dropped"), ("row@L11:dot", "dropped")],
        lines: &[Notch("row", 9), Notch("row", 10), NoNotch("row", 13), NoNotch("i", 13), Unusable("row", 12, 13), Usable("row", 7, 8), Usable("out", 5, 6), Notch("out", 15)],
        ..PROGRAM
    },
    // The pattern `Some(s)` over three lines moves the String to s, which is
    // dropped at the end of its arm. With None nothing moves.
    Program {
        id: "crfix3_multiline_pattern_label",
        must_contain: &[("o>s@L7:arrow", "s"), ("s@L8:dot", "dropped")],
        must_not_contain: &[("o@L11:dot", "Its resource is dropped"), ("o@L5:dot", "moves"), ("o@L9:dot", "moves"), ("s@L7:dot", "cop")],
        lines: &[Usable("o", 4, 5), Unusable("o", 7, 8), Unusable("o", 10, 11), Notch("s", 8), NoNotch("o", 11)],
        ..PROGRAM
    },
    // Rc::clone makes a second Rc of the same String; dropping s drops that Rc
    // only, and outer's stays usable. The s of c is a plain String.
    Program {
        id: "crfix3_rc_drop_note_clone_sibling",
        must_contain: &[("s@L7:dot", "Rc is dropped"), ("s@L8:dot", "Rc is dropped"), ("s@L10:dot", "dropped"), ("o@L11:dot", "Rc is dropped")],
        must_not_contain: &[("s@L10:dot", "Rc"), ("s@L7:dot", "String is dropped"), ("outer@L7:dot", "moves"), ("outer@L9:dot", "dropped")],
        lines: &[Notch("s", 7), Notch("s", 8), Notch("s", 10), Notch("o", 11), NoNotch("outer", 9), Usable("outer", 6, 7)],
        ..PROGRAM
    },
    // Each branch makes an Rc of its own, and drops it at the branch's end.
    Program {
        id: "crfix3_rc_drop_note_sibling",
        must_contain: &[("s@L6:dot", "Rc is dropped"), ("s@L7:dot", "Rc is dropped")],
        must_not_contain: &[("s@L6:dot", "Its resource is dropped"), ("s@L7:dot", "Its resource is dropped")],
        lines: &[Notch("s", 6), Notch("s", 7), NoNotch("cond", 8)],
        ..PROGRAM
    },
    // `return S { a: s }` moves s into the returned struct, once. Where the
    // `if` doesn't run, s is dropped at the end of f.
    Program {
        id: "crfix3_return_struct_field_move",
        must_contain: &[("s>caller@L7:arrow", "s"), ("s@L7:dot", "s"), ("s@L10:dot", "dropped")],
        must_not_contain: &[("s@L7:dot", "Its resource is dropped"), ("s@L7:dot", "S moves"), ("s@L10:dot", "drop flag")],
        lines: &[Usable("s", 5, 6), Usable("s", 8, 9), NoNotch("s", 7), Notch("s", 10), Arrow("s", "caller", 7)],
        ..PROGRAM
    },
    // g is a guard: its drop ends the borrow of c, and c keeps its String. Each
    // arm drops its own g once, the loop's body one g in each pass.
    Program {
        id: "crfix3_scope_end_refcell_arms",
        must_contain: &[("g@L10:dot", "dropped"), ("g@L13:dot", "dropped"), ("g@L14:dot", "On each pass"), ("c@L10:dot", "ends"), ("c@L13:dot", "ends")],
        must_not_contain: &[("g@L10:dot", "On each pass"), ("g@L13:dot", "On each pass"), ("g@L9:dot", "String inside g"), ("g@L10:dot", "String is dropped"), ("c@L9:dot", "ends")],
        lines: &[ReadOnly("c", 8, 9), ReadOnly("c", 11, 12), Usable("c", 13, 15), Notch("g", 10), Notch("g", 13), Notch("g", 14), Notch("c", 15)],
        ..PROGRAM
    },
    // The block's g is dropped once, the loop's g at the end of each pass.
    Program {
        id: "crfix3_scope_end_same_name_loop",
        must_contain: &[("g@L9:dot", "dropped"), ("g@L13:dot", "dropped")],
        must_not_contain: &[("g@L9:dot", "pass")],
        lines: &[Usable("g", 7, 9), Usable("g", 11, 13), Notch("g", 9), Notch("g", 13)],
        ..PROGRAM
    },
    // What the call makes goes into the Err or Some that is returned; it isn't
    // the return value itself. `Some(make());` keeps nothing: the String is
    // dropped on its own line.
    Program {
        id: "ctor_call_result_783",
        must_contain: &[("String::from>caller@L7:arrow", "String::from"), ("make>caller@L17:arrow", "make"), ("(temporary)@L25:dot", "drop"), ("_w@L33:dot", "dropped")],
        must_not_contain: &[("make>caller@L17:arrow", "copy"), ("(temporary)@L25:dot", "returned by Some")],
        absent_marks: &["Some>", "Err>", "Ok>"],
        lines: &[Notch("(temporary)", 25), Notch("_w", 33), Notch("_b", 33), NoNotch("x", 10)],
        ..PROGRAM
    },
    // _x, _y and _p hold a Some or an Ok with the number that the call gave,
    // not the number itself. `h()` only borrows the closure.
    Program {
        id: "ctor_call_value_1183",
        must_contain: &[("one>_x@L5:arrow", "_x"), ("h>_y@L7:arrow", "_y"), ("h@L7:dot", "h")],
        must_not_contain: &[("one>_x@L5:arrow", "_x receives the value returned by one"), ("h>_y@L7:arrow", "_y receives the value returned by h"), ("h@L7:dot", "move")],
        absent_marks: &["Some>", "Ok>"],
        lines: &[Usable("h", 6, 10), Usable("_x", 5, 10), NoNotch("_x", 10), NoNotch("_y", 10), NoNotch("_p", 10)],
        ..PROGRAM
    },
    // The Option (or tuple, or struct) gets a reference to a or to b, in one
    // branch each. Both stay borrowed until its last use, for rustc doesn't
    // know which branch ran. x in L46 is the only holder left of the `&mut`.
    Program {
        id: "ctor_cond_assign_holder_1470",
        must_contain: &[("a@L16:dot", "When c is true"), ("a@L17:dot", "a"), ("b@L17:dot", "b"), ("a@L45:dot", "mutabl"), ("a@L71:dot", "a"), ("x@L47:dot", "push")],
        must_not_contain: &[("b@L16:dot", "When c is true"), ("a@L46:dot", "ends"), ("a@L69:dot", "ends"), ("a@L17:dot", "moved")],
        lines: &[ReadOnly("a", 16, 17), ReadOnly("b", 16, 17), Usable("a", 17, 18), ReadOnly("b", 26, 27), Unusable("a", 45, 47), Unusable("b", 45, 47), Usable("a", 48, 50), ReadOnly("d", 57, 58), Usable("a", 60, 61), ReadOnly("a", 80, 81), ReadOnly("a", 88, 89), ReadOnly("b", 98, 99), ReadOnly("b", 106, 107), ReadOnly("a", 116, 117), Usable("a", 117, 118)],
        ..PROGRAM
    },
    // k, km and kr each hold a reference to one of two Strings, and both stay
    // borrowed until the last use. Of r1 and r2 each is read in one branch; the
    // borrows of s and u go on in kr.
    Program {
        id: "ctor_cond_holder_1457",
        must_contain: &[("s@L9:dot", "When c is true"), ("s@L10:dot", "s"), ("m1@L17:dot", "mutabl"), ("m2@L21:dot", "m2"), ("s@L28:dot", "s")],
        must_not_contain: &[("u@L9:dot", "When c is true"), ("m1@L20:dot", "ends"), ("s@L10:dot", "moved"), ("r1@L27:dot", "moves"), ("km@L22:dot", "dropped")],
        lines: &[ReadOnly("s", 9, 10), ReadOnly("u", 9, 10), Usable("s", 10, 16), Unusable("m1", 19, 21), Unusable("m2", 19, 21), Usable("m1", 22, 29), ReadOnly("s", 25, 28), ReadOnly("u", 26, 28)],
        ..PROGRAM
    },
    // The Option holds the reference from the branch's own r, and has no value
    // before the `if` or `match` is done. Both Strings stay borrowed until the
    // Option's last use; the `&mut` in yu too.
    Program {
        id: "ctor_cond_ref_value_1472",
        must_contain: &[("s1>r@L15:arrow", "r"), ("s1@L21:dot", "s1"), ("s2@L30:dot", "s2"), ("ym@L46:dot", "ym now"), ("s1@L55:dot", "mutabl"), ("s1@L94:dot", "s1")],
        must_not_contain: &[("s1>r@L15:arrow", "s2"), ("s1@L17:dot", "ends"), ("s2@L20:dot", "ends"), ("s1@L57:dot", "ends"), ("s1@L90:dot", "ends"), ("r@L17:dot", "dropped")],
        lines: &[ReadOnly("s1", 20, 21), ReadOnly("s2", 20, 21), Usable("s1", 21, 22), Unusable("s1", 60, 61), Unusable("s2", 60, 61), Usable("s1", 61, 63), ReadOnly("s1", 77, 78), ReadOnly("s2", 93, 94), Unusable("ym", 39, 40)],
        ..PROGRAM
    },
    // `let W(y) = W(g)` moves g's String to y. What the pattern leaves out (b
    // and d) is dropped with the rest of the value at the end of its line.
    // wrap takes m, and v gets the String out of what it returns.
    Program {
        id: "ctor_let_950",
        must_contain: &[("g@L16:dot", "g"), ("y@L16:dot", "y"), ("b@L21:dot", "b"), ("(temporary)@L21:dot", "drop"), ("m>wrap@L48:arrow", "m"), ("v@L48:dot", "v"), ("p@L22:dot", "drop")],
        must_not_contain: &[("g@L16:dot", "g moves to W"), ("p@L21:dot", "from b"), ("d@L26:dot", "to q"), ("v@L48:dot", "from m"), ("b@L23:dot", "Its resource is dropped")],
        absent_marks: &["W>", "W2>", "g>W@", "a>W2@"],
        lines: &[Unusable("g", 16, 18), Unusable("a", 21, 23), Unusable("b", 21, 23), Unusable("d", 26, 28), Unusable("m", 48, 50), Usable("y", 16, 17), Unusable("y", 17, 18), Notch("(temporary)", 21), Notch("(temporary)", 26), NoNotch("g", 18), NoNotch("b", 23)],
        ..PROGRAM
    },
    // b, c and d each hold a reference to s, w's moves on into c, and p's comes
    // from pick. s stays borrowed until d's last use on L43. m, m2 and w move
    // into an Option and can't be used again.
    Program {
        id: "ctor_literals_768",
        must_contain: &[("s@L29:dot", "s"), ("w@L31:dot", "w"), ("m@L35:dot", "m"), ("m2@L37:dot", "take"), ("s@L43:dot", "ends"), ("c@L41:dot", "map"), ("wrapped@L44:dot", "dropped")],
        must_not_contain: &[("s@L29:dot", "moves"), ("s@L33:dot", "moves"), ("m@L35:dot", "copied"), ("a@L14:dot", "ends"), ("m@L44:dot", "Its resource is dropped")],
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
        must_contain: &[("a@L21:dot", "a moves"), ("b@L21:dot", "borrow"), ("o@L23:dot", "drop"), ("s@L26:dot", "s"), ("pt.0>px@L31:arrow", "pt.0"), ("t.0@L33:dot", "t.0")],
        must_not_contain: &[("y@L18:dot", "drops the old String"), ("b@L21:dot", "moves"), ("pt.0>px@L31:arrow", "Move"), ("n@L33:dot", "Its resource is dropped"), ("s@L33:dot", "Its resource is dropped")],
        absent_marks: &["Fruit::Banana>", "Pair::Two>", "Some>", "None>", "Marker>", "Wrapper>"],
        lines: &[Unusable("a", 21, 33), Usable("b", 20, 33), Unusable("s", 26, 33), Usable("pt", 30, 33), Notch("o", 23), Notch("o", 33), Notch("t.0", 33), NoNotch("n", 33), NoNotch("pt.0", 33), NoNotch("p", 33)],
        // Right: "t now owns a Wrapper. Its field t.0 owns the String that format! made."
        known_wrong: &[("t@L29:dot", "with 0 set by the format! expression")],
        ..PROGRAM
    },
    // Every number is copied: z into the Apples, and out of them, the Options
    // and the Pair again. The matched values stay whole, and nothing is
    // dropped.
    Program {
        id: "ctor_payload_copy_866",
        note: "\"matching Some then Apple\" joins the let-else of L29 to the match of L31; only `f is an Apple` matters",
        must_contain: &[("z@L20:dot", "z"), ("x@L26:dot", "x"), ("w@L29:dot", "w"), ("n@L32:dot", "n"), ("a@L37:dot", "a"), ("b@L37:dot", "b"), ("k@L39:dot", "k")],
        must_not_contain: &[("z@L20:dot", "move"), ("f@L31:dot", "moves"), ("x@L26:dot", "copy of opt."), ("k@L39:dot", "copy of y."), ("w>read@L30:arrow", "Move")],
        absent_marks: &["Some>", "Fruit::Banana>", "Pair::Two>"],
        lines: &[Usable("z", 19, 42), Usable("f", 20, 42), Usable("y", 22, 42), Usable("opt", 25, 42), NoNotch("f", 42), NoNotch("y", 42), NoNotch("opt", 42)],
        // Right: "When f is an Apple, n now holds a copy of the number in it."
        known_wrong: &[("n@L32:dot", "When matching Some then Apple, ")],
        ..PROGRAM
    },
    // `q = Some(r)` copies the reference: z stays borrowed until q's last use.
    // `t = Some(&b)` replaces the reference to a, so a can be changed on L16
    // while b is borrowed until L17.
    Program {
        id: "ctor_ref_assign_875",
        must_contain: &[("z@L8:dot", "ends"), ("a@L16:dot", "push"), ("b@L15:dot", "b")],
        must_not_contain: &[("z@L7:dot", "ends"), ("a@L16:dot", "still"), ("r@L7:dot", "moves"), ("b@L16:dot", "ends"), ("t@L15:dot", "dropped")],
        lines: &[ReadOnly("z", 5, 8), Usable("z", 8, 18), ReadOnly("a", 13, 14), Solid("a", 14, 18), ReadOnly("b", 15, 17), Usable("b", 17, 18), Notch("a", 18), Notch("z", 18), NoNotch("t", 18)],
        ..PROGRAM
    },
];
