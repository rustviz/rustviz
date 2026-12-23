//! Programs 81 to 160 of the old tests' list.
//!
//! Each entry's comment says what the old tests of `corpus.rs` were about.
//! A `known_wrong` text is followed by what the figure should say instead.

use crate::common::facts::{Fact::*, How::*};
use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // r isn't used again when c is true, and is read once more when c is false:
    // on each path the borrow of s ends on this line, before s.push.
    Program {
        id: "rv3_issues/1695_mut_read_then_oneline_if",
        note: "push can borrow s only after r's borrow has ended, yet the end is told last",
        says: &[("r@L4:dot", Anything)],
        lines: &[Unusable("s", 3, 4), Usable("s", 4, 5), Arrow("r", "s", 4)],
        // Right: r's borrow ends, then push borrows s.
        ..PROGRAM
    },
    // `?` moves the Result out of a Box. On the early exit the Box itself is
    // still dropped, but nothing in it; a flag is needed only where the path matters.
    Program {
        id: "known_bugs/1699_try_projected_place",
        note: "*right was moved on every path on which its own ? fails; and maybe_nested's second dot on L52 stands between its lanes",
        says: &[("moved@L7:dot", Anything), ("polled@L19:dot", Anything), ("right@L78:dot", Anything)],
        lines: &[Unusable("moved", 7, 9), Unusable("nested", 13, 15), Unusable("maybe_nested", 53, 55), NoLooseDot("maybe_nested", 52)],
        // Right: "When (*right)? fails, *right was moved out: Rust only frees right's Box."
        // Right: the second dot on L52 stands on one of the lanes, not between them.
        ..PROGRAM
    },
    // &Ok(N) of a const is 'static, so nothing is dropped after the call.
    // &Err(message) is a real temporary: it lives as long as local, and is dropped.
    Program {
        id: "known_bugs/1700_promoted_named_constant",
        says: &[("(temporary)@L25:dot", Drops("(temporary)"))],
        denies: &[("tuple.0@L18:dot", Drops("tuple.0"))],
        absent_marks: &["(temporary)@L15", "(temporary)@L16", "(temporary)@L17", "(temporary)@L18", "(temporary)@L19"],
        lines: &[Unusable("message", 23, 26), Notch("(temporary)", 25), ReadOnly("(temporary)", 23, 24)],
        ..PROGRAM
    },
    // take moves the captured s out as the closure's result, so dropping the
    // closure doesn't drop that String.
    Program {
        id: "rv3_issues/1702_fnmut_closure_takes_capture",
        says: &[("s>run@L4:arrow", Moves("s", ""))],
        denies: &[("s@L4:dot", Drops("s"))],
        lines: &[Unusable("s", 4, 7), NoNotch("s", 4), Usable("out", 4, 5)],
        ..PROGRAM
    },
    // Calling a Box<dyn FnOnce> uses it up, also as a field; f = g fills f again
    // after f was moved into the call that is being prepared.
    Program {
        id: "rv3_issues/1704_fnonce_field_and_arg_reassign",
        note: "one step is told twice, and the article is wrong",
        says: &[("h.f@L4:dot", Moves("h.f", "")), ("f@L7:dot", NoUse("f")), ("f@L7:dot", Gets("f"))],
        denies: &[("f@L7:dot", Drops("f"))],
        lines: &[Unusable("h.f", 4, 10), NoNotch("f", 7), Usable("f", 7, 8), Unusable("g", 7, 10), Unusable("f", 8, 10)],
        ..PROGRAM
    },
    // keep stores r's reference in holder: println! lends only holder.r, and
    // its end is told for holder.r.
    Program {
        id: "rv3_issues/1706_reborrow_stored_in_holder",
        note: "a borrow doesn't `take effect`: it starts when the reference is made",
        says: &[("holder.r@L8:call", Borrows("holder.r", Shared)), ("holder.r@L8:dot", Ends("holder.r", Shared)), ("s@L8:dot", Ends("s", Mutable))],
        lines: &[Unusable("s", 5, 8), Unusable("r", 7, 8), Usable("s", 8, 9), Usable("holder", 7, 9)],
        // Right: "h.r now holds a mutable reference to *r."
        ..PROGRAM
    },
    // Two holders borrow s, h.r and other: s stays borrowed until other's last use.
    Program {
        id: "rv3_issues/1708_field_repoint_other_ref_borrows_lender",
        note: "drop(s) on L11 is E0505: other still borrows s",
        says: &[("t@L11:dot", Ends("t", Shared)), ("s@L15:dot", Ends("s", Shared))],
        denies: &[("s@L11:dot", On("c is true", &Ends("s", Shared)))],
        lines: &[ReadOnly("s", 8, 15), Usable("s", 15, 16), Arrow("other", "s", 15), Usable("t", 14, 16)],
        // Right: "When c is true, h.r's borrow of s ends here. s stays borrowed by other."
        ..PROGRAM
    },
    // r = &t is r's first assignment on that path, not a second reference.
    Program {
        id: "rv3_issues/1710_borrow_join_uncorrelated",
        note: "compiler words; and r's dots at the forks stand where r has no line",
        says: &[("r@L9:dot", Gets("r"))],
        denies: &[("r@L9:dot", Drops("r")), ("r@L7:dot", NoUse("r"))],
        lines: &[Unusable("r", 2, 4), Unusable("r", 6, 9), Usable("t", 13, 14), NoLoneDot("r", 3), NoLoneDot("r", 8), NoLoneDot("r", 12)],
        // Right: "r holds a reference only if a is true, so you can't use it here."
        ..PROGRAM
    },
    // The pattern moves q.a[0] when Some matches, before c is tested: it is
    // gone also when c is false, and q.a[1] is still dropped at the end.
    Program {
        id: "known_bugs/1711_struct_inner_move_chain",
        note: "the strip's text only repeats the column's name",
        says: &[("q.a>s@L7:arrow", Anything)],
        denies: &[("r@L16:dot", Drops("r"))],
        lines: &[Unusable("q.a", 9, 10), Unusable("r.pair", 13, 16), Notch("q", 10), NoNotch("r", 16)],
        // Right: "q.a owns its array here."
        ..PROGRAM
    },
    // Of p.a only the second String is left to drop, and of p.q only the Box.
    // Where the moves are in an if, p.a[0] and *p.q need a flag.
    Program {
        id: "known_bugs/1711_struct_inner_moves",
        note: "p.z and p.q are dropped there too",
        says: &[("p@L9:dot", Gone("p.q")), ("p@L9:dot", Drops("p.a"))],
        denies: &[("p@L17:dot", Drops("p.a"))],
        lines: &[Notch("p.a", 9), Unusable("p.a", 6, 9), Unusable("p.q", 7, 9), Usable("p.z", 6, 9), Usable("p", 22, 23)],
        // Right: "Rust drops p.a[1] and p.z, and what p.a[0] and p.q still hold."
        ..PROGRAM
    },
    // r is a reference to p, and y one to a part of what r refers to.
    Program {
        id: "rv3_issues/1712_two_letelse_one_line",
        says: &[("p>r@L3:arrow", Gets("r")), ("r>y@L3:arrow", Gets("y")), ("p@L3:dot", Sometimes(&Ends("p", Shared)))],
        lines: &[ReadOnly("p", 3, 4), Usable("p", 4, 5), ReadOnly("y", 3, 4)],
        ..PROGRAM
    },
    // The test's borrow of o ends before o = None replaces the value.
    Program {
        id: "rv3_issues/1714_while_chain_overwrite_order",
        says: &[("o@L3:dot", Ends("o", Shared))],
        lines: &[Usable("o", 3, 4)],
        ..PROGRAM
    },
    // The closure writes through the reference in h.r. h isn't `mut`, so its
    // borrow is unique, neither shared nor mutable.
    Program {
        id: "rv3_issues/1716_closure_unique_capture_of_struct",
        note: "h isn't `mut`, so nothing can borrow it mutably",
        says: &[("h@L7:dot", Ends("h", Either))],
        lines: &[Unusable("h", 6, 7), Unusable("n", 5, 7), Usable("h", 7, 8), Arrow("f", "n", 7)],
        // Right: "h is uniquely borrowed by f. You can't use it directly here."
        ..PROGRAM
    },
    // Between the start of v.remove( and the call itself, v can still be read.
    Program {
        id: "rv3_issues/1717_two_phase_multiline_remove",
        says: &[("v@L5:dot", Ends("v", Mutable))],
        lines: &[Solid("v", 5, 6)],
        ..PROGRAM
    },
    // Two writes to h.r on one line are two borrows. t is still borrowed
    // through the old h.r when the first one starts; all of them end here.
    Program {
        id: "rv3_issues/1718_field_two_writes_one_line",
        note: "the two ends of a borrow of t can't be told apart",
        says: &[("s@L6:dot", Ends("s", Shared)), ("u@L6:dot", Ends("u", Shared)), ("h.r@L6:dot", Gets("h.r"))],
        lines: &[
            Arrow("t", "h.r", 6), Arrow("u", "h.r", 6), Arrow("h.r", "s", 6), Arrow("h.r", "t", 6),
            ReadOnly("s", 4, 6), ReadOnly("t", 4, 6), Usable("s", 6, 7), Usable("t", 6, 7), Usable("u", 6, 7),
        ],
        // Right: "The borrow of t from L4 ends here, and the new one too."
        ..PROGRAM
    },
    // The borrow of s ends at the fork when c is true, and at the println!
    // otherwise. t's borrow, from L4, ends at once.
    Program {
        id: "rv3_issues/1722_repoint_arm_read_other_then_reassign",
        says: &[("s@L3:dot", On("c is true", &Ends("s", Shared))), ("t@L4:dot", Ends("t", Shared)), ("r>s@L6:arrow", Ends("s", Shared))],
        lines: &[Usable("s", 7, 10), Usable("t", 7, 10), ReadOnly("u", 8, 9)],
        ..PROGRAM
    },
    // Five values from make reach s on one line, and the last four each drop
    // the one before. Each has its own arrow.
    Program {
        id: "rv3_issues/1723_five_calls_one_line",
        says: &[("make>s@L3:arrow", Gets("s")), ("s@L3:dot", Drops("s"))],
        lines: &[Notch("s", 3), Usable("s", 3, 5)],
        ..PROGRAM
    },
    // The first pattern always takes chain_pair.0, and only then is enabled
    // tested: until its dot it holds its String. chain_pair.1 always keeps its own.
    Program {
        id: "known_bugs/1724_try_and_or_pattern_let_chains",
        note: "chain_pair.1 is never moved: rustc only refuses to tell the alternatives apart",
        says: &[
            ("chain_pair.0>x@L12:arrow", Moves("chain_pair.0", "x")),
            ("chain_pair.0>x@L12:arrow", Moves("chain_pair.0", "")),
            ("chain_pair.1@L15:dot", Drops("chain_pair.1")),
        ],
        denies: &[("chain_pair.1@L12-14:line", MayBeGone("chain_pair.1"))],
        lines: &[Unusable("chain_pair.0", 14, 15), Unusable("chain_pair.1", 12, 15), Notch("chain_pair.1", 15), NoNotch("chain_pair.0", 15), Unusable("x", 14, 15)],
        // Right: "The second pattern would move chain_pair.1, so rustc doesn't let you read it here."
        ..PROGRAM
    },
    // o? leaves only the try block, not the function: o's scope ends on L8.
    // d is dropped at the early exit, or moved on L6.
    Program {
        id: "rv3_issues/1726_try_block_scope_end",
        says: &[("d@L5:dot", Sometimes(&Drops("d"))), ("d@L6:dot", Moves("d", "drop"))],
        lines: &[Usable("o", 2, 8), Unusable("d", 6, 9)],
        ..PROGRAM
    },
    // Calling p.f by value moves it, when c is true. p.z stays, and is always
    // dropped at the end; p.f only when c is false.
    Program {
        id: "rv3_issues/1730_fnonce_field_partly_moved",
        says: &[("p.f>p.f@L4:arrow", Moves("p.f", "")), ("p@L4:dot", NoUse("p")), ("p.z@L7:dot", Drops("p.z")), ("p.f@L7:dot", MayDrop("p.f"))],
        absent_marks: &["p.z@L4:dot"],
        lines: &[Usable("p.z", 2, 7), Unusable("p.f", 6, 7), Notch("p.z", 7), NoNotch("p.f", 7), Notch("p", 7)],
        ..PROGRAM
    },
    // choose may return either reference, so a and b both stay borrowed as long as
    // the result is used: through r, and then through v.
    Program {
        id: "rv3_issues/1732_choose_id_two_lenders",
        says: &[("a@L14:dot", Ends("a", Mutable)), ("b@L14:dot", Ends("b", Shared))],
        denies: &[("a@L13:dot", Ends("a", Either)), ("b@L13:dot", Ends("b", Either))],
        lines: &[Unusable("a", 12, 14), ReadOnly("b", 12, 14), ReadOnly("r", 12, 13), Usable("a", 14, 15)],
        ..PROGRAM
    },
    // The tuple holds a copy of r, which borrows a, and a new reference to b.
    Program {
        id: "rv3_issues/1732_extend_mixed_tuple",
        says: &[("a@L7:dot", Ends("a", Mutable)), ("b@L7:dot", Ends("b", Mutable))],
        denies: &[("r@L6:dot", Moves("r", ""))],
        lines: &[Unusable("a", 4, 7), Unusable("b", 6, 7), Usable("a", 7, 8), Usable("b", 7, 8), Arrow("v", "a", 7), Arrow("v", "b", 7)],
        ..PROGRAM
    },
    // store puts both references into v: of a, taken from `&mut a`, and of b.
    Program {
        id: "rv3_issues/1732_receiver_store_two_args",
        says: &[("a@L18:dot", Borrows("a", Mutable)), ("w>b@L20:arrow", Ends("b", Shared))],
        denies: &[("a@L18:dot", Ends("a", Either))],
        lines: &[Arrow("a", "v", 18), Arrow("b", "v", 18), Unusable("a", 18, 20), ReadOnly("b", 18, 20), Usable("a", 20, 21)],
        ..PROGRAM
    },
    // rx refers to x or to y, so on each path one of a's and b's borrows is
    // over. After the join both stay borrowed: a.push is E0499 there.
    Program {
        id: "rv3_issues/1732_ref_to_one_of_two_holders",
        note: "compiler words: a reader doesn't know a checker that tracks something",
        says: &[("x>rx@L11:arrow", On("flag is true", &Gets("rx"))), ("y>rx@L11:arrow", Borrows("y", Shared))],
        lines: &[Unusable("a", 8, 14), ReadOnly("b", 10, 14), ReadOnly("x", 11, 13), ReadOnly("y", 11, 13), Usable("a", 14, 15), Usable("y", 13, 15)],
        // Right: "If w holds a's reference, the mutable borrow of a ends here."
        ..PROGRAM
    },
    // Each function stores references of different kinds. What lends &mut can't
    // be used, what lends & can be read; pick makes no flow between p and q.
    Program {
        id: "known_bugs/1732_stored_loan_kinds",
        note: "nothing on the page says what a direct or an indirect use is",
        says: &[
            ("c@L25:dot", Ends("c", Mutable)),
            ("j@L57:dot", Ends("j", Mutable)),
            ("p@L71:dot", Ends("p", Mutable)),
            ("q@L71:dot", Ends("q", Shared)),
        ],
        absent_marks: &["q>p@L", "p>q@L", "k>v@L54:arrow:mutable"],
        lines: &[
            Unusable("c", 22, 25), ReadOnly("d", 22, 25), Unusable("j", 54, 57), ReadOnly("k", 54, 57),
            ReadOnly("q", 68, 71), Unusable("p", 70, 71), Arrow("j", "v", 54), Arrow("k", "v", 54),
        ],
        // Right: "nested keeps p's reference: p is used no more by name."
        ..PROGRAM
    },
    // Each `?` can return early. What the function owns there is dropped on that
    // path, also the loop's iterator; what moved into the call is not told as a drop.
    Program {
        id: "known_bugs/1736_try_call_arguments",
        note: "one variable is called iter in this function, so its line number tells nothing",
        says: &[
            ("(temporary)@L34:dot", Sometimes(&Drops("(temporary)"))),
            ("local@L34:dot", Sometimes(&Drops("local"))),
            ("(temporary)@L36:dot", Sometimes(&Drops("(temporary)"))),
        ],
        denies: &[("item@L34:dot", Drops("item")), ("items@L38:dot", Drops("items")), ("iter@L38:dot", Drops("iter"))],
        lines: &[Notch("s", 8), Usable("s", 8, 11), Unusable("iter", 32, 38)],
        // Right: "iter owns its IntoIter."
        ..PROGRAM
    },
    // When c is true r isn't read again, so s is free for push before r is
    // given another reference.
    Program {
        id: "rv3_issues/1740_repoint_arm_uses_lender_first",
        note: "the strip has no length, and its text says nothing about s",
        says: &[("s@L3:dot", On("c is true", &Ends("s", Shared))), ("s@L4:dot", Borrows("s", Mutable)), ("s@L7:dot", Ends("s", Shared))],
        lines: &[ReadOnly("s", 2, 3), Usable("s", 8, 9), Arrow("r", "t", 5), Arrow("r", "s", 7)],
        // Right: no strip, or "s is borrowed immutably by r."
        ..PROGRAM
    },
    // r's last use before both assignments is the test, so s is free in both arms.
    Program {
        id: "rv3_issues/1741_cond_last_use_then_repoint_all_paths",
        says: &[("s@L3:dot", Ends("s", Shared)), ("r@L9:dot", Gets("r")), ("r@L11:dot", Gets("r"))],
        lines: &[ReadOnly("s", 2, 3), Solid("s", 3, 14), ReadOnly("t", 12, 13), ReadOnly("u", 12, 13), Usable("t", 13, 14)],
        ..PROGRAM
    },
    // y keeps the reference that x had, and x gets it back by a copy. So a
    // stays borrowed through both writes to x, and b by x only for a moment.
    Program {
        id: "rv3_issues/1742_copy_chain_over_four_c",
        note: "x and y are both `&String`: `x = y` copies y's reference",
        says: &[("y@L5:dot", Gets("y")), ("k@L5:dot", Gets("k")), ("a@L6:dot", Ends("a", Mutable)), ("b@L6:dot", Ends("b", Shared))],
        denies: &[("x@L5:dot", Ends("x", Either))],
        absent_marks: &["x>b@L6:arrow"],
        lines: &[Unusable("a", 4, 6), Usable("a", 6, 7), Arrow("y", "a", 6), ReadOnly("b", 5, 6)],
        // Right: "x now holds a copy of the immutable reference in y."
        ..PROGRAM
    },
    // The return leaves from L5, so c, q, b and _old go on beside it. What is
    // dropped at the return is told there and not again.
    Program {
        id: "rv3_issues/1743_return_if_rebox",
        note: "the return's own drops are on L5; L8 is only reached without it",
        says: &[("_old@L5:dot", Drops("_old"))],
        lines: &[Usable("c", 6, 8), Usable("q", 6, 7), Unusable("b", 6, 8), Usable("_old", 6, 8), Unusable("q", 7, 8)],
        ..PROGRAM
    },
    // s moves into the vector, and drop takes the vector: s itself isn't dropped by name.
    Program {
        id: "rv3_issues/1745_drop_of_temp_vec",
        denies: &[("s@L4:dot", Drops("s"))],
        lines: &[Unusable("s", 3, 5), NoNotch("s", 3), NoNotch("s", 4)],
        ..PROGRAM
    },
    // hold.r refers to a or, after the if, to b. When flag is true, the borrow
    // of a ends before the write; after the join both are borrowed.
    Program {
        id: "rv3_issues/1747_holder_overwritten_if",
        note: "an H, not a H",
        says: &[("a@L6:dot", On("flag is true", &Ends("a", Shared))), ("b@L7:dot", Borrows("b", Shared))],
        denies: &[("a@L7:dot", Ends("a", Either))],
        lines: &[ReadOnly("a", 5, 6), ReadOnly("a", 8, 9), ReadOnly("b", 8, 9), Usable("a", 9, 10), Usable("b", 9, 10), ReadOnly("hold.r", 8, 9)],
        // Right: "When flag is true, hold now holds an H."
        ..PROGRAM
    },
    // Every pass overwrites hold.r. Its borrow of a is over when an item
    // arrives, and lasts to L9 only when no pass runs.
    Program {
        id: "rv3_issues/1747_holder_overwritten_loop",
        note: "a.push is allowed right after L6, so the borrow has ended there and not on L7",
        says: &[("b@L7:dot", Borrows("b", Shared)), ("hold.r@L7:dot", Gets("hold.r"))],
        lines: &[ReadOnly("a", 5, 6), Usable("a", 6, 8), ReadOnly("a", 8, 9), ReadOnly("b", 7, 9), Usable("a", 9, 10)],
        // Right, on L6: "When an item arrives, the immutable borrow of a ends here."
        ..PROGRAM
    },
    // Only the if's true branch borrows a and b. After the if let, on both of
    // its paths, b is free for `b = 3`.
    Program {
        id: "rv3_issues/1750_if_arms_mixed_kinds",
        says: &[
            ("b@L5:dot", On("cond is true", &Borrows("b", Mutable))),
            ("a@L5:dot", On("cond is true", &Borrows("a", Shared))),
            ("h>m@L6:arrow", Anything),
        ],
        denies: &[("b@L7:dot", Drops("b"))],
        lines: &[ReadOnly("a", 5, 6), Unusable("b", 5, 6), Solid("b", 6, 8), Usable("a", 6, 8)],
        ..PROGRAM
    },
    // On L3 r's borrow of s ends with len, push then borrows s, and r borrows
    // it anew. t is borrowed only for a moment.
    Program {
        id: "rv3_issues/1752_several_writes_one_line",
        says: &[
            ("s@L3:dot", Ends("s", Shared)),
            ("s@L3:dot", Ends("s", Mutable)),
            ("s@L3:dot", Borrows("s", Shared)),
            ("s@L3:dot", Borrows("s", Mutable)),
            ("s@L3:call", Borrows("s", Mutable)),
            ("t@L3:dot", Ends("t", Shared)),
        ],
        lines: &[ReadOnly("s", 2, 4), Usable("t", 3, 5), Usable("s", 4, 5)],
        ..PROGRAM
    },
    // either is empty from L3 on, and only the c path gives it a value again.
    // Both arms leave the block, so on L12 it can't be used.
    Program {
        id: "rv3_issues/1755_labeled_both_arms_break",
        note: "either was moved on every path; what differs is whether it got a new value",
        says: &[("either@L6:dot", Gets("either")), ("either@L13:dot", MayDrop("either"))],
        denies: &[("either@L6:dot", Drops("either"))],
        lines: &[Unusable("either", 3, 6), Usable("either", 6, 7), Unusable("either", 11, 13), NoNotch("either", 6), NoNotch("either", 13)],
        // Right: "either holds a value only if c is true, so you can't read it here."
        ..PROGRAM
    },
    // The closure borrows both fields. After its call r only refers to p.a, so
    // p.b can be changed while p.a stays borrowed.
    Program {
        id: "rv3_issues/1758_closure_two_field_captures",
        note: "p.b.clear() on L4 is E0502 too: g borrows both fields until its call on L5",
        says: &[("p.b@L5:dot", Ends("p.b", Shared)), ("p.a@L7:dot", Ends("p.a", Shared))],
        denies: &[("p.a@L5:dot", Ends("p.a", Either))],
        lines: &[ReadOnly("p.a", 4, 7), ReadOnly("p.b", 4, 5), Solid("p.b", 5, 8), ReadOnly("p", 4, 7), Arrow("g", "p.b", 5)],
        // Right: "While p.a and p.b are borrowed immutably, you can't move p as a whole or change them."
        ..PROGRAM
    },
    // f took owned by move and lends s, and moves on to g in one arm. The call
    // uses the closure up, so the borrow of s ends in each arm after its call.
    Program {
        id: "rv3_issues/1759_closure_moved_in_one_arm",
        says: &[("s@L8:dot", Ends("s", Shared)), ("s@L11:dot", Ends("s", Shared))],
        denies: &[("s@L5:dot", Moves("s", "")), ("s@L7:dot", Ends("s", Either)), ("s@L8:dot", Drops("s"))],
        lines: &[ReadOnly("s", 5, 6), Unusable("owned", 5, 13), Usable("s", 12, 13), Unusable("f", 12, 13), Unusable("g", 8, 13)],
        ..PROGRAM
    },
    // While insert's arguments are made, p can still be read. Then r borrows
    // p.a, and with it p as a whole, until its last use.
    Program {
        id: "rv3_issues/1765_two_phase_multiline_insert",
        says: &[("p@L5:dot", Ends("p", Shared)), ("p.a@L7:dot", Ends("p.a", Mutable))],
        denies: &[("p.a@L6:dot", Ends("p.a", Either))],
        lines: &[Unusable("p", 6, 7), Unusable("p.a", 6, 7), Usable("p.a", 7, 8), Usable("r", 6, 7)],
        ..PROGRAM
    },
    // Writing h ends the need for p.0's borrow at once. h.a then holds a copy
    // of other's reference, so p.1 stays borrowed until h.a's last use.
    Program {
        id: "rv3_issues/1766_overwrite_sibling_field_same_row",
        note: "other isn't used after L6, h.a holds the reference now; and other's dot on L7 stands beside no line",
        says: &[("p.0@L4:dot", Ends("p.0", Shared))],
        denies: &[("p.1@L6:dot", Ends("p.1", Either))],
        lines: &[Solid("p.0", 5, 8), ReadOnly("p.1", 4, 7), ReadOnly("p", 4, 7), Usable("p.1", 7, 8), ReadOnly("h.a", 6, 7), NoLooseDot("other", 7)],
        // Right: "While p.1 is borrowed immutably through h.a, …"
        ..PROGRAM
    },
    // `break 'b` leaves the block before s gets its new value, so after the
    // block s holds one only when c is false.
    Program {
        id: "rv3_issues/1771_labeled_break_value_skips_assign",
        says: &[("s@L7:dot", Gets("s")), ("flag@L6:dot", On("c is true", &Gets("flag"))), ("s@L11:dot", MayDrop("s"))],
        denies: &[("s@L7:dot", Drops("s"))],
        lines: &[Unusable("s", 3, 7), Usable("s", 7, 8), Unusable("s", 8, 11), NoNotch("s", 7), NoNotch("s", 11)],
        ..PROGRAM
    },
    // x keeps the copy of h.r's old reference, so a stays borrowed through x,
    // also after h is overwritten.
    Program {
        id: "rv3_issues/1772_copied_out_of_old_holder",
        says: &[("h.r>x@L6:arrow", Copies("h.r", "")), ("h.r>b@L8:arrow", Ends("b", Shared))],
        denies: &[("a@L7:dot", Ends("a", Either))],
        absent_marks: &["h.r>a@L"],
        lines: &[ReadOnly("a", 5, 8), ReadOnly("b", 7, 8), ReadOnly("x", 6, 8), Usable("a", 8, 9), Usable("b", 8, 9)],
        ..PROGRAM
    },
    // set gets a mutable reference to one element of slots, not to slots. The
    // reference it stores there keeps t borrowed until the last read.
    Program {
        id: "rv3_issues/1776_indexed_setter_empty_slot",
        note: "after L6 slots still borrows t: drop(t) is E0505 there",
        says: &[("slots>t@L7:arrow", Ends("t", Shared))],
        lines: &[ReadOnly("t", 5, 7), Usable("t", 7, 8), Usable("slots", 4, 8)],
        // Right: "println!'s borrow of t ends when the call returns. t stays borrowed by slots."
        ..PROGRAM
    },
    // H has a destructor that may read its reference. So b's borrow lasts until
    // the old h is dropped: by drop(h) in one arm, by the write on L14 in the other.
    Program {
        id: "rv3_issues/1778_drop_holder_moved_in_rhs",
        note: "h.0 is only written on L14, after the arms; and drop(h) doesn't call Drop::drop by name",
        says: &[
            ("b@L9:dot", Ends("b", Shared)),
            ("h>drop@L9:arrow", Moves("h", "drop")),
            ("h>drop@L9:arrow", Moves("h", "")),
            ("h@L14:dot", MayDrop("h")),
            ("b@L10:dot", Borrows("b", Mutable)),
        ],
        denies: &[("b@L13:dot", Ends("b", Either)), ("b@L7:dot", Ends("b", Either)), ("h.0@L8:dot", On("c is true", &Gets("h.0")))],
        lines: &[ReadOnly("b", 7, 8), Usable("b", 14, 16), ReadOnly("a", 14, 16), NoNotch("h", 14), Notch("h", 16)],
        ..PROGRAM
    },
    // vec! takes loop_s and call_s: once in the vector, they aren't dropped by name.
    Program {
        id: "rv3_issues/1779_vec_macro_loop_and_closure_elements",
        says: &[("lv@L3:dot", Gets("lv")), ("cv@L8:dot", Gets("cv"))],
        denies: &[("call_s@L12:dot", Drops("call_s")), ("loop_s@L5:dot", Drops("loop_s"))],
        lines: &[Unusable("loop_s", 3, 5), Unusable("call_s", 8, 12), Arrow("loop_s", "lv", 3), Arrow("call_s", "cv", 8), Notch("lv", 5)],
        ..PROGRAM
    },
    // This String is the program's own, in the module other: not std's.
    Program {
        id: "rv3_issues/1781_user_string_from",
        note: "String::from is another function: std's",
        says: &[("s>t@L9:arrow", Moves("s", "t")), ("s>t@L9:arrow", Moves("s", ""))],
        denies: &[("s@L10:dot", Drops("s")), ("t@L10:dot", Drops("t"))],
        lines: &[Arrow("other::String::from", "s", 8), Unusable("s", 9, 11), Usable("t", 9, 10), NoNotch("t", 10)],
        ..PROGRAM
    },
    // The path splits where the pattern is tested, on L4, not at the brace.
    // Only when both tests match is s moved.
    Program {
        id: "rv3_issues/1782_iflet_brace_own_line",
        says: &[("s@L7:dot", Moves("s", "_t")), ("v@L10:dot", Ends("v", Shared))],
        denies: &[("s@L4:dot", Moves("s", ""))],
        lines: &[Usable("s", 2, 6), Unusable("s", 12, 14), NoNotch("s", 14), ReadOnly("x", 4, 9), Usable("v", 12, 14)],
        ..PROGRAM
    },
    // *b was moved out, so b = Box::new(…) only frees the old Box. In the
    // other arm the Box is freed at the return.
    Program {
        id: "rv3_issues/1787_box_emptied_return_if",
        note: "when c is true the old Box is freed, else b's Box at the return: a drop on every path",
        says: &[
            ("Box::new>b@L5:arrow", Anything),
            ("b@L5:dot", Anything),
            ("q>caller@L5:arrow", Sometimes(&Moves("q", "caller"))),
            ("q>caller@L5:arrow", Sometimes(&Moves("q", ""))),
            ("q@L7:dot", Anything),
        ],
        lines: &[Unusable("b", 3, 4), Unusable("b", 6, 8), Usable("q", 6, 7), Usable("_old", 6, 8), Unusable("q", 7, 8)],
        known_wrong_lines: &[Notch("b", 5)],
        ..PROGRAM
    },
    // The loop may give s a value or not. If it did, that value is dropped by
    // the next assignment, not at the end of the scope.
    Program {
        id: "known_bugs/1789_join_after_arm_loop",
        note: "every path arrives there, so there is no other path to tell it from",
        says: &[
            ("s@L10:dot", MayDrop("s")),
            ("t@L22:dot", MayDrop("t")),
            ("s@L12:dot", Drops("s")),
            ("items>(temporary)@L6:arrow", Moves("items", "")),
        ],
        denies: &[("s@L8:dot", Drops("s")), ("t@L19:dot", Drops("t"))],
        lines: &[Unusable("s", 9, 10), Usable("s", 10, 12), Unusable("t", 21, 22), Usable("t", 22, 23), NoNotch("s", 10), Notch("s", 12), Unusable("items", 9, 12)],
        // Right: "s now owns a String moved from String::from's result."
        ..PROGRAM
    },
    // `stop && {…}` may skip the assignment: after it s is empty when c was
    // true and stop is false. Both drops need a flag.
    Program {
        id: "rv3_issues/1791_short_circuit_assign",
        note: "the move comes first, then the paths join",
        says: &[("s@L4:dot", On("stop is true", &MayDrop("s"))), ("s@L6:dot", MayDrop("s"))],
        denies: &[("s@L4:dot", Drops("s"))],
        lines: &[Unusable("s", 3, 6), NoNotch("s", 4), NoNotch("s", 6), Usable("c", 1, 6)],
        // Right: "When c is true, s's resource has moved into drop. After the if, you can't use s."
        ..PROGRAM
    },
    // g refers to a part of make's result. That result lives in a temporary,
    // which is dropped at the end of each pass, and also when Err ends the loop.
    Program {
        id: "rv3_issues/1792_while_let_failed_pattern_temp",
        says: &[("(temporary)@L7:dot", Drops("(temporary)"))],
        lines: &[Notch("(temporary)", 7), Arrow("(temporary)", "g", 5), ReadOnly("g", 5, 6), Unusable("g", 6, 8)],
        ..PROGRAM
    },
    // The break moves a or b out as the loop's value, and drops the other one
    // there. On L6 both are dropped only at the end of a pass without the break.
    Program {
        id: "rv3_issues/1794_break_value_if_drops",
        note: "with c true, L5 has told already what happens to a, and to b",
        says: &[("a@L5:dot", Sometimes(&Drops("a"))), ("b@L5:dot", Sometimes(&Drops("b")))],
        denies: &[("n@L6:dot", Moves("n", "")), ("a@L6:dot", On("c is true", &MayDrop("a")))],
        lines: &[Usable("a", 3, 6), Usable("b", 4, 6), Usable("n", 6, 8)],
        // Right: only the sentence for c false.
        ..PROGRAM
    },
    // A guard runs although its arm never does: both assignments happen when k
    // is 0, and each drops the String before.
    Program {
        id: "rv3_issues/1795_two_failing_guards_assign",
        note: "a reader sees a guard that ends in `false`, not a constant that is tested",
        says: &[("z@L4:dot", Drops("z")), ("z@L5:dot", Drops("z")), ("z@L6:call", Borrows("z", Shared))],
        lines: &[Usable("z", 2, 8), Notch("z", 4), Notch("z", 5)],
        // Right: "When k is 0 and the first guard is false, …"
        ..PROGRAM
    },
    // When c is true, r is either given y or not used again. Both ways the
    // borrow of x is over before push, whatever d is.
    Program {
        id: "rv3_issues/1796_dead_loan_maybe_reassign",
        says: &[("x@L3:dot", On("c is true", &Ends("x", Shared))), ("x@L10:dot", Ends("x", Shared)), ("y@L7:dot", Ends("y", Shared))],
        lines: &[ReadOnly("x", 2, 3), Usable("x", 11, 12), Usable("y", 11, 12), Arrow("r", "x", 10), Arrow("r", "y", 7)],
        ..PROGRAM
    },
    // pick returns only one of the references in its array. The signature ties
    // both to the result, so a and b stay borrowed while r is used.
    Program {
        id: "rv3_issues/1797_aggregate_arg",
        note: "the source says xs[0], and a reader has to know which element that is",
        says: &[("a@L6:dot", Ends("a", Shared)), ("b@L6:dot", Ends("b", Shared))],
        lines: &[ReadOnly("a", 5, 6), ReadOnly("b", 5, 6), Usable("a", 6, 7), Usable("b", 6, 7), Arrow("r", "a", 6), Arrow("r", "b", 6)],
        // Right: "This copies *xs[0]."
        ..PROGRAM
    },
    // reset can put another reference into r. In the else r is a shared
    // reference that may still be a's, so a stays borrowed there.
    Program {
        id: "rv3_issues/1802_letchain_mut_of_ref_local",
        note: "o has to be Some and reset has to return true: that is the path",
        says: &[("r@L5:dot", On("Some", &Borrows("r", Mutable))), ("a@L8:dot", Ends("a", Shared))],
        denies: &[("a@L5:dot", Ends("a", Shared))],
        lines: &[ReadOnly("a", 4, 5), ReadOnly("r", 7, 8), Usable("a", 9, 10), Arrow("r", "a", 8)],
        // Right: "When Some matches and reset returns true, the immutable borrow of a created for r ends here."
        ..PROGRAM
    },
    // The arm `1` never runs, since `_` takes everything. Rustc still counts
    // its move: s can't be used on L9, and is dropped on L10.
    Program {
        id: "rv3_issues/1804_arm_shadowed_by_wildcard",
        note: "no path moves s, and nothing on the page says that the arm never runs",
        says: &[("s@L10:dot", Drops("s"))],
        denies: &[("s@L8-10:line", MayBeGone("s"))],
        lines: &[Unusable("s", 8, 10), Notch("s", 10), Usable("s", 2, 5)],
        // Right: "The second arm never runs, but it moves s, so rustc doesn't let you read s here."
        ..PROGRAM
    },
    // The else never runs, since the pattern always matches: its assignment
    // isn't told as one that happens. s is empty from L6 on.
    Program {
        id: "rv3_issues/1804_imaginary_else_assigns",
        note: "one scope end told in two sentences; and s has no value on any path, so `may` is too little",
        says: &[("s@L5:dot", Moves("s", "drop"))],
        denies: &[("s@L12:dot", Scope("s")), ("s@L6-7:line", MayBeGone("s"))],
        absent_marks: &["String::new>s@L9"],
        lines: &[Unusable("s", 2, 4), NoNotch("s", 12)],
        known_wrong_lines: &[Unusable("s", 6, 12)],
        ..PROGRAM
    },
    // Every path that runs assigns s, but rustc also counts an else that never
    // runs. So s can't be used after the if, and is always dropped.
    Program {
        id: "rv3_issues/1804_imaginary_path_only_unassigned",
        note: "s has a value on every path that runs, as the drop on L7 says",
        says: &[("s@L4:dot", Gets("s")), ("s@L7:dot", Drops("s"))],
        lines: &[Unusable("s", 5, 7), Notch("s", 7), Unusable("s", 2, 4), Usable("s", 4, 5)],
        // Right: "s has a value here, but rustc doesn't let you read it: it also counts an else that never runs."
        ..PROGRAM
    },
    // The first pattern always matches, so x is t.0. t.1 keeps its String and
    // is dropped with t, but rustc doesn't let you read it.
    Program {
        id: "rv3_issues/1804_or_pattern_irrefutable_first",
        note: "t.1 is moved on no path, as the drop on L5 says",
        says: &[
            ("t.0>x@L3:arrow", Moves("t.0", "x")),
            ("t.0>x@L3:arrow", Moves("t.0", "")),
            ("t.1@L5:dot", Drops("t.1")),
            ("t@L5:dot", Drops("t.1")),
        ],
        denies: &[("t.1@L3-5:line", MayBeGone("t.1"))],
        absent_marks: &["t.1>x@L3:arrow"],
        lines: &[Unusable("t.1", 3, 5), Notch("t.1", 5), Unusable("t.0", 3, 5)],
        // Right: "The second pattern never runs, but it moves t.1, so rustc doesn't let you read it here."
        ..PROGRAM
    },
    // Both alternatives move both Strings, so neither field has a value after
    // the match, and nothing is left to drop.
    Program {
        id: "rv3_issues/1804_or_pattern_sibling_bindings",
        says: &[("t@L5:dot", NoDrop("t"))],
        lines: &[Usable("t.1", 1, 3), Usable("t.2", 1, 3), Unusable("t.1", 3, 5), Unusable("t.2", 3, 5), NoNotch("t.1", 5), NoNotch("t.2", 5)],
        ..PROGRAM
    },
    // x is empty at the end on both paths: moved out, or never assigned.
    // Nothing is dropped.
    Program {
        id: "rv3_issues/1804_runtime_moved_or_unassigned",
        note: "the drawing and rustc disagree there; the lines\' author has it",
        lines: &[Unusable("x", 2, 4), Usable("x", 4, 6), Unusable("x", 8, 10), NoNotch("x", 10)],
        known_wrong_lines: &[Unusable("x", 6, 10)],
        ..PROGRAM
    },
    // r still holds its mutable reference while shared borrows r, but r is only
    // borrowed, and n stays mutably borrowed.
    Program {
        id: "rv3_issues/1810_deref_deref_mut_ref",
        note: "**s += 1 writes to n, and n's dot on that line says nothing",
        lines: &[Unusable("n", 3, 7), Usable("n", 7, 9), Unusable("r", 4, 5), Usable("r", 5, 6), ReadOnly("r", 6, 7)],
        known_wrong_lines: &[Told("n", 5)],
        // Right: "This writes a new value to n through s."
        ..PROGRAM
    },
    // The first a loses a[0] to s, so only a[1] is dropped. The second a is
    // dropped as a whole.
    Program {
        id: "rv3_issues/1812_same_name_blocks_arrays",
        note: "a[1] is dropped on L2 on the only path, and the dot has no notch",
        says: &[("a>s@L2:arrow", Moves("a", "s")), ("a>s@L2:arrow", Moves("a", ""))],
        lines: &[Notch("a", 3), Notch("a", 2)],
        ..PROGRAM
    },
    // drop(*b) takes the String, so only the first Box's allocation is freed.
    // The second Box is dropped with its String.
    Program {
        id: "rv3_issues/1813_same_name_blocks_boxes",
        says: &[("b>drop@L2:arrow", Moves("*b", "drop")), ("b>drop@L2:arrow", Moves("*b", "")), ("b@L3:dot", Drops("b"))],
        lines: &[Notch("b", 3)],
        ..PROGRAM
    },
    // u keeps c borrowed until the println!. push gets the reference: rc isn't
    // copied, and c isn't moved.
    Program {
        id: "rv3_issues/1823_explicit_reborrow_of_mut",
        says: &[("u>c@L6:arrow", Ends("c", Mutable))],
        denies: &[("c@L6:dot", Moves("c", ""))],
        lines: &[Unusable("c", 4, 6), Usable("c", 6, 7), ReadOnly("rc", 4, 5), Notch("c", 7), Arrow("u", "c", 6)],
        ..PROGRAM
    },
    // Each lender keeps its own kind of borrow: a20 mutable, b20 immutable. The
    // Options may hold a reference to one of two or three Strings.
    Program {
        id: "known_bugs/1823_shared_ref_of_mut_hedge",
        says: &[("a20@L43-44:line", Lent("a20", Mutable)), ("b20@L43-44:line", Lent("b20", Shared)), ("q24@L69:dot", Ends("q24", Shared))],
        denies: &[("x19@L45:dot", Borrows("x19", Either))],
        lines: &[
            Unusable("a18", 29, 31), ReadOnly("b18", 30, 31), Usable("a18", 31, 45),
            Unusable("a20", 41, 44), ReadOnly("b20", 41, 44), Usable("a20", 44, 45),
            Unusable("a23", 60, 62), ReadOnly("b23", 61, 62), ReadOnly("c23", 61, 62),
            Unusable("p24", 68, 69), ReadOnly("q24", 66, 69),
        ],
        ..PROGRAM
    },
    // Every arm lends its own String, in its own way. r17 lets go of a17 when
    // it takes b17. r8 is an immutable reference, so r8.x can't be changed.
    Program {
        id: "known_bugs/1823_shared_ref_of_mut_siblings",
        note: "a9 is a String, without parts",
        says: &[
            ("a9@L97:dot", On("flag is true", &Borrows("a9", Mutable))),
            ("e9@L97:dot", Borrows("e9", Shared)),
            ("b12@L120:dot", Borrows("b12", Shared)),
            ("a17@L151:dot", Ends("a17", Mutable)),
            ("r17@L151:dot", Gets("r17")),
        ],
        lines: &[
            Unusable("a9", 97, 98), ReadOnly("e9", 97, 98), ReadOnly("b12", 121, 122),
            Usable("a17", 151, 154), ReadOnly("b17", 151, 153), Usable("b17", 153, 154), Unusable("a8", 91, 94), ReadOnly("r8.x", 91, 93),
        ],
        // Right: "While the mutable borrow of a9 lasts, you can't use a9."
        ..PROGRAM
    },
    // The iterator adapters keep the Vecs borrowed until the loop ends, each in
    // its own way.
    Program {
        id: "adapter_loops_on_mut_1066",
        note: "*x += *y changes *a, and a's dot on that line says nothing",
        says: &[("self.a@L10:dot", Ends("self.a", Mutable)), ("self.b@L10:dot", Ends("self.b", Shared))],
        lines: &[
            Unusable("self.a", 8, 10), ReadOnly("self.b", 8, 10), Usable("self.a", 10, 12), Usable("self.n", 8, 12),
            Unusable("a", 20, 22), ReadOnly("b", 20, 22), Usable("b", 22, 23),
            Unusable("a", 26, 29), Unusable("b", 26, 29), Unusable("v", 32, 34), Unusable("v", 37, 39),
        ],
        // Right: "On each pass, this writes a new value to *a through x."
        known_wrong_lines: &[Told("a", 21)],
        ..PROGRAM
    },
    // z borrows y, the reference, not x. *z = &c makes y point to c.
    Program {
        id: "advanced_deref",
        says: &[("y>z@L5:arrow", Gets("z")), ("c@L7:dot", Ends("c", Shared))],
        absent_marks: &["x>z@L5:arrow"],
        lines: &[ReadOnly("x", 4, 7), Unusable("y", 5, 7), ReadOnly("c", 6, 7), Solid("c", 7, 10), Solid("x", 7, 8), ReadOnly("x", 8, 9), NoLoneDot("x", 7), NoLoneDot("c", 7), NoLoneDot("y", 6), NoLoneDot("y", 7)],
        ..PROGRAM
    },
    // y never uses its reference to x, so x is free before y borrows c.
    Program {
        id: "advanced_deref2",
        says: &[("x@L3:dot", Ends("x", Mutable)), ("y@L5:dot", Gets("y"))],
        denies: &[("y@L5:dot", Moves("y", ""))],
        lines: &[Usable("x", 3, 9), Usable("c", 4, 5), Unusable("c", 5, 8), Usable("c", 8, 9), Usable("y", 5, 8)],
        ..PROGRAM
    },
    // *b = *d makes a point to y. b is read on L12, and then its borrow of a
    // ends. x stays borrowed until then as well.
    Program {
        id: "advanced_deref3",
        note: "the dot stands beside no line of d, which ends on L11",
        says: &[("b@L12:dot", Borrows("**b", Shared)), ("a@L12:dot", Ends("a", Mutable)), ("c@L11:dot", Ends("c", Mutable))],
        lines: &[ReadOnly("x", 5, 12), ReadOnly("y", 8, 12), Unusable("a", 6, 12), Unusable("c", 9, 11), Arrow("d", "b", 11), NoLooseDot("d", 12)],
        // Right: no dot on L12: d isn't used there.
        ..PROGRAM
    },
    // The references inside an enum value are lent, not moved: h gets reborrows
    // of *a and *b.
    Program {
        id: "aggregate_alias_1657",
        note: "b is borrowed until the write on L22 has happened. No arrow shows that h gets its references from a and b",
        denies: &[("a@L19:dot", Moves("a", "")), ("b@L19:dot", Moves("b", ""))],
        lines: &[ReadOnly("x", 5, 6), ReadOnly("a", 19, 21), Unusable("b", 19, 21), Usable("b", 21, 22)],
        // Right: "This writes a new value to y through b. The mutable borrow of y created for b ends here."
        known_wrong_lines: &[Arrow("a", "h", 19), Arrow("b", "h", 19)],
        ..PROGRAM
    },
    // rustc tracks a copied tuple, struct or array as a whole: every lender
    // stays borrowed until the last use of any part.
    Program {
        id: "aggregate_hold_end_1941",
        note: "items[1] is always &c. EMPTY's name is printed over flag's line",
        says: &[("a@L11:dot", Ends("a", Shared)), ("a@L22:dot", Ends("a", Shared)), ("a@L38:dot", Ends("a", Shared))],
        absent_marks: &["a@L186:dot"],
        lines: &[
            ReadOnly("a", 8, 11), ReadOnly("b", 8, 11), Usable("a", 11, 14),
            ReadOnly("a", 19, 22), ReadOnly("b", 19, 22), Usable("a", 22, 25),
            ReadOnly("a", 35, 38), ReadOnly("b", 35, 38), ReadOnly("a", 47, 51), ReadOnly("b", 47, 51), ReadOnly("c", 47, 51),
            ReadOnly("c", 98, 104), ReadOnly("a", 118, 120), ReadOnly("a", 127, 130), ReadOnly("b", 127, 130),
            ReadOnly("a", 183, 187), Unusable("data", 195, 199), Usable("data", 199, 200),
        ],
        // Right: "Copy from the immutable reference in items[1] to second."
        known_wrong_lines: &[HeaderClear("EMPTY")],
        ..PROGRAM
    },
    // The first loop keeps second borrowed until it ends, and the second loop
    // keeps first borrowed. Then second is lent once more.
    Program {
        id: "aggregate_iterator_controls_agg7",
        says: &[
            ("second@L21:dot", Ends("second", Shared)),
            ("first@L22:dot", Borrows("first", Shared)),
            ("second@L25:dot", Borrows("second", Shared)),
        ],
        lines: &[ReadOnly("second", 19, 21), Usable("second", 21, 25), ReadOnly("first", 22, 24), Usable("first", 24, 28), ReadOnly("second", 25, 27)],
        ..PROGRAM
    },
    // A reference that goes into a tuple, struct, array or enum keeps its
    // lender borrowed for as long as that value is used.
    Program {
        id: "aggregate_operand_loans_1657",
        note: "Pair::Values(..) builds a value: there is no call. refs' dots on L109 and L110 stand above its line, which starts on L111",
        says: &[("b@L123:dot", Borrows("b", Shared)), ("carried@L123:dot", Anything)],
        lines: &[Unusable("x", 7, 13), Usable("h", 12, 13), Unusable("x", 20, 27), Unusable("x", 64, 77), Usable("x", 77, 78), Unusable("x", 82, 87), Unusable("x", 98, 101), Unusable("a", 107, 112), ReadOnly("b", 109, 112), Unusable("a", 121, 124), ReadOnly("b", 123, 124), ReadOnly("c", 123, 124), NoLooseDot("refs", 110)],
        // Right: "While pair's first field is being made ready, you can read *r, but not change it."
        ..PROGRAM
    },
    // A raw pointer borrows nothing and moves nothing: source can still write
    // to x after ptr is made.
    Program {
        id: "aggregate_raw_coercion_1657",
        note: "x is borrowed until the write has happened",
        denies: &[("ptr@L4:dot", Moves("ptr", ""))],
        absent_marks: &["source>ptr@L4:arrow"],
        lines: &[Unusable("x", 3, 5), Usable("x", 5, 7), Usable("source", 3, 5)],
        // Right: "This writes a new value to x through source. The mutable borrow of x created for source ends here."
        ..PROGRAM
    },
    // A reference put into an Option is lent, and free again after the Option's
    // last use. Without a written type it is moved instead (original).
    Program {
        id: "aggregate_reborrow_1657",
        note: "later's dot on L61 stands above its line, which starts on L64",
        says: &[
            ("r@L5:dot", Borrows("*r", Shared)),
            ("r@L6:dot", Ends("*r", Shared)),
            ("m@L25:dot", Borrows("*m", Mutable)),
            ("p@L49:dot", On("flag is true", &Borrows("*p", Mutable))),
            ("parent@L61:dot", Borrows("*parent", Shared)),
        ],
        denies: &[("r@L5:dot", Moves("r", "")), ("m@L25:dot", Moves("m", "")), ("source@L40:dot", Moves("source", ""))],
        absent_marks: &["r>unwrap@", "s>unwrap@"],
        lines: &[ReadOnly("r", 5, 6), Usable("r", 6, 7), Unusable("b", 4, 7), ReadOnly("s", 16, 17), Unusable("m", 25, 26), Usable("m", 26, 27), Unusable("original", 33, 35), Usable("source", 39, 41), Unusable("p", 49, 50), ReadOnly("parent", 61, 65), Usable("parent", 65, 66), NoLooseDot("later", 61)],
        ..PROGRAM
    },
];
