//! Programs 1 to 80 of the old tests' list.
//!
//! Each entry's comment says what the old tests of `corpus.rs` were about.
//! A `known_wrong` text is followed by what the figure should say instead.

use crate::common::facts::{Fact::*, How::*};
use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // The slice taken from v is narrowed through itself: the one borrow of v
    // goes on to the write through the narrowed slice.
    Program {
        id: "known_bugs/1123_self_reslice",
        note: "a beginner can't know what `tracking` a reborrow is",
        says: &[("v@L7:dot", Ends("v", Mutable))],
        lines: &[Unusable("v", 5, 7), Usable("slice", 5, 7), Usable("v", 7, 9)],
        // Right: "slice now holds a mutable reference to a part of the same Vec. v stays borrowed."
        ..PROGRAM
    },
    // part() returns a copy of the reference in e, so dropping e doesn't end
    // the borrow of novel.
    Program {
        id: "known_bugs/1127_drop_struct_with_ref",
        says: &[("novel@L12:dot", Ends("novel", Shared)), ("self.part@L5:dot", Copies("self.part", ""))],
        denies: &[("e@L11:dot", Ends("novel", Either))],
        lines: &[ReadOnly("novel", 9, 12), Usable("p", 10, 12), Unusable("e", 11, 13)],
        ..PROGRAM
    },
    // s is moved in one arm and lent in the other: after the join it can't be used.
    Program {
        id: "known_bugs/1132_mut_borrow_vs_drop_arms",
        says: &[("s@L11:dot", MayBeGone("s"))],
        lines: &[Unusable("s", 11, 14), Unusable("other", 11, 12), Usable("other", 12, 14), NoNotch("s", 14)],
        ..PROGRAM
    },
    // Both fields are moved out before the tuple is written: nothing is dropped there.
    Program {
        id: "known_bugs/1138_tuple_self_swap",
        says: &[("t.0@L5:dot", Gets("t.0")), ("t.1@L5:dot", Gets("t.1"))],
        lines: &[NoNotch("t", 5), NoNotch("t.0", 5), NoNotch("t.1", 5), Arrow("t.0", "t.1", 5), Arrow("t.1", "t.0", 5)],
        ..PROGRAM
    },
    // The closure takes r by move, and push borrows the String behind it.
    Program {
        id: "known_bugs/1148_move_closure_mut_ref",
        says: &[("s@L8:dot", Ends("s", Mutable))],
        lines: &[Unusable("s", 6, 8), Usable("s", 8, 11), Unusable("r", 7, 9)],
        ..PROGRAM
    },
    // A slice pattern's unused references end where they are made.
    Program {
        id: "known_bugs/1566_arm_ref_copy_end",
        note: "the [x2] arm has a name, and only one of the pattern's two names gets an arrow",
        says: &[("v@L17:dot", Ends("v", Shared)), ("s@L19:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 14, 19), Usable("v", 18, 20)],
        // Right: "When v has one element, x2 now holds an immutable reference."
        ..PROGRAM
    },
    // The fork on c isn't m's last use: only c's true branch is done with m.
    Program {
        id: "rv3_issues/1569_nested_return_other_arm_b",
        says: &[("s@L6:dot", Sometimes(&Ends("s", Mutable))), ("s@L11:dot", Ends("s", Mutable))],
        lines: &[Unusable("s", 5, 6), Unusable("s", 10, 11), Usable("s", 13, 14)],
        ..PROGRAM
    },
    // The one-line else lends s and is done with it. r2 is a `&String`, also when it borrows from `&mut s`.
    Program {
        id: "rv3_issues/1572_oneline_else_end_order",
        says: &[("s@L4:dot", Ends("s", Mutable)), ("s@L4:dot", Borrows("s", Mutable)), ("r2@L4:dot", Gets("r2"))],
        denies: &[("s@L5:dot", Ends("s", Either))],
        lines: &[Usable("s", 4, 5), Usable("t", 3, 5)],
        ..PROGRAM
    },
    // m2 isn't used when c is true: its borrow ends on that path before s2 is read.
    Program {
        id: "rv3_issues/1572_oneline_if_end_order_b",
        says: &[("s2@L4:dot", Ends("s2", Mutable)), ("s2@L4:dot", On("c is true", &Ends("s2", Shared)))],
        lines: &[Unusable("s2", 3, 4), Usable("s2", 4, 5)],
        ..PROGRAM
    },
    // r's first borrow ends on each path at its own row; the new one at once.
    Program {
        id: "rv3_issues/1580_repoint_else_if_dead_old_b",
        says: &[("s@L4:dot", Ends("s", Shared)), ("t@L5:dot", Ends("t", Shared))],
        // r's line runs from L5 to L6, and ends in a dot without words.
        lines: &[ReadOnly("s", 2, 4), Usable("t", 6, 9), Arrow("r", "t", 5)],
        ..PROGRAM
    },
    // The field's old borrow lasts as long as h: s is free after the last read.
    Program {
        id: "known_bugs/1580_repoint_later_use",
        note: "h.r's two borrows of s get the same sentence twice",
        says: &[("s@L22:dot", Ends("s", Shared))],
        absent_marks: &["h.r>s@L22:arrow"],
        lines: &[Arrow("h.r", "t", 22), ReadOnly("s", 21, 22), Usable("s", 22, 23), Usable("t", 22, 23)],
        // Right: "h.r's old and its new borrow of s end here."
        ..PROGRAM
    },
    // binding takes a reference into opt only for Some. On None nothing is dropped.
    Program {
        id: "rv3_issues/1581_letelse_ref_mut_then_if",
        note: "the drawing and rustc disagree there; the lines\' author has it",
        lines: &[Unusable("opt", 3, 4), Usable("opt", 4, 6), Notch("opt", 6)],
        known_wrong_lines: &[NoNotch("opt", 3)],
        ..PROGRAM
    },
    // r and r2 both borrow s. r2's borrow ends at the end of each branch, r's after them.
    Program {
        id: "known_bugs/1581_nested_shared_ends",
        note: "s stays borrowed for r on both paths, and r2's borrow is the one that ends: \
               drop(s) in any branch is E0505 because of r",
        says: &[("s@L10:dot", Ends("s", Shared)), ("s@L12:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 5, 12), Usable("s", 12, 13), Usable("r", 15, 16)],
        ..PROGRAM
    },
    // x may or may not hold a value at each of these rows: a write or an exit
    // drops it only if it does.
    Program {
        id: "known_bugs/1582_maybe_held_assign_move_join",
        says: &[("x@L79:dot", MayDrop("x")), ("x@L117:dot", MayDrop("x")), ("x@L119:dot", MayDrop("x"))],
        denies: &[("x@L79:dot", Drops("x"))],
        lines: &[Unusable("x", 73, 74), Unusable("x", 78, 80), Unusable("x", 115, 116), Unusable("x", 123, 124), NoNotch("x", 79)],
        ..PROGRAM
    },
    // a is never read: s is free again before the nested if.
    Program {
        id: "rv3_issues/1585_unused_ref_binding_nested_return",
        says: &[("o@L9:dot", NoDrop("o"))],
        lines: &[Usable("s", 4, 9), NoNotch("o", 5), NoNotch("o", 9)],
        ..PROGRAM
    },
    // The return on L16 drops the String that moved into x3: not a write of a new value.
    Program {
        id: "known_bugs/1585_unused_ref_binding_nested_return",
        says: &[("x3@L16:dot", Sometimes(&Drops("x3")))],
        lines: &[Unusable("o2", 42, 43)],
        ..PROGRAM
    },
    // r's borrow ends in the test, before the branch that moves s.
    Program {
        id: "rv3_issues/1586_repoint_after_if_cond_read",
        says: &[("s@L3:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 2, 3), Solid("s", 3, 4), Solid("s", 5, 6), NoNotch("s", 5)],
        ..PROGRAM
    },
    // s is assigned in a loop that may not run, then on one path of each if.
    Program {
        id: "known_bugs/1587_loop_two_conditionals",
        note: "the drawing and rustc disagree there; the lines\' author has it",
        says: &[("s@L13:dot", MayDrop("s"))],
        lines: &[Unusable("s", 11, 13), Unusable("s", 8, 9)],
        known_wrong_lines: &[Unusable("s", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1587_maybe_held_reassign_after_loop",
        note: "the row stands after the loop, so every path there has left it",
        says: &[("s@L22:dot", MayDrop("s"))],
        lines: &[Unusable("s", 24, 25), Unusable("s", 20, 22), NoNotch("s", 22)],
        // Right: "When d is true, s now owns the new String."
        ..PROGRAM
    },
    // h.r is written while h is still used: s stays borrowed up to that use.
    Program {
        id: "known_bugs/1588_field_repoint_in_arm",
        note: "both borrows of t end on L21, and nothing says which one the first sentence means",
        says: &[("s@L49:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 48, 49), Usable("s", 21, 22), Usable("t", 21, 22), Usable("s", 49, 50)],
        // Right: "h.r's old borrow of t and its new one end here."
        ..PROGRAM
    },
    // *b may have been moved out: the write drops it only if it is still there,
    // and always frees the old Box.
    Program {
        id: "rv3_issues/1590_box_rebox_in_arm",
        lines: &[Unusable("b", 5, 6), Unusable("b", 8, 9), Notch("s", 5)],
        ..PROGRAM
    },
    // A let-else on one line: what its pattern moves, it moves only for Some.
    Program {
        id: "known_bugs/1594_let_else_one_line_binds_at_join",
        note: "drop takes t for Some; only None drops t at this dot",
        says: &[("p@L41:dot", NoUse("p")), ("o>x@L56:arrow", Anything), ("t@L56:dot", Drops("t"))],
        lines: &[Unusable("p", 41, 43), NoNotch("p", 43), Usable("o", 56, 58), NoNotch("t", 56)],
        // A path arrives at t's dot and drops nothing there.
        ..PROGRAM
    },
    // Fields moved out one by one: the other fields can still be read.
    Program {
        id: "known_bugs/1595_struct_arm_parts_moved",
        note: "the sentence starts with a small letter",
        says: &[("op@L202:dot", NoDrop("op")), ("aj@L236:dot", Gone("aj.a")), ("aj@L236:dot", Drops("aj.b"))],
        denies: &[("de@L264:dot", Gone("de.a"))],
        lines: &[
            Usable("aj.a", 231, 235), Unusable("op.opt", 201, 202), Arrow("sl.a", "drop", 240), Arrow("jl.a", "drop", 272),
            // The compiler rejects a read of de.a even after an else that never runs.
            Unusable("de.a", 262, 264), Usable("de.b", 262, 264), Unusable("jl.a", 272, 274),
        ],
        // Right: "The String in op.opt may ..."
        ..PROGRAM
    },
    // A call that takes `&mut` and gives back `&` keeps text mutably borrowed
    // while its result is used.
    Program {
        id: "known_bugs/1596_downgraded_arm_loan",
        says: &[("text@L25:dot", Ends("text", Mutable)), ("result@L24:dot", Gets("result"))],
        absent_marks: &["data@L38:dot", "third>data@L38:arrow"],
        lines: &[Unusable("text", 24, 25), Usable("text", 25, 26), Unusable("data", 33, 40), Usable("data", 40, 41)],
        ..PROGRAM
    },
    // as_mut borrows o again only after x's borrow has ended.
    Program {
        id: "rv3_issues/1597_letchain_call_read_order",
        note: "nothing on the page is about whether a call returns: m is made, and never used",
        says: &[("o@L3:dot", Ends("o", Shared))],
        // Right: "There are no further direct uses of this reference in m."
        ..PROGRAM
    },
    // o's String moved on one of three paths: o can't be used after the join.
    Program {
        id: "rv3_issues/1598_else_if_let_implicit_else",
        says: &[("o@L3:dot", Anything), ("o@L5:dot", NoUse("o"))],
        lines: &[Unusable("o", 5, 7), NoNotch("o", 7), Notch("x", 5)],
        ..PROGRAM
    },
    // The same, with r2's borrow of s ending on each path while r's goes on.
    Program {
        id: "rv3_issues/1598_else_if_let_implicit_else_b",
        note: "s stays borrowed for r on every path (drop(s) after the if is E0505). r2's borrow ends on each",
        says: &[("s@L7:dot", Ends("s", Shared)), ("s@L9:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 3, 9), Usable("s", 9, 10), Unusable("o", 8, 10)],
        ..PROGRAM
    },
    // h.r may come from s or t, and is written with &t: all three borrows end there.
    Program {
        id: "rv3_issues/1604_field_repoint_two_lender_straight",
        note: "both borrows of t end here, and nothing says which one the first sentence means",
        says: &[("s@L10:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 8, 10), ReadOnly("t", 8, 10), Usable("s", 10, 11), Usable("t", 10, 11), Arrow("h.r", "s", 10), Arrow("h.r", "t", 10), NoLoneDot("h.r", 11)],
        // Right: "h.r's old borrow of t and its new one end here."
        // h.r's dot on L11 has no line, no words and no arrow.
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1604_field_two_lender_repoint",
        says: &[("h.r@L21:dot", Gets("h.r")), ("s@L73:dot", Ends("s", Mutable)), ("t@L73:dot", Ends("t", Mutable))],
        // After the write h.r points to u: no arrow says it gives back s or t.
        absent_marks: &["h.r>s@L73:arrow", "h.r>t@L73:arrow"],
        lines: &[Arrow("h.r", "s", 64), Arrow("h.r", "t", 64), Arrow("h.r", "u", 73), Unusable("s", 70, 73), Unusable("t", 70, 73), Usable("s", 73, 74)],
        ..PROGRAM
    },
    // x and rest both borrow v: v is free after the last use of either, before the return.
    Program {
        id: "rv3_issues/1606_two_bindings_one_arm_dot",
        note: "the row closes the arm for a nonempty slice whose x isn't empty; `this path` doesn't say so",
        says: &[("v@L5:dot", Ends("v", Shared))],
        denies: &[("x@L6:dot", Scope("x"))],
        lines: &[ReadOnly("v", 3, 5), Usable("v", 5, 8)],
        // Right: "When the L3 slice is nonempty and x.is_empty() is false, x goes out of scope."
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        ..PROGRAM
    },
    // A return inside a loop: s2 is given back there, and again after the push.
    Program {
        id: "rv3_issues/1617_return_in_loop_before_push",
        note: "only one way leads to the rows after the loop, so their condition says nothing",
        says: &[
            ("s2@L6:dot", On("vr.is_empty() is true", &Ends("s2", Shared))),
            ("s2@L6:dot", On("vr.is_empty() is true", &Drops("s2"))),
            ("s2@L10:dot", Ends("s2", Shared)),
        ],
        denies: &[("r2@L9:dot", On("vr.is_empty() is false", &Gets("r2")))],
        lines: &[ReadOnly("s2", 4, 10), Usable("s2", 10, 12), Usable("s3", 3, 12)],
        // Right: "r2 now holds an immutable reference."
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        ..PROGRAM
    },
    // push(r.len()): the argument is read before push borrows *r.
    Program {
        id: "known_bugs/1621_two_phase_reborrow",
        says: &[("a@L22:dot", Ends("a", Mutable)), ("b@L22:dot", Ends("b", Mutable))],
        lines: &[Unusable("a", 21, 22), Usable("a", 22, 24), Usable("b", 22, 24), Unusable("v", 15, 17)],
        ..PROGRAM
    },
    // f() calls f and moves it. The value it gives back is a String, not f.
    Program {
        id: "rv3_issues/1623_call_fnonce_param_tail",
        says: &[("f>caller@L2:arrow", Anything), ("f@L2:dot", NoUse("f"))],
        lines: &[Unusable("f", 2, 3), NoNotch("f", 3)],
        ..PROGRAM
    },
    // r can be given a new target while a still borrows the old one.
    Program {
        id: "rv3_issues/1625_repoint_with_live_reborrow",
        says: &[("x@L8:dot", Ends("x", Mutable)), ("r@L6:dot", Gets("r"))],
        absent_marks: &["x@L6:dot"],
        lines: &[Unusable("r", 5, 6), Usable("r", 6, 7), Unusable("x", 4, 8), Usable("x", 8, 9)],
        ..PROGRAM
    },
    // The write through r drops a's old String and stores a new one: nothing moves out of a.
    Program {
        id: "rv3_issues/1626_let_else_repoint_return",
        note: "a is written through r while it is borrowed, and free after that",
        says: &[("a@L5:dot", Ends("a", Mutable)), ("a@L9:dot", Ends("a", Mutable)), ("a@L9:dot", Gets("a"))],
        lines: &[Unusable("a", 4, 5), Usable("a", 9, 10), Usable("b", 8, 10)],
        ..PROGRAM
    },
    // The arm that returns doesn't reach the write: only left and right may be borrowed there.
    Program {
        id: "known_bugs/1626_repoint_return_let_else",
        note: "`tracking` is the compiler's word: what ends is a borrow of left or of right",
        says: &[("a@L11:dot", Ends("a", Mutable)), ("a@L11:dot", Gets("a"))],
        absent_marks: &["leaving@L28:dot", "cursor>leaving@L28:arrow"],
        lines: &[Unusable("left", 19, 20), Unusable("left", 27, 28), Unusable("right", 27, 28), Solid("leaving", 27, 29), Solid("left", 28, 29)],
        // Right: "If cursor holds a reference to left, that borrow ends here."
        ..PROGRAM
    },
    // What a closure takes: r by move, s.r by a borrow that lets nobody else use it, k by copy.
    Program {
        id: "known_bugs/1627_closure_captures_review",
        note: "g changes n through s.r. `unique borrow` is the compiler's name for that access",
        says: &[("f>f@L32:arrow", Copies("f", "")), ("f>f@L33:arrow", Copies("f", ""))],
        lines: &[Unusable("s.r", 25, 29), Unusable("n", 24, 29), Usable("n", 29, 34), Usable("f", 31, 34)],
        // Right: "g takes mutable access through s.r, so nothing else can use s.r until g's last use."
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1627_closure_unique_capture",
        note: "an immutable borrow lets others read r. This one doesn't: println!(\"{}\", r) while the closure lives is E0501. \
               `unique borrow` is the compiler's name for it",
        lines: &[Unusable("r", 14, 18), Usable("r", 18, 19), Unusable("n", 13, 22), Usable("n", 22, 24)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1627_closure_unique_capture_of_mut_ref",
        note: "`unique borrow` is the compiler's name for the closure's access",
        lines: &[Unusable("r", 4, 8), Unusable("n", 3, 8), Usable("n", 8, 9)],
        ..PROGRAM
    },
    // &Ok(1) lives as long as the program: r borrows from no variable.
    Program {
        id: "rv3_issues/1630_promoted_ok_in_if_arm",
        says: &[("r@L3:dot", Gets("r")), ("r@L5:dot", Gets("r"))],
        lines: &[Unusable("r", 3, 4), Unusable("r", 5, 6), Usable("r", 6, 7)],
        ..PROGRAM
    },
    // v keeps a borrow of one field: the other can be written meanwhile.
    Program {
        id: "known_bugs/1632_extend_field_loan",
        says: &[("p.0@L12:dot", Borrows("p.0", Shared)), ("p.0@L14:dot", Ends("p.0", Shared))],
        denies: &[("p.1@L13:dot", Borrows("p.1", Either))],
        lines: &[ReadOnly("p.0", 12, 14), Solid("p.1", 12, 14), Solid("q.b", 21, 23), ReadOnly("q.a", 21, 23), Unusable("t.0", 30, 31), Usable("t.1", 30, 31), Unusable("p2.0", 60, 61), Arrow("z", "p2.0", 61)],
        ..PROGRAM
    },
    // r may point to a or to b: both are borrowed until it is read.
    Program {
        id: "rv3_issues/1634_unwrap_or_else_closure_ref",
        note: "assigning to b before L6 is E0506 as well: r may hold the closure's reference to b",
        says: &[("b@L5:dot", Borrows("b", Shared)), ("a@L6:dot", Ends("a", Shared)), ("b@L6:dot", Ends("b", Shared))],
        lines: &[ReadOnly("a", 4, 6), ReadOnly("b", 5, 6), Usable("b", 6, 7), Arrow("r", "a", 6)],
        known_wrong_lines: &[Arrow("r", "b", 6)],
        ..PROGRAM
    },
    // d's drop writes through its reference: n is borrowed up to the drop, also on the return.
    Program {
        id: "rv3_issues/1637_drop_holder_return",
        says: &[("n@L12:dot", Ends("n", Mutable))],
        absent_marks: &["n@L9:dot"],
        lines: &[Unusable("n", 7, 12), Usable("n", 12, 13), Unusable("d", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1637_drop_holder_return",
        note: "guard is dropped at both returns, so value's borrow ends at L33 as at L36",
        says: &[("n2@L22:dot", Sometimes(&Ends("n2", Mutable))), ("n2@L23:dot", Ends("n2", Mutable))],
        absent_marks: &["value@L37:dot", "guard@L37:dot", "guard.0@L37:dot"],
        lines: &[Unusable("n2", 21, 23), Usable("n2", 23, 25), Unusable("value", 30, 36)],
        // Right: "In the else branch, the mutable borrow of value ends when guard is dropped." and the same on L33.
        // value's line ends at the returns. Nothing leads to this dot.
        ..PROGRAM
    },
    // `match &mut r` borrows r itself: r isn't moved, and can be used after it.
    Program {
        id: "known_bugs/1638_borrow_ref_scrutinee",
        says: &[("r>s@L7:arrow", Borrows("r", Mutable)), ("r@L8:dot", Ends("r", Mutable)), ("r>shared@L11:arrow", Borrows("r", Shared))],
        lines: &[Unusable("r", 7, 8), Usable("r", 8, 11), ReadOnly("r", 11, 12), Unusable("r", 14, 15), Unusable("r", 17, 18), Unusable("r", 21, 22)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1638_chain_ref_scrutinee",
        says: &[
            ("reference>link@L7:arrow", Borrows("reference", Mutable)),
            ("reference@L8:dot", Ends("reference", Mutable)),
            ("reference@L7:dot", Ends("reference", Mutable)),
        ],
        lines: &[Unusable("reference", 7, 8), Usable("reference", 9, 10), Unusable("value", 6, 10)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1638_match_mut_ref_of_ref_var",
        says: &[("r>s@L4:arrow", Borrows("r", Mutable)), ("r@L5:dot", Ends("r", Mutable))],
        lines: &[Unusable("r", 4, 5), Usable("r", 5, 7), Unusable("n", 3, 7), Usable("n", 7, 8)],
        ..PROGRAM
    },
    // `(*b)?` moves the Result out of the Box: the exit only frees the Box.
    Program {
        id: "rv3_issues/1639_try_box_deref",
        note: "L5 is reached by only one way, and the exit on L3 has been told there",
        lines: &[Unusable("b", 3, 5)],
        // Right: "Rust frees b's Box here. b goes out of scope."
        ..PROGRAM
    },
    // A return between the join and the write: s may or may not hold a value at both.
    Program {
        id: "known_bugs/1643_join_before_return",
        note: "a drop flag is the compiler's bookkeeping, not something in the program",
        says: &[("s@L8:dot", MayDrop("s")), ("s@L16:dot", MayDrop("s")), ("x@L23:dot", MayDrop("x"))],
        lines: &[Unusable("s", 6, 8), Unusable("s", 14, 16), Unusable("x", 21, 23), NoNotch("s", 7), NoNotch("s", 8), NoNotch("x", 22), NoNotch("x", 23)],
        // Right: "When c is false, Rust drops s's old value only if s still holds one."
        ..PROGRAM
    },
    // u is read in both inner branches of the 1 arm, and never in the other arm.
    Program {
        id: "rv3_issues/1648_match_reborrow_inner_if_reads",
        says: &[("u@L6:dot", Anything)],
        lines: &[ReadOnly("r", 2, 3), Usable("u", 4, 6), Usable("r", 11, 12)],
        ..PROGRAM
    },
    // Both arms give r a new target: a's borrow has ended before the if.
    Program {
        id: "rv3_issues/1658_repoint_both_arms_dead_old",
        note: "the same end is told twice, once for `d is false` and once for every path",
        says: &[("b@L11:dot", On("d is true", &Ends("b", Shared))), ("a@L5:dot", Ends("a", Shared)), ("b@L13:dot", Ends("b", Shared))],
        absent_marks: &["r>a@L7:arrow", "r>a@L9:arrow"],
        lines: &[Usable("a", 5, 14), ReadOnly("b", 4, 13), Usable("b", 13, 14)],
        // Right: "When d is false, the immutable borrow of b created for r ends when len returns."
        ..PROGRAM
    },
    // v may hold a borrow made with `&mut` or one made with `&`, or a value that borrows nothing.
    Program {
        id: "known_bugs/1662_arm_loan_kinds",
        says: &[("s@L10:dot", Borrows("s", Shared)), ("a@L23:dot", Ends("a", Mutable))],
        lines: &[Unusable("a", 18, 23), Usable("a", 23, 24), ReadOnly("b", 22, 23), Arrow("w", "b", 23), Arrow("o", "d", 35), Arrow("o", "e", 35)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1662_arms_mixed_kinds_one_lender",
        note: "a beginner can't know what `reborrowing` and `tracking` are",
        says: &[("s@L4:dot", Ends("s", Mutable)), ("s@L4:dot", Borrows("s", Shared)), ("r@L3:dot", Gets("r"))],
        lines: &[Unusable("s", 3, 5), Usable("s", 5, 6), Arrow("v", "s", 5)],
        ..PROGRAM
    },
    // w may hold a reference to a or to b, and holds one to c.
    Program {
        id: "rv3_issues/1662_cond_tuple_element_lenders",
        says: &[("b@L8:dot", Borrows("b", Shared)), ("a@L9:dot", Ends("a", Mutable))],
        lines: &[Unusable("a", 6, 9), ReadOnly("b", 8, 9), ReadOnly("c", 8, 9), Arrow("w", "a", 9), Arrow("w", "b", 9), Arrow("w", "c", 9)],
        ..PROGRAM
    },
    // o9 holds a `&String` on both paths, though a9 was lent with `&mut`.
    Program {
        id: "rv3_issues/1665_branch_downgrade_in_some",
        says: &[("a9@L5:dot", On("flag is true", &Borrows("a9", Mutable))), ("o9@L5:dot", Gets("o9"))],
        lines: &[Unusable("a9", 5, 6), ReadOnly("e9", 5, 6), Arrow("o9", "a9", 6), Arrow("o9", "e9", 6)],
        ..PROGRAM
    },
    // p.b is lent while p.a is moved out: each field has its own line.
    Program {
        id: "rv3_issues/1666_struct_last_field_moved_in_every_arm_b",
        note: "p.a's dot on L6 stands alone: it has no line, no words and no arrow",
        says: &[("p@L4:dot", NoUse("p")), ("p@L6:dot", Gone("p.a")), ("p@L6:dot", Drops("p.b"))],
        lines: &[Usable("p.a", 3, 4), Unusable("p.a", 4, 6), Unusable("p.b", 3, 5), Usable("p.b", 5, 6), Unusable("p", 3, 5), NoLoneDot("p.a", 6)],
        ..PROGRAM
    },
    // Three statements on one line: a's borrow ends, then b's starts and ends.
    Program {
        id: "rv3_issues/1668_repoint_read_oneline",
        says: &[("a@L6:dot", Ends("a", Shared)), ("b@L6:dot", Ends("b", Shared)), ("b@L6:dot", Borrows("b", Shared))],
        lines: &[ReadOnly("a", 4, 6), Usable("a", 6, 7), Usable("b", 6, 7), Arrow("r", "a", 6), Arrow("r", "b", 6)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1669_oneline_in_arm_end_order",
        says: &[("r@L4:dot", Gets("r")), ("s@L4:dot", Ends("s", Shared)), ("s@L5:dot", Ends("s", Mutable))],
        lines: &[Unusable("s", 4, 5), Usable("s", 5, 6), Usable("m", 4, 5)],
        ..PROGRAM
    },
    // Both fields move out of r on one path only; x's and y's old values are dropped.
    Program {
        id: "rv3_issues/1674_destructure_assign_in_arm",
        says: &[("x@L4:dot", Drops("x")), ("x@L4:dot", Gets("x"))],
        lines: &[Notch("x", 4), Notch("y", 4), Unusable("r.a", 5, 6), Unusable("r.b", 5, 6), NoNotch("r", 6)],
        ..PROGRAM
    },
    // (z, 1) moves z on every path, whether or not the pattern matches.
    Program {
        id: "rv3_issues/1674_tuple_scrutinee_moves_whole",
        note: "the arm has a condition of its own, which `this path` doesn't tell",
        says: &[("z>(temporary)@L2:arrow", Moves("z", "")), ("z@L2:dot", NoUse("z"))],
        denies: &[("z@L5:dot", Drops("z"))],
        lines: &[Unusable("z", 2, 5), NoNotch("z", 5), Usable("c", 2, 4), Notch("c", 4)],
        // Right: "When the tuple matches (Some, 0), c now owns a String."
        ..PROGRAM
    },
    // h has a Drop: b stays borrowed until the old H is dropped at the write.
    Program {
        id: "rv3_issues/1677_drop_holder_reassign_if",
        note: "h is written after the if, on L15: inside the branches h.0 is still b's reference, and drop(b) is E0505",
        says: &[("h@L15:dot", Drops("h")), ("b@L15:dot", Ends("b", Shared))],
        absent_marks: &["b@L10:dot"],
        lines: &[ReadOnly("b", 9, 15), Usable("b", 15, 17), Notch("h", 15), Arrow("h.0", "b", 15)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1677_drop_holder_rhs",
        note: "p.h is written after the if, on L87",
        says: &[("p.h@L87:dot", Drops("p.h")), ("p.h@L87:dot", Gets("p.h")), ("old@L89:dot", Ends("old", Either))],
        absent_marks: &["p.h@L83:dot"],
        lines: &[ReadOnly("old", 82, 89), Notch("p.h", 87), ReadOnly("b", 15, 17), Usable("b", 17, 19)],
        ..PROGRAM
    },
    // vec![…] with several elements: each goes to its own place; what follows a
    // panic never moves.
    Program {
        id: "known_bugs/1682_mixed_vec_elements",
        note: "later's line ends at a panic: its dot there has neither line nor words",
        says: &[
            ("early@L47:dot", NoUse("early")),
            ("(temporary)@L41:dot", Sometimes(&Drops("(temporary)"))),
            ("(temporary)@L57:dot", Sometimes(&Drops("(temporary)"))),
        ],
        absent_marks: &["later>missing@L47:arrow"],
        lines: &[Unusable("head", 30, 33), Unusable("early", 47, 48), NoNotch("yes", 27)],
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1682_vec_macro_element_move",
        denies: &[
            ("panic_s@L31:dot", Moves("panic_s", "")),
            ("quit_s@L43:dot", Moves("quit_s", "")),
            ("wrap_s@L57:dot", Moves("wrap_s", "")),
            ("block_s@L60:dot", Moves("block_s", "")),
        ],
        // panic_s and quit_s stand after a panic and after a call that never returns.
        absent_marks: &["pv@", "qv@", "wv@", "bv@", "panic_s>pv@L31:arrow", "quit_s>qv@L43:arrow"],
        lines: &[Usable("panic_s", 33, 34), Notch("panic_s", 34)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1682_vec_macro_elem_with_format",
        says: &[("v@L4:dot", Gets("v")), ("r@L4:dot", Ends("r", Shared))],
        denies: &[("r@L4:dot", Moves("r", ""))],
        lines: &[Unusable("s2", 4, 6), Usable("r", 2, 6)],
        ..PROGRAM
    },
    // break 'blk leaves before the write: s2 holds a value on one path only.
    Program {
        id: "rv3_issues/1685_labeled_break_skips_assign",
        says: &[("s2@L8:dot", Gets("s2"))],
        lines: &[Unusable("s2", 5, 8), Usable("s2", 8, 9), Unusable("s2", 9, 11), NoNotch("s2", 8), NoNotch("s2", 11)],
        ..PROGRAM
    },
    // s is borrowed in the loop's body and given back there; s2 moves after the loop.
    Program {
        id: "rv3_issues/1686_a_while_borrow_then_move_in_else",
        says: &[("s@L9:dot", Ends("s", Mutable)), ("s2@L11:dot", Moves("s2", "Box::new"))],
        lines: &[Usable("s", 5, 13), Usable("s2", 5, 11), Unusable("s2", 12, 13), NoNotch("s2", 13)],
        ..PROGRAM
    },
    // r2 borrows the String in the Box, up to the print after both loops.
    Program {
        id: "rv3_issues/1686_b_break_outer_box_deref_loan",
        says: &[("b>r2@L3:arrow", Gets("r2")), ("b@L10:dot", Ends("*b", Shared))],
        absent_marks: &["b@L6:dot"],
        lines: &[ReadOnly("b", 3, 10), Usable("b", 10, 11)],
        ..PROGRAM
    },
    // On None the borrow of first() ends, then r borrows v[0] on its own.
    Program {
        id: "rv3_issues/1686_c_let_else_unused_index_borrow",
        says: &[("v@L3:dot", Ends("v", Shared))],
        lines: &[Usable("v", 6, 7), Usable("v", 2, 3), Arrow("x3", "v", 6)],
        ..PROGRAM
    },
    // x's borrow of *b ends in each arm at its own row, before r's starts.
    Program {
        id: "rv3_issues/1686_d_match_arm_unused_deref_borrow",
        says: &[("b@L5:dot", Ends("*b", Shared)), ("b@L7:dot", Ends("*b", Shared)), ("b@L8:dot", Ends("*b", Shared))],
        lines: &[ReadOnly("b", 3, 5), Usable("b", 5, 6), Solid("b", 7, 14)],
        ..PROGRAM
    },
    // Every borrow of a let chain ends in the chain: v is free in the body.
    Program {
        id: "rv3_issues/1686_e_nested_let_chains_body",
        note: "the inner chain has conditions of its own, which `this path` doesn't tell",
        says: &[("v@L3:dot", Ends("v", Shared)), ("v@L4:dot", Sometimes(&Ends("v", Shared)))],
        absent_marks: &["v@L5:dot"],
        lines: &[Usable("v", 5, 8)],
        // Right: "When first returns Some, x2 now holds the immutable reference ..."
        ..PROGRAM
    },
    // x's borrow of *b ends where each branch no longer needs it.
    Program {
        id: "known_bugs/1686_match_unused_ref",
        note: "the first test's else has a condition: x.len() > 1 is false",
        says: &[("b@L9:dot", Sometimes(&Ends("*b", Shared))), ("b@L10:dot", Ends("*b", Shared))],
        lines: &[Usable("b", 10, 12), Usable("b", 16, 17), ReadOnly("b", 5, 7)],
        // Right: "When the comparison is false and x.len() > 1 is false on L9, ..."
        ..PROGRAM
    },
    // s moves into the closure on one path of the nested chain.
    Program {
        id: "known_bugs/1686_nested_chain",
        says: &[("s@L8:dot", NoUse("s")), ("v@L12:dot", Ends("v", Shared))],
        denies: &[("s@L14:dot", Drops("s"))],
        lines: &[Unusable("s", 13, 14), Unusable("s", 10, 11), Usable("v", 8, 14), NoNotch("s", 14)],
        ..PROGRAM
    },
    // One tuple holds an immutable borrow and a mutable one: each lender by its own kind.
    Program {
        id: "rv3_issues/1689_extend_mixed_tuple",
        says: &[("a@L6:dot", Ends("a", Shared)), ("b@L6:dot", Ends("b", Mutable))],
        lines: &[ReadOnly("a", 5, 6), Unusable("b", 5, 6), Usable("b", 6, 7), Arrow("v", "a", 6), Arrow("v", "b", 6)],
        ..PROGRAM
    },
    // v borrows the field s.0 itself, not only what it points to.
    Program {
        id: "rv3_issues/1689_extend_ref_field",
        note: "s.0's dot on L8 has no line, no words and no arrow",
        says: &[("s.0@L5:dot", Borrows("s.0", Shared)), ("s.0@L7:dot", Ends("s.0", Shared))],
        lines: &[ReadOnly("s.0", 5, 7), Solid("s.1", 3, 8), ReadOnly("x", 3, 7), NoLoneDot("s.0", 8)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1689_kept_field_loans",
        note: "packaged holds the borrow of item that ends here (assigning to item before L136 is E0506)",
        says: &[("s.0@L22:dot", Borrows("s.0", Shared)), ("s.0@L24:dot", Ends("s.0", Shared))],
        // slot_holder borrows the variable slot, not x behind it.
        absent_marks: &["x>slot_holder@L118:arrow"],
        // A holder keeps what its closure argument lent, each by its own kind and to its last use.
        lines: &[ReadOnly("s.0", 22, 24), Solid("s.1", 22, 25), Solid("p.1", 14, 17), Arrow("shelf", "p.0", 16), Arrow("dst", "p.0", 40), Arrow("dst", "extra", 40), ReadOnly("a", 48, 49), Unusable("b", 48, 49), Usable("b", 49, 52), Arrow("value", "a", 49), Arrow("value", "b", 49), Unusable("ignored", 57, 58), Usable("ignored", 58, 60), ReadOnly("shared", 66, 70), Usable("shared", 70, 72), Unusable("exclusive_b", 77, 79), Usable("exclusive_b", 79, 81), Arrow("moved", "exclusive_b", 79), Unusable("assigned", 89, 90), Usable("assigned", 90, 92), Arrow("replacement", "assigned", 90), Unusable("left", 101, 102), Unusable("right", 101, 102), Arrow("joined", "left", 102), Arrow("joined", "right", 102), Unusable("maybe", 109, 110), Arrow("maybe_ref", "maybe", 110), Arrow("slot", "slot_holder", 118), Unusable("slot", 118, 119), Arrow("item", "packaged.item", 134), Unusable("item", 134, 136), Arrow("element", "tuple.1", 139), Unusable("element", 139, 140), ReadOnly("both", 149, 150), ReadOnly("both", 151, 153), Arrow("separate", "both", 150), Arrow("same", "both", 153), Unusable("nested_item", 163, 164), Usable("nested_item", 164, 165), Arrow("nested.inner.0", "nested_item", 164), Unusable("new_item", 167, 168), Arrow("nested.inner.0", "new_item", 168)],
        known_wrong_lines: &[Arrow("packaged", "item", 136)],
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        ..PROGRAM
    },
    // Each closure gives back the reference it holds, not a reference to its own copy.
    Program {
        id: "rv3_issues/1691_move_and_named_closure",
        lines: &[ReadOnly("b", 4, 9), ReadOnly("a", 5, 9), Usable("b", 9, 10), Arrow("r2", "b", 9)],
        ..PROGRAM
    },
    // collect ends the borrow of w before the first pass: the body may change w.
    Program {
        id: "rv3_issues/1692_for_collect_through_shared_ref_b",
        says: &[("w@L7:dot", Ends("w", Shared)), ("w@L9:dot", Borrows("w", Mutable))],
        absent_marks: &["w@L11:dot"],
        lines: &[ReadOnly("w", 3, 7), Solid("w", 7, 12), SameLane("w", 7, 9)],
        ..PROGRAM
    },
    // self.a is free after collect; self.b stays borrowed over the loop.
    Program {
        id: "rv3_issues/1692_for_collect_two_fields_self",
        note: "in the loop self.b is borrowed, so `&mut *self` is E0502: self can't be used as a whole",
        says: &[("self.a@L4:dot", Ends("self.a", Shared))],
        lines: &[ReadOnly("self.b", 4, 7), Usable("self.b", 7, 8)],
        // Right: "self.b is borrowed. You can't change self as a whole."
        ..PROGRAM
    },
    // v is lent mutably up to collect, then immutably over the loop.
    Program {
        id: "rv3_issues/1692_for_collect_two_loans_one_place",
        says: &[("v@L3:dot", Ends("v", Mutable)), ("v@L3:dot", Borrows("v", Shared)), ("v@L6:dot", Ends("v", Shared))],
        lines: &[ReadOnly("v", 3, 6), Usable("v", 6, 7)],
        ..PROGRAM
    },
    // The caller gets a reference into *a or into *b: each stays lent on its own path.
    Program {
        id: "rv3_issues/1693_returned_first_mut",
        says: &[("a@L4:dot", Borrows("*a", Mutable)), ("b@L6:dot", Borrows("*b", Mutable))],
        denies: &[("a@L4:dot", Ends("*a", Either))],
        lines: &[Unusable("b", 7, 8), Unusable("a", 7, 8), Usable("a", 1, 4), Usable("b", 5, 6)],
        ..PROGRAM
    },
    // Two references into one Vec: the one that ends first doesn't free it.
    Program {
        id: "known_bugs/1694_nested_overlapping_loans",
        note: "maybe may still borrow mixed_v on both paths (drop(mixed_v) is E0505): mixed_x's borrow is the one that ends",
        says: &[
            ("mixed_v>maybe@L30:arrow", On("choose is true", &Borrows("mixed_v", Shared))),
            ("x17>v17@L23:arrow", Ends("v17", Shared)),
            ("v17@L26:dot", Ends("v17", Shared)),
        ],
        denies: &[("mixed_v@L35:dot", Ends("mixed_v", Either)), ("mixed_v@L36:dot", Ends("mixed_v", Either))],
        lines: &[ReadOnly("v17", 19, 26), Usable("v17", 26, 27), Unusable("s17", 25, 27)],
        // get's result carries the borrow into mixed_x. No name is proven for it here, so no end is told.
        ..PROGRAM
    },
];
