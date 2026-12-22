//! Programs 81 to 160 of the old tests' list.
//!
//! Each entry's comment says what the old tests of `corpus.rs` were about.
//! A `known_wrong` text is followed by what the figure should say instead.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // r isn't used again when c is true, and is read once more when c is false:
    // on each path the borrow of s ends on this line, before s.push.
    Program {
        id: "rv3_issues/1695_mut_read_then_oneline_if",
        note: "push can borrow s only after r's borrow has ended, yet the end is told last",
        must_contain: &[
            ("s@L4:dot", "The mutable borrow of s created for r ends here on both paths."),
            ("r@L4:dot", "In the else branch, this is the last direct use of the current reference in r."),
            ("r@L4:dot", "When c is true, there are no more direct uses"),
        ],
        lines: &[Unusable("s", 3, 4), Usable("s", 4, 5), Arrow("r", "s", 4)],
        // Right: r's borrow ends, then push borrows s.
        known_wrong: &[("s@L4:dot", "the mutable borrow of s ends when push returns. The mutable borrow of s created for r ends here on both paths.")],
        ..PROGRAM
    },
    // `?` moves the Result out of a Box. On the early exit the Box itself is
    // still dropped, but nothing in it; a flag is needed only where the path matters.
    Program {
        id: "known_bugs/1699_try_projected_place",
        note: "*right was moved on every path on which its own ? fails",
        must_contain: &[
            ("moved@L7:dot", "When ? takes the early exit, Rust runs the Box destructor for moved here."),
            ("moved@L9:dot", "without dropping its contents"),
            ("polled@L19:dot", "When ? takes the early exit, Rust runs the Box destructor for polled here."),
            ("right@L78:dot", "When ? takes the early exit, Rust runs the Box destructor for right here."),
        ],
        must_not_contain: &[
            ("polled@L19:dot", "drop flag"),
            ("p@L28:dot", "Box"),
            ("(temporary)@L68:dot", "goes out of scope"),
        ],
        lines: &[Dashed("moved", 7, 9), Dashed("nested", 13, 15), Dashed("maybe_nested", 53, 55), Notch("moved", 7), Notch("moved", 9)],
        // Right: "When (*right)? fails, *right was moved out: Rust only frees right's Box."
        known_wrong: &[("right@L78:dot", "When one ? succeeds and the next fails, Rust checks a drop flag and drops *right only if it still holds a value.")],
        // The second dot on L52 stands between the lanes.
        known_wrong_lines: &[NoLooseDot("maybe_nested", 52)],
        ..PROGRAM
    },
    // &Ok(N) of a const is 'static, so nothing is dropped after the call.
    // &Err(message) is a real temporary: it lives as long as local, and is dropped.
    Program {
        id: "known_bugs/1700_promoted_named_constant",
        must_contain: &[
            ("message@L23:dot", "message's resource has moved."),
            ("(temporary)@L25:dot", "Rust drops this temporary here."),
        ],
        must_not_contain: &[("branch@L17:dot", "temporary"), ("tuple.0@L18:dot", "drops")],
        absent_marks: &["(temporary)@L15", "(temporary)@L16", "(temporary)@L17", "(temporary)@L18", "(temporary)@L19"],
        lines: &[Unusable("message", 23, 26), Notch("(temporary)", 25), ReadOnly("(temporary)", 23, 24)],
        ..PROGRAM
    },
    // take moves the captured s out as the closure's result, so dropping the
    // closure doesn't drop that String.
    Program {
        id: "rv3_issues/1702_fnmut_closure_takes_capture",
        must_contain: &[
            ("s@L4:dot", "s's resource has moved."),
            ("s>run@L4:arrow", "Move from s to the closure passed to run."),
        ],
        must_not_contain: &[("s@L4:dot", "dropped")],
        lines: &[Unusable("s", 4, 7), NoNotch("s", 4), Usable("out", 4, 5)],
        ..PROGRAM
    },
    // Calling a Box<dyn FnOnce> uses it up, also as a field; f = g fills f again
    // after f was moved into the call that is being prepared.
    Program {
        id: "rv3_issues/1704_fnonce_field_and_arg_reassign",
        note: "one step is told twice, and the article is wrong",
        must_contain: &[
            ("h.f@L4:dot", "Move from h.f to the FnOnce call."),
            ("f@L7:dot", "You can't use f until this assignment gives it a new value. f now holds a Box."),
            ("f@L8:dot", "f's resource has moved."),
        ],
        must_not_contain: &[("f@L7:dot", "drops the old value")],
        lines: &[Unusable("h.f", 4, 10), NoNotch("f", 7), Usable("f", 7, 8), Unusable("g", 7, 10), Unusable("f", 8, 10)],
        known_wrong: &[
            // Right: "h now owns an H."
            ("h@L3:dot", "h now owns a H."),
            // Right: only the first of the two sentences.
            ("h.f@L3:dot", "h.f receives the result of Box::new. This provides the result of Box::new for h.f."),
        ],
        ..PROGRAM
    },
    // keep stores r's reference in holder: println! lends only holder.r, and
    // its end is told for holder.r.
    Program {
        id: "rv3_issues/1706_reborrow_stored_in_holder",
        note: "a borrow doesn't `take effect`: it starts when the reference is made",
        must_contain: &[
            ("holder.r@L8:call", "println! borrows holder.r immutably for formatting."),
            ("holder.r@L8:dot", "The immutable borrow of holder.r ends when the call in println! returns."),
            ("s@L8:dot", "The mutable borrow of s created for r ends when the call in println! returns."),
        ],
        must_not_contain: &[("holder@L8:dot", "mutabl")],
        lines: &[Unusable("s", 5, 8), Unusable("r", 7, 8), Usable("s", 8, 9), Usable("holder", 7, 9)],
        // Right: "h.r now holds a mutable reference to *r."
        known_wrong: &[("r@L2:dot", "The mutable borrow of *r takes effect as the reference enters the new value.")],
        ..PROGRAM
    },
    // Two holders borrow s, h.r and other: s stays borrowed until other's last use.
    Program {
        id: "rv3_issues/1708_field_repoint_other_ref_borrows_lender",
        note: "drop(s) on L11 is E0505: other still borrows s",
        must_contain: &[
            ("t@L11:dot", "When c is true, the immutable borrow of t ends here."),
            ("s@L15:dot", "The immutable borrow of s created for other ends when the call in println! returns."),
        ],
        lines: &[ReadOnly("s", 8, 15), Usable("s", 15, 16), Arrow("other", "s", 15), Usable("t", 14, 16)],
        // Right: "When c is true, h.r's borrow of s ends here. s stays borrowed by other."
        known_wrong: &[("s@L11:dot", "When c is true, the immutable borrow of s ends here.")],
        ..PROGRAM
    },
    // r = &t is r's first assignment on that path, not a second reference.
    Program {
        id: "rv3_issues/1710_borrow_join_uncorrelated",
        note: "compiler words; and r's dots at the forks stand where r has no line",
        must_contain: &[("r@L9:dot", "When a is false and c is true, r now holds an immutable reference.")],
        must_not_contain: &[("r@L9:dot", "new"), ("r@L9:dot", "drops")],
        lines: &[Unusable("r", 2, 4), Unusable("r", 6, 9), Usable("t", 13, 14)],
        // Right: "r holds a reference only if a is true, so you can't use it here."
        known_wrong: &[("r@L7:dot", "At the join, only some incoming paths leave r fully initialized, so you can't use it as a whole.")],
        known_wrong_lines: &[NoLoneDot("r", 3), NoLoneDot("r", 8), NoLoneDot("r", 12)],
        ..PROGRAM
    },
    // The pattern moves q.a[0] when Some matches, before c is tested: it is
    // gone also when c is false, and q.a[1] is still dropped at the end.
    Program {
        id: "known_bugs/1711_struct_inner_move_chain",
        note: "the strip's text only repeats the column's name",
        must_contain: &[
            ("q.a>s@L7:arrow", "When Rust matches Some, move from the String in q.a[0] to s."),
            ("q@L10:dot", "Rust drops q.a[1]."),
        ],
        must_not_contain: &[("q.a>s@L7:arrow", "c is true"), ("r@L16:dot", "drops")],
        lines: &[Dashed("q.a", 9, 10), Dashed("r.pair", 13, 16), Notch("q", 10), NoNotch("r", 16)],
        // Right: "q.a owns its array here."
        known_wrong: &[("q.a@L7:line", "This line tracks q.a in the if branch.")],
        ..PROGRAM
    },
    // Of p.a only the second String is left to drop, and of p.q only the Box.
    // Where the moves are in an if, p.a[0] and *p.q need a flag.
    Program {
        id: "known_bugs/1711_struct_inner_moves",
        note: "p.z and p.q are dropped there too",
        must_contain: &[
            ("p@L9:dot", "Rust drops p.a[1] and p.z. *p.q was moved out."),
            ("p.a>x@L6:arrow", "Move from p.a[0] to x."),
            ("p.a@L17:dot", "Rust drops p.a[0] only if it still holds a value. Rust drops p.a[1]."),
            ("p@L22:dot", "*p.q was moved out."),
            ("p.q@L22:dot", "Rust runs the Box destructor for the old value in p.q."),
            ("p@L31:dot", "When ? succeeds, Rust drops p.a[1] and p.z."),
        ],
        lines: &[Notch("p.a", 9), Notch("p.q", 9), Dashed("p.a", 6, 9), Dashed("p.q", 7, 9), Usable("p.z", 6, 9), Usable("p", 22, 23)],
        // Right: "Rust drops p.a[1] and p.z, and what p.a[0] and p.q still hold."
        known_wrong: &[("p@L17:dot", "Rust drops the initialized fields of p separately. Rust drops p.a[1].")],
        ..PROGRAM
    },
    // r is a reference to p, and y one to a part of what r refers to.
    Program {
        id: "rv3_issues/1712_two_letelse_one_line",
        must_contain: &[
            ("p>r@L3:arrow", "r receives an immutable reference to p."),
            ("r>y@L3:arrow", "y receives an immutable reference to the Some part of *r."),
            ("p@L3:dot", "When matching Some then None, the immutable borrow of p created for r ends here."),
        ],
        must_not_contain: &[("r>y@L3:arrow", "reference to r")],
        lines: &[ReadOnly("p", 3, 4), Usable("p", 4, 5), ReadOnly("y", 3, 4)],
        ..PROGRAM
    },
    // The test's borrow of o ends before o = None replaces the value.
    Program {
        id: "rv3_issues/1714_while_chain_overwrite_order",
        must_contain: &[
            ("o@L3:dot", "the immutable borrow of o ends when len returns. When matching Some and x.len() > 1, Rust drops the old value in o before replacing it."),
            ("o@L3:dot", "When Rust matches None, the immutable borrow of o ends here."),
        ],
        lines: &[Notch("o", 3), Usable("o", 3, 4)],
        ..PROGRAM
    },
    // The closure writes through the reference in h.r. h isn't `mut`, so its
    // borrow is unique, neither shared nor mutable.
    Program {
        id: "rv3_issues/1716_closure_unique_capture_of_struct",
        note: "h isn't `mut`, so nothing can borrow it mutably",
        must_contain: &[
            ("h@L7:dot", "The unique borrow of h ends when f returns."),
            ("h@L6:dot", "this assignment writes a new value to the value behind field r of the captured h."),
        ],
        must_not_contain: &[("h@L6:dot", "new value to h"), ("h@L7:dot", "immutable")],
        lines: &[Unusable("h", 6, 7), Unusable("n", 5, 7), Usable("h", 7, 8), Arrow("f", "n", 7)],
        // Right: "h is uniquely borrowed by f. You can't use it directly here."
        known_wrong: &[("h@L6-7:line", "h is mutably borrowed.")],
        ..PROGRAM
    },
    // Between the start of v.remove( and the call itself, v can still be read.
    Program {
        id: "rv3_issues/1717_two_phase_multiline_remove",
        must_contain: &[
            ("v@L3:dot", "The call needs a mutable reference to v"),
            ("v@L3-4:line", "remove on L3 needs to borrow v mutably."),
            ("v@L5:dot", "remove borrows v mutably. The mutable borrow of v ends when remove returns."),
        ],
        lines: &[ReadOnly("v", 3, 5), Solid("v", 5, 6)],
        ..PROGRAM
    },
    // Two writes to h.r on one line are two borrows. t is still borrowed
    // through the old h.r when the first one starts; all of them end here.
    Program {
        id: "rv3_issues/1718_field_two_writes_one_line",
        note: "the two ends of a borrow of t can't be told apart",
        must_contain: &[
            ("s@L6:dot", "The immutable borrow of s ends here."),
            ("u@L6:dot", "The immutable borrow of u ends here."),
            ("h.r@L6:dot", "h.r receives an immutable reference to t. h.r now holds an immutable reference. h.r receives an immutable reference to u."),
        ],
        lines: &[
            Arrow("t", "h.r", 6), Arrow("u", "h.r", 6), Arrow("h.r", "s", 6), Arrow("h.r", "t", 6),
            ReadOnly("s", 4, 6), ReadOnly("t", 4, 6), Usable("s", 6, 7), Usable("t", 6, 7), Usable("u", 6, 7),
        ],
        // Right: "The borrow of t from L4 ends here, and the new one too."
        known_wrong: &[("t@L6:dot", "The immutable borrow of t ends here. The immutable borrow of t for h.r ends here.")],
        ..PROGRAM
    },
    // The borrow of s ends at the fork when c is true, and at the println!
    // otherwise. t's borrow, from L4, ends at once.
    Program {
        id: "rv3_issues/1722_repoint_arm_read_other_then_reassign",
        must_contain: &[
            ("s@L3:dot", "When c is true, the immutable borrow of s created for r ends here."),
            ("t@L4:dot", "The immutable borrow of t ends here."),
            ("r>s@L6:arrow", "In the else branch, the immutable borrow of s created for r ends when the call in println! returns."),
        ],
        must_not_contain: &[("s@L3:dot", "of t"), ("t@L4:dot", "of s"), ("r>s@L6:arrow", "of t")],
        lines: &[Usable("s", 7, 10), Usable("t", 7, 10), ReadOnly("u", 8, 9)],
        ..PROGRAM
    },
    // Five values from make reach s on one line, and the last four each drop
    // the one before. Each has its own arrow.
    Program {
        id: "rv3_issues/1723_five_calls_one_line",
        must_contain: &[
            ("make>s@L3:arrow", "s receives the value returned by make."),
            ("s@L3:dot", "Before the first reassignment, Rust drops the old value in s."),
            ("s@L3:dot", "Before the fourth reassignment, Rust drops the old value in s."),
        ],
        must_not_contain: &[("s@L3:dot", "fifth")],
        lines: &[Notch("s", 3), Usable("s", 3, 5)],
        ..PROGRAM
    },
    // The first pattern always takes chain_pair.0, and only then is enabled
    // tested: until its dot it holds its String. chain_pair.1 always keeps its own.
    Program {
        id: "known_bugs/1724_try_and_or_pattern_let_chains",
        note: "chain_pair.1 is never moved: rustc only refuses to tell the alternatives apart",
        must_contain: &[
            ("chain_pair.0@L11-12:line", "chain_pair.0 owns its String."),
            ("chain_pair.0>x@L12:arrow", "move from chain_pair.0 to x."),
            ("chain_pair.1@L15:dot", "Rust drops chain_pair.1 here."),
            ("a@L5:dot", "If the option is None, ? returns None to the caller."),
        ],
        lines: &[Unusable("chain_pair.0", 14, 15), Unusable("chain_pair.1", 12, 15), Notch("chain_pair.1", 15), NoNotch("chain_pair.0", 15), Unusable("x", 14, 15)],
        // Right: "The second pattern would move chain_pair.1, so rustc doesn't let you read it here."
        known_wrong: &[("chain_pair.1@L12-14:line", "chain_pair.1 may have been moved out on an earlier path, so you can't read it here.")],
        ..PROGRAM
    },
    // o? leaves only the try block, not the function: o's scope ends on L8.
    // d is dropped at the early exit, or moved on L6.
    Program {
        id: "rv3_issues/1726_try_block_scope_end",
        must_contain: &[
            ("o@L8:dot", "goes out of scope"),
            ("d@L5:dot", "When ? takes the early exit, d goes out of scope. Its resource is dropped."),
            ("d@L6:dot", "d's resource has moved into drop."),
        ],
        must_not_contain: &[("o@L5:dot", "to the caller"), ("o@L7:dot", "goes out of scope")],
        lines: &[Usable("o", 2, 8), Unusable("d", 6, 9), Notch("d", 5)],
        ..PROGRAM
    },
    // Calling p.f by value moves it, when c is true. p.z stays, and is always
    // dropped at the end; p.f only when c is false.
    Program {
        id: "rv3_issues/1730_fnonce_field_partly_moved",
        must_contain: &[
            ("p.f>p.f@L4:arrow", "When c is true, move from p.f to the FnOnce call."),
            ("p@L4:dot", "moving p.f out means you can't use p as a whole."),
            ("p.z@L7:dot", "The value in p.z is dropped here."),
            ("p.f@L7:dot", "drops p.f only if it still holds a value."),
        ],
        must_not_contain: &[("p@L4:dot", "p.z")],
        absent_marks: &["p.z@L4:dot"],
        lines: &[Usable("p.z", 2, 7), Dashed("p.f", 6, 7), Notch("p.z", 7), NoNotch("p.f", 7), Notch("p", 7)],
        ..PROGRAM
    },
    // choose may return either reference, so a and b both stay borrowed as long as
    // the result is used: through r, and then through v.
    Program {
        id: "rv3_issues/1732_choose_id_two_lenders",
        must_contain: &[
            ("r@L12:dot", "Rust keeps a borrowed through the last direct use of r. Rust keeps b borrowed through the last direct use of r."),
            ("a@L14:dot", "The mutable borrow of a ends when the call in println! returns."),
            ("b@L14:dot", "The immutable borrow of b ends when the call in println! returns."),
        ],
        must_not_contain: &[("a@L13:dot", "ends"), ("b@L13:dot", "ends")],
        lines: &[Unusable("a", 12, 14), ReadOnly("b", 12, 14), ReadOnly("r", 12, 13), Usable("a", 14, 15)],
        ..PROGRAM
    },
    // The tuple holds a copy of r, which borrows a, and a new reference to b.
    Program {
        id: "rv3_issues/1732_extend_mixed_tuple",
        must_contain: &[
            ("r@L6:dot", "This copies the immutable reference in r."),
            ("a@L7:dot", "The mutable borrow of a ends when len returns."),
            ("b@L7:dot", "The mutable borrow of b ends when len returns."),
        ],
        must_not_contain: &[("r@L6:dot", "moved")],
        lines: &[Unusable("a", 4, 7), Unusable("b", 6, 7), Usable("a", 7, 8), Usable("b", 7, 8), Arrow("v", "a", 7), Arrow("v", "b", 7)],
        ..PROGRAM
    },
    // store puts both references into v: of a, taken from `&mut a`, and of b.
    Program {
        id: "rv3_issues/1732_receiver_store_two_args",
        must_contain: &[
            ("a@L18:dot", "The mutable borrow of a starts here (requires mut on a)."),
            ("w>a@L20:arrow", "The mutable borrow of a ends when the call in println! returns."),
            ("w>b@L20:arrow", "The immutable borrow of b ends when the call in println! returns."),
        ],
        must_not_contain: &[("a@L18:dot", "immutabl"), ("a@L18:dot", "ends")],
        lines: &[Arrow("a", "v", 18), Arrow("b", "v", 18), Unusable("a", 18, 20), ReadOnly("b", 18, 20), Usable("a", 20, 21)],
        ..PROGRAM
    },
    // rx refers to x or to y, so on each path one of a's and b's borrows is
    // over. After the join both stay borrowed: a.push is E0499 there.
    Program {
        id: "rv3_issues/1732_ref_to_one_of_two_holders",
        note: "compiler words: a reader doesn't know a checker that tracks something",
        must_contain: &[
            ("x>rx@L11:arrow", "When flag is true, rx receives an immutable reference to x."),
            ("y>rx@L11:arrow", "In the else branch, the immutable borrow of y starts here."),
        ],
        lines: &[Unusable("a", 8, 14), ReadOnly("b", 10, 14), ReadOnly("x", 11, 13), ReadOnly("y", 11, 13), Usable("a", 14, 15), Usable("y", 13, 15)],
        // Right: "If w holds a's reference, the mutable borrow of a ends here."
        known_wrong: &[("a@L14:dot", "The checker stops tracking a possible mutable borrow of a here.")],
        ..PROGRAM
    },
    // Each function stores references of different kinds. What lends &mut can't
    // be used, what lends & can be read; pick makes no flow between p and q.
    Program {
        id: "known_bugs/1732_stored_loan_kinds",
        note: "nothing on the page says what a direct or an indirect use is",
        must_contain: &[
            ("c@L25:dot", "The mutable borrow of c ends when the call in println! returns."),
            ("d@L25:dot", "The immutable borrow of d used for y in choose ends when the call in println! returns."),
            ("j@L57:dot", "The mutable borrow of j ends when the call in println! returns."),
            ("k@L57:dot", "The immutable borrow of k used for argument 2 of store ends when the call in println! returns."),
            ("p@L71:dot", "The mutable borrow of p ends when the call in println! returns."),
            ("q@L71:dot", "The immutable borrow of q ends when the call in println! returns."),
        ],
        must_not_contain: &[("q@L71:dot", "mutable borrow of p"), ("nested@L71:dot", "borrow of p"), ("self@L45:dot", "immutabl"), ("dest@L25:dot", "borrow of c")],
        absent_marks: &["q>p@L", "p>q@L", "k>v@L54:arrow:mutable"],
        lines: &[
            Unusable("c", 22, 25), ReadOnly("d", 22, 25), Unusable("j", 54, 57), ReadOnly("k", 54, 57),
            ReadOnly("q", 68, 71), Unusable("p", 70, 71), Arrow("j", "v", 54), Arrow("k", "v", 54),
        ],
        // Right: "nested keeps p's reference: p is used no more by name."
        known_wrong: &[("p@L70:dot", "This is the last direct use of p. Indirect uses count separately.")],
        ..PROGRAM
    },
    // Each `?` can return early. What the function owns there is dropped on that
    // path, also the loop's iterator; what moved into the call is not told as a drop.
    Program {
        id: "known_bugs/1736_try_call_arguments",
        note: "one variable is called iter in this function, so its line number tells nothing",
        must_contain: &[
            ("o@L8:dot", "If the option is None, ? returns None to the caller."),
            ("s@L8:dot", "When ? takes the early exit, s goes out of scope."),
            ("(temporary)@L34:dot", "When ? fails, Rust drops this iterator here."),
            ("local@L34:dot", "When ? fails, local goes out of scope. Its resource is dropped."),
            ("(temporary)@L36:dot", "When the loop runs out of items, Rust drops this iterator here."),
        ],
        must_not_contain: &[("item@L34:dot", "dropped"), ("items@L38:dot", "resource is dropped"), ("iter@L38:dot", "resource is dropped")],
        lines: &[Notch("s", 8), Notch("local", 34), Notch("(temporary)", 34), Usable("s", 8, 11), Unusable("iter", 32, 38)],
        // Right: "iter owns its IntoIter."
        known_wrong: &[("iter@L31-32:line", "iter from L31 owns its IntoIter.")],
        ..PROGRAM
    },
    // When c is true r isn't read again, so s is free for push before r is
    // given another reference.
    Program {
        id: "rv3_issues/1740_repoint_arm_uses_lender_first",
        note: "the strip has no length, and its text says nothing about s",
        must_contain: &[
            ("s@L3:dot", "When c is true, the immutable borrow of s created for r ends here."),
            ("s@L4:dot", "When c is true, push borrows s mutably"),
            ("s@L7:dot", "In the else branch, the immutable borrow of s created for r ends when the call in println! returns."),
        ],
        must_not_contain: &[("s@L4:dot", "for r"), ("s@L3:dot", "line 5")],
        lines: &[ReadOnly("s", 2, 3), Usable("s", 8, 9), Arrow("r", "t", 5), Arrow("r", "s", 7)],
        // Right: no strip, or "s is borrowed immutably by r."
        known_wrong: &[("s@L3:line", "The immutable borrow of s reaches this test, before the paths split.")],
        ..PROGRAM
    },
    // r's last use before both assignments is the test, so s is free in both arms.
    Program {
        id: "rv3_issues/1741_cond_last_use_then_repoint_all_paths",
        must_contain: &[
            ("s@L3:dot", "The immutable borrow of s created for r ends when is_empty returns."),
            ("r@L9:dot", "When b is true, r receives an immutable reference to t."),
            ("r@L11:dot", "In the else branch, r receives an immutable reference to u."),
        ],
        must_not_contain: &[("s@L4:dot", "for r"), ("s@L6:dot", "for r")],
        lines: &[ReadOnly("s", 2, 3), Solid("s", 3, 14), ReadOnly("t", 12, 13), ReadOnly("u", 12, 13), Usable("t", 13, 14)],
        ..PROGRAM
    },
    // y keeps the reference that x had, and x gets it back by a copy. So a
    // stays borrowed through both writes to x, and b by x only for a moment.
    Program {
        id: "rv3_issues/1742_copy_chain_over_four_c",
        note: "x and y are both `&String`: `x = y` copies y's reference",
        must_contain: &[
            ("y@L5:dot", "y now holds a copy of the immutable reference in x."),
            ("k@L5:dot", "k now holds a copy of the immutable reference in x."),
            ("a@L6:dot", "The mutable borrow of a ends when the call in println! returns."),
            ("b@L6:dot", "The immutable borrow of b ends"),
        ],
        must_not_contain: &[("x@L5:dot", "borrow of a ends"), ("a@L6:dot", "for k")],
        absent_marks: &["x>b@L6:arrow"],
        lines: &[Unusable("a", 4, 6), Usable("a", 6, 7), Arrow("y", "a", 6), ReadOnly("b", 5, 6)],
        // Right: "x now holds a copy of the immutable reference in y."
        known_wrong: &[("x@L5:dot", "x now holds an immutable reborrow through y.")],
        ..PROGRAM
    },
    // The return leaves from L5, so c, q, b and _old go on beside it. What is
    // dropped at the return is told there and not again.
    Program {
        id: "rv3_issues/1743_return_if_rebox",
        note: "the return's own drops are on L5; L8 is only reached without it",
        must_contain: &[
            ("_old@L5:dot", "Its resource is dropped."),
            ("b@L5:dot", "Rust runs the Box destructor for the old value in b."),
            ("_old@L8:dot", "_old goes out of scope. Its resource is dropped."),
        ],
        must_not_contain: &[("c@L8:dot", "_old"), ("q@L8:dot", "_old")],
        lines: &[Usable("c", 6, 8), Usable("q", 6, 7), Dashed("b", 6, 8), Usable("_old", 6, 8), Unusable("q", 7, 8)],
        known_wrong: &[
            // Right: only the sentence for the path that arrives there.
            ("_old@L8:dot", "On return at L5, _old goes out of scope. Its resource is dropped."),
            // Right: `if true` always holds, so these texts need no condition.
            ("q@L7:dot", "When the Boolean constant tests false"),
        ],
        ..PROGRAM
    },
    // s moves into the vector, and drop takes the vector: s itself isn't dropped by name.
    Program {
        id: "rv3_issues/1745_drop_of_temp_vec",
        must_contain: &[
            ("s@L3:dot", "This provides the value moved from s for element 0 of the new vector."),
            ("s>drop@L3:fn", "The result of vec! moves to drop."),
        ],
        must_not_contain: &[("s@L3:dot", "moved into drop"), ("s@L4:dot", "dropped")],
        lines: &[Unusable("s", 3, 5), NoNotch("s", 3), NoNotch("s", 4)],
        ..PROGRAM
    },
    // hold.r refers to a or, after the if, to b. When flag is true, the borrow
    // of a ends before the write; after the join both are borrowed.
    Program {
        id: "rv3_issues/1747_holder_overwritten_if",
        note: "an H, not a H",
        must_contain: &[
            ("a@L6:dot", "When flag is true, the immutable borrow of a ends here."),
            ("b@L7:dot", "When flag is true, the immutable borrow of b starts here."),
        ],
        must_not_contain: &[("a@L7:dot", "ends"), ("a@L8:dot", "is borrowed again")],
        lines: &[ReadOnly("a", 5, 6), ReadOnly("a", 8, 9), ReadOnly("b", 8, 9), Usable("a", 9, 10), Usable("b", 9, 10), ReadOnly("hold.r", 8, 9)],
        // Right: "When flag is true, hold now holds an H."
        known_wrong: &[("hold@L7:dot", "hold now holds a H.")],
        ..PROGRAM
    },
    // Every pass overwrites hold.r. Its borrow of a is over when an item
    // arrives, and lasts to L9 only when no pass runs.
    Program {
        id: "rv3_issues/1747_holder_overwritten_loop",
        note: "a.push is allowed right after L6, so the borrow has ended there and not on L7",
        must_contain: &[("b@L7:dot", "The immutable borrow of b starts here."), ("hold.r@L7:dot", "hold.r receives an immutable reference to b.")],
        must_not_contain: &[("a@L7:dot", "The borrow ended here")],
        lines: &[ReadOnly("a", 5, 6), Usable("a", 6, 8), ReadOnly("a", 8, 9), ReadOnly("b", 7, 9), Usable("a", 9, 10)],
        // Right, on L6: "When an item arrives, the immutable borrow of a ends here."
        known_wrong: &[("a@L7:dot", "On each pass, the checker stops tracking a possible immutable borrow of a here.")],
        ..PROGRAM
    },
    // Only the if's true branch borrows a and b. After the if let, on both of
    // its paths, b is free for `b = 3`.
    Program {
        id: "rv3_issues/1750_if_arms_mixed_kinds",
        must_contain: &[
            ("b@L5:dot", "When cond is true, the mutable borrow of b starts here (requires mut on b)."),
            ("a@L5:dot", "When cond is true, the immutable borrow of a starts here."),
            ("h>m@L6:arrow", "In the Some arm, move from the mutable reference"),
        ],
        must_not_contain: &[("b@L6:dot", "Else"), ("a@L5:dot", "In the else branch"), ("b@L7:dot", "drops")],
        lines: &[ReadOnly("a", 5, 6), Unusable("b", 5, 6), Solid("b", 6, 8), Usable("a", 6, 8)],
        ..PROGRAM
    },
    // On L3 r's borrow of s ends with len, push then borrows s, and r borrows
    // it anew. t is borrowed only for a moment.
    Program {
        id: "rv3_issues/1752_several_writes_one_line",
        must_contain: &[
            ("s@L3:dot", "The immutable borrow of s created for r ends when len returns. push borrows s mutably (requires mut on s). The mutable borrow of s ends when push returns. The immutable borrow of s starts here."),
            ("s@L3:call", "push borrows s mutably."),
            ("t@L3:dot", "The immutable borrow of t ends here."),
        ],
        must_not_contain: &[("r@L3:dot", "When"), ("s@L3:dot", "When")],
        lines: &[ReadOnly("s", 2, 4), Usable("t", 3, 5), Usable("s", 4, 5)],
        ..PROGRAM
    },
    // either is empty from L3 on, and only the c path gives it a value again.
    // Both arms leave the block, so on L12 it can't be used.
    Program {
        id: "rv3_issues/1755_labeled_both_arms_break",
        note: "either was moved on every path; what differs is whether it got a new value",
        must_contain: &[("either@L6:dot", "When c is true, either now owns a String"), ("either@L13:dot", "drops either only if it still holds a value.")],
        must_not_contain: &[("either@L6:dot", "drops the old value")],
        lines: &[Unusable("either", 3, 6), Usable("either", 6, 7), Dashed("either", 11, 13), NoNotch("either", 6), NoNotch("either", 13)],
        // Right: "either holds a value only if c is true, so you can't read it here."
        known_wrong: &[("either@L11-13:line", "either may have been moved out on an earlier path")],
        ..PROGRAM
    },
    // The closure borrows both fields. After its call r only refers to p.a, so
    // p.b can be changed while p.a stays borrowed.
    Program {
        id: "rv3_issues/1758_closure_two_field_captures",
        note: "p.b.clear() on L4 is E0502 too: g borrows both fields until its call on L5",
        must_contain: &[
            ("p.b@L5:dot", "The immutable borrow of p.b ends when g returns."),
            ("p.a@L7:dot", "The immutable borrow of p.a ends when the call in println! returns."),
        ],
        must_not_contain: &[("p.a@L5:dot", "ends"), ("p@L5-7:line", "p.b")],
        lines: &[ReadOnly("p.a", 4, 7), ReadOnly("p.b", 4, 5), Solid("p.b", 5, 8), ReadOnly("p", 4, 7), Arrow("g", "p.b", 5)],
        // Right: "While p.a and p.b are borrowed immutably, you can't move p as a whole or change them."
        known_wrong: &[("p@L4-5:line", "While p.a is borrowed immutably, you can't move p as a whole, change p.a or borrow p.a mutably.")],
        ..PROGRAM
    },
    // f took owned by move and lends s, and moves on to g in one arm. The call
    // uses the closure up, so the borrow of s ends in each arm after its call.
    Program {
        id: "rv3_issues/1759_closure_moved_in_one_arm",
        must_contain: &[
            ("owned@L5:dot", "owned's resource has moved."),
            ("s@L8:dot", "When c is true, the immutable borrow of s ends when g returns."),
            ("s@L11:dot", "In the else branch, the immutable borrow of s ends when f returns."),
        ],
        must_not_contain: &[("s@L5:dot", "move"), ("s@L7:dot", "ends"), ("s@L8:dot", "drop")],
        lines: &[ReadOnly("s", 5, 6), Unusable("owned", 5, 13), Usable("s", 12, 13), Unusable("f", 12, 13), Unusable("g", 8, 13)],
        ..PROGRAM
    },
    // While insert's arguments are made, p can still be read. Then r borrows
    // p.a, and with it p as a whole, until its last use.
    Program {
        id: "rv3_issues/1765_two_phase_multiline_insert",
        must_contain: &[
            ("p.a@L4:dot", "The call needs a mutable reference to p.a (requires mut on p)."),
            ("p@L5:dot", "The immutable borrow of p ends when see returns."),
            ("p.a@L7:dot", "The mutable borrow of p.a ends when push returns."),
        ],
        must_not_contain: &[("p@L4:dot", "needs a mutable reference to p "), ("p.a@L6:dot", "ends")],
        lines: &[ReadOnly("p", 4, 6), ReadOnly("p.a", 4, 6), Unusable("p", 6, 7), Unusable("p.a", 6, 7), Usable("p.a", 7, 8), Usable("r", 6, 7)],
        ..PROGRAM
    },
    // Writing h ends the need for p.0's borrow at once. h.a then holds a copy
    // of other's reference, so p.1 stays borrowed until h.a's last use.
    Program {
        id: "rv3_issues/1766_overwrite_sibling_field_same_row",
        note: "other isn't used after L6, h.a holds the reference now; and other's dot on L7 stands beside no line",
        must_contain: &[
            ("p.0@L4:dot", "The immutable borrow of p.0 ends here."),
            ("other@L6:dot", "This is the last direct use of the reference in other."),
            ("p.1@L7:dot", "ends when the call in println! returns."),
        ],
        must_not_contain: &[("p.1@L6:dot", "ends"), ("p@L4-6:line", "p.0")],
        lines: &[Solid("p.0", 5, 8), ReadOnly("p.1", 4, 7), ReadOnly("p", 4, 7), Usable("p.1", 7, 8), ReadOnly("h.a", 6, 7)],
        // Right: "While p.1 is borrowed immutably through h.a, …"
        known_wrong: &[("p@L6-7:line", "While p.1 is borrowed immutably through other")],
        known_wrong_lines: &[NoLooseDot("other", 7)],
        ..PROGRAM
    },
];
