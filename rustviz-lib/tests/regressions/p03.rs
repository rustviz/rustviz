//! Programs 161 to 240 of the old tests' list.
//!
//! Each entry's comment says what the old tests of `corpus.rs` were about.
//! A `known_wrong` text is followed by what the figure should say instead.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // The one lifetime of two ties d8 to both arguments, which are the same *x:
    // so s stays borrowed through d8 up to d8's last use. The reference
    // written into x on L11 doesn't reach d8.
    Program {
        id: "alias_d_later",
        note: "the new reference in x isn't told: only the borrow of x the write goes through",
        must_contain: &[
            ("d8@L10:dot", "In two's signature, c (from *x) shares a lifetime with the return type."),
            ("d8@L10:dot", "In two's signature, d (from *x) shares a lifetime with the return type."),
            ("s@L11-12:line", "s is borrowed immutably through d8."),
        ],
        must_not_contain: &[("s@L11-12:line", "through x"), ("d8@L10:dot", "x changed")],
        absent_marks: &["d8@L11:dot", "d8.a@L11:dot"],
        lines: &[ReadOnly("s", 9, 12), Usable("s", 12, 13), Unusable("x", 11, 13)],
        // Right: "... x now holds a new immutable reference to s."
        known_wrong: &[("x@L11:dot", "The mutable borrow of x starts here (requires mut on x). The mutable borrow of x ends here.")],
        ..PROGRAM
    },
    // **z = &t writes x, not m: h.r may refer to t, so s2, t and s all stay
    // borrowed up to h.r's last use.
    Program {
        id: "alias_d_nested",
        note: "x's own column doesn't say that x gets the new reference",
        must_contain: &[
            ("z@L15:dot", "This assignment writes a new immutable reference to **z."),
            ("t@L17:dot", "The immutable borrow of t ends when the call in println! returns."),
        ],
        must_not_contain: &[("m@L15:dot", "receives"), ("h.r@L16:dot", "s2"), ("t>z@L15:arrow", "stored in m")],
        lines: &[ReadOnly("t", 15, 17), ReadOnly("s", 16, 17), ReadOnly("s2", 11, 17), Unusable("x", 13, 15), Usable("x", 15, 16), Usable("t", 17, 18)],
        // Right: "Writing through z makes x point to t. The mutable borrow of x created for m ends here."
        known_wrong: &[("x@L15:dot", "The mutable borrow of x created for m ends here.")],
        ..PROGRAM
    },
    // &q may be stored in second. Writing &b through m makes first point to b;
    // the signature's one lifetime keeps a and b borrowed all the same.
    Program {
        id: "alias_d_other",
        must_contain: &[
            ("q>second@L13:arrow", "src in store_second receives an immutable reborrow of &q."),
            ("first@L14:dot", "Writing through m makes first point to b."),
        ],
        must_not_contain: &[("first@L14-15:line", "to a"), ("a@L15:dot", "first still points to a"), ("a@L15:dot", "second held this")],
        lines: &[ReadOnly("a", 10, 15), ReadOnly("q", 13, 15), Unusable("first", 12, 14), Usable("first", 14, 15), Usable("a", 16, 17)],
        ..PROGRAM
    },
    // The reference is written through the raw pointer p; p doesn't borrow t.
    // h.r may refer to t, so t stays borrowed up to h.r's last use.
    Program {
        id: "alias_d_raw",
        must_contain: &[
            ("p@L13:dot", "&raw mut x takes the address of x without borrowing it."),
            ("p@L14:dot", "This writes through the raw pointer p. *p receives an immutable reference to t."),
            ("h.r>s@L16:arrow", "The immutable borrow of s ends when the call in println! returns."),
        ],
        must_not_contain: &[("t@L14-15:line", "through p"), ("h.r@L15:dot", "s2")],
        lines: &[Usable("x", 12, 15), ReadOnly("t", 14, 16), ReadOnly("s", 15, 16), Usable("p", 13, 17), Usable("t", 16, 17)],
        ..PROGRAM
    },
    // first = &b changes first, but a stays borrowed: init has a too, and the
    // signature ties first and second to one lifetime.
    Program {
        id: "alias_d_redirect",
        must_contain: &[
            ("first@L13:dot", "first now holds an immutable reference. first receives an immutable reference to b."),
            ("a@L15:dot", "The immutable borrow of a created for init ends when eq returns."),
        ],
        must_not_contain: &[("init@L15:dot", "first"), ("second@L12:dot", "drops")],
        lines: &[ReadOnly("a", 8, 14), Unusable("first", 12, 13), ReadOnly("first", 13, 14), ReadOnly("init", 8, 14), Usable("a", 15, 16)],
        ..PROGRAM
    },
    // Every pass makes a new d8 from *x; x stays readable, and s is given back
    // after the loop.
    Program {
        id: "alias_d_repeat",
        note: "it tells the borrows Rust makes to convert an argument, not what the program says",
        must_contain: &[
            ("d8@L11:dot", "On each pass, d8 now owns a Two."),
            ("s@L13:dot", "After the loop, the immutable borrow of s created for x ends here."),
        ],
        must_not_contain: &[("d8@L12:dot", "s"), ("x@L11:dot", "last direct use")],
        lines: &[Usable("x", 9, 13), ReadOnly("s", 9, 13), Usable("s", 13, 14)],
        // Right: "On each pass, the immutable borrow of *x for d8 ends here."
        known_wrong: &[("x@L12:dot", "the immutable borrow of *x and its reborrow used to prepare argument 1 of two end here. The immutable borrow of *x and its reborrow used to prepare argument 2 of two end here.")],
        ..PROGRAM
    },
    // replace puts &t into x and gives back the old reference: t's borrow goes
    // into x and on into h.r, not into _old.
    Program {
        id: "alias_d_replace",
        note: "the sentences about h.r stand on t's dot, and h.r's own dot is silent",
        must_contain: &[
            ("std::mem::replace>_old@L13:arrow", "_old receives the immutable reference returned by replace."),
            ("t>x@L13:arrow", "Argument 2 of replace receives an immutable reborrow of &t."),
        ],
        must_not_contain: &[("_old@L13:dot", "to t"), ("_old@L13:dot", "to x")],
        absent_marks: &["_old>x@L13", "x>_old@L13", "t>_old@L13"],
        lines: &[ReadOnly("t", 13, 15), ReadOnly("s", 14, 15), ReadOnly("s2", 11, 15), Unusable("_old", 13, 16), Usable("t", 15, 16)],
        // Right, on h.r's dot: "This is the last direct use of h.r."
        known_wrong: &[("t@L15:dot", "Rust converts h.r to std::ptr::eq's first *const String to compare addresses. This is h.r's last direct use.")],
        known_wrong_lines: &[Told("h.r", 15)],
        ..PROGRAM
    },
    // The closure in change writes &b into first when it is called; a and q
    // stay borrowed through second's last use.
    Program {
        id: "alias_d_slot_capture",
        note: "a closure that writes needs mutable access; and the call doesn't tell the write into first",
        must_contain: &[
            ("change@L15:call", "The call takes a mutable reference to the closure in change (requires mut on change)."),
            ("change@L16-17:line", "You can't use change after the read on L16. That would keep first mutably borrowed across the read."),
            ("b>change@L14:arrow", "The closure in change captures an immutable reference to b."),
        ],
        must_not_contain: &[("first@L15-16:line", "to a"), ("a@L16:dot", "first still points to a")],
        lines: &[Unusable("first", 12, 15), Usable("first", 15, 16), Unusable("m", 14, 18), Usable("change", 14, 16), ReadOnly("a", 8, 16)],
        // Right: "The closure captures m by mutable reference, to write to *m."
        known_wrong: &[("m>change@L14:arrow", "The closure takes a unique borrow of *m.")],
        ..PROGRAM
    },
    // The write of &b goes through a raw pointer made from m: it changes first,
    // and no borrow is recorded for it.
    Program {
        id: "alias_d_slot_raw",
        note: "the same write as in alias_d_other, but no arrow brings &b to m",
        must_contain: &[
            ("m@L15:dot", "Rust forms &raw mut *m and writes &b through that pointer."),
            ("first@L15:dot", "The mutable borrow of first created for m ends here."),
        ],
        must_not_contain: &[("first@L15-16:line", "to a"), ("a@L16:dot", "first still points to a")],
        lines: &[Unusable("first", 12, 15), Usable("first", 15, 16), ReadOnly("a", 8, 16), ReadOnly("b", 9, 16), Unusable("m", 15, 18)],
        known_wrong_lines: &[Arrow("b", "m", 15)],
        ..PROGRAM
    },
    // longest's result may be either argument, whatever their lengths: s and s2
    // both stay borrowed up to h.r's last use. h.n's use keeps s2 borrowed in
    // the other branch.
    Program {
        id: "alias_d_tie",
        note: "the dots of h, h.r and h.n on L20 have no words",
        must_contain: &[
            ("s@L16:dot", "When s.len() > 1, the immutable borrow of s ends when the call in println! returns."),
            ("s2@L16:dot", "The immutable borrow of s2 used for a in longest ends when the call in println! returns."),
            ("s2@L19:dot", "When s.len() > 1 tests false then true, the immutable borrow of s2 ends here."),
            ("s2@L15-16:line", "Even after the write to h.r, Rust keeps s2 immutably borrowed for h."),
        ],
        must_not_contain: &[("h.r@L15:dot", "returns the first"), ("h.r@L15:dot", "to s2")],
        lines: &[ReadOnly("s", 15, 16), ReadOnly("s2", 13, 16), ReadOnly("s2", 17, 19), Unusable("s", 18, 20), Usable("s2", 20, 21)],
        // Right: "When s.len() > 1 is false on both lines, ..."
        known_wrong: &[("s2@L20:dot", "On this path, the immutable borrow of s2 ends here.")],
        ..PROGRAM
    },
    // _addr is never used, so x can be read again at once; h.r may be either
    // argument, so s and s2 stay borrowed.
    Program {
        id: "alias_d_unused",
        must_contain: &[
            ("_addr@L13:dot", "There are no further direct uses of this reference in _addr."),
            ("x@L13:dot", "The mutable borrow of x created for _addr ends here."),
            ("s2@L14-15:line", "Even after the write to h.r, Rust keeps s2 immutably borrowed for h."),
        ],
        must_not_contain: &[("h.r@L14:dot", "s2"), ("h.r@L14:dot", "to s.")],
        lines: &[Usable("x", 12, 14), Unusable("_addr", 13, 16), ReadOnly("s", 14, 15), ReadOnly("s2", 11, 15), Usable("t", 9, 16)],
        ..PROGRAM
    },
    // v copies x after the write through z: v may refer to t, so t stays
    // borrowed up to h.r's last use.
    Program {
        id: "alias_d_via",
        must_contain: &[
            ("v@L13:dot", "v now holds a copy of the immutable reference in x."),
            ("x>v@L13:arrow", "Copy from the immutable reference in x to v."),
        ],
        must_not_contain: &[("v@L13:dot", "s2"), ("v@L13-14:line", "s2"), ("x@L13:dot", "passing")],
        lines: &[ReadOnly("t", 13, 15), ReadOnly("v", 13, 14), Unusable("v", 14, 16), Usable("t", 15, 16)],
        ..PROGRAM
    },
    // a, b, c refer to each other in a chain. println! needs **c, a copy of a:
    // only x and a stay borrowed until it returns.
    Program {
        id: "aliasing1",
        must_contain: &[
            ("x@L6:dot", "The immutable borrow of x created for a ends when the call in println! returns."),
            ("a@L6:dot", "The immutable borrow of a created for b ends when the call in println! returns."),
            ("b@L6:dot", "The immutable borrow of b created for c ends here."),
            ("c@L6:dot", "println! borrows **c immutably for formatting."),
        ],
        must_not_contain: &[("b@L6:dot", "println!"), ("x@L3-4:line", "through b")],
        lines: &[ReadOnly("x", 3, 6), ReadOnly("a", 3, 6), ReadOnly("b", 4, 6), ReadOnly("c", 5, 6), Unusable("c", 6, 7)],
        ..PROGRAM
    },
    // b = &mut c ends the borrow of a, so a is readable again; but the type of
    // b holds one lifetime for both, so x stays borrowed up to b's last use.
    Program {
        id: "aliasing2",
        must_contain: &[
            ("a@L6:dot", "The mutable borrow of a created for b ends here."),
            ("b@L7:dot", "b receives a mutable reference to c."),
            ("x@L9:dot", "The mutable borrow of x created for a ends when the call in println! returns."),
            ("b@L9:call", "println! borrows **b immutably for formatting."),
        ],
        must_not_contain: &[("a@L6-8:line", "through b"), ("x@L8:dot", "ends"), ("z@L8:dot", "ends")],
        lines: &[Unusable("x", 4, 9), Usable("a", 6, 8), Unusable("c", 7, 9), Unusable("z", 5, 9), Solid("x", 9, 10), NoLooseDot("b", 9)],
        ..PROGRAM
    },
    // push_str gets the reference that world_slice returns.
    Program {
        id: "anonymous_call",
        must_contain: &[
            ("push_str@L3:fn", "push_str reborrows world_slice's result immutably."),
            ("z@L3:dot", "push_str borrows z mutably (requires mut on z) until the call returns."),
        ],
        must_not_contain: &[("push_str@L3:fn", "hello")],
        lines: &[Usable("z", 2, 4), Notch("z", 4)],
        ..PROGRAM
    },
    // The caller gets a copy of z; f's result goes to x.
    Program {
        id: "anonymous_copy2caller",
        must_contain: &[
            ("z>caller@L11:arrow", "Copy from z to the return value. bool implements Copy"),
            ("f>x@L2:arrow", "x receives the value returned by f."),
        ],
        must_not_contain: &[("x@L3:dot", "drop"), ("z@L12:dot", "drop"), ("z@L11:dot", "ove from")],
        lines: &[NoNotch("x", 3), NoNotch("z", 12)],
        ..PROGRAM
    },
    // The value of a match, an if or a block has no name of its own: the page
    // says what each arm gives, and nothing "anonymous".
    Program {
        id: "anonymous_copy_source",
        note: "one path's step is told twice, and the other path isn't named",
        must_contain: &[
            ("len>n@L6:arrow", "In the Some arm, n receives the value returned by len once the let ends on L8."),
            ("n@L7:dot", "In the None arm, n holds a usize once the let ends on L8."),
            ("t>k@L11:arrow", "Copy from t to k."),
            ("m@L10:dot", "In the else arm, m receives a copy of n."),
        ],
        must_not_contain: &[("n@L8-10:line", "nonymous"), ("m@L10:dot", "nonymous"), ("k@L11:dot", "nonymous")],
        lines: &[Unusable("c", 5, 13), Dashed("n", 5, 8), Notch("x", 6), Usable("n", 8, 13)],
        // Right: "When flag is true, m now holds a usize."
        known_wrong: &[("m@L10:dot", "On this path, m now holds a usize. On this path, m now holds a usize.")],
        ..PROGRAM
    },
    // The write through s drops the old String behind it.
    Program {
        id: "anonymous_deref",
        must_contain: &[
            ("s@L2:dot", "Rust drops the old value in *s before replacing it."),
            ("s@L2:dot", "*s receives the result of String::from."),
            ("s@L1-2:line", "s holds a mutable reference here."),
        ],
        must_not_contain: &[("s@L3:dot", "drop"), ("s@L2:dot", "s now owns")],
        lines: &[NoNotch("s", 3), Unusable("s", 2, 3)],
        ..PROGRAM
    },
    // x + 1 reads the i32 behind x; one arrow takes x's reference to +, and
    // the sum goes to the caller.
    Program {
        id: "anonymous_fnparam",
        note: "the sentence is hard to read; the page has a shorter one for it (anonymous_deref)",
        must_contain: &[
            ("inc>y@L2:arrow", "y receives inc's return value, with five's result passed to z in inc."),
            ("inc_by_ref>c@L3:arrow", "inc_by_ref borrows five's result immutably until the call returns."),
            ("x>+@L15:arrow", "Copy from the immutable reference in x to +."),
        ],
        must_not_contain: &[("z@L12:dot", "drop"), ("x>+@L15:arrow", "ove from")],
        lines: &[Arrow("+", "caller", 15), ReadOnly("x", 14, 15)],
        // Right: "This is the last direct use of the caller's reference in x."
        known_wrong: &[("x@L15:dot", "This function needs no more direct uses of the reference originally passed as x.")],
        ..PROGRAM
    },
    // get(a) only makes a future: a goes into it, and is dropped with it or by
    // the body. A plain fn's parameter is dropped at its end.
    Program {
        id: "approx_async_135",
        must_contain: &[
            ("get>fut@L15:arrow", "Its body runs only when polled."),
            ("fut@L15:dot", "fut now holds get's future. If it runs to completion, it drops the value passed as s."),
            ("a@L15:dot", "a's resource has moved into get."),
            ("t@L11:dot", "Its resource is dropped."),
        ],
        must_not_contain: &[("a@L15:dot", "dropped"), ("block@L16:dot", "closure"), ("fut@L15:dot", "closure"), ("t@L9:dot", "polled")],
        lines: &[Unusable("a", 15, 21), Unusable("fut", 18, 21), Unusable("block", 19, 21), NoNotch("a", 15), Notch("t", 11)],
        ..PROGRAM
    },
];
