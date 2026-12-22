//! Programs 1 to 80 of the old tests' list.
//!
//! Each entry's comment says what the old tests of `corpus.rs` were about.
//! A `known_wrong` text is followed by what the figure should say instead.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // The slice taken from v is narrowed through itself: the one borrow of v
    // goes on to the write through the narrowed slice.
    Program {
        id: "known_bugs/1123_self_reslice",
        note: "a beginner can't know what `tracking` a reborrow is",
        must_contain: &[("v@L7:dot", "The mutable borrow of v ends here.")],
        must_not_contain: &[("slice@L6:dot", "no further direct uses")],
        lines: &[Unusable("v", 5, 7), Usable("slice", 5, 7), Usable("v", 7, 9)],
        // Right: "slice now holds a mutable reference to a part of the same Vec. v stays borrowed."
        known_wrong: &[("slice@L6:dot", "Reassigning slice ends tracking of this loan through the old reference.")],
        ..PROGRAM
    },
    // part() returns a copy of the reference in e, so dropping e doesn't end
    // the borrow of novel.
    Program {
        id: "known_bugs/1127_drop_struct_with_ref",
        must_contain: &[
            ("novel@L12:dot", "The immutable borrow of novel ends when the call in println! returns."),
            ("self.part@L5:dot", "The caller receives a copy of self.part"),
        ],
        must_not_contain: &[("e@L11:dot", "borrow of novel ends")],
        lines: &[ReadOnly("novel", 9, 12), Usable("p", 10, 12), Unusable("e", 11, 13)],
        ..PROGRAM
    },
    // s is moved in one arm and lent in the other: after the join it can't be used.
    Program {
        id: "known_bugs/1132_mut_borrow_vs_drop_arms",
        must_contain: &[("s@L11:dot", "s may have been moved out.")],
        lines: &[Dashed("s", 11, 14), Unusable("other", 11, 12), Usable("other", 12, 14), NoNotch("s", 14)],
        ..PROGRAM
    },
    // Both fields are moved out before the tuple is written: nothing is dropped there.
    Program {
        id: "known_bugs/1138_tuple_self_swap",
        must_contain: &[
            ("t.0@L5:dot", "t.0 receives the value moved from t.1."),
            ("t.1@L5:dot", "t.1 receives the value moved from t.0."),
        ],
        lines: &[NoNotch("t", 5), NoNotch("t.0", 5), NoNotch("t.1", 5), Arrow("t.0", "t.1", 5), Arrow("t.1", "t.0", 5)],
        ..PROGRAM
    },
    // The closure takes r by move, and push borrows the String behind it.
    Program {
        id: "known_bugs/1148_move_closure_mut_ref",
        must_contain: &[
            ("r@L7:dot", "push borrows the value behind the captured r mutably"),
            ("s@L8:dot", "The mutable borrow of s created for r ends when f returns."),
        ],
        lines: &[Unusable("s", 6, 8), Usable("s", 8, 11), Unusable("r", 7, 9)],
        ..PROGRAM
    },
    // A slice pattern's unused references end where they are made.
    Program {
        id: "known_bugs/1566_arm_ref_copy_end",
        note: "the [x2] arm has a name, and only one of the pattern's two names gets an arrow",
        must_contain: &[
            ("v@L17:dot", "The immutable borrow of v ends"),
            ("s@L19:dot", "The immutable borrow of s created for r ends"),
        ],
        must_not_contain: &[("v@L18:dot", "borrow of v")],
        lines: &[ReadOnly("s", 14, 19), Usable("v", 18, 20)],
        // Right: "When v has one element, x2 now holds an immutable reference."
        known_wrong: &[("x2@L14:dot", "On this path, x2 now holds an immutable reference.")],
        ..PROGRAM
    },
    // The fork on c isn't m's last use: only c's true branch is done with m.
    Program {
        id: "rv3_issues/1569_nested_return_other_arm_b",
        must_contain: &[
            ("s@L6:dot", "When b is true and c is true, the mutable borrow of s created for m ends here."),
            ("s@L11:dot", "When b is true and c is false, the mutable borrow of s created for m ends when push returns."),
        ],
        must_not_contain: &[("m@L6:dot", "last direct use")],
        lines: &[Unusable("s", 5, 6), Unusable("s", 10, 11), Usable("s", 13, 14)],
        ..PROGRAM
    },
    // The one-line else lends s and is done with it. r2 is a `&String`, also when it borrows from `&mut s`.
    Program {
        id: "rv3_issues/1572_oneline_else_end_order",
        must_contain: &[
            ("s@L4:dot", "In the else branch, the mutable borrow of s starts here (requires mut on s). In the else branch, the mutable borrow of s ends here."),
            ("r2@L4:dot", "In the else branch, r2 now holds an immutable reference."),
        ],
        must_not_contain: &[("r2@L4:dot", "receives a mutable reference"), ("s@L5:dot", "borrow of s ends")],
        lines: &[Usable("s", 4, 5), Usable("t", 3, 5)],
        ..PROGRAM
    },
    // m2 isn't used when c is true: its borrow ends on that path before s2 is read.
    Program {
        id: "rv3_issues/1572_oneline_if_end_order_b",
        must_contain: &[
            ("s2@L4:dot", "The mutable borrow of s2 created for m2 ends here on both paths."),
            ("s2@L4:dot", "When c is true, the immutable borrow of s2 ends when len returns."),
        ],
        lines: &[Unusable("s2", 3, 4), Usable("s2", 4, 5)],
        ..PROGRAM
    },
    // r's first borrow ends on each path at its own row; the new one at once.
    Program {
        id: "rv3_issues/1580_repoint_else_if_dead_old_b",
        must_contain: &[
            ("s@L4:dot", "When r.is_empty() is true, the immutable borrow of s created for r ends here."),
            ("s@L6:dot", "When r.is_empty() is false, the immutable borrow of s created for r ends here."),
            ("t@L5:dot", "The immutable borrow of t ends here."),
        ],
        // r's line runs from L5 to L6, and ends in a dot without words.
        lines: &[ReadOnly("s", 2, 4), Usable("t", 6, 9), Arrow("r", "t", 5)],
        ..PROGRAM
    },
    // The field's old borrow lasts as long as h: s is free after the last read.
    Program {
        id: "known_bugs/1580_repoint_later_use",
        note: "h.r's two borrows of s get the same sentence twice",
        must_contain: &[("s@L22:dot", "When c is true, the immutable borrow of s ends when the call in println! returns.")],
        must_not_contain: &[("h.r@L22:dot", "borrow of s")],
        absent_marks: &["h.r>s@L22:arrow"],
        lines: &[Arrow("h.r", "t", 22), ReadOnly("s", 21, 22), Usable("s", 22, 23), Usable("t", 22, 23)],
        // Right: "h.r's old and its new borrow of s end here."
        known_wrong: &[("s@L64:dot", "The immutable borrow of s for h.r ends here. The immutable borrow of s for h.r ends here.")],
        ..PROGRAM
    },
    // binding takes a reference into opt only for Some. On None nothing is dropped.
    Program {
        id: "rv3_issues/1581_letelse_ref_mut_then_if",
        must_contain: &[
            ("opt>binding@L4:arrow", "When Rust matches Some, binding receives a mutable reference to the String in opt."),
            ("opt@L3:dot", "None has no fields to drop."),
        ],
        must_not_contain: &[("opt@L3:dot", "Its resource is dropped")],
        lines: &[NoNotch("opt", 3), Unusable("opt", 3, 4), Usable("opt", 4, 6), Notch("opt", 6)],
        ..PROGRAM
    },
    // r and r2 both borrow s. r2's borrow ends at the end of each branch, r's after them.
    Program {
        id: "known_bugs/1581_nested_shared_ends",
        note: "s stays borrowed for r on both paths, and r2's borrow is the one that ends: \
               drop(s) in any branch is E0505 because of r",
        must_contain: &[
            ("s@L10:dot", "the immutable borrow of s created for r2 ends when len returns."),
            ("s@L12:dot", "The immutable borrow of s created for r ends"),
        ],
        lines: &[ReadOnly("s", 5, 12), Usable("s", 12, 13), Usable("r", 15, 16)],
        known_wrong: &[
            // Right: "In the branch where a is true, the immutable borrow of s through r2 ends. s stays borrowed through r."
            ("s@L7:dot", "The immutable borrow of s ends when a is true and continues when a is false."),
            // Right: "In the branch where b is true, the immutable borrow of s through r2 ends. s stays borrowed through r."
            ("s@L8:dot", "The immutable borrow of s ends when b is true and continues when b is false."),
        ],
        ..PROGRAM
    },
    // x may or may not hold a value at each of these rows: a write or an exit
    // drops it only if it does.
    Program {
        id: "known_bugs/1582_maybe_held_assign_move_join",
        must_contain: &[
            ("x@L79:dot", "drops x only if it still holds a value"),
            ("x@L117:dot", "drops x only if it still holds a value"),
            ("x@L119:dot", "drops x only if it still holds a value"),
        ],
        must_not_contain: &[("x@L78:dot", "holds nothing"), ("x@L79:dot", "Its resource is dropped")],
        lines: &[Dashed("x", 73, 74), Dashed("x", 78, 80), Dashed("x", 115, 116), Dashed("x", 123, 124), NoNotch("x", 79)],
        ..PROGRAM
    },
    // a is never read: s is free again before the nested if.
    Program {
        id: "rv3_issues/1585_unused_ref_binding_nested_return",
        must_contain: &[
            ("s@L4:dot", "the immutable borrow of s created for a ends here."),
            ("o@L9:dot", "nothing is left to drop"),
        ],
        lines: &[Usable("s", 4, 9), Notch("s", 5), Notch("x3", 5), NoNotch("o", 5), NoNotch("o", 9)],
        ..PROGRAM
    },
    // The return on L16 drops the String that moved into x3: not a write of a new value.
    Program {
        id: "known_bugs/1585_unused_ref_binding_nested_return",
        must_contain: &[("x3@L16:dot", "When matching Some and c is true, x3 goes out of scope. Its resource is dropped.")],
        must_not_contain: &[("x3@L16:dot", "receives")],
        lines: &[Notch("x3", 16), Dashed("o2", 42, 43)],
        ..PROGRAM
    },
    // r's borrow ends in the test, before the branch that moves s.
    Program {
        id: "rv3_issues/1586_repoint_after_if_cond_read",
        must_contain: &[
            ("s@L3:dot", "The immutable borrow of s created for r ends when is_empty returns."),
            ("s@L5:dot", "This write runs no destructor for s."),
        ],
        must_not_contain: &[("s@L3:dot", "When r.is_empty() is true")],
        lines: &[ReadOnly("s", 2, 3), Solid("s", 3, 4), Solid("s", 5, 6), NoNotch("s", 5)],
        ..PROGRAM
    },
    // s is assigned in a loop that may not run, then on one path of each if.
    Program {
        id: "known_bugs/1587_loop_two_conditionals",
        must_contain: &[("s@L13:dot", "drops s only if it still holds a value")],
        must_not_contain: &[("s@L12:dot", "no value yet")],
        lines: &[Solid("s", 13, 14), Dashed("s", 11, 13), Dashed("s", 14, 16), Dashed("s", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1587_maybe_held_reassign_after_loop",
        note: "the row stands after the loop, so every path there has left it",
        must_contain: &[("s@L22:dot", "drops s only if it still holds a value")],
        must_not_contain: &[("s@L25:dot", "every path")],
        lines: &[Dashed("s", 24, 25), Dashed("s", 20, 22), Solid("s", 22, 23), NoNotch("s", 22)],
        // Right: "When d is true, s now owns the new String."
        known_wrong: &[("s@L22:dot", "When the iterator ends and d is true, s now owns")],
        ..PROGRAM
    },
    // h.r is written while h is still used: s stays borrowed up to that use.
    Program {
        id: "known_bugs/1588_field_repoint_in_arm",
        note: "both borrows of t end on L21, and nothing says which one the first sentence means",
        must_contain: &[
            ("s@L49:dot", "When c is true, the immutable borrow of s ends when the call in println! returns."),
            ("s@L50:dot", "In the else branch, the immutable borrow of s ends here."),
        ],
        must_not_contain: &[("h.r@L48:dot", "reference to s")],
        lines: &[ReadOnly("s", 48, 49), Usable("s", 21, 22), Usable("t", 21, 22), Usable("s", 49, 50)],
        // Right: "h.r's old borrow of t and its new one end here."
        known_wrong: &[("t@L21:dot", "The immutable borrow of t ends here. The immutable borrow of t for h.r ends here.")],
        ..PROGRAM
    },
    // *b may have been moved out: the write drops it only if it is still there,
    // and always frees the old Box.
    Program {
        id: "rv3_issues/1590_box_rebox_in_arm",
        must_contain: &[("b@L7:dot", "drops *b only if it still holds a value")],
        must_not_contain: &[("b@L7:dot", "This write runs no destructor")],
        lines: &[Dashed("b", 5, 6), Dashed("b", 8, 9), Notch("b", 7), Notch("s", 5)],
        ..PROGRAM
    },
    // A let-else on one line: what its pattern moves, it moves only for Some.
    Program {
        id: "known_bugs/1594_let_else_one_line_binds_at_join",
        note: "drop takes t for Some; only None drops t at this dot",
        must_contain: &[
            ("p@L41:dot", "you can't use p as a whole"),
            ("p>a@L41:arrow", "When Rust matches Some, move from the first field of the Some part of p to a."),
            ("o>x@L56:arrow", "When Rust matches Some, copy from the Some part of o to x."),
            ("t@L56:dot", "When Rust matches None, t goes out of scope. Its resource is dropped."),
        ],
        lines: &[Dashed("p", 41, 43), NoNotch("p", 43), Usable("o", 56, 58)],
        // A path arrives at t's dot and drops nothing there.
        known_wrong_lines: &[NoNotch("t", 56)],
        ..PROGRAM
    },
    // Fields moved out one by one: the other fields can still be read.
    Program {
        id: "known_bugs/1595_struct_arm_parts_moved",
        note: "the sentence starts with a small letter",
        must_contain: &[
            ("op@L202:dot", "Nothing is left to drop."),
            ("aj@L236:dot", "Rust drops aj.b. aj.a was moved out."),
        ],
        must_not_contain: &[("de@L264:dot", "de.a was moved out")],
        lines: &[
            Usable("aj.a", 231, 235), Dashed("op.opt", 201, 202), Arrow("sl.a", "drop", 240), Arrow("jl.a", "drop", 272),
            // The compiler rejects a read of de.a even after an else that never runs.
            Dashed("de.a", 262, 264), Usable("de.b", 262, 264), Dashed("jl.a", 272, 274),
        ],
        // Right: "The String in op.opt may ..."
        known_wrong: &[("op@L201-202:line", "the String in op.opt may")],
        ..PROGRAM
    },
    // A call that takes `&mut` and gives back `&` keeps text mutably borrowed
    // while its result is used.
    Program {
        id: "known_bugs/1596_downgraded_arm_loan",
        must_contain: &[
            ("text@L25:dot", "When c is true, the mutable borrow of text ends when len returns."),
            ("result@L24:dot", "result now holds an immutable reference"),
        ],
        must_not_contain: &[
            ("result@L25:dot", "mutable borrow"),
            ("result>text@L25:arrow", "borrowed by result"),
        ],
        absent_marks: &["data@L38:dot", "third>data@L38:arrow"],
        lines: &[Unusable("text", 24, 25), Usable("text", 25, 26), Unusable("data", 33, 40), Usable("data", 40, 41)],
        ..PROGRAM
    },
    // as_mut borrows o again only after x's borrow has ended.
    Program {
        id: "rv3_issues/1597_letchain_call_read_order",
        note: "nothing on the page is about whether a call returns: m is made, and never used",
        must_contain: &[("o@L3:dot", "When Rust matches Some, the immutable borrow of o ends when len returns. When matching Some and x.len() > 1, the call needs a mutable reference to o (requires mut on o).")],
        // Right: "There are no further direct uses of this reference in m."
        known_wrong: &[("m@L3:dot", "if the call returns, the function never uses the reference it puts in m.")],
        ..PROGRAM
    },
    // o's String moved on one of three paths: o can't be used after the join.
    Program {
        id: "rv3_issues/1598_else_if_let_implicit_else",
        must_contain: &[
            ("o@L3:dot", "When a is false and matching Some, moving the String in o out"),
            ("o@L5:dot", "you can't use it as a whole"),
        ],
        lines: &[Dashed("o", 5, 7), NoNotch("o", 7), Notch("x", 5)],
        ..PROGRAM
    },
    // The same, with r2's borrow of s ending on each path while r's goes on.
    Program {
        id: "rv3_issues/1598_else_if_let_implicit_else_b",
        note: "s stays borrowed for r on every path (drop(s) after the if is E0505). r2's borrow ends on each",
        must_contain: &[
            ("s@L7:dot", "the immutable borrow of s created for r2 ends when len returns."),
            ("s@L9:dot", "The immutable borrow of s created for r ends"),
        ],
        lines: &[ReadOnly("s", 3, 9), Usable("s", 9, 10), Dashed("o", 8, 10)],
        known_wrong: &[
            // Right: "In the branch where a is true, the immutable borrow of s through r2 ends. s stays borrowed through r."
            ("s@L5:dot", "The immutable borrow of s ends when a is true and continues when a is false."),
            // Right: "In the None branch, the immutable borrow of s through r2 ends. s stays borrowed through r."
            ("s@L8:dot", "The immutable borrow of s ends for None and continues for Some."),
        ],
        ..PROGRAM
    },
    // h.r may come from s or t, and is written with &t: all three borrows end there.
    Program {
        id: "rv3_issues/1604_field_repoint_two_lender_straight",
        note: "both borrows of t end here, and nothing says which one the first sentence means",
        must_contain: &[("s@L10:dot", "The immutable borrow of s ends here.")],
        lines: &[ReadOnly("s", 8, 10), ReadOnly("t", 8, 10), Usable("s", 10, 11), Usable("t", 10, 11), Arrow("h.r", "s", 10), Arrow("h.r", "t", 10)],
        // Right: "h.r's old borrow of t and its new one end here."
        known_wrong: &[("t@L10:dot", "The immutable borrow of t ends here. The immutable borrow of t for h.r ends here.")],
        // h.r's dot on L11 has no line, no words and no arrow.
        known_wrong_lines: &[NoLoneDot("h.r", 11)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1604_field_two_lender_repoint",
        must_contain: &[
            ("h.r@L21:dot", "h.r receives an immutable reference to t."),
            ("s@L73:dot", "The mutable borrow of s ends when push returns."),
            ("t@L73:dot", "The mutable borrow of t ends when push returns."),
            ("s@L80:dot", "The immutable borrow of s for a in longest ends here. The immutable borrow of s for b in longest ends here."),
        ],
        // After the write h.r points to u: no arrow says it gives back s or t.
        absent_marks: &["h.r>s@L73:arrow", "h.r>t@L73:arrow"],
        lines: &[Arrow("h.r", "s", 64), Arrow("h.r", "t", 64), Arrow("h.r", "u", 73), Unusable("s", 70, 73), Unusable("t", 70, 73), Usable("s", 73, 74)],
        ..PROGRAM
    },
    // x and rest both borrow v: v is free after the last use of either, before the return.
    Program {
        id: "rv3_issues/1606_two_bindings_one_arm_dot",
        note: "the row closes the arm for a nonempty slice whose x isn't empty; `this path` doesn't say so",
        must_contain: &[
            ("v@L5:dot", "When the L3 slice is nonempty, the immutable borrow of v ends when is_empty returns."),
            ("v@L6:dot", "When the L3 slice is empty, the immutable borrow of v ends here."),
        ],
        must_not_contain: &[("rest@L3:dot", "borrow of v ends")],
        lines: &[ReadOnly("v", 3, 5), Usable("v", 5, 8), Notch("v", 5), Notch("s", 5)],
        // Right: "When the L3 slice is nonempty and x.is_empty() is false, x goes out of scope."
        known_wrong: &[("x@L6:dot", "On this path, x goes out of scope.")],
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        known_wrong_attributes: &["↩@L7:fn:output"],
        ..PROGRAM
    },
    // A return inside a loop: s2 is given back there, and again after the push.
    Program {
        id: "rv3_issues/1617_return_in_loop_before_push",
        note: "only one way leads to the rows after the loop, so their condition says nothing",
        must_contain: &[
            ("s2@L6:dot", "When vr.is_empty() is true, the immutable borrow of s2 ends here. When vr.is_empty() is true, s2 goes out of scope. Its resource is dropped."),
            ("s2@L10:dot", "the immutable borrow of s2 ends when push returns."),
        ],
        lines: &[ReadOnly("s2", 4, 10), Usable("s2", 10, 12), Usable("s3", 3, 12), Notch("s2", 6), Notch("vr", 6)],
        // Right: "r2 now holds an immutable reference."
        known_wrong: &[("r2@L9:dot", "When vr.is_empty() is false, r2 now holds an immutable reference.")],
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        known_wrong_attributes: &["↩@L11:fn:output"],
        ..PROGRAM
    },
    // push(r.len()): the argument is read before push borrows *r.
    Program {
        id: "known_bugs/1621_two_phase_reborrow",
        must_contain: &[
            ("r@L16:dot", "Until the call starts, r.len() can read *r"),
            ("a@L22:dot", "The mutable borrow of a created for q ends when push returns."),
            ("b@L22:dot", "The mutable borrow of b ends when push returns."),
        ],
        lines: &[Unusable("a", 21, 22), Usable("a", 22, 24), Usable("b", 22, 24), Unusable("v", 15, 17)],
        ..PROGRAM
    },
    // f() calls f and moves it. The value it gives back is a String, not f.
    Program {
        id: "rv3_issues/1623_call_fnonce_param_tail",
        must_contain: &[("f>caller@L2:arrow", "The call to f supplies this function's return value."), ("f@L2:dot", "You can't use f.")],
        must_not_contain: &[("f>caller@L2:arrow", "Move from f")],
        lines: &[Unusable("f", 2, 3), NoNotch("f", 3)],
        ..PROGRAM
    },
    // r can be given a new target while a still borrows the old one.
    Program {
        id: "rv3_issues/1625_repoint_with_live_reborrow",
        must_contain: &[("x@L8:dot", "The mutable borrow of x created for r ends here."), ("r@L6:dot", "r receives a mutable reference to y.")],
        absent_marks: &["x@L6:dot"],
        lines: &[Unusable("r", 5, 6), Usable("r", 6, 7), Unusable("x", 4, 8), Usable("x", 8, 9)],
        ..PROGRAM
    },
    // The write through r drops a's old String and stores a new one: nothing moves out of a.
    Program {
        id: "rv3_issues/1626_let_else_repoint_return",
        note: "a is written through r while it is borrowed, and free after that",
        must_contain: &[
            ("r@L9:dot", "Rust drops the old value in *r before replacing it."),
            ("a@L5:dot", "When Rust matches None, the mutable borrow of a created for r ends here."),
        ],
        must_not_contain: &[("r@L9:dot", "r acquires"), ("a@L9:dot", "moved out")],
        lines: &[Unusable("a", 4, 5), Usable("a", 9, 10), Usable("b", 8, 10)],
        // Right: "This writes a new value to a through r. Then the mutable borrow of a ends."
        known_wrong: &[("a@L9:dot", "the mutable borrow of a created for r ends here. This writes a new value to a through r.")],
        ..PROGRAM
    },
    // The arm that returns doesn't reach the write: only left and right may be borrowed there.
    Program {
        id: "known_bugs/1626_repoint_return_let_else",
        note: "`tracking` is the compiler's word: what ends is a borrow of left or of right",
        must_contain: &[("left@L23:dot", "In the _ arm, the mutable borrow of left created for cursor ends here.")],
        absent_marks: &["leaving@L28:dot", "cursor>leaving@L28:arrow"],
        lines: &[Unusable("left", 19, 20), Unusable("left", 27, 28), Unusable("right", 27, 28), Solid("leaving", 27, 29), Solid("left", 28, 29)],
        // Right: "If cursor holds a reference to left, that borrow ends here."
        known_wrong: &[("left@L28:dot", "The checker stops tracking a possible mutable borrow of left")],
        ..PROGRAM
    },
    // What a closure takes: r by move, s.r by a borrow that lets nobody else use it, k by copy.
    Program {
        id: "known_bugs/1627_closure_captures_review",
        note: "g changes n through s.r. `unique borrow` is the compiler's name for that access",
        must_contain: &[
            ("f>f@L32:arrow", "Copy from f to the closure call."),
            ("f>f@L33:arrow", "Copy from f to the closure call."),
        ],
        must_not_contain: &[("s@L25-29:line", "borrow of s"), ("r@L21:dot", "move from the value behind"), ("s.r@L26:dot", "borrows the captured s.r mutably")],
        lines: &[Unusable("s.r", 25, 29), Unusable("n", 24, 29), Usable("n", 29, 34), Usable("f", 31, 34)],
        // Right: "g takes mutable access through s.r, so nothing else can use s.r until g's last use."
        known_wrong: &[("s.r>g@L25:arrow", "The closure takes a unique borrow of s.r.")],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1627_closure_unique_capture",
        note: "an immutable borrow lets others read r. This one doesn't: println!(\"{}\", r) while the closure lives is E0501. \
               `unique borrow` is the compiler's name for it",
        must_not_contain: &[("r>f@L14:arrow", "mutable reference to r")],
        lines: &[Unusable("r", 14, 18), Usable("r", 18, 19), Unusable("n", 13, 22), Usable("n", 22, 24)],
        known_wrong: &[
            // Right: "f takes mutable access through r, so nothing else can use r until f's last use."
            ("r>f@L14:arrow", "The closure takes a unique borrow of r."),
            // Right: "f's access through r ends when f returns."
            ("r@L18:dot", "The unique borrow of r ends when f returns."),
            // Right: "The closure takes mutable access through r and is passed to apply."
            ("r@L19:dot", "unique immutable borrow"),
        ],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1627_closure_unique_capture_of_mut_ref",
        note: "`unique borrow` is the compiler's name for the closure's access",
        must_not_contain: &[("r@L4:dot", "immutable borrow")],
        lines: &[Unusable("r", 4, 8), Unusable("n", 3, 8), Usable("n", 8, 9)],
        known_wrong: &[
            // Right: "f takes mutable access through r, so nothing else can use r until f's last use."
            ("r>f@L4:arrow", "The closure takes a unique borrow of r."),
            // Right: "f's access through r ends when f returns."
            ("r@L8:dot", "The unique borrow of r ends when f returns."),
        ],
        ..PROGRAM
    },
    // &Ok(1) lives as long as the program: r borrows from no variable.
    Program {
        id: "rv3_issues/1630_promoted_ok_in_if_arm",
        must_contain: &[("r@L3:dot", "r holds an immutable reference once the let ends on L6."), ("r@L5:dot", "r holds an immutable reference once the let ends on L6.")],
        must_not_contain: &[("r@L7:dot", "borrow of Ok")],
        lines: &[Dashed("r", 3, 4), Dashed("r", 5, 6), Usable("r", 6, 7)],
        ..PROGRAM
    },
    // v keeps a borrow of one field: the other can be written meanwhile.
    Program {
        id: "known_bugs/1632_extend_field_loan",
        must_contain: &[("p.0@L12:dot", "The immutable borrow of p.0 starts here."), ("p.0@L14:dot", "The immutable borrow of p.0 ends here.")],
        must_not_contain: &[("p.1@L13:dot", "borrow"), ("p2.0@L60-61:line", "moved out")],
        lines: &[ReadOnly("p.0", 12, 14), Solid("p.1", 12, 14), Solid("q.b", 21, 23), ReadOnly("q.a", 21, 23), Unusable("t.0", 30, 31), Usable("t.1", 30, 31), Unusable("p2.0", 60, 61), Arrow("z", "p2.0", 61)],
        ..PROGRAM
    },
    // r may point to a or to b: both are borrowed until it is read.
    Program {
        id: "rv3_issues/1634_unwrap_or_else_closure_ref",
        note: "assigning to b before L6 is E0506 as well: r may hold the closure's reference to b",
        must_contain: &[
            ("b@L5:dot", "The closure borrows b immutably and is passed to unwrap_or_else."),
            ("a@L6:dot", "The immutable borrow of a ends here."),
            ("b@L6:dot", "The immutable borrow of b ends here."),
        ],
        lines: &[ReadOnly("a", 4, 6), ReadOnly("b", 5, 6), Usable("b", 6, 7), Arrow("r", "a", 6)],
        known_wrong_lines: &[Arrow("r", "b", 6)],
        ..PROGRAM
    },
    // d's drop writes through its reference: n is borrowed up to the drop, also on the return.
    Program {
        id: "rv3_issues/1637_drop_holder_return",
        must_contain: &[("n@L12:dot", "the mutable borrow of n ends when drop returns."), ("n@L10:dot", "borrow of n")],
        absent_marks: &["n@L9:dot"],
        lines: &[Unusable("n", 7, 12), Usable("n", 12, 13), Unusable("d", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1637_drop_holder_return",
        note: "guard is dropped at both returns, so value's borrow ends at L33 as at L36",
        must_contain: &[
            ("n2@L22:dot", "When ? takes the early exit, the mutable borrow of n2 ends"),
            ("n2@L23:dot", "the mutable borrow of n2 ends when drop returns."),
        ],
        absent_marks: &["value@L37:dot", "guard@L37:dot", "guard.0@L37:dot"],
        lines: &[Unusable("n2", 21, 23), Usable("n2", 23, 25), Unusable("value", 30, 36)],
        // Right: "In the else branch, the mutable borrow of value ends when guard is dropped." and the same on L33.
        known_wrong: &[("value@L36:dot", "The mutable borrow of value ends here.")],
        // value's line ends at the returns. Nothing leads to this dot.
        known_wrong_marks: &["value@L38:dot"],
        ..PROGRAM
    },
    // `match &mut r` borrows r itself: r isn't moved, and can be used after it.
    Program {
        id: "known_bugs/1638_borrow_ref_scrutinee",
        must_contain: &[
            ("r>s@L7:arrow", "The mutable borrow of r starts here"),
            ("r@L8:dot", "The mutable borrow of r ends here."),
            ("r>shared@L11:arrow", "The immutable borrow of r starts here."),
        ],
        must_not_contain: &[("r>s@L7:arrow", "Move from")],
        lines: &[Unusable("r", 7, 8), Usable("r", 8, 11), ReadOnly("r", 11, 12), Unusable("r", 14, 15), Unusable("r", 17, 18), Unusable("r", 21, 22)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1638_chain_ref_scrutinee",
        must_contain: &[
            ("reference>link@L7:arrow", "The mutable borrow of reference starts here"),
            ("reference@L8:dot", "When check is true, the mutable borrow of reference ends here."),
            ("reference@L7:dot", "When check is false, the mutable borrow of reference ends here."),
        ],
        must_not_contain: &[("reference>link@L7:arrow", "Move from")],
        lines: &[Unusable("reference", 7, 8), Usable("reference", 9, 10), Unusable("value", 6, 10)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1638_match_mut_ref_of_ref_var",
        must_contain: &[("r>s@L4:arrow", "The mutable borrow of r starts here"), ("r@L5:dot", "The mutable borrow of r ends here.")],
        must_not_contain: &[("r>s@L4:arrow", "Move from")],
        lines: &[Unusable("r", 4, 5), Usable("r", 5, 7), Unusable("n", 3, 7), Usable("n", 7, 8)],
        ..PROGRAM
    },
    // `(*b)?` moves the Result out of the Box: the exit only frees the Box.
    Program {
        id: "rv3_issues/1639_try_box_deref",
        note: "L5 is reached by only one way, and the exit on L3 has been told there",
        must_contain: &[("b@L3:dot", "The ? operator receives the value moved from *b."), ("b@L3:dot", "Rust runs the Box destructor for b here.")],
        must_not_contain: &[("b@L3:dot", "drops *b")],
        lines: &[Dashed("b", 3, 5), Notch("b", 3), Notch("b", 5)],
        // Right: "Rust frees b's Box here. b goes out of scope."
        known_wrong: &[("b@L5:dot", "When ? succeeds")],
        ..PROGRAM
    },
    // A return between the join and the write: s may or may not hold a value at both.
    Program {
        id: "known_bugs/1643_join_before_return",
        note: "a drop flag is the compiler's bookkeeping, not something in the program",
        must_contain: &[
            ("s@L8:dot", "drops s only if it still holds a value"),
            ("s@L16:dot", "drops s only if it still holds a value"),
            ("x@L23:dot", "drops x only if it still holds a value"),
        ],
        lines: &[Dashed("s", 6, 8), Dashed("s", 14, 16), Dashed("x", 21, 23), NoNotch("s", 7), NoNotch("s", 8), NoNotch("x", 22), NoNotch("x", 23)],
        // Right: "When c is false, Rust drops s's old value only if s still holds one."
        known_wrong: &[("s@L8:dot", "Rust checks a drop flag")],
        ..PROGRAM
    },
    // u is read in both inner branches of the 1 arm, and never in the other arm.
    Program {
        id: "rv3_issues/1648_match_reborrow_inner_if_reads",
        must_contain: &[
            ("u@L6:dot", "When n == 1 and d is true, this is the last direct use of the reference in u."),
            ("r@L11:dot", "For values other than 1, the immutable borrow of *r created for u ends here."),
        ],
        lines: &[ReadOnly("r", 2, 3), Usable("u", 4, 6), Usable("r", 11, 12)],
        ..PROGRAM
    },
    // Both arms give r a new target: a's borrow has ended before the if.
    Program {
        id: "rv3_issues/1658_repoint_both_arms_dead_old",
        note: "the same end is told twice, once for `d is false` and once for every path",
        must_contain: &[("b@L11:dot", "When d is true, the immutable borrow of b created for q ends here."), ("a@L5:dot", "The immutable borrow of a created for r ends here."), ("b@L13:dot", "the immutable borrow of b created for q ends when len returns.")],
        absent_marks: &["r>a@L7:arrow", "r>a@L9:arrow"],
        lines: &[Usable("a", 5, 14), ReadOnly("b", 4, 13), Usable("b", 13, 14)],
        // Right: "When d is false, the immutable borrow of b created for r ends when len returns."
        known_wrong: &[("b@L12:dot", "of b here. The checker stops tracking")],
        ..PROGRAM
    },
    // v may hold a borrow made with `&mut` or one made with `&`, or a value that borrows nothing.
    Program {
        id: "known_bugs/1662_arm_loan_kinds",
        must_contain: &[
            ("s@L10:dot", "In the 1 arm, the mutable borrow of s ends here. The immutable borrow of s starts here."),
            ("s@L11:dot", "In the _ arm, the mutable borrow of s ends here."),
            ("a@L23:dot", "The mutable borrow of a ends when the call in println! returns."),
        ],
        must_not_contain: &[("late@L54:dot", "copy of x"), ("fixed>v@L11:arrow", "borrow of s"), ("r@L7:dot", "r now holds a mutable reference")],
        lines: &[Unusable("a", 18, 23), Usable("a", 23, 24), ReadOnly("b", 22, 23), Arrow("w", "b", 23), Arrow("o", "d", 35), Arrow("o", "e", 35)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1662_arms_mixed_kinds_one_lender",
        note: "a beginner can't know what `reborrowing` and `tracking` are",
        must_contain: &[("s@L4:dot", "In the else branch, the mutable borrow of s ends here. The immutable borrow of s starts here."), ("r@L3:dot", "r gets an immutable reference")],
        lines: &[Unusable("s", 3, 5), Usable("s", 5, 6), Arrow("v", "s", 5)],
        known_wrong: &[
            // Right: "r now holds an immutable reference to s. s stays mutably borrowed."
            ("r@L3:dot", "Rust stops tracking the reborrow separately."),
            // Right: "The borrow of s ends when the call in println! returns."
            ("s@L5:dot", "The checker stops tracking a possible mutable borrow of s here. The checker stops tracking a possible immutable borrow of s here."),
        ],
        ..PROGRAM
    },
    // w may hold a reference to a or to b, and holds one to c.
    Program {
        id: "rv3_issues/1662_cond_tuple_element_lenders",
        must_contain: &[("b@L8:dot", "In the else branch, the immutable borrow of b starts here."), ("a@L9:dot", "The mutable borrow of a ends")],
        must_not_contain: &[("c@L8:dot", "In the else branch")],
        lines: &[Unusable("a", 6, 9), ReadOnly("b", 8, 9), ReadOnly("c", 8, 9), Arrow("w", "a", 9), Arrow("w", "b", 9), Arrow("w", "c", 9)],
        ..PROGRAM
    },
    // o9 holds a `&String` on both paths, though a9 was lent with `&mut`.
    Program {
        id: "rv3_issues/1665_branch_downgrade_in_some",
        must_contain: &[("a9@L5:dot", "When flag is true, the mutable borrow of a9 starts here"), ("o9@L5:dot", "the Some payload of o9 receives an immutable reference to e9.")],
        must_not_contain: &[("o9@L5:dot", "mutable reference to a9"), ("o9@L6:dot", "mutable borrow of a9")],
        lines: &[Unusable("a9", 5, 6), ReadOnly("e9", 5, 6), Arrow("o9", "a9", 6), Arrow("o9", "e9", 6)],
        ..PROGRAM
    },
    // p.b is lent while p.a is moved out: each field has its own line.
    Program {
        id: "rv3_issues/1666_struct_last_field_moved_in_every_arm_b",
        note: "p.a's dot on L6 stands alone: it has no line, no words and no arrow",
        must_contain: &[("p@L4:dot", "you can't use p as a whole"), ("p@L6:dot", "Rust drops p.b. p.a was moved out.")],
        lines: &[Usable("p.a", 3, 4), Unusable("p.a", 4, 6), Unusable("p.b", 3, 5), Usable("p.b", 5, 6), Unusable("p", 3, 5)],
        known_wrong_lines: &[NoLoneDot("p.a", 6)],
        ..PROGRAM
    },
    // Three statements on one line: a's borrow ends, then b's starts and ends.
    Program {
        id: "rv3_issues/1668_repoint_read_oneline",
        must_contain: &[
            ("a@L6:dot", "The immutable borrow of a created for r ends when len returns."),
            ("b@L6:dot", "The immutable borrow of b starts here. The immutable borrow of b ends when is_empty returns."),
            ("r@L6:dot", "This is the last direct use of the current reference in r before reassignment."),
        ],
        lines: &[ReadOnly("a", 4, 6), Usable("a", 6, 7), Usable("b", 6, 7), Arrow("r", "a", 6), Arrow("r", "b", 6)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1669_oneline_in_arm_end_order",
        must_contain: &[
            ("r@L4:dot", "r now holds an immutable reference."),
            ("s@L4:dot", "When c is true, the immutable borrow of s created for r ends when len returns."),
            ("s@L5:dot", "When c is true, the mutable borrow of s created for m ends when push returns."),
        ],
        must_not_contain: &[("s@L4:dot", "borrow of s created for m ends")],
        lines: &[Unusable("s", 4, 5), Usable("s", 5, 6), Usable("m", 4, 5)],
        ..PROGRAM
    },
    // Both fields move out of r on one path only; x's and y's old values are dropped.
    Program {
        id: "rv3_issues/1674_destructure_assign_in_arm",
        must_contain: &[
            ("x@L4:dot", "Rust drops the old value in x before replacing it."),
            ("x@L4:dot", "x receives the value moved from r.a."),
            ("r@L6:dot", "Rust drops r.a only if it still holds a value."),
        ],
        lines: &[Notch("x", 4), Notch("y", 4), Dashed("r.a", 5, 6), Dashed("r.b", 5, 6), NoNotch("r", 6)],
        ..PROGRAM
    },
    // (z, 1) moves z on every path, whether or not the pattern matches.
    Program {
        id: "rv3_issues/1674_tuple_scrutinee_moves_whole",
        note: "the arm has a condition of its own, which `this path` doesn't tell",
        must_contain: &[("z>(temporary)@L2:arrow", "Move from z to the first field of a temporary tuple."), ("z@L2:dot", "You can't use z.")],
        must_not_contain: &[("z>(temporary)@L2:arrow", "On this path"), ("z@L5:dot", "Its resource is dropped")],
        lines: &[Unusable("z", 2, 5), NoNotch("z", 5), Usable("c", 2, 4), Notch("c", 4)],
        // Right: "When the tuple matches (Some, 0), c now owns a String."
        known_wrong: &[("c@L2:dot", "On this path, c now owns a String.")],
        ..PROGRAM
    },
    // h has a Drop: b stays borrowed until the old H is dropped at the write.
    Program {
        id: "rv3_issues/1677_drop_holder_reassign_if",
        note: "h is written after the if, on L15: inside the branches h.0 is still b's reference, and drop(b) is E0505",
        must_contain: &[("h@L15:dot", "Rust drops the old value in h before replacing it."), ("b@L15:dot", "The immutable borrow of b ends here.")],
        absent_marks: &["b@L10:dot"],
        lines: &[ReadOnly("b", 9, 15), Usable("b", 15, 17), Notch("h", 15), Arrow("h.0", "b", 15)],
        known_wrong: &[
            // Right, on L15: "h.0 now holds an immutable reference to a."
            ("h.0@L10:dot", "When c is true, h.0 receives an immutable reference to *r. In the else branch, h.0 receives an immutable reference to a."),
            // Right: "h now holds an H."
            ("h@L15:dot", "h now holds a H."),
        ],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1677_drop_holder_rhs",
        note: "p.h is written after the if, on L87",
        must_contain: &[("p.h@L87:dot", "Rust drops the old value in p.h before replacing it. p.h now holds the new H."), ("old@L89:dot", "borrow of old ends here.")],
        absent_marks: &["p.h@L83:dot"],
        lines: &[ReadOnly("old", 82, 89), Notch("p.h", 87), ReadOnly("b", 15, 17), Usable("b", 17, 19)],
        // Right, on L87: "p.h.0 now holds an immutable reference to new."
        known_wrong: &[("p.h.0@L83:dot", "When c is true, p.h.0 receives an immutable reference to new.")],
        ..PROGRAM
    },
    // vec![…] with several elements: each goes to its own place; what follows a
    // panic never moves.
    Program {
        id: "known_bugs/1682_mixed_vec_elements",
        note: "later's line ends at a panic: its dot there has neither line nor words",
        must_contain: &[
            ("no@L25:dot", "element 1 of the new vector"),
            ("yes@L23:dot", "element 0 of the new vector"),
            ("early@L47:dot", "You can't use early."),
            ("(temporary)@L30:dot", "The loop gets its items from this iterator."),
            // What is already in the Vec when `?` leaves is dropped with it.
            ("(temporary)@L41:dot", "When ? takes the early exit, Rust drops this temporary here."),
            ("(temporary)@L57:dot", "When ? takes the early exit, Rust drops this temporary here."),
        ],
        absent_marks: &["later>missing@L47:arrow"],
        must_not_contain: &[("head@L30:dot", "On each pass")],
        lines: &[Unusable("head", 30, 33), Unusable("early", 47, 48), NoNotch("yes", 27)],
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        known_wrong_attributes: &["↩@L23:fn:output", "↩@L25:fn:output"],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1682_vec_macro_element_move",
        must_contain: &[("moved_arg@L20:dot", "This provides the value moved from moved_arg for element 0 of the new vector.")],
        // panic_s and quit_s stand after a panic and after a call that never returns.
        must_not_contain: &[("panic_s@L31:dot", "moved"), ("quit_s@L43:dot", "moved"), ("wrap_s@L57:dot", "moved"), ("block_s@L60:dot", "moved")],
        absent_marks: &["pv@", "qv@", "wv@", "bv@", "panic_s>pv@L31:arrow", "quit_s>qv@L43:arrow"],
        lines: &[Usable("panic_s", 33, 34), Notch("panic_s", 34)],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1682_vec_macro_elem_with_format",
        must_contain: &[
            ("v@L4:dot", "v[0] receives the value moved from s2."),
            ("v@L4:dot", "v[1] now owns a String moved from format!'s result."),
            ("r@L4:dot", "The immutable borrow of r ends when the call in format! returns."),
        ],
        must_not_contain: &[("r@L4:dot", "moved")],
        lines: &[Unusable("s2", 4, 6), Usable("r", 2, 6)],
        ..PROGRAM
    },
    // break 'blk leaves before the write: s2 holds a value on one path only.
    Program {
        id: "rv3_issues/1685_labeled_break_skips_assign",
        must_contain: &[("s2@L8:dot", "When c is false, s2 now owns a String"), ("s2@L8:dot", "This write runs no destructor for s2.")],
        lines: &[Unusable("s2", 5, 8), Usable("s2", 8, 9), Dashed("s2", 9, 11), NoNotch("s2", 8), NoNotch("s2", 11)],
        ..PROGRAM
    },
    // s is borrowed in the loop's body and given back there; s2 moves after the loop.
    Program {
        id: "rv3_issues/1686_a_while_borrow_then_move_in_else",
        must_contain: &[
            ("s@L9:dot", "the mutable borrow of s created for m ends here."),
            ("s2@L11:dot", "When (s.len() > 5) is false and n >= 3, s2's resource has moved into Box::new."),
        ],
        lines: &[Usable("s", 5, 13), Usable("s2", 5, 11), Dashed("s2", 12, 13), NoNotch("s2", 13)],
        ..PROGRAM
    },
    // r2 borrows the String in the Box, up to the print after both loops.
    Program {
        id: "rv3_issues/1686_b_break_outer_box_deref_loan",
        must_contain: &[("b>r2@L3:arrow", "r2 receives an immutable reference to *b."), ("b@L10:dot", "The immutable borrow of *b created for r2 ends")],
        must_not_contain: &[("b@L9:dot", "borrow of *b")],
        absent_marks: &["b@L6:dot"],
        lines: &[ReadOnly("b", 3, 10), Usable("b", 10, 11)],
        ..PROGRAM
    },
    // On None the borrow of first() ends, then r borrows v[0] on its own.
    Program {
        id: "rv3_issues/1686_c_let_else_unused_index_borrow",
        must_contain: &[
            ("v@L3:dot", "When Rust matches None, the immutable borrow of v ends here."),
            ("v@L4:dot", "The immutable borrow of v used for r ends here."),
            ("v@L6:dot", "When Rust matches Some, the immutable borrow of v ends here."),
        ],
        lines: &[Usable("v", 6, 7), Usable("v", 2, 3), Arrow("x3", "v", 6)],
        ..PROGRAM
    },
    // x's borrow of *b ends in each arm at its own row, before r's starts.
    Program {
        id: "rv3_issues/1686_d_match_arm_unused_deref_borrow",
        must_contain: &[
            ("b@L5:dot", "When the comparison is true, the immutable borrow of *b ends here."),
            ("b@L7:dot", "When the comparison is false, the immutable borrow of *b ends when len returns."),
            ("b@L8:dot", "the immutable borrow of *b created for r ends here."),
        ],
        lines: &[ReadOnly("b", 3, 5), Usable("b", 5, 6), Solid("b", 7, 14)],
        ..PROGRAM
    },
    // Every borrow of a let chain ends in the chain: v is free in the body.
    Program {
        id: "rv3_issues/1686_e_nested_let_chains_body",
        note: "the inner chain has conditions of its own, which `this path` doesn't tell",
        must_contain: &[
            ("v@L3:dot", "When Rust matches None, the immutable borrow of v ends here."),
            ("v@L4:dot", "When first returns None, the immutable borrow of v ends here."),
        ],
        absent_marks: &["v@L5:dot"],
        lines: &[Usable("v", 5, 8)],
        // Right: "When first returns Some, x2 now holds the immutable reference ..."
        known_wrong: &[("x2@L4:dot", "On this path, x2 now holds")],
        ..PROGRAM
    },
    // x's borrow of *b ends where each branch no longer needs it.
    Program {
        id: "known_bugs/1686_match_unused_ref",
        note: "the first test's else has a condition: x.len() > 1 is false",
        must_contain: &[
            ("b@L9:dot", "When the comparison is false and x.len() > 1, the immutable borrow of *b ends here."),
            ("b@L10:dot", "the immutable borrow of *b created for r ends here."),
        ],
        must_not_contain: &[("b@L10:dot", "borrow of b created for r")],
        lines: &[Usable("b", 10, 12), Usable("b", 16, 17), ReadOnly("b", 5, 7)],
        // Right: "When the comparison is false and x.len() > 1 is false on L9, ..."
        known_wrong: &[("b@L12:dot", "On this path, the immutable borrow of *b ends when len returns.")],
        ..PROGRAM
    },
    // s moves into the closure on one path of the nested chain.
    Program {
        id: "known_bugs/1686_nested_chain",
        must_contain: &[("s@L8:dot", "You can't use s."), ("v@L12:dot", "The immutable borrow of v ends when len returns.")],
        must_not_contain: &[("s@L14:dot", "Its resource is dropped")],
        lines: &[Dashed("s", 13, 14), Dashed("s", 10, 11), Usable("v", 8, 14), NoNotch("s", 14)],
        ..PROGRAM
    },
    // One tuple holds an immutable borrow and a mutable one: each lender by its own kind.
    Program {
        id: "rv3_issues/1689_extend_mixed_tuple",
        must_contain: &[
            ("a@L6:dot", "The immutable borrow of a ends when len returns."),
            ("b@L6:dot", "The mutable borrow of b ends when len returns."),
        ],
        must_not_contain: &[("a@L5:dot", "The mutable borrow of a"), ("b@L5:dot", "immutable borrow of b")],
        lines: &[ReadOnly("a", 5, 6), Unusable("b", 5, 6), Usable("b", 6, 7), Arrow("v", "a", 6), Arrow("v", "b", 6)],
        ..PROGRAM
    },
    // v borrows the field s.0 itself, not only what it points to.
    Program {
        id: "rv3_issues/1689_extend_ref_field",
        note: "s.0's dot on L8 has no line, no words and no arrow",
        must_contain: &[("s.0@L5:dot", "The immutable borrow of s.0 starts here."), ("s.0@L7:dot", "The immutable borrow of s.0 ends when len returns.")],
        lines: &[ReadOnly("s.0", 5, 7), Solid("s.1", 3, 8), ReadOnly("x", 3, 7), Arrow("v", "s.0", 7)],
        known_wrong_lines: &[NoLoneDot("s.0", 8)],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1689_kept_field_loans",
        note: "packaged holds the borrow of item that ends here (assigning to item before L136 is E0506)",
        must_contain: &[("s.0@L22:dot", "The immutable borrow of s.0 starts here."), ("s.0@L24:dot", "The immutable borrow of s.0 ends")],
        must_not_contain: &[("element@L140:dot", "earlier reference")],
        // slot_holder borrows the variable slot, not x behind it.
        absent_marks: &["x>slot_holder@L118:arrow"],
        // A holder keeps what its closure argument lent, each by its own kind and to its last use.
        lines: &[
            ReadOnly("s.0", 22, 24), Solid("s.1", 22, 25), Solid("p.1", 14, 17), Arrow("shelf", "p.0", 16),
            Arrow("dst", "p.0", 40), Arrow("dst", "extra", 40), ReadOnly("a", 48, 49), Unusable("b", 48, 49), Usable("b", 49, 52), Arrow("value", "a", 49), Arrow("value", "b", 49),
            Unusable("ignored", 57, 58), Usable("ignored", 58, 60), ReadOnly("shared", 66, 70), Usable("shared", 70, 72),
            Unusable("exclusive_b", 77, 79), Usable("exclusive_b", 79, 81), Arrow("moved", "exclusive_b", 79),
            Unusable("assigned", 89, 90), Usable("assigned", 90, 92), Arrow("replacement", "assigned", 90),
            Unusable("left", 101, 102), Unusable("right", 101, 102), Arrow("joined", "left", 102), Arrow("joined", "right", 102),
            Unusable("maybe", 109, 110), Arrow("maybe_ref", "maybe", 110),
            Arrow("slot", "slot_holder", 118), Unusable("slot", 118, 119),
            Arrow("item", "packaged.item", 134), Unusable("item", 134, 136), Arrow("element", "tuple.1", 139), Unusable("element", 139, 140),
            ReadOnly("both", 149, 150), ReadOnly("both", 151, 153), Arrow("separate", "both", 150), Arrow("same", "both", 153),
            Unusable("nested_item", 163, 164), Usable("nested_item", 164, 165), Arrow("nested.inner.0", "nested_item", 164),
            Unusable("new_item", 167, 168), Arrow("nested.inner.0", "new_item", 168),
        ],
        known_wrong_lines: &[Arrow("packaged", "item", 136)],
        // The return's fn mark has no data-rv-to ("caller", docs/element-ids.md).
        known_wrong_attributes: &["↩@L159:fn:output"],
        ..PROGRAM
    },
    // Each closure gives back the reference it holds, not a reference to its own copy.
    Program {
        id: "rv3_issues/1691_move_and_named_closure",
        must_contain: &[
            ("p@L6:dot", "the immutable borrow of the value behind the captured p starts here. The closure returns this immutable reference."),
            ("b@L7:dot", "the immutable borrow of the captured b starts here."),
        ],
        must_not_contain: &[("p@L6:dot", "borrow of the captured p")],
        lines: &[ReadOnly("b", 4, 9), ReadOnly("a", 5, 9), Usable("b", 9, 10), Arrow("r2", "b", 9)],
        ..PROGRAM
    },
    // collect ends the borrow of w before the first pass: the body may change w.
    Program {
        id: "rv3_issues/1692_for_collect_through_shared_ref_b",
        must_contain: &[("w@L7:dot", "The immutable borrow of w created for v ends when collect returns."), ("w@L9:dot", "clear borrows w mutably")],
        must_not_contain: &[("v@L4:dot", "until the loop ends")],
        absent_marks: &["w@L11:dot"],
        lines: &[ReadOnly("w", 3, 7), Solid("w", 7, 12), SameLane("w", 7, 9)],
        ..PROGRAM
    },
    // self.a is free after collect; self.b stays borrowed over the loop.
    Program {
        id: "rv3_issues/1692_for_collect_two_fields_self",
        note: "in the loop self.b is borrowed, so `&mut *self` is E0502: self can't be used as a whole",
        must_contain: &[
            ("self.a@L4:dot", "The immutable borrow of self.a ends when collect returns."),
            ("self.b@L7:dot", "After the loop, the immutable borrow of self.b ends here."),
        ],
        must_not_contain: &[("self.b@L4:dot", "ends")],
        lines: &[Solid("self.a", 4, 8), ReadOnly("self.b", 4, 7), Usable("self.b", 7, 8)],
        // Right: "self.b is borrowed. You can't change self as a whole."
        known_wrong: &[("self@L5-7:line", "self holds a mutable reference here.")],
        ..PROGRAM
    },
    // v is lent mutably up to collect, then immutably over the loop.
    Program {
        id: "rv3_issues/1692_for_collect_two_loans_one_place",
        must_contain: &[
            ("v@L3:dot", "The mutable borrow of v ends when collect returns. iter borrows v immutably."),
            ("v@L6:dot", "After the loop, the immutable borrow of v ends here."),
        ],
        must_not_contain: &[("v@L3:dot", "on the other path")],
        lines: &[ReadOnly("v", 3, 6), Usable("v", 6, 7)],
        ..PROGRAM
    },
    // The caller gets a reference into *a or into *b: each stays lent on its own path.
    Program {
        id: "rv3_issues/1693_returned_first_mut",
        must_contain: &[
            ("a@L4:dot", "first_mut borrows *a mutably."),
            ("b@L6:dot", "first_mut borrows *b mutably."),
        ],
        must_not_contain: &[("a@L4:dot", "borrow of *a ends")],
        lines: &[Unusable("b", 7, 8), Unusable("a", 7, 8), Usable("a", 1, 4), Usable("b", 5, 6)],
        ..PROGRAM
    },
    // Two references into one Vec: the one that ends first doesn't free it.
    Program {
        id: "known_bugs/1694_nested_overlapping_loans",
        note: "maybe may still borrow mixed_v on both paths (drop(mixed_v) is E0505): mixed_x's borrow is the one that ends",
        must_contain: &[
            ("mixed_v>maybe@L30:arrow", "When choose is true, first borrows mixed_v immutably."),
            ("x17>v17@L23:arrow", "the immutable borrow of v17 ends when clone returns."),
            ("v17@L26:dot", "The immutable borrow of v17 ends when len returns."),
        ],
        lines: &[ReadOnly("v17", 19, 26), Usable("v17", 26, 27), Dashed("s17", 25, 27)],
        known_wrong: &[
            // Right: "In the branch where c is false, the immutable borrow of mixed_v through mixed_x ends." (maybe may hold another.)
            ("mixed_v@L35:dot", "The immutable borrow of mixed_v ends when c is false and continues when c is true."),
            // Right: nothing about an end, unless the holder can be proven.
            ("mixed_v@L36:dot", "The immutable borrow of mixed_v ends for None and continues for Some."),
        ],
        ..PROGRAM
    },
];
