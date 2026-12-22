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
    // a moves into k, b and c are only lent to it: at k's last use b and c are
    // given back, once each, and a gets no end of a borrow of its own.
    Program {
        id: "array_moved_mut_params_one_end_1337",
        note: "it tells how rustc prepares the values, in the wrong order: x owns its String last",
        must_contain: &[
            ("a>k@L7:arrow", "Move from the mutable reference in a to k[0]."),
            ("b>k@L7:arrow", "k[1] receives a mutable reference to *b."),
            ("b@L8:dot", "The mutable borrow of *b ends when push returns."),
            ("c@L18:dot", "When f is false, the mutable borrow of *c ends here."),
        ],
        must_not_contain: &[("k@L8:dot", "mutable borrow of *a"), ("a@L8:dot", "borrow of *a ends"), ("a@L9:dot", "ends"), ("k@L9:dot", "ends")],
        absent_marks: &["k@L9:arrow", "a>k@L8", "k>a@L8"],
        lines: &[Unusable("a", 7, 9), Unusable("b", 7, 8), Unusable("d", 11, 12), Usable("k", 7, 9), Usable("x", 21, 25)],
        known_wrong: &[
            // Right: "x receives the result of the first String::new. x now owns a String."
            ("x@L21:dot", "Move from the first field of a temporary tuple. This prepares the result of String::new in a temporary. The assignment to x uses that value."),
            // Right: only the first sentence.
            ("b@L8:dot", "By the end of this reborrow, the function has finished using parameter b directly."),
        ],
        ..PROGRAM
    },
    // [a, b] moves a, but only lends *b to k: b can be used again after k's
    // last use. A tuple moves both.
    Program {
        id: "array_of_mut_refs_1330",
        note: "drop(k) is std::mem::drop, so the remark has no place here; and vec! doesn't show what [..] shows",
        must_contain: &[
            ("a>k@L11:arrow", "Move from the mutable reference in a to k[0]."),
            ("b>k@L11:arrow", "k[1] receives a mutable reference to *b."),
            ("k@L12-14:line", "You can't use k after push on L13. That would keep *b mutably borrowed across the call."),
            ("b@L42:dot", "The mutable borrow of *b ends when drop returns."),
            ("a>k@L55:arrow", "k[0] receives an immutable reference to *a."),
            ("b>k.1@L62:arrow", "Move from the mutable reference in b to k.1."),
        ],
        must_not_contain: &[("b@L11:dot", "moved"), ("b@L22:dot", "moved"), ("b@L41:dot", "moved"), ("b@L55:dot", "mutable borrow of *b starts")],
        lines: &[Unusable("b", 11, 12), Usable("b", 12, 13), Unusable("a", 11, 14), Unusable("b", 22, 23), Usable("b", 23, 24), ReadOnly("a", 55, 56), Unusable("b", 62, 64)],
        // Right: only "Move from k to drop."
        known_wrong: &[("k>drop@L42:arrow", "Rust forbids calling Drop::drop directly.")],
        known_wrong_lines: &[Told("k", 63)],
        ..PROGRAM
    },
    // An array of Strings owns them all: a new array drops the old one, a move
    // takes it along, and a move in one branch leaves the end to a flag.
    Program {
        id: "array_of_strings_drop",
        note: "a branch either moved it or not: the page can say which",
        must_contain: &[
            ("again@L16:dot", "Rust drops the old value in again before replacing it."),
            ("gone@L20:dot", "gone's resource has moved into drop."),
            ("maybe@L29:dot", "Rust checks a drop flag and drops maybe only if it still holds a value."),
            ("names@L7:dot", "The immutable borrow of names ends when len returns."),
        ],
        must_not_contain: &[("again@L14:dot", "old value"), ("again@L16:dot", "borrow"), ("gone@L29:dot", "drop"), ("nums@L29:dot", "drop")],
        lines: &[Notch("again", 16), Notch("again", 29), Notch("names", 29), NoNotch("gone", 29), NoNotch("maybe", 29), Dashed("maybe", 25, 29), Unusable("first", 11, 29), NoNotch("nums", 29)],
        // Right: "When names.len() > 5, maybe moved into drop, so you can't read it after the if."
        known_wrong: &[("maybe@L25:dot", "At the join, maybe may have been moved out. Only some incoming paths leave it initialized, so you can't read it.")],
        ..PROGRAM
    },
    // One arrow per part: n is copied out of msg and s moved out; o's two
    // Strings go to x and _y, so nothing is left in o.
    Program {
        id: "arrow_heads_1316",
        note: "nothing is assigned: 1 stands in the source",
        must_contain: &[
            ("s>Box::new@L11:arrow", "Move from s to Box::new."),
            ("msg>n@L18:arrow", "Copy from the first field of Pair(…) in msg to n."),
            ("msg>s@L18:arrow", "Move from the second field of Pair(…) in msg to s."),
            ("o>_y@L28:arrow", "In the Some arm, move from the second field of the Some part of o to _y."),
            ("o@L29:dot", "Nothing is left to drop."),
            ("a>w@L34:arrow", "In the 0 arm, move from a to w."),
            ("(temporary)@L40:dot", "Rust drops this temporary here."),
        ],
        must_not_contain: &[("s@L11:dot", "Its resource is dropped"), ("n@L18:dot", "ove"), ("d@L25:dot", "drop"), ("a@L34:dot", "each pass")],
        absent_marks: &["(temporary)@L42"],
        lines: &[Notch("s", 18), Notch("_y", 28), NoNotch("x", 28), NoNotch("o", 29), Dashed("o", 28, 29), Dashed("a", 35, 37), Notch("w", 37), Unusable("s", 11, 12)],
        // Right: "The first field of Pair(…) in msg is 1."
        known_wrong: &[("msg@L16:dot", "The first field of Pair(…) in msg now holds the assigned value.")],
        ..PROGRAM
    },
    // y is only copied into *r, though r's arrow back to x passes over it; p
    // takes its fields along to q.
    Program {
        id: "arrow_hops_over_dots",
        note: "the write needs the borrow, so the borrow ends after it",
        must_contain: &[
            ("y>r@L19:arrow", "Copy from y to *r."),
            ("r>x@L19:arrow", "The mutable borrow of x created for r ends here."),
            ("q.name@L22:dot", "Moving p carries the value from p.name into q.name."),
            ("p@L22:dot", "This User value isn't Copy, so p's value moves to q."),
        ],
        must_not_contain: &[("y@L19:dot", "borrow"), ("p@L24:dot", "drop"), ("y@L19:dot", "ove from")],
        lines: &[Unusable("x", 18, 19), Usable("x", 19, 24), Unusable("p", 22, 24), Unusable("p.name", 22, 24), Notch("q", 24), Clear("y", 19), Clear("p.name", 22)],
        known_wrong: &[("x@L19:dot", "The mutable borrow of x created for r ends here. This writes a new value to x through r.")],
        ..PROGRAM
    },
    // s moves to t; a is borrowed by b and by c, and both end at println!.
    Program {
        id: "arrow_tail_off_source_dot",
        must_contain: &[
            ("s>t@L11:arrow", "Move from s to t."),
            ("s@L11:dot", "String isn't Copy, so s's value moves to t."),
            ("a>b@L13:arrow", "b receives an immutable reference to a."),
            ("a>c@L13:arrow", "c receives an immutable reference to a."),
            ("a@L13-14:line", "a is borrowed immutably through b and c."),
        ],
        must_not_contain: &[("s@L15:dot", "drop"), ("a@L13:dot", "move"), ("b@L13:dot", "drop")],
        lines: &[Unusable("s", 11, 15), ReadOnly("a", 13, 14), Usable("a", 14, 15), Notch("t", 15), Notch("a", 15)],
        ..PROGRAM
    },
    // The loop's iterator keeps v borrowed until the loop ends: after the last
    // pass, or at the break. A for by value moves v, and the iterator is
    // dropped after the loop.
    Program {
        id: "arrow_tracks_1300",
        note: "no string `in` opt before; it is the content of its Some",
        must_contain: &[
            ("v@L31:dot", "When the loop runs out of items, the immutable borrow of v ends here."),
            ("v@L26:dot", "When d.len() > 1, the immutable borrow of v ends here."),
            ("t@L27:dot", "the immutable borrow of t created for r ends when the call in println! returns."),
            ("(temporary)@L52:dot", "After the loop, Rust drops this iterator here."),
            ("third₂>v@L81:arrow", "In the Some arm, the immutable borrow of v ends when the call in println! returns."),
            ("third>third₂@L81:arrow", "In the Some arm, copy from the immutable reference in the Some part of third to third₂."),
        ],
        must_not_contain: &[("v@L24:dot", "each pass"), ("third@L81:dot", "ove"), ("v@L53:dot", "drop"), ("v@L81:dot", "by third₂")],
        absent_marks: &["third>v@L81"],
        lines: &[ReadOnly("v", 24, 26), Unusable("v", 50, 53), Notch("s", 52), Notch("(temporary)", 52), Usable("third", 79, 84), Notch("v", 32), ReadOnly("r", 25, 26)],
        // Right: "String::from's result moves into opt's Some."
        known_wrong: &[("String::from>opt@L36:arrow", "The value returned by String::from moves to the String in opt.")],
        ..PROGRAM
    },
    // The call inside assert! lends n and m through r1 and r2, until pred returns.
    Program {
        id: "assert_call_dot",
        must_contain: &[
            ("r1@L18:call", "_a in pred receives an immutable reborrow of *r1."),
            ("r2@L18:call", "_b in pred receives an immutable reborrow of *r2."),
            ("r1>n@L18:arrow", "The immutable borrow of n created for r1 ends when pred returns."),
            ("_a@L11:dot", "This function returns without using the caller's reference in _a."),
        ],
        must_not_contain: &[("n@L18:dot", "panic"), ("n@L19:dot", "drop")],
        lines: &[ReadOnly("n", 16, 18), Usable("n", 18, 19), ReadOnly("m", 17, 18), Unusable("r1", 18, 19)],
        ..PROGRAM
    },
    // r1 and r2 keep s borrowed through the last assertion that uses them; a
    // failed assertion drops s on its way out.
    Program {
        id: "assert_macro_args_817",
        note: "the source says debug_assert_eq!; and the same end is told twice",
        must_contain: &[
            ("r1@L6:call", "s1 in compare_strings receives an immutable reborrow of *r1."),
            ("s@L8-9:line", "s is borrowed immutably through r1 and r2."),
            ("s@L6:line", "In the assertion, s owns its String."),
            ("r3>s@L14:arrow", "The mutable borrow of s created for r3 ends when clear_string returns."),
        ],
        must_not_contain: &[("s@L6:dot", "ends"), ("r1@L6:dot", "last direct use"), ("r1@L9:dot", "last direct use of the reference in r1")],
        lines: &[ReadOnly("s", 4, 6), ReadOnly("s", 10, 11), Usable("s", 11, 13), Unusable("s", 13, 14), ReadOnly("r2", 5, 11), Unusable("r1", 10, 15), Notch("s", 6), Notch("s", 15)],
        known_wrong: &[
            // Right: "debug_assert_eq! borrows r1 immutably ..."
            ("r1@L10:dot", "On this path, assert_eq! borrows r1 immutably"),
            // Right: once.
            ("s@L10:dot", "On this path, the immutable borrow of s created for r1 ends here. On this path, the immutable borrow of s created for r1 ends here."),
        ],
        ..PROGRAM
    },
    // r gets a copy of x, a reference into o: o stays borrowed up to r's last
    // use, and t too, for the None arm.
    Program {
        id: "assign_arm_ref_binding_1327",
        note: "it tells how rustc works, in place of what holds in the program",
        must_contain: &[
            ("r@L8:dot", "In the Some arm, r receives an immutable reference to *x."),
            ("r@L8:dot", "In the None arm, r receives an immutable reference to t."),
            ("o@L8:dot", "In the None arm, the immutable borrow of o ends here."),
            ("t@L7:dot", "The immutable borrow of t created for r ends when the call in println! returns."),
        ],
        must_not_contain: &[("r@L9:dot", "borrow of x"), ("x@L8:dot", "drop"), ("o@L8:dot", "In the Some arm, the immutable borrow of o ends")],
        lines: &[ReadOnly("o", 8, 9), ReadOnly("t", 6, 7), Usable("t", 7, 8), ReadOnly("t", 8, 9), Usable("o", 9, 10), Unusable("r", 7, 8)],
        // Right: "The immutable borrow of o ends when the call in println! returns."
        known_wrong: &[("o@L9:dot", "The checker stops tracking a possible immutable borrow of o here.")],
        ..PROGRAM
    },
    // What the block gives v is r's borrow of a: r goes out of scope at the
    // block's end, and a stays borrowed up to v's last use.
    Program {
        id: "assign_block_reborrow_1486",
        note: "r3 doesn't exist yet on L41; and it tells how rustc works, in place of what holds in the program",
        must_contain: &[
            ("v@L16:dot", "Rust drops the old value in v before replacing it."),
            ("a@L17:dot", "The mutable borrow of a created for r ends when push returns."),
            ("y>q@L45:arrow", "In the Some arm, move from the mutable reference in the Some part of y to q."),
            ("c@L47:dot", "When Rust matches None, the mutable borrow of c created for r3 ends here."),
            ("v@L17-23:line", "That would keep a mutably borrowed across the call."),
        ],
        must_not_contain: &[("r@L16:dot", "drop"), ("v@L17:dot", "*r"), ("y@L49:dot", "drop"), ("a@L16:dot", "ends")],
        lines: &[Unusable("a", 14, 17), Usable("a", 17, 23), Unusable("z", 11, 12), Usable("z", 12, 23), Unusable("d", 59, 62), Unusable("f", 69, 72), Notch("v", 16), Notch("v", 23), Dashed("y", 47, 48)],
        known_wrong: &[
            // Right, on L44: "The Some payload of y receives a mutable reference to *r3."
            ("y@L41:dot", "The Some payload of y receives a mutable reference to *r3."),
            // Right: "r goes out of scope. a stays borrowed through v."
            ("r@L16:dot", "Rust stops tracking this loan through r when it goes out of scope. The reborrow's lifetime continues."),
        ],
        ..PROGRAM
    },
    // q may hold r2's reference to a, or one to b: both stay borrowed up to q's
    // last use. n's branches hold no reference.
    Program {
        id: "assign_branch_holder_1455",
        note: "q gets its value on L19, after the branches; and a copy isn't `prepared if the assignment is reached`",
        must_contain: &[
            ("a>r2@L15:arrow", "When c is true, r2 receives an immutable reference to a."),
            ("b@L18:dot", "In the else branch, the immutable borrow of b starts here."),
            ("v@L29:dot", "Rust drops the old value in v before replacing it."),
            ("r@L26:dot", "When c is true, this provides an immutable reference to *r for element 0 of the new vector."),
        ],
        must_not_contain: &[("n@L34:dot", "reference"), ("n@L39:dot", "reference"), ("a@L17:dot", "ends"), ("r2@L17:dot", "ends")],
        lines: &[ReadOnly("a", 19, 20), ReadOnly("b", 19, 20), Usable("a", 20, 24), ReadOnly("a", 29, 30), Usable("b", 30, 41), Notch("v", 29), Usable("k", 35, 37), Unusable("r2", 16, 20)],
        known_wrong: &[
            // Right: on L19.
            ("q@L14:dot", "When c is true, the Some payload of q receives a copy of r2."),
            // Right: "When c is true, r2 is copied into Some."
            ("r2@L16:dot", "When c is true, this prepares a copy of r2 for the Some payload of q if the assignment is reached."),
        ],
        ..PROGRAM
    },
    // In the branch that keeps best, its old loan goes on: so a stays borrowed
    // up to best's last use, and b and e with it.
    Program {
        id: "assign_branch_keeps_ref_1430",
        note: "best stays as it is in the else branch: nothing is copied for a reader to see, least of all before the len call",
        must_contain: &[
            ("a@L13:dot", "The immutable borrow of a ends when b.len() > best.len() and continues when (b.len() > best.len()) is false."),
            ("e>best@L15:arrow", "In the 3 arm, the immutable borrow of e starts here."),
            ("s@L23:dot", "The mutable borrow of s ends when t.len() > 0 and continues when (t.len() > 0) is false."),
            ("t@L23:dot", "When t.len() > 0, the mutable borrow of t starts here"),
        ],
        must_not_contain: &[("best@L14:dot", "last"), ("best@L16:dot", "last"), ("a@L14:dot", "ends")],
        absent_marks: &["best>a@L14", "best>best@", "best>a@L13"],
        lines: &[ReadOnly("a", 12, 18), ReadOnly("b", 13, 18), ReadOnly("e", 15, 18), Usable("e", 11, 15), Usable("a", 18, 26), Unusable("s", 21, 24), Unusable("t", 23, 24)],
        known_wrong: &[
            // Right: "In the else branch, best keeps its reference."
            ("best@L13:dot", "In the else branch, this provides a copy of best for best. The immutable reborrow through best ends when len returns."),
            // Right: nothing here.
            ("m@L23:dot", "Reassigning m ends tracking of a possible mutable reborrow through it. Its lifetime continues."),
        ],
        ..PROGRAM
    },
    // w goes out of scope in its branch, but m holds what it lent: s and t are
    // given back at m's last use.
    Program {
        id: "assign_branch_mut_ref_arms_1393",
        note: "it tells how rustc works, in place of what holds in the program",
        must_contain: &[
            ("s>w@L9:arrow", "When s.len() > 0, w receives a mutable reference to s (requires mut on s)."),
            ("t>m@L9:arrow", "In the else branch, the mutable borrow of t starts here"),
            ("m@L9:dot", "When s.len() > 0, m receives a mutable reference to *w. In the else branch, m receives a mutable reference to t."),
            ("t@L8:dot", "The mutable borrow of t created for m ends when push returns."),
        ],
        must_not_contain: &[("t@L9:dot", "ends"), ("w@L9:dot", "drop")],
        absent_marks: &["w@L10"],
        lines: &[Unusable("s", 9, 10), Unusable("t", 9, 10), Usable("s", 10, 11), Usable("t", 8, 9), Unusable("m", 8, 9)],
        // Right: "... w goes out of scope. s stays borrowed through m."
        known_wrong: &[("w@L9:dot", "Rust stops tracking this loan through w when it goes out of scope. The reborrow's lifetime continues.")],
        ..PROGRAM
    },
    // The same where m, n are given the value by a let, by &mut *w2 and by a
    // match on take: the lenders are given back at the last use, never at the join.
    Program {
        id: "assign_branch_reborrow_arm_1431",
        note: "x's value is told twice, with two names for the same part",
        must_contain: &[
            ("n@L16:dot", "When t.len() > 0, n receives a mutable reference to *w2. In the else branch, n receives a mutable reference to u."),
            ("s@L19:dot", "The mutable borrow of s ends for None and continues for Some."),
            ("o@L19:dot", "take borrows o mutably (requires mut on o) until the call returns."),
            ("n@L19:dot", "In the Some arm, n receives a mutable reference to *x."),
        ],
        must_not_contain: &[("t@L11:dot", "mutable borrow of t ends"), ("u@L16:dot", "ends"), ("x@L19:dot", "copy")],
        absent_marks: &["w@L12", "w2@L17", "x@L20"],
        lines: &[Unusable("s", 11, 12), Unusable("t", 11, 12), Unusable("t", 16, 17), Unusable("u", 16, 17), Unusable("s", 18, 20), Unusable("u", 19, 20), Usable("o", 18, 21), Usable("s", 12, 18)],
        // Right: only the first sentence.
        known_wrong: &[("x@L19:dot", "In the Some arm, x now holds the mutable reference moved from the Some payload of take's result. Move from the Some part of take's result.")],
        ..PROGRAM
    },
    // Each r is lent to v, y, t.0 or w.o when its branch ends: a and b are given
    // back at the holder's last use, not at the join and not at r's end.
    Program {
        id: "assign_branch_reborrow_holder_1482",
        note: "L102's sentence is about t, not t.1; and L17 needn't say that r was declared on L17",
        must_contain: &[
            ("v@L22:dot", "Rust drops the old value in v before replacing it."),
            ("w@L62:dot", "In the 0 arm, w[0] receives a mutable reference to *q. For values other than 0, w[0] receives a mutable reference to b."),
            ("s1@L39:dot", "When c is true, the mutable borrow of s1 starts here (requires mut on s1)."),
            ("t.1>k@L104:arrow", "Copy from t.1 to k."),
            ("w.o@L119:dot", "In the Some arm, the mutable borrow of w.o ends when push returns."),
        ],
        must_not_contain: &[("v@L22:dot", "ends"), ("a@L22:dot", "ends"), ("r2@L43:dot", "borrow of s2 ends"), ("z@L106:dot", "borrow")],
        lines: &[
            Unusable("a", 22, 23), Unusable("b", 22, 23), Usable("a", 23, 30), Unusable("a", 62, 63), Unusable("b", 62, 63),
            Unusable("a", 102, 104), Unusable("b", 102, 104), Unusable("a", 146, 147), Usable("z", 95, 106), Dashed("y", 46, 48), Dashed("y", 85, 87),
            Notch("v", 22), Notch("w", 62),
        ],
        known_wrong: &[
            // Right: "t.1 receives a constant."
            ("t.1@L102:dot", "t now holds a tuple."),
            // Right: without the last sentence.
            ("a>r@L17:arrow", "When c is true, r receives a mutable reference to a (requires mut on a). r was declared on L17."),
        ],
        ..PROGRAM
    },
    // r gets what y or z refers to: a, b or c stay borrowed up to r's last use,
    // and y's end gives nothing back.
    Program {
        id: "assign_branch_ref_1335",
        must_contain: &[
            ("a>y@L9:arrow", "When a.len() > 0, y receives an immutable reference to a."),
            ("r@L9:dot", "When a.len() > 0, r receives an immutable reference to *y. In the else branch, r receives an immutable reference to b."),
            ("x>z@L13:arrow", "In the Some arm, copy from the immutable reference in x to z."),
            ("c@L13:dot", "The immutable borrow of c ends for None and continues for Some."),
        ],
        must_not_contain: &[("y@L9:dot", "borrow of a ends"), ("b@L9:dot", "borrow of b ends"), ("y@L9:dot", "drop")],
        absent_marks: &["y@L10", "z@L14", "y>a@"],
        lines: &[ReadOnly("a", 9, 10), ReadOnly("b", 9, 10), Usable("a", 10, 15), ReadOnly("c", 12, 14), ReadOnly("b", 13, 14), Usable("b", 14, 15)],
        ..PROGRAM
    },
    // Each branch's reference goes into r in that branch, before y or x goes
    // out of scope; a, b and v are given back at r's last use.
    Program {
        id: "assign_branch_ref_arms_1393",
        must_contain: &[
            ("a>y@L16:arrow", "When a.len() > 1, y receives an immutable reference to a."),
            ("v>r@L16:arrow", "When (a.len() > 1) is false and b.len() > 1, Rust borrows v immutably, then reborrows it for v in first."),
            ("v>caller@L7:arrow", "This function returns an immutable reference into v."),
            ("b@L16:dot", "When (a.len() > 1) is false, the immutable borrow of b ends when len returns."),
            ("a@L19:dot", "The immutable borrow of a ends for None and continues for Some."),
        ],
        must_not_contain: &[("y@L16:dot", "borrow of a ends"), ("v@L16:dot", "ends"), ("x@L19:dot", "ove from")],
        absent_marks: &["y@L17", "x@L20"],
        lines: &[ReadOnly("a", 16, 17), ReadOnly("b", 16, 17), ReadOnly("v", 16, 17), Usable("v", 17, 21), ReadOnly("a", 18, 20), ReadOnly("b", 19, 20), Usable("b", 17, 19)],
        ..PROGRAM
    },
    // Each branch's borrow is told on its own lane; a and b are given back at
    // the last use of q, m and w.
    Program {
        id: "assign_branch_split_1463",
        note: "it is w.o's column",
        must_contain: &[
            ("a@L18:dot", "When c is true, the immutable borrow of a starts here."),
            ("b@L20:dot", "In the else branch, the immutable borrow of b starts here."),
            ("a>r2@L28:arrow", "When c is true, r2 receives an immutable reference to a."),
            ("b@L31:dot", "When c is false, the immutable borrow of b starts here."),
        ],
        must_not_contain: &[("a@L17:dot", "to a"), ("r2@L30:dot", "ends"), ("r3@L40:dot", "ends"), ("m@L32:dot", "drop")],
        absent_marks: &["w.o>a@L39", "r3>a@L39"],
        lines: &[ReadOnly("a", 21, 22), ReadOnly("b", 21, 22), Usable("a", 22, 26), ReadOnly("a", 32, 33), ReadOnly("b", 42, 43), Usable("b", 43, 44), OtherLane("a", 18, 21)],
        // Right: nothing here, or "println! reads w.o through w."
        known_wrong: &[("w.o@L43:dot", "The immutable borrow of w ends when the call in println! returns.")],
        ..PROGRAM
    },
    // H and N have a Drop impl that reads the reference: a and b stay borrowed
    // until h, h2 or k is dropped. G, M and K have none: their last use ends it.
    Program {
        id: "assign_branch_struct_fields_1483",
        note: "the article is wrong; and q.0 is not a K",
        must_contain: &[
            ("h@L30:dot", "Rust drops the old value in h before replacing it."),
            ("b@L30:dot", "The immutable borrow of b ends here."),
            ("b@L62:dot", "The immutable borrow of b ends when the call in println! returns."),
            ("r>h2.0@L46:arrow", "When c is true, h2.0 receives an immutable reference to *r."),
            ("m@L118-120:line", "You can't use m after println! on L119. That would keep a or b mutably borrowed across the call."),
        ],
        must_not_contain: &[("r@L30:dot", "ends"), ("h.0@L24:dot", "to H"), ("g@L69:dot", "drop"), ("g@L71:dot", "drop")],
        absent_marks: &["r>H@", "h.0>b@L31"],
        lines: &[
            ReadOnly("a", 30, 37), ReadOnly("b", 30, 37), ReadOnly("a", 50, 52), ReadOnly("b", 50, 52), ReadOnly("a", 69, 70), Usable("a", 70, 71),
            ReadOnly("a", 97, 99), Unusable("a", 117, 118), Usable("a", 118, 120), ReadOnly("b", 137, 138), Usable("b", 138, 139),
            Notch("h", 30), Notch("h", 37), Notch("k", 97), NoNotch("g", 69), NoNotch("m", 117), NoNotch("q", 137),
        ],
        known_wrong: &[
            // Right: "h now holds an H."
            ("h@L30:dot", "h now holds a H."),
            // Right: nothing here; q's own dot says it.
            ("q.0@L137:dot", "q now holds a K."),
        ],
        ..PROGRAM
    },
    // Only the branch that runs moves its String; the other's is still dropped
    // at the end, which a flag decides.
    Program {
        id: "assign_branch_value_1006",
        note: "f must have moved before the branches come together; and paths don't come `in`",
        must_contain: &[
            ("v@L7:dot", "When c is true, v receives the value moved from f. In the else branch, v receives the value moved from g."),
            ("f@L9:dot", "Rust checks a drop flag and drops f only if it still holds a value."),
            ("p@L15:dot", "In the 0 arm, p's resource has moved."),
            ("x@L27:dot", "When c is true, x's resource has moved."),
            ("a>x@L26:arrow", "When c is true, move from a to x."),
        ],
        must_not_contain: &[("v@L7:dot", "old value"), ("w@L17:dot", "old value"), ("x@L28:dot", "drop"), ("n@L14:dot", "ove from")],
        lines: &[Dashed("f", 7, 8), Dashed("g", 7, 8), Dashed("p", 17, 18), Dashed("q", 17, 18), Dashed("a", 30, 31), Dashed("b", 30, 31), NoNotch("f", 9), NoNotch("a", 32), Usable("v", 7, 8), Unusable("x", 27, 32)],
        // Right: "When c is true, f moved to v. After the if, you can't read f."
        known_wrong: &[("f@L7:dot", "At the join, f may have been moved out. Only some incoming paths leave it initialized, so you can't read it. When c is true, f's resource has moved.")],
        ..PROGRAM
    },
    // v[0] refers to a or to b: both stay borrowed up to v's last use, and the
    // Vec that v held is dropped. y can only refer to s1.
    Program {
        id: "assign_branch_vec_holder_1477",
        note: "one move is told three times, the last time under a condition that never fails",
        must_contain: &[
            ("a>r@L14:arrow", "When c is true, r receives an immutable reference to a."),
            ("b>r@L17:arrow", "In the else branch, r receives an immutable reference to b."),
            ("v@L19:dot", "Rust drops the old value in v before replacing it."),
            ("w@L34:dot", "Rust drops the old value in w before replacing it."),
            ("r>s2@L52:arrow", "In the else branch, the mutable borrow of s2 created for r ends when push returns."),
        ],
        must_not_contain: &[("b@L19:dot", "ends"), ("r@L16:dot", "ends"), ("y@L54:dot", "s2")],
        lines: &[ReadOnly("a", 19, 20), ReadOnly("b", 19, 20), ReadOnly("a", 34, 35), ReadOnly("b", 34, 35), Usable("b", 12, 13), Unusable("s1", 54, 55), Usable("s2", 52, 59), Notch("v", 19), Notch("w", 34)],
        // Right: "When c is true, r's value moves into Some. You can't use r after this."
        known_wrong: &[("r@L49:dot", "When c is true, Rust moves r. If the assignment completes, its value goes to the Some payload of y.")],
        ..PROGRAM
    },
    // The right side never finishes, so nothing is assigned: the way out drops
    // the old value. process::exit drops nothing.
    Program {
        id: "assign_diverging_rhs_1142",
        note: "`diverges` is a compiler's word, and println! has nothing to do with the other branch",
        must_contain: &[
            ("a@L14:dot", "When c is true, a goes out of scope. Its resource is dropped."),
            ("d@L32:dot", "The immutable borrow of d ends when the call in println! returns."),
            ("p@L46:dot", "When c is true, p goes out of scope. Its resource is dropped."),
            ("u@L55:dot", "When c is true, u goes out of scope. Its resource is dropped."),
            ("r@L53:dot", "There are no further direct uses of this reference in r."),
        ],
        must_not_contain: &[("a@L14:dot", "old value"), ("a@L14:dot", "receives"), ("p.f@L46:dot", "old value"), ("u@L55:dot", "new value"), ("d@L31:dot", "drop")],
        absent_marks: &["d@L30:dot"],
        lines: &[Notch("a", 14), Notch("a", 17), Notch("b", 22), NoNotch("e", 38), Notch("e", 41), Notch("p", 46), Notch("u", 55), Usable("d", 28, 33), Usable("u", 53, 54)],
        // Right: "When c is false, println! borrows b immutably for formatting."
        known_wrong: &[("b@L24:call", "The other branch diverges and cannot reach this borrow.")],
        ..PROGRAM
    },
    // last_mut borrows v for the whole statement, and the write goes through
    // the reference it returns: v is dropped at the end as before.
    Program {
        id: "assign_field_of_method_result",
        note: "the write itself isn't told, only the borrow it goes through",
        must_contain: &[
            ("v@L10:call", "last_mut borrows v mutably."),
            ("v@L12:dot", "Its resource is dropped."),
        ],
        must_not_contain: &[("v@L10:dot", "old value"), ("v@L10:dot", "moved")],
        lines: &[Usable("v", 9, 12), Notch("v", 12), NoNotch("v", 10)],
        // Right: "This assignment writes a new value to field n of the element that last_mut found. ..."
        known_wrong: &[("v@L10:dot", "last_mut borrows v mutably. The mutable borrow of v ends here.")],
        ..PROGRAM
    },
    // What is written to self.name, r.name or v[0] is moved there: a, b and c are
    // not dropped, but the old String of each place is.
    Program {
        id: "assign_unmodelled_place",
        note: "it is r.name's column; and c's String has no arrow to v",
        must_contain: &[
            ("a>self.name@L13:arrow", "Move from a to self.name."),
            ("self.name@L13:dot", "Rust drops the old value in self.name before replacing it."),
            ("b>r.name@L24:arrow", "Move from b to r.name."),
            ("u.name@L24:dot", "This writes a new value to u.name through r."),
            ("v@L28:dot", "Rust drops the old element of v before storing the new one."),
            ("self.visits@L14:dot", "This assignment writes a new value to self.visits."),
        ],
        must_not_contain: &[("a@L15:dot", "drop"), ("b@L30:dot", "drop"), ("c@L30:dot", "drop"), ("self.visits@L14:dot", "old value")],
        lines: &[Unusable("a", 13, 15), Unusable("b", 24, 30), Unusable("c", 28, 30), Notch("self.name", 13), Notch("r.name", 24), Notch("v", 28), Notch("v", 30), NoNotch("c", 30), Unusable("u.name", 23, 24)],
        // Right: nothing here; r's own dot says it.
        known_wrong: &[("r.name@L23:dot", "r now holds a mutable reference.")],
        ..PROGRAM
    },
    // s is mut, so it can be given a new value after the move: the page says
    // that until then it can't be used.
    Program {
        id: "assigned_again_mut_join_841",
        must_contain: &[
            ("s@L9:dot", "You can't use s until you assign it a new value."),
            ("s>takes_ownership@L9:arrow", "In the else branch, move from s to some_string in takes_ownership."),
            ("s@L11:dot", "Rust checks a drop flag and drops s only if it still holds a value."),
            ("s@L10-11:line", "s may have been moved out on an earlier path, so you can't read it here."),
        ],
        must_not_contain: &[("s@L7:dot", "ove"), ("s@L9:dot", "drop")],
        lines: &[Dashed("s", 10, 11), Usable("s", 4, 6), NoNotch("s", 11), Notch("some_string", 15), OtherLane("s", 7, 9)],
        ..PROGRAM
    },
    // s isn't mut, so nothing may promise it a new value after the move.
    Program {
        id: "assigned_again_nonmut_join_841",
        must_contain: &[
            ("s@L9:dot", "You can't use s."),
            ("s>takes_ownership@L9:arrow", "In the else branch, move from s to some_string in takes_ownership."),
            ("s@L11:dot", "Rust checks a drop flag and drops s only if it still holds a value."),
        ],
        must_not_contain: &[("s@L9:dot", "until"), ("s@L10-11:line", "until"), ("s@L11:dot", "until"), ("s@L9:dot", "drop")],
        lines: &[Dashed("s", 10, 11), OtherLane("s", 7, 9), NoNotch("s", 11), Notch("some_string", 15)],
        ..PROGRAM
    },
    // p isn't mut and stays moved; m is, and could be given a new value.
    Program {
        id: "assigned_again_value_841",
        must_contain: &[
            ("p>q@L9:arrow", "Move from p to q."),
            ("p@L9:dot", "You can't use p after this."),
            ("m>n@L11:arrow", "Move from m to n."),
            ("m@L11:dot", "You can't use m until you assign it a new value."),
        ],
        must_not_contain: &[("p@L9:dot", "until"), ("p@L13:dot", "drop"), ("q@L13:dot", "drop"), ("n@L13:dot", "drop")],
        lines: &[Unusable("p", 9, 13), Unusable("m", 11, 13), Usable("q", 9, 13), Usable("n", 11, 13), NoNotch("q", 13)],
        ..PROGRAM
    },
    // The same after a branch: a plain value has nothing to drop, moved or not.
    Program {
        id: "assigned_again_value_join_841",
        must_contain: &[
            ("p@L17:dot", "In the else branch, p's value has moved into eat. You can't use p."),
            ("m@L18:dot", "You can't use m until you assign it a new value."),
            ("p@L19-20:line", "p may have been moved out on an earlier path, so you can't read it here."),
            ("p.a>caller@L7:arrow", "Copy from p.a to the return value."),
        ],
        must_not_contain: &[("p@L17:dot", "until"), ("p@L20:dot", "drop"), ("m@L20:dot", "drop"), ("p@L8:dot", "drop")],
        lines: &[Dashed("p", 19, 20), Dashed("m", 19, 20), Dashed("p.a", 19, 20), Usable("m", 16, 18), NoNotch("p", 20), NoNotch("m", 20)],
        ..PROGRAM
    },
    // Each assignment drops exactly what is still there: a's first new value on
    // L14, the rest of pair on L57, and nothing where all had moved out.
    Program {
        id: "edition2024/assignment_review_p4",
        note: "the arm is `0 | 1`, so `match arm 1` reads as the pattern 1; and x is assigned before the branches come together",
        must_contain: &[
            ("a@L14:dot", "Before the second reassignment, Rust drops the old value in a."),
            ("a@L14:dot", "a receives the value moved from c."),
            ("d@L14:dot", "Rust drops the old value in d before replacing it."),
            ("x@L26:dot", "Rust checks a drop flag and drops x only if it still holds a value."),
            ("boxed_array>first@L46:arrow", "When take is true, move from (*boxed_array)[0] to first."),
            ("boxed_array@L49:dot", "Rust checks a drop flag before dropping (*boxed_array)[0]."),
            ("pair.left@L57:dot", "Rust checks a drop flag and drops pair.left only if it still holds a value."),
            ("pair.right@L57:dot", "Rust drops the old value in pair.right before replacing it."),
            ("exhausted@L63:dot", "This write runs no destructor for exhausted."),
            ("original@L75:dot", "This write runs no destructor for original."),
            ("ticket>drop@L71:arrow", "When exit is true, move from ticket to drop."),
        ],
        must_not_contain: &[("b@L14:dot", "drops"), ("original@L68:dot", "drop"), ("c@L16:dot", "resource is dropped"), ("next@L59:dot", "resource is dropped")],
        lines: &[Notch("a", 14), Notch("d", 14), NoNotch("b", 14), NoNotch("exhausted", 63), NoNotch("original", 75), Notch("pair.right", 57), Notch("guarded", 82), Dashed("pair.left", 56, 57), Dashed("left", 33, 35), Unusable("next", 57, 59)],
        known_wrong: &[
            // Right: "This line skips the 0 | 1 arm."
            ("guarded@L84-86:line", "This line skips code outside match arm 1."),
            // Right: "When c and d are true, x now holds a Token. ..."; if d is false, x stays moved out.
            ("x@L22:dot", "At the join, x may have been moved out. Only some incoming paths leave it initialized, so you can't read it. When c is true and d is true, x now holds a Token."),
        ],
        ..PROGRAM
    },
    // A tail call's result goes to the caller, also as a part of a tuple, a
    // struct or an array; log and drop give back nothing.
    Program {
        id: "bare_call_return_792",
        must_contain: &[
            ("make>caller@L17:arrow", "The call to make supplies this function's return value."),
            ("make>caller@L22:arrow", "When c is true, the call to make supplies this function's return value."),
            ("String::from>caller@L24:arrow", "When c is false, the call to String::from supplies this function's return value."),
            ("make>caller@L28:arrow", "The value returned by make moves to the first field of the return value."),
            ("String::from>caller@L28:arrow", "The value returned by String::from moves to the second field of the return value."),
            ("num>caller@L40:arrow", "The call to num supplies this function's return value."),
            ("s@L58:call", "s in log receives an immutable reborrow of *s."),
        ],
        must_not_contain: &[("_f@L50:dot", "drop"), ("s@L55:dot", "drop")],
        absent_marks: &["log>caller", "drop>caller"],
        lines: &[Notch("_a", 50), Notch("_c", 50), Notch("_d", 50), NoNotch("_f", 50), Usable("_e", 48, 50)],
        ..PROGRAM
    },
    // Reading through c needs a, b and c; x is given back when println! returns.
    Program {
        id: "basic_alias",
        must_contain: &[
            ("x>a@L3:arrow", "a receives an immutable reference to x."),
            ("a>b@L4:arrow", "b receives an immutable reference to a."),
            ("b>c@L5:arrow", "c receives an immutable reference to b."),
            ("x@L6:dot", "The immutable borrow of x created for a ends when the call in println! returns."),
        ],
        must_not_contain: &[("a@L4:dot", "ove from"), ("a@L7:dot", "drop"), ("x@L7:dot", "drop")],
        lines: &[ReadOnly("x", 3, 6), ReadOnly("a", 4, 6), ReadOnly("b", 5, 6), Usable("x", 6, 7), NoNotch("x", 7)],
        ..PROGRAM
    },
    // c is a copy of x's reference: y stays borrowed up to c's last use, not x's.
    Program {
        id: "basic_deref2",
        must_contain: &[
            ("x>c@L4:arrow", "Copy from the immutable reference in x to c."),
            ("c>z@L5:arrow", "Copy from *c to z."),
            ("y@L5:dot", "The immutable borrow of y created for x ends here."),
            ("x@L4:dot", "This is the last direct use of the reference in x."),
        ],
        must_not_contain: &[("x@L4:dot", "ove"), ("y@L6:dot", "drop")],
        absent_marks: &["y@L4:dot"],
        lines: &[ReadOnly("y", 3, 5), Usable("y", 5, 6), Usable("z", 5, 6)],
        ..PROGRAM
    },
    // Three copies of one reference to x, all used last on L6.
    Program {
        id: "basic_deref3",
        must_contain: &[
            ("y>z@L4:arrow", "Copy from the immutable reference in y to z."),
            ("z>a@L5:arrow", "Copy from the immutable reference in z to a."),
            ("y>x@L6:arrow", "The immutable borrow of x created for y ends here."),
            ("a@L6:dot", "This copies the value in *a."),
        ],
        must_not_contain: &[("y@L4:dot", "last"), ("z@L5:dot", "last"), ("x@L7:dot", "drop")],
        lines: &[ReadOnly("x", 3, 6), Usable("x", 6, 7), Usable("y", 3, 6), Usable("z", 4, 6), Usable("a", 5, 6)],
        ..PROGRAM
    },
    // A mutable reference moves: y is over on L4, and z keeps x borrowed.
    Program {
        id: "basic_deref4",
        must_contain: &[
            ("y>z@L4:arrow", "Move from the mutable reference in y to z."),
            ("x@L3-4:line", "x is mutably borrowed through y. You can't use x directly here."),
            ("x@L4-5:line", "x is mutably borrowed through z. You can't use x directly here."),
            ("z@L5:call", "println! borrows *z immutably"),
        ],
        must_not_contain: &[("y>z@L4:arrow", "opy"), ("y@L4:dot", "borrow of x")],
        absent_marks: &["x@L4:dot"],
        lines: &[Unusable("x", 3, 5), Usable("x", 5, 6), Unusable("y", 4, 6), Usable("z", 4, 5)],
        ..PROGRAM
    },
    // y and z are used last on L5, so x may be changed on L6.
    Program {
        id: "basic_deref5",
        note: "x held 7 since L2; the page doesn't say that L6 changes it",
        must_contain: &[
            ("y>x@L5:arrow", "The immutable borrow of x created for y ends here."),
            ("z>x@L5:arrow", "The immutable borrow of x created for z ends here."),
            ("x@L4-5:line", "x is borrowed immutably through y and z."),
        ],
        must_not_contain: &[("x@L6:dot", "borrow"), ("c@L7:dot", "borrow of x")],
        lines: &[ReadOnly("x", 3, 5), Usable("x", 5, 8), Usable("c", 5, 8)],
        // Right: "x += 6 adds 6 to x."
        known_wrong: &[("x@L6:dot", "x now holds an i32.")],
        ..PROGRAM
    },
    // z's borrow ends on L5, y's only on L7.
    Program {
        id: "basic_deref6",
        must_contain: &[
            ("z>x@L5:arrow", "The immutable borrow of x created for z ends here."),
            ("y>x@L7:arrow", "The immutable borrow of x created for y ends when the call in println! returns."),
            ("z@L5:dot", "This is the last direct use of the reference in z."),
        ],
        must_not_contain: &[("y@L5:dot", "last"), ("x@L5:dot", "created for y")],
        absent_marks: &["y>x@L5"],
        lines: &[ReadOnly("x", 3, 7), Usable("x", 7, 8), Usable("y", 3, 7), Usable("z", 4, 5)],
        ..PROGRAM
    },
    // i is a new i32 on each pass, and println! only borrows it.
    Program {
        id: "basic_for",
        must_contain: &[
            ("i@L2:dot", "On each pass, i now holds a copy of the iterator's next i32."),
            ("i@L3:call", "On each pass, println! borrows i immutably"),
            ("i@L4:dot", "On each pass, i goes out of scope."),
        ],
        must_not_contain: &[("i@L3:dot", "ove"), ("i@L4:dot", "drop")],
        absent_marks: &["i@L5"],
        lines: &[Usable("i", 2, 4), NoNotch("i", 4)],
        ..PROGRAM
    },
    // The loop only borrows animals, up to its last pass.
    Program {
        id: "basic_for2",
        must_contain: &[
            ("animals>animal@L4:arrow", "On each pass, animal receives the immutable reference yielded by the iterator over &animals."),
            ("animals@L6:dot", "After the loop, the immutable borrow of animals ends here."),
            ("animals@L7:dot", "Its resource is dropped."),
        ],
        must_not_contain: &[("animals@L4:dot", "ove"), ("animals@L6:dot", "drop"), ("animal@L6:dot", "drop")],
        absent_marks: &["animals@L5"],
        lines: &[ReadOnly("animals", 4, 6), Usable("animals", 6, 7), Notch("animals", 7), NoNotch("animal", 6)],
        ..PROGRAM
    },
    // The same with iter().enumerate(): index is a copied usize, animal a
    // reference, and animals is borrowed to the end of the loop.
    Program {
        id: "basic_for3",
        note: "animals is a Vec: `*animals` isn't in the program and nothing is reborrowed; and the arrow must say what animal gets",
        must_contain: &[
            ("animals@L4:dot", "iter borrows animals immutably."),
            ("index@L4:dot", "On each pass, index now holds the usize copied"),
            ("animals@L6:dot", "After the loop, the immutable borrow of animals ends here."),
        ],
        must_not_contain: &[("animals@L4:dot", "ove"), ("index@L6:dot", "drop"), ("animals@L6:dot", "drop")],
        absent_marks: &["animals@L5", "animals>index"],
        lines: &[ReadOnly("animals", 4, 6), Usable("animals", 6, 7), Notch("animals", 7), NoNotch("index", 6)],
        known_wrong: &[
            // Right: "iter borrows animals immutably."
            ("animals@L4:call", "iter reborrows *animals immutably."),
            // Right: "On each pass, animal receives an immutable reference to an element of animals."
            ("animals>animal@L4:arrow", "iter borrows animals immutably."),
        ],
        ..PROGRAM
    },
];
