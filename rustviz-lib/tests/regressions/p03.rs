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
    // A closure's captures start where it is made; its body runs where it is
    // called, and for an FnOnce that uses up the closure.
    Program {
        id: "approx_closure_body_133",
        must_contain: &[
            ("s>f@L10:arrow", "The closure in f captures an immutable reference to s."),
            ("g@L12:call", "The call takes an immutable reference to the closure in g."),
            ("s@L14:dot", "The immutable borrow of s ends when map returns."),
            ("t>eat@L17:arrow", "Move from t to the closure in eat."),
            ("t@L17:dot", "Inside the closure, move from the captured t to drop."),
            ("eat@L18:dot", "eat's resource has moved."),
        ],
        must_not_contain: &[("add@L15:dot", "captur"), ("o@L14:dot", "Move"), ("eat@L20:dot", "drop")],
        lines: &[ReadOnly("s", 10, 14), Unusable("t", 17, 21), Unusable("eat", 18, 21), Usable("o", 13, 20), Usable("f", 10, 20), NoNotch("t", 17)],
        ..PROGRAM
    },
    // *slots[0] += 10 writes through the reference in the element: x stays
    // borrowed through slots; v[0] = 5 and *boxes[0] = 7 touch no other variable.
    Program {
        id: "approx_element_ref_689",
        note: "one copy is told three times",
        must_contain: &[
            ("x@L8:dot", "Element 0 of the new vector holds this reference."),
            ("slots@L9:dot", "This assignment writes a new value to *slots[0]."),
            ("v@L12:dot", "This assignment changes an element of v."),
            ("boxes@L14:dot", "This assignment writes a new value to *boxes[0]."),
        ],
        must_not_contain: &[("v@L12:dot", "slots"), ("boxes@L14:dot", "reference")],
        lines: &[Unusable("x", 8, 10), Solid("x", 10, 16), Usable("slots", 8, 16), Notch("slots", 16)],
        // Right: "n receives a copy of *slots[0]."
        known_wrong: &[("n@L10:dot", "This copies *slots[0] to n. This provides *slots[0] for n. n receives *slots[0].")],
        ..PROGRAM
    },
    // One note per loop, also for nested ones: row and cell are new references
    // on each pass; the loop on L17 breaks in its first pass.
    Program {
        id: "approx_loop_nested_853",
        note: "total had a value before; and L11 always runs, whatever the while tested",
        must_contain: &[
            ("grid>row@L11:arrow", "On each pass, row gets an immutable reference to the next element of grid."),
            ("cell@L12:dot", "On each pass, cell now holds the immutable reference copied from the iterator's next item."),
            ("s@L20:dot", "Its resource is dropped."),
        ],
        must_not_contain: &[("row@L11:dot", "owns"), ("cell@L14:dot", "drop"), ("stack@L18:dot", "each pass of the loop on L17")],
        lines: &[ReadOnly("grid", 11, 15), Usable("grid", 15, 27), Notch("s", 20), Usable("stack", 16, 27)],
        known_wrong: &[
            // Right: "On each pass, this adds 10 to total."
            ("total@L9:dot", "On each pass, total now holds a usize."),
            // Right: "iter borrows grid immutably."
            ("grid@L11:dot", "When (total < 100) is false, iter borrows grid immutably."),
        ],
        ..PROGRAM
    },
    // A loop is drawn as one pass. t is dropped at the break, and n gets its
    // value only once, when the let ends.
    Program {
        id: "approx_loop_one_pass_853",
        note: "the while let always ends with None before L22",
        must_contain: &[
            ("w@L12:dot", "On each pass, w now holds the immutable reference copied from the iterator's next item."),
            ("top@L17:dot", "On each pass where Rust matches Some, top now holds a copy from the Some payload of pop's result."),
            ("words@L15:dot", "After the loop, the immutable borrow of words ends here."),
            ("words@L12:dot", "iter borrows words immutably."),
        ],
        must_not_contain: &[("t@L22:dot", "each pass"), ("n@L22:dot", "each pass"), ("words@L12:dot", "each pass"), ("msg@L26:dot", "each pass")],
        lines: &[ReadOnly("words", 12, 15), Usable("words", 15, 30), Notch("t", 22), Unusable("t", 22, 31), Dashed("n", 22, 23), Notch("s", 15)],
        // Right: "n receives the value returned by len once the let ends on L23."
        known_wrong: &[("n@L22:dot", "When iteration ends and Rust matches None, n holds a usize once the let ends on L23.")],
        ..PROGRAM
    },
    // The values between the calls of a chain have no name and end with the
    // statement; so do the borrows they need. RefCell's guard is a temporary.
    Program {
        id: "approx_method_chain_687",
        must_contain: &[
            ("v@L10:dot", "The immutable borrow of v ends when collect returns."),
            ("s@L12:dot", "The immutable borrow of s ends when to_string returns."),
            ("cell@L15:dot", "The immutable borrow of cell ends when Rust drops the Ref guard."),
            ("borrow>(temporary)@L15:arrow", "borrow returns a temporary Ref guard."),
        ],
        must_not_contain: &[("v@L10:call", "map borrows v"), ("s@L13:dot", "max")],
        lines: &[Usable("v", 9, 18), Usable("s", 11, 18), Usable("cell", 14, 18), Notch("(temporary)", 15), Arrow("x", "+", 10)],
        ..PROGRAM
    },
    // A raw pointer borrows nothing: x is free again as soon as p is made. A
    // write through the reference r is told for z too.
    Program {
        id: "approx_raw_pointer_194",
        note: "the write needs the borrow, so the borrow ends after it",
        must_contain: &[
            ("p@L7:dot", "p now holds a raw pointer. Rust converts &mut x to *mut i32."),
            ("p@L9:dot", "This writes through the raw pointer p."),
            ("z@L15:dot", "This writes a new value to z through r."),
        ],
        must_not_contain: &[("x@L7-11:line", "borrowed"), ("y@L12:dot", "x")],
        lines: &[Usable("x", 6, 17), Usable("p", 7, 17), Unusable("z", 14, 15), Solid("z", 15, 17), Unusable("r", 15, 17)],
        // Right: "This writes a new value to z through r. The mutable borrow of z created for r ends here."
        known_wrong: &[("z@L15:dot", "The mutable borrow of z created for r ends here. This writes a new value to z through r.")],
        ..PROGRAM
    },
    // For the compiler these calls only borrow immutably. The guard they
    // return ends the run-time borrow when it is dropped, at the statement's
    // end. Borrow::borrow and Cell::set return no guard.
    Program {
        id: "approx_runtime_borrow_685",
        note: "a write through a Mutex's guard isn't told; one through RefCell's is",
        must_contain: &[
            ("cell@L12:dot", "This writes through the mutable RefCell borrow obtained via cell."),
            ("(temporary)@L12:dot", "Rust drops the temporary RefMut guard here."),
            ("(temporary 3)@L15:dot", "Rust drops this temporary here."),
            ("c@L22:dot", "The immutable borrow of c ends when set returns."),
        ],
        must_not_contain: &[("m@L14:dot", "lock"), ("s@L20:dot", "guard"), ("c@L22:dot", "guard"), ("cell@L12:call", "borrows cell mutably")],
        absent_marks: &["(temporary 5)@L20", "(temporary 6)"],
        lines: &[Usable("cell", 11, 24), Usable("m", 14, 24), Usable("l", 16, 24), ReadOnly("s", 20, 23), Usable("c", 21, 24)],
        // Right: "This writes through the Mutex guard obtained via m. ..."
        known_wrong: &[("m@L15:dot", "The immutable borrow of m ends here.")],
        ..PROGRAM
    },
    // What an arm gives r is what o's Some held, or the other arm's reference:
    // so r keeps the lender of either borrowed; x is only the way there.
    Program {
        id: "arm_binding_value_1327",
        note: "it tells how rustc works, in place of what holds in the program",
        must_contain: &[
            ("r1@L9:dot", "In the None arm, r1 now holds an immutable reference to a string literal."),
            ("s3@L25:dot", "The mutable borrow of s3 ends for None and continues for Some."),
            ("r3@L25:dot", "In the Some arm, r3 receives the value moved from x3."),
            ("h7.r@L57:call", "println! borrows h7.r immutably for formatting."),
            ("h7.r@L56:dot", "In the None arm, h7.r receives an immutable reference to t7."),
        ],
        must_not_contain: &[("x3@L25:dot", "copy"), ("x1@L9:dot", "ove from"), ("o1@L10:dot", "moved")],
        lines: &[Unusable("s3", 24, 27), Unusable("t3", 25, 27), ReadOnly("s2", 15, 18), ReadOnly("s4", 32, 35), ReadOnly("t7", 56, 57), Dashed("o3", 25, 27), Usable("o1", 8, 11)],
        known_wrong: &[
            // Right: "The mutable borrow of s3 ends here."
            ("s3@L27:dot", "The checker stops tracking a possible mutable borrow of s3 here."),
            // Right: "After the match, you can't use o3 as a whole: in the Some arm, its Some part has moved to x3."
            ("o3@L25:dot", "At the join, only some incoming paths leave o3 fully initialized, so you can't use it as a whole."),
        ],
        ..PROGRAM
    },
    // push's borrow ends with the call, and with it r's borrow of s: only the
    // second is an arrow between variables.
    Program {
        id: "arm_call_borrow_end_no_blank_row",
        must_contain: &[
            ("r>s@L9:arrow", "When c is true, the mutable borrow of s created for r ends when push returns."),
            ("r@L9:dot", "push borrows *r mutably until the call returns."),
        ],
        must_not_contain: &[("s@L13:dot", "ends"), ("r@L11:dot", "ends")],
        absent_marks: &["r>s@L10", "r>s@L11"],
        lines: &[Unusable("s", 8, 9), Usable("s", 9, 11), Usable("s", 11, 14), Usable("r", 8, 9), Notch("s", 14)],
        ..PROGRAM
    },
    // The guard is dropped at the end of its arm, and its borrow of value or
    // trace ends there. input is moved in one arm only, so the function's end
    // decides whether it is still dropped.
    Program {
        id: "arm_join_boundaries_1966",
        note: "it tells how rustc checks the guard, and L40 can't assign to input anyway",
        must_contain: &[
            ("value@L15:dot", "In the else branch, the mutable borrow of value ends here."),
            ("value@L23:dot", "Rust checks a drop flag and drops value only if it still holds a value."),
            ("input@L53:dot", "On this return, input goes out of scope."),
            ("input>saved@L80:arrow", "When flag is true, move from input to saved."),
            ("saved@L81:dot", "When flag is true, saved receives the value moved from input."),
        ],
        must_not_contain: &[("input@L53:dot", "dropped"), ("_guard@L80:dot", "ach pass"), ("value@L18:dot", "drop")],
        lines: &[Usable("value", 15, 17), Unusable("trace", 63, 65), Notch("_guard", 15), Notch("_guard", 80), Notch("_guard", 43), Dashed("value", 22, 23), NoNotch("input", 53), NoNotch("value", 23)],
        // Right: nothing here; the arrow and the moves say it.
        known_wrong: &[("input@b12_p0@L40:dot", "In the Some arm, the guard's immutable borrow of the String in input for binding prevents reassignment.")],
        ..PROGRAM
    },
    // x2 lives only in its arm; vr may still hold a reference to it, so vr
    // can't be used after the match, only dropped.
    Program {
        id: "arm_local_lender_outer_holder_1498",
        note: "o had no String before; and a condition should name the pattern, not a line",
        must_contain: &[
            ("vr@L12-13:line", "You can't use vr after the match. It may still borrow from x2, which goes out of scope on L10."),
            ("vr@L46-47:line", "You can't use vr after the if. It may still borrow from s4, which goes out of scope on L45."),
            ("x2@L10:dot", "Its resource is dropped."),
            ("o@L13:dot", "Any String it held was moved out, so nothing is dropped."),
        ],
        must_not_contain: &[("x2@L10:dot", "no value"), ("vr@L10:dot", "no value"), ("tp@L37:dot", "Its resource is dropped")],
        absent_marks: &["x2@L9", "x2@L11", "x2@L18", "x2@L23", "s4@L42", "s4@L47"],
        lines: &[Usable("vr", 8, 12), Unusable("vr", 12, 13), Unusable("vr", 46, 47), Unusable("vr", 71, 72), Notch("x2", 21), Notch("vr", 13), NoNotch("o", 13)],
        known_wrong: &[
            // Right: "String::from's result moves into o's Some."
            ("String::from>o@L7:arrow", "The value returned by String::from moves to the String in o."),
            // Right: "In the [] arm, the immutable borrow of v ends here."
            ("v@L53:dot", "When the L53 slice is empty, the immutable borrow of v ends here."),
        ],
        ..PROGRAM
    },
    // m2 takes over the caller's reference in its own arm and ends there; the
    // arms before and after it say nothing of m2.
    Program {
        id: "arm_local_ref_caller_end_1502",
        note: "x has no further use before it has a value: the order is wrong; and a condition should name the pattern",
        must_contain: &[
            ("m>m2@L10:arrow", "In the (Some, None) arm, move from the mutable reference in m to m2."),
            ("m2@L10:dot", "In the (Some, None) arm, there are no further direct uses of this reference in m2."),
            ("o@L8:dot", "When o is None, the immutable borrow of o ends here."),
            ("y>p@L12:arrow", "In the (Some, Some) arm, the immutable borrow of p ends here."),
            ("r2@L31:dot", "In the 1 arm, r2 now holds a copy of the immutable reference in r."),
        ],
        must_not_contain: &[("m@L12:dot", "m2"), ("m@L14:dot", "drop"), ("m2@L11:dot", "drop")],
        absent_marks: &["m2@L12", "m2@L23", "m2@L9", "r2@L33"],
        lines: &[Unusable("m2", 11, 14), Notch("o", 14), Notch("p", 14), Notch("v", 25), ReadOnly("r", 27, 31)],
        known_wrong: &[
            // Right: "x now holds an immutable reference. There are no further direct uses of it."
            ("x@L9:dot", "there are no further direct uses of this reference in x. In the (Some, None) arm, x now holds an immutable reference."),
            // Right: "In the [] arm, ..."
            ("v@L19:dot", "When the L19 slice is empty, the immutable borrow of v ends here."),
        ],
        ..PROGRAM
    },
    // The None arm uses nothing of name: its lane is dashed beside the other
    // arm and solid on its own row.
    Program {
        id: "arm_no_events_own_rows_843",
        must_contain: &[
            ("name@L6:dot", "In the Some arm, the immutable borrow of name ends when the call in println! returns."),
            ("name@L8:dot", "In the None arm, the immutable borrow of name ends here."),
            ("n@L6:dot", "In the Some arm, n holds an immutable reference to the String in name's Some variant."),
        ],
        must_not_contain: &[("n@L6:dot", "drop"), ("name@L8:dot", "drop")],
        lines: &[OtherLane("name", 6, 8), Notch("name", 11), NoNotch("name", 9), NoLooseDot("name", 8)],
        ..PROGRAM
    },
    // In the one-line arm x gets its reference by one arrow, and v is given
    // back by another.
    Program {
        id: "arm_one_line_borrow_return_710",
        must_contain: &[
            ("get>x@L4:arrow", "In the Some arm, x receives a copy of the payload from get's result."),
            ("x>v@L4:arrow", "In the Some arm, the immutable borrow of v ends when the call in println! returns."),
            ("v@L5:dot", "In the None arm, the immutable borrow of v ends here."),
        ],
        must_not_contain: &[("x@L4:dot", "drop"), ("get>x@L4:arrow", "ove from")],
        lines: &[Usable("v", 2, 7), OtherLane("v", 4, 5), NoLooseDot("v", 4), Notch("v", 7)],
        ..PROGRAM
    },
    // The arm's binding is the match's value: the borrow goes with it to show,
    // until show returns, or to pick's caller.
    Program {
        id: "arm_ref_binding_passed_on_1327",
        note: "nothing on L16 says that show gets the reference and that the borrow lasts until it returns",
        must_contain: &[
            ("x2>caller@L10:arrow", "In the Some arm, copy from x2 to the return value."),
            ("t2>caller@L10:arrow", "In the None arm, copy from the immutable reference in t2 to the return value."),
            ("o1@L17-18:line", "The signature keeps o1 immutably borrowed for p."),
            ("p@L17:dot", "Rust keeps o1 and t1 borrowed through the last direct use of p."),
        ],
        must_not_contain: &[("x2@L10:dot", "no longer"), ("x1@L16:dot", "mutable reference to"), ("o2@L10:dot", "The immutable borrow of o2 ends")],
        lines: &[ReadOnly("o1", 17, 18), ReadOnly("t1", 17, 18), Usable("o1", 14, 19), Notch("o1", 19)],
        // Right: "The immutable borrow of o1 ends when show returns."
        known_wrong: &[("o1@L16:dot", "The checker stops tracking a possible immutable borrow of o1 here.")],
        ..PROGRAM
    },
    // r1 may hold the reference to the String in o1: o1 stays borrowed up to
    // r1's last use, not just to the arm's end.
    Program {
        id: "arm_ref_binding_value_1327",
        note: "ref x2 on L19 gets its arrow, x1 doesn't",
        must_contain: &[
            ("x1>r1@L9:arrow", "In the Some arm, copy from the immutable reference in x1 to r1."),
            ("o1@L10:dot", "In the None arm, the immutable borrow of o1 ends here."),
            ("t2>r2@L19:arrow", "In the None arm, the immutable borrow of t2 starts here."),
            ("o2@L19-20:line", "While the String in o2 is borrowed immutably, you can't move, replace or mutably borrow o2"),
        ],
        must_not_contain: &[("x1@L9:dot", "ove from"), ("r1@L12:dot", "x1"), ("r2@L20:dot", "x2")],
        lines: &[ReadOnly("o1", 11, 12), ReadOnly("t1", 11, 12), ReadOnly("o2", 19, 20), Usable("o1", 12, 14), Dashed("r1", 8, 11), Arrow("o2", "x2", 19)],
        // Right: only the first of the two sentences.
        known_wrong: &[("r1@L9:dot", "In the Some arm, r1 holds a copy of the immutable reference in x1 once the let ends on L11. In the Some arm, this prepares a copy of x1 for r1 before binding.")],
        known_wrong_lines: &[Arrow("o1", "x1", 9)],
        ..PROGRAM
    },
    // The mutable reference moves from o over x to r: r's last use gives s
    // back, and x tells no end of a borrow after its move.
    Program {
        id: "arm_ref_handoff_1333",
        must_contain: &[
            ("r>s@L8:arrow", "In the Some arm, the mutable borrow of s ends when push returns."),
            ("s@L8:dot", "In the None arm, the mutable borrow of s ends here."),
            ("x2@L16:dot", "x2's value has moved to r2."),
            ("s2@L17:dot", "In the Some arm, the mutable borrow of s2 ends when push returns."),
            ("y3>r3@L25:arrow", "When c is true, move from the mutable reference in y3 to r3."),
        ],
        must_not_contain: &[("x@L8:dot", "borrow of s"), ("x2@L16:dot", "borrow of s2"), ("x2@L18:dot", "ends"), ("y3@L25:dot", "borrow of s3 ends")],
        absent_marks: &["x2>s2@", "x>s@"],
        lines: &[Unusable("s", 7, 8), Usable("s", 8, 10), Unusable("x2", 16, 21), Unusable("s3", 25, 26), Unusable("t3", 25, 26), Usable("s3", 26, 28), Dashed("o2", 18, 19)],
        ..PROGRAM
    },
    // The early return comes before s moves to t: s still has its String there
    // and is dropped on that way out.
    Program {
        id: "arm_value_after_early_exit_1501",
        note: "t4 has nothing to do with L45's exit any more at L51; and paths don't come `in`",
        must_contain: &[
            ("s@L9:dot", "When c is true and r.is_empty() is true, s goes out of scope. Its resource is dropped."),
            ("s2@L22:dot", "When c == 0 and r2.is_empty() is true, s2 goes out of scope. Its resource is dropped."),
            ("s>t@L10:arrow", "When c is true and r.is_empty() is false, move from s to t."),
            ("s4@L45:dot", "When c is true and ? fails, s4 goes out of scope. Its resource is dropped."),
            ("s@L15:dot", "Rust checks a drop flag and drops s only if it still holds a value."),
        ],
        must_not_contain: &[("s@L12:dot", "drop"), ("t@L10:dot", "drop"), ("s3@L35:dot", "dropped")],
        lines: &[Notch("s", 9), Notch("s2", 22), Notch("s4", 45), NoNotch("s", 15), Dashed("s", 13, 14), Dashed("s3", 38, 39), Dashed("t", 8, 10), Usable("t", 13, 15), Unusable("t3", 33, 35)],
        known_wrong: &[
            // Right: "After the if, you can't read s: in the if branch, it moved to t."
            ("s@L13:dot", "At the join, s may have been moved out. Only some incoming paths leave it initialized, so you can't read it."),
            // Right: nothing here.
            ("t4@L51:dot", "When ? returns early on L45, execution leaves this scope without initializing t4. Rust skips binding t4."),
        ],
        ..PROGRAM
    },
    // k[0].push borrows the String behind the reference in k[0], not k: k needn't
    // be mut. s stays borrowed through k up to the push.
    Program {
        id: "array_elem_mut_ref_1319",
        note: "the source names the element: k[0]",
        must_contain: &[
            ("r>k@L13:arrow", "Move from the mutable reference in r to k[0]."),
            ("s@L14:dot", "The mutable borrow of s created for r ends when push returns."),
            ("s>k@L59:arrow", "Copy from the immutable reference in s to k[0]."),
            ("k@L14-16:line", "You can't use k after println! on L15. That would keep s mutably borrowed across the call."),
        ],
        must_not_contain: &[("k@L14:dot", "requires mut"), ("k@L21:dot", "requires mut"), ("k@L14:dot", "borrows k mutably"), ("k@L16:dot", "drop")],
        lines: &[Unusable("s", 12, 14), Usable("s", 14, 16), Unusable("r", 13, 16), Usable("k", 13, 15), Unusable("r", 20, 22)],
        // Right: "push borrows *k[0] mutably until the call returns."
        known_wrong: &[("k@L14:dot", "push borrows the value behind the indexed element of k mutably until the call returns.")],
        ..PROGRAM
    },
    // The array is one value: s and t move into it, x is copied, and a struct
    // takes its fields along.
    Program {
        id: "array_literal_moves",
        note: "nothing is assigned: 2 and 3 stand in the source",
        must_contain: &[
            ("s>a@L12:arrow", "Move from s to a[0]."),
            ("t>a@L12:arrow", "Move from t to a[1]."),
            ("x>nums@L14:arrow", "Copy from x to nums[0]. x's type is Copy, so you can still use x."),
            ("p@L17:dot", "p's resource has moved. You can't use p. This P value isn't Copy."),
        ],
        must_not_contain: &[("nums@L19:dot", "drop"), ("p@L19:dot", "drop"), ("x@L14:dot", "ove from")],
        lines: &[Unusable("s", 12, 19), Unusable("t", 12, 19), Usable("x", 13, 19), Unusable("p.name", 17, 19), Notch("a", 19), Notch("ps", 19), NoNotch("nums", 19)],
        // Right: "nums[1] is 2. nums[2] is 3."
        known_wrong: &[("nums@L14:dot", "nums[1] now holds the assigned value. nums[2] now holds the assigned value.")],
        ..PROGRAM
    },
];
