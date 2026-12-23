//! Programs 161 to 240 of the old tests' list.
//!
//! Each entry's comment says what the old tests of `corpus.rs` were about.
//! A `known_wrong` text is followed by what the figure should say instead.

use crate::common::facts::{Fact::*, How::*};
use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // The one lifetime of two ties d8 to both arguments, which are the same *x:
    // so s stays borrowed through d8 up to d8's last use. The reference
    // written into x on L11 doesn't reach d8.
    Program {
        id: "alias_d_later",
        note: "the new reference in x isn't told: only the borrow of x the write goes through",
        says: &[("s@L11-12:line", Lent("s", Shared))],
        denies: &[("x@L11:dot", Ends("x", Mutable))],
        absent_marks: &["d8@L11:dot", "d8.a@L11:dot"],
        lines: &[ReadOnly("s", 9, 12), Usable("s", 12, 13), Unusable("x", 11, 13)],
        // Right: "... x now holds a new immutable reference to s."
        ..PROGRAM
    },
    // **z = &t writes x, not m: h.r may refer to t, so s2, t and s all stay
    // borrowed up to h.r's last use.
    Program {
        id: "alias_d_nested",
        note: "x's own column doesn't say that x gets the new reference",
        says: &[("t@L17:dot", Ends("t", Shared))],
        lines: &[ReadOnly("t", 15, 17), ReadOnly("s", 16, 17), ReadOnly("s2", 11, 17), Unusable("x", 13, 15), Usable("x", 15, 16), Usable("t", 17, 18)],
        // Right: "Writing through z makes x point to t. The mutable borrow of x created for m ends here."
        ..PROGRAM
    },
    // &q may be stored in second. Writing &b through m makes first point to b;
    // the signature's one lifetime keeps a and b borrowed all the same.
    Program {
        id: "alias_d_other",
        lines: &[ReadOnly("a", 10, 15), ReadOnly("q", 13, 15), Unusable("first", 12, 14), Usable("first", 14, 15), Usable("a", 16, 17)],
        ..PROGRAM
    },
    // The reference is written through the raw pointer p; p doesn't borrow t.
    // h.r may refer to t, so t stays borrowed up to h.r's last use.
    Program {
        id: "alias_d_raw",
        says: &[("p@L14:dot", Gets("p")), ("h.r>s@L16:arrow", Ends("s", Shared))],
        lines: &[Usable("x", 12, 15), ReadOnly("t", 14, 16), ReadOnly("s", 15, 16), Usable("p", 13, 17), Usable("t", 16, 17)],
        ..PROGRAM
    },
    // first = &b changes first, but a stays borrowed: init has a too, and the
    // signature ties first and second to one lifetime.
    Program {
        id: "alias_d_redirect",
        says: &[("first@L13:dot", Gets("first")), ("a@L15:dot", Ends("a", Shared))],
        denies: &[("second@L12:dot", Drops("second"))],
        lines: &[ReadOnly("a", 8, 14), Unusable("first", 12, 13), ReadOnly("first", 13, 14), ReadOnly("init", 8, 14), Usable("a", 15, 16)],
        ..PROGRAM
    },
    // Every pass makes a new d8 from *x; x stays readable, and s is given back
    // after the loop.
    Program {
        id: "alias_d_repeat",
        says: &[("d8@L11:dot", Gets("d8")), ("s@L13:dot", Ends("s", Shared))],
        lines: &[Usable("x", 9, 13), ReadOnly("s", 9, 13), Usable("s", 13, 14)],
        ..PROGRAM
    },
    // replace puts &t into x and gives back the old reference: t's borrow goes
    // into x and on into h.r, not into _old.
    Program {
        id: "alias_d_replace",
        note: "the sentences about h.r stand on t's dot, and h.r's own dot is silent",
        says: &[("std::mem::replace>_old@L13:arrow", Gets("_old"))],
        absent_marks: &["_old>x@L13", "x>_old@L13", "t>_old@L13"],
        lines: &[ReadOnly("t", 13, 15), ReadOnly("s", 14, 15), ReadOnly("s2", 11, 15), Unusable("_old", 13, 16), Usable("t", 15, 16), Told("h.r", 15)],
        // Right, on h.r's dot: "This is the last direct use of h.r."
        ..PROGRAM
    },
    // The closure in change writes &b into first when it is called; a and q
    // stay borrowed through second's last use.
    Program {
        id: "alias_d_slot_capture",
        note: "a closure that writes needs mutable access; and the call doesn't tell the write into first",
        says: &[("change@L16-17:line", NoUse("change"))],
        lines: &[Unusable("first", 12, 15), Usable("first", 15, 16), Unusable("m", 14, 18), Usable("change", 14, 16), ReadOnly("a", 8, 16)],
        // Right: "The closure captures m by mutable reference, to write to *m."
        ..PROGRAM
    },
    // The write of &b goes through a raw pointer made from m: it changes first,
    // and no borrow is recorded for it.
    Program {
        id: "alias_d_slot_raw",
        note: "the same write as in alias_d_other, but no arrow brings &b to m",
        says: &[("first@L15:dot", Ends("first", Mutable))],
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
        says: &[("s@L16:dot", Ends("s", Shared)), ("s2@L19:dot", Ends("s2", Shared))],
        denies: &[("s2@L20:dot", Ends("s2", Shared))],
        lines: &[ReadOnly("s", 15, 16), ReadOnly("s2", 13, 16), ReadOnly("s2", 17, 19), Unusable("s", 18, 20), Usable("s2", 20, 21)],
        // Right: "When s.len() > 1 is false on both lines, ..."
        ..PROGRAM
    },
    // _addr is never used, so x can be read again at once; h.r may be either
    // argument, so s and s2 stay borrowed.
    Program {
        id: "alias_d_unused",
        says: &[("x@L13:dot", Ends("x", Mutable))],
        lines: &[Usable("x", 12, 14), Unusable("_addr", 13, 16), ReadOnly("s", 14, 15), ReadOnly("s2", 11, 15), Usable("t", 9, 16)],
        ..PROGRAM
    },
    // v copies x after the write through z: v may refer to t, so t stays
    // borrowed up to h.r's last use.
    Program {
        id: "alias_d_via",
        says: &[("v@L13:dot", Gets("v")), ("x>v@L13:arrow", Copies("x", ""))],
        lines: &[ReadOnly("t", 13, 15), ReadOnly("v", 13, 14), Unusable("v", 14, 16), Usable("t", 15, 16)],
        ..PROGRAM
    },
    // a, b, c refer to each other in a chain. println! needs **c, a copy of a:
    // only x and a stay borrowed until it returns.
    Program {
        id: "aliasing1",
        says: &[
            ("x@L6:dot", Ends("x", Shared)),
            ("a@L6:dot", Ends("a", Shared)),
            ("b@L6:dot", Ends("b", Shared)),
            ("c@L6:dot", Borrows("**c", Shared)),
        ],
        lines: &[ReadOnly("x", 3, 6), ReadOnly("a", 3, 6), ReadOnly("b", 4, 6), ReadOnly("c", 5, 6), Unusable("c", 6, 7)],
        ..PROGRAM
    },
    // b = &mut c ends the borrow of a, so a is readable again; but the type of
    // b holds one lifetime for both, so x stays borrowed up to b's last use.
    Program {
        id: "aliasing2",
        says: &[("a@L6:dot", Ends("a", Mutable)), ("b@L7:dot", Gets("b")), ("x@L9:dot", Ends("x", Mutable)), ("b@L9:call", Borrows("**b", Shared))],
        denies: &[("x@L8:dot", Ends("x", Either)), ("z@L8:dot", Ends("z", Either))],
        lines: &[Unusable("x", 4, 9), Usable("a", 6, 8), Unusable("c", 7, 9), Unusable("z", 5, 9), Solid("x", 9, 10), NoLooseDot("b", 9)],
        ..PROGRAM
    },
    // push_str gets the reference that world_slice returns.
    Program {
        id: "anonymous_call",
        says: &[("z@L3:dot", Borrows("z", Mutable))],
        lines: &[Usable("z", 2, 4), Notch("z", 4)],
        ..PROGRAM
    },
    // The caller gets a copy of z; f's result goes to x.
    Program {
        id: "anonymous_copy2caller",
        says: &[("z>caller@L11:arrow", Copies("z", "")), ("f>x@L2:arrow", Gets("x"))],
        denies: &[("x@L3:dot", Drops("x")), ("z@L12:dot", Drops("z"))],
        lines: &[NoNotch("x", 3), NoNotch("z", 12)],
        ..PROGRAM
    },
    // The value of a match, an if or a block has no name of its own: the page
    // says what each arm gives, and nothing "anonymous".
    Program {
        id: "anonymous_copy_source",
        note: "one path's step is told twice, and the other path isn't named",
        says: &[("len>n@L6:arrow", Gets("n")), ("n@L7:dot", Gets("n")), ("t>k@L11:arrow", Copies("t", "")), ("m@L10:dot", Copies("n", ""))],
        lines: &[Unusable("c", 5, 13), Unusable("n", 5, 8), Notch("x", 6), Usable("n", 8, 13)],
        // Right: "When flag is true, m now holds a usize."
        ..PROGRAM
    },
    // The write through s drops the old String behind it.
    Program {
        id: "anonymous_deref",
        says: &[("s@L2:dot", Gets("s"))],
        denies: &[("s@L3:dot", Drops("s"))],
        lines: &[NoNotch("s", 3), Unusable("s", 2, 3)],
        ..PROGRAM
    },
    // x + 1 reads the i32 behind x; one arrow takes x's reference to +, and
    // the sum goes to the caller.
    Program {
        id: "anonymous_fnparam",
        note: "the sentence is hard to read; the page has a shorter one for it (anonymous_deref)",
        denies: &[("z@L12:dot", Drops("z"))],
        lines: &[Arrow("+", "caller", 15), ReadOnly("x", 14, 15)],
        // Right: "This is the last direct use of the caller's reference in x."
        ..PROGRAM
    },
    // get(a) only makes a future: a goes into it, and is dropped with it or by
    // the body. A plain fn's parameter is dropped at its end.
    Program {
        id: "approx_async_135",
        says: &[("a@L15:dot", Moves("a", "get")), ("t@L11:dot", Drops("t"))],
        denies: &[("a@L15:dot", Drops("a"))],
        lines: &[Unusable("a", 15, 21), Unusable("fut", 18, 21), Unusable("block", 19, 21), NoNotch("a", 15), Notch("t", 11)],
        ..PROGRAM
    },
    // A closure's captures start where it is made; its body runs where it is
    // called, and for an FnOnce that uses up the closure.
    Program {
        id: "approx_closure_body_133",
        says: &[("s@L14:dot", Ends("s", Shared)), ("t>eat@L17:arrow", Moves("t", ""))],
        denies: &[("o@L14:dot", Moves("o", "")), ("eat@L20:dot", Drops("eat"))],
        lines: &[ReadOnly("s", 10, 14), Unusable("t", 17, 21), Unusable("eat", 18, 21), Usable("o", 13, 20), Usable("f", 10, 20), NoNotch("t", 17)],
        ..PROGRAM
    },
    // *slots[0] += 10 writes through the reference in the element: x stays
    // borrowed through slots; v[0] = 5 and *boxes[0] = 7 touch no other variable.
    Program {
        id: "approx_element_ref_689",
        note: "one copy is told three times",
        says: &[("slots@L9:dot", Anything), ("boxes@L14:dot", Anything)],
        lines: &[Unusable("x", 8, 10), Solid("x", 10, 16), Usable("slots", 8, 16), Notch("slots", 16)],
        // Right: "n receives a copy of *slots[0]."
        ..PROGRAM
    },
    // One note per loop, also for nested ones: row and cell are new references
    // on each pass; the loop on L17 breaks in its first pass.
    Program {
        id: "approx_loop_nested_853",
        note: "total had a value before; and L11 always runs, whatever the while tested",
        says: &[("cell@L12:dot", Gets("cell")), ("s@L20:dot", Drops("s"))],
        denies: &[("cell@L14:dot", Drops("cell")), ("grid@L11:dot", On("(total < 100) is false", &Borrows("grid", Shared)))],
        lines: &[ReadOnly("grid", 11, 15), Usable("grid", 15, 27), Notch("s", 20), Usable("stack", 16, 27)],
        ..PROGRAM
    },
    // A loop is drawn as one pass. t is dropped at the break, and n gets its
    // value only once, when the let ends.
    Program {
        id: "approx_loop_one_pass_853",
        note: "the while let always ends with None before L22",
        says: &[
            ("w@L12:dot", Gets("w")),
            ("top@L17:dot", Gets("top")),
            ("words@L15:dot", Ends("words", Shared)),
            ("words@L12:dot", Borrows("words", Shared)),
        ],
        denies: &[("n@L22:dot", Sometimes(&Gets("n")))],
        lines: &[ReadOnly("words", 12, 15), Usable("words", 15, 30), Notch("t", 22), Unusable("t", 22, 31), Unusable("n", 22, 23), Notch("s", 15)],
        // Right: "n receives the value returned by len once the let ends on L23."
        ..PROGRAM
    },
    // The values between the calls of a chain have no name and end with the
    // statement; so do the borrows they need. RefCell's guard is a temporary.
    Program {
        id: "approx_method_chain_687",
        says: &[("v@L10:dot", Ends("v", Shared)), ("s@L12:dot", Ends("s", Shared)), ("cell@L15:dot", Ends("cell", Shared))],
        lines: &[Usable("v", 9, 18), Usable("s", 11, 18), Usable("cell", 14, 18), Notch("(temporary)", 15), Arrow("x", "+", 10)],
        ..PROGRAM
    },
    // A raw pointer borrows nothing: x is free again as soon as p is made. A
    // write through the reference r is told for z too.
    Program {
        id: "approx_raw_pointer_194",
        note: "the write needs the borrow, so the borrow ends after it",
        says: &[("p@L7:dot", Gets("p"))],
        denies: &[("x@L7-11:line", Lent("x", Either))],
        lines: &[Usable("x", 6, 17), Usable("p", 7, 17), Unusable("z", 14, 15), Solid("z", 15, 17), Unusable("r", 15, 17)],
        // Right: "This writes a new value to z through r. The mutable borrow of z created for r ends here."
        ..PROGRAM
    },
    // For the compiler these calls only borrow immutably. The guard they
    // return ends the run-time borrow when it is dropped, at the statement's
    // end. Borrow::borrow and Cell::set return no guard.
    Program {
        id: "approx_runtime_borrow_685",
        note: "a write through a Mutex's guard isn't told; one through RefCell's is",
        says: &[("(temporary 3)@L15:dot", Drops("(temporary 3)")), ("c@L22:dot", Ends("c", Shared))],
        denies: &[("cell@L12:call", Borrows("cell", Mutable))],
        absent_marks: &["(temporary 5)@L20", "(temporary 6)"],
        lines: &[Usable("cell", 11, 24), Usable("m", 14, 24), Usable("l", 16, 24), ReadOnly("s", 20, 23), Usable("c", 21, 24)],
        // Right: "This writes through the Mutex guard obtained via m. ..."
        ..PROGRAM
    },
    // What an arm gives r is what o's Some held, or the other arm's reference:
    // so r keeps the lender of either borrowed; x is only the way there.
    Program {
        id: "arm_binding_value_1327",
        note: "it tells how rustc works, in place of what holds in the program",
        says: &[
            ("r1@L9:dot", On("None", &Gets("r1"))),
            ("r3@L25:dot", On("Some", &Moves("x3", "r3"))),
            ("r3@L25:dot", On("Some", &Gets("r3"))),
            ("h7.r@L57:call", Borrows("h7.r", Shared)),
            ("h7.r@L56:dot", On("None", &Gets("h7.r"))),
        ],
        denies: &[("o1@L10:dot", Moves("o1", ""))],
        lines: &[Unusable("s3", 24, 27), Unusable("t3", 25, 27), ReadOnly("s2", 15, 18), ReadOnly("s4", 32, 35), ReadOnly("t7", 56, 57), Unusable("o3", 25, 27), Usable("o1", 8, 11)],
        ..PROGRAM
    },
    // push's borrow ends with the call, and with it r's borrow of s: only the
    // second is an arrow between variables.
    Program {
        id: "arm_call_borrow_end_no_blank_row",
        says: &[("r>s@L9:arrow", Ends("s", Mutable)), ("r@L9:dot", Borrows("*r", Mutable))],
        denies: &[("s@L13:dot", Ends("s", Either)), ("r@L11:dot", Ends("r", Either))],
        absent_marks: &["r>s@L10", "r>s@L11"],
        lines: &[Unusable("s", 8, 9), Usable("s", 9, 11), Usable("s", 11, 14), Usable("r", 8, 9), Notch("s", 14)],
        ..PROGRAM
    },
    // The guard is dropped at the end of its arm, and its borrow of value or
    // trace ends there. input is moved in one arm only, so the function's end
    // decides whether it is still dropped.
    Program {
        id: "arm_join_boundaries_1966",
        says: &[
            ("value@L15:dot", Ends("value", Mutable)),
            ("value@L23:dot", MayDrop("value")),
            ("input@L53:dot", Scope("input")),
            ("input>saved@L80:arrow", Moves("input", "saved")),
            ("input>saved@L80:arrow", Moves("input", "")),
        ],
        denies: &[("input@L53:dot", Drops("input")), ("value@L18:dot", Drops("value"))],
        lines: &[Usable("value", 15, 17), Unusable("trace", 63, 65), Notch("_guard", 15), Notch("_guard", 80), Notch("_guard", 43), Unusable("value", 22, 23), NoNotch("input", 53), NoNotch("value", 23)],
        ..PROGRAM
    },
    // x2 lives only in its arm; vr may still hold a reference to it, so vr
    // can't be used after the match, only dropped.
    Program {
        id: "arm_local_lender_outer_holder_1498",
        note: "o had no String before; and a condition should name the pattern, not a line",
        says: &[("vr@L12-13:line", NoUse("vr")), ("vr@L46-47:line", NoUse("vr")), ("x2@L10:dot", Drops("x2")), ("o@L13:dot", NoDrop("o"))],
        denies: &[("tp@L37:dot", Drops("tp")), ("v@L53:dot", Sometimes(&Ends("v", Shared)))],
        absent_marks: &["x2@L9", "x2@L11", "x2@L18", "x2@L23", "s4@L42", "s4@L47"],
        lines: &[Unusable("vr", 12, 13), Unusable("vr", 46, 47), Unusable("vr", 71, 72), Notch("x2", 21), Notch("vr", 13), NoNotch("o", 13)],
        known_wrong_lines: &[Usable("vr", 8, 12)],
        ..PROGRAM
    },
    // m2 takes over the caller's reference in its own arm and ends there; the
    // arms before and after it say nothing of m2.
    Program {
        id: "arm_local_ref_caller_end_1502",
        note: "x has no further use before it has a value: the order is wrong; and a condition should name the pattern",
        says: &[("m>m2@L10:arrow", Anything), ("m2@L10:dot", Anything), ("y>p@L12:arrow", Ends("p", Shared)), ("r2@L31:dot", Gets("r2"))],
        denies: &[("m@L14:dot", Drops("m")), ("m2@L11:dot", Drops("m2")), ("v@L19:dot", Sometimes(&Ends("v", Shared)))],
        absent_marks: &["m2@L12", "m2@L23", "m2@L9", "r2@L33"],
        lines: &[Unusable("m2", 11, 14), Notch("o", 14), Notch("p", 14), Notch("v", 25), ReadOnly("r", 27, 31)],
        ..PROGRAM
    },
    // The None arm uses nothing of name: its lane is dashed beside the other
    // arm and solid on its own row.
    Program {
        id: "arm_no_events_own_rows_843",
        says: &[("name@L6:dot", Ends("name", Shared)), ("n@L6:dot", Gets("n"))],
        denies: &[("n@L6:dot", Drops("n")), ("name@L8:dot", Drops("name"))],
        lines: &[Notch("name", 11), NoNotch("name", 9), NoLooseDot("name", 8)],
        ..PROGRAM
    },
    // In the one-line arm x gets its reference by one arrow, and v is given
    // back by another.
    Program {
        id: "arm_one_line_borrow_return_710",
        says: &[("x>v@L4:arrow", Ends("v", Shared))],
        denies: &[("x@L4:dot", Drops("x"))],
        lines: &[Usable("v", 2, 7), NoLooseDot("v", 4), Notch("v", 7)],
        ..PROGRAM
    },
    // The arm's binding is the match's value: the borrow goes with it to show,
    // until show returns, or to pick's caller.
    Program {
        id: "arm_ref_binding_passed_on_1327",
        note: "nothing on L16 says that show gets the reference and that the borrow lasts until it returns",
        says: &[("t2>caller@L10:arrow", On("None", &Copies("t2", "")))],
        denies: &[("o2@L10:dot", Ends("o2", Shared))],
        lines: &[ReadOnly("o1", 17, 18), ReadOnly("t1", 17, 18), Usable("o1", 14, 19), Notch("o1", 19)],
        // Right: "The immutable borrow of o1 ends when show returns."
        ..PROGRAM
    },
    // r1 may hold the reference to the String in o1: o1 stays borrowed up to
    // r1's last use, not just to the arm's end.
    Program {
        id: "arm_ref_binding_value_1327",
        note: "ref x2 on L19 gets its arrow, x1 doesn't",
        says: &[
            ("x1>r1@L9:arrow", Copies("x1", "")),
            ("t2>r2@L19:arrow", On("None", &Borrows("t2", Shared))),
            ("o2@L19-20:line", Lent("o2", Shared)),
        ],
        denies: &[("r1@L9:dot", On("Some", &Copies("r1", ""))), ("r1@L9:dot", On("Some", &Gets("r1")))],
        lines: &[ReadOnly("o1", 11, 12), ReadOnly("t1", 11, 12), ReadOnly("o2", 19, 20), Usable("o1", 12, 14), Unusable("r1", 8, 11), Arrow("o2", "x2", 19), Arrow("o1", "x1", 9)],
        // Right: only the first of the two sentences.
        ..PROGRAM
    },
    // The mutable reference moves from o over x to r: r's last use gives s
    // back, and x tells no end of a borrow after its move.
    Program {
        id: "arm_ref_handoff_1333",
        says: &[
            ("r>s@L8:arrow", Ends("s", Mutable)),
            ("s@L8:dot", Ends("s", Mutable)),
            ("x2@L16:dot", Moves("x2", "r2")),
            ("s2@L17:dot", Ends("s2", Mutable)),
            ("y3>r3@L25:arrow", Anything),
        ],
        denies: &[("x2@L18:dot", Ends("x2", Either)), ("y3@L25:dot", Ends("s3", Either))],
        absent_marks: &["x2>s2@", "x>s@"],
        lines: &[Unusable("s", 7, 8), Usable("s", 8, 10), Unusable("x2", 16, 21), Unusable("s3", 25, 26), Unusable("t3", 25, 26), Usable("s3", 26, 28), Unusable("o2", 18, 19)],
        ..PROGRAM
    },
    // The early return comes before s moves to t: s still has its String there
    // and is dropped on that way out.
    Program {
        id: "arm_value_after_early_exit_1501",
        note: "t4 has nothing to do with L45's exit any more at L51",
        says: &[
            ("s@L9:dot", Sometimes(&Drops("s"))),
            ("s2@L22:dot", Sometimes(&Drops("s2"))),
            ("s>t@L10:arrow", Moves("s", "t")),
            ("s>t@L10:arrow", Moves("s", "")),
            ("s4@L45:dot", Sometimes(&Drops("s4"))),
            ("s@L15:dot", MayDrop("s")),
        ],
        denies: &[("s@L12:dot", Drops("s")), ("t@L10:dot", Drops("t")), ("s3@L35:dot", Drops("s3"))],
        lines: &[NoNotch("s", 15), Unusable("s", 13, 14), Unusable("s3", 38, 39), Unusable("t", 8, 10), Usable("t", 13, 15), Unusable("t3", 33, 35)],
        ..PROGRAM
    },
    // k[0].push borrows the String behind the reference in k[0], not k: k needn't
    // be mut. s stays borrowed through k up to the push.
    Program {
        id: "array_elem_mut_ref_1319",
        note: "the source names the element: k[0]",
        says: &[("s@L14:dot", Ends("s", Mutable)), ("s>k@L59:arrow", Copies("s", "")), ("k@L14-16:line", NoUse("k"))],
        denies: &[("k@L14:dot", Borrows("k", Mutable)), ("k@L16:dot", Drops("k"))],
        lines: &[Unusable("s", 12, 14), Usable("s", 14, 16), Unusable("r", 13, 16), Usable("k", 13, 15), Unusable("r", 20, 22)],
        // Right: "push borrows *k[0] mutably until the call returns."
        ..PROGRAM
    },
    // The array is one value: s and t move into it, x is copied, and a struct
    // takes its fields along.
    Program {
        id: "array_literal_moves",
        note: "nothing is assigned: 2 and 3 stand in the source",
        says: &[
            ("s>a@L12:arrow", Moves("s", "a")),
            ("s>a@L12:arrow", Moves("s", "")),
            ("t>a@L12:arrow", Moves("t", "a")),
            ("t>a@L12:arrow", Moves("t", "")),
            ("x>nums@L14:arrow", Copies("x", "")),
            ("p@L17:dot", NoUse("p")),
        ],
        denies: &[("nums@L19:dot", Drops("nums")), ("p@L19:dot", Drops("p"))],
        lines: &[Unusable("s", 12, 19), Unusable("t", 12, 19), Usable("x", 13, 19), Unusable("p.name", 17, 19), Notch("a", 19), Notch("ps", 19), NoNotch("nums", 19)],
        // Right: "nums[1] is 2. nums[2] is 3."
        ..PROGRAM
    },
    // a moves into k, b and c are only lent to it: at k's last use b and c are
    // given back, once each, and a gets no end of a borrow of its own.
    Program {
        id: "array_moved_mut_params_one_end_1337",
        note: "the end of the borrow says it already",
        says: &[("b>k@L7:arrow", Gets("k")), ("b@L8:dot", Ends("*b", Mutable))],
        denies: &[("a@L8:dot", Ends("*a", Either)), ("a@L9:dot", Ends("a", Either)), ("k@L9:dot", Ends("k", Either))],
        absent_marks: &["k@L9:arrow", "a>k@L8", "k>a@L8"],
        lines: &[Unusable("a", 7, 9), Unusable("b", 7, 8), Unusable("d", 11, 12), Usable("k", 7, 9), Usable("x", 21, 25)],
        ..PROGRAM
    },
    // [a, b] moves a, but only lends *b to k: b can be used again after k's
    // last use. A tuple moves both.
    Program {
        id: "array_of_mut_refs_1330",
        note: "drop(k) is std::mem::drop, so the remark has no place here; and vec! doesn't show what [..] shows",
        says: &[("b>k@L11:arrow", Gets("k")), ("k@L12-14:line", NoUse("k")), ("b@L42:dot", Ends("*b", Mutable)), ("a>k@L55:arrow", Gets("k"))],
        denies: &[("b@L11:dot", Moves("b", "")), ("b@L22:dot", Moves("b", "")), ("b@L41:dot", Moves("b", ""))],
        lines: &[Unusable("b", 11, 12), Usable("b", 12, 13), Unusable("a", 11, 14), Unusable("b", 22, 23), Usable("b", 23, 24), ReadOnly("a", 55, 56), Unusable("b", 62, 64), Told("k", 63)],
        // Right: only "Move from k to drop."
        ..PROGRAM
    },
    // An array of Strings owns them all: a new array drops the old one, a move
    // takes it along, and a move in one branch leaves the end to a flag.
    Program {
        id: "array_of_strings_drop",
        says: &[
            ("again@L16:dot", Drops("again")),
            ("gone@L20:dot", Moves("gone", "drop")),
            ("maybe@L29:dot", MayDrop("maybe")),
            ("names@L7:dot", Ends("names", Shared)),
        ],
        denies: &[("again@L16:dot", Borrows("again", Either)), ("gone@L29:dot", Drops("gone")), ("nums@L29:dot", Drops("nums"))],
        lines: &[Notch("again", 16), Notch("again", 29), Notch("names", 29), NoNotch("gone", 29), NoNotch("maybe", 29), Unusable("maybe", 25, 29), Unusable("first", 11, 29), NoNotch("nums", 29)],
        ..PROGRAM
    },
    // One arrow per part: n is copied out of msg and s moved out; o's two
    // Strings go to x and _y, so nothing is left in o.
    Program {
        id: "arrow_heads_1316",
        note: "nothing is assigned: 1 stands in the source",
        says: &[
            ("s>Box::new@L11:arrow", Moves("s", "Box::new")),
            ("s>Box::new@L11:arrow", Moves("s", "")),
            ("o@L29:dot", NoDrop("o")),
            ("a>w@L34:arrow", Sometimes(&Moves("a", "w"))),
            ("a>w@L34:arrow", Sometimes(&Moves("a", ""))),
            ("(temporary)@L40:dot", Drops("(temporary)")),
        ],
        denies: &[("s@L11:dot", Drops("s")), ("d@L25:dot", Drops("d"))],
        absent_marks: &["(temporary)@L42"],
        lines: &[Notch("s", 18), Notch("_y", 28), NoNotch("x", 28), NoNotch("o", 29), Unusable("o", 28, 29), Unusable("a", 35, 37), Notch("w", 37), Unusable("s", 11, 12)],
        // Right: "The first field of Pair(…) in msg is 1."
        ..PROGRAM
    },
    // y is only copied into *r, though r's arrow back to x passes over it; p
    // takes its fields along to q.
    Program {
        id: "arrow_hops_over_dots",
        note: "the write needs the borrow, so the borrow ends after it",
        says: &[("y>r@L19:arrow", Copies("y", "")), ("r>x@L19:arrow", Ends("x", Mutable))],
        denies: &[("y@L19:dot", Borrows("y", Either)), ("p@L24:dot", Drops("p"))],
        lines: &[Unusable("x", 18, 19), Usable("x", 19, 24), Unusable("p", 22, 24), Unusable("p.name", 22, 24), Notch("q", 24), Clear("y", 19), Clear("p.name", 22)],
        ..PROGRAM
    },
    // s moves to t; a is borrowed by b and by c, and both end at println!.
    Program {
        id: "arrow_tail_off_source_dot",
        says: &[
            ("s>t@L11:arrow", Moves("s", "t")),
            ("s>t@L11:arrow", Moves("s", "")),
            ("a>b@L13:arrow", Gets("b")),
            ("a>c@L13:arrow", Gets("c")),
            ("a@L13-14:line", Lent("a", Shared)),
        ],
        denies: &[("s@L15:dot", Drops("s")), ("a@L13:dot", Moves("a", "")), ("b@L13:dot", Drops("b"))],
        lines: &[Unusable("s", 11, 15), ReadOnly("a", 13, 14), Usable("a", 14, 15), Notch("t", 15), Notch("a", 15)],
        ..PROGRAM
    },
    // The loop's iterator keeps v borrowed until the loop ends: after the last
    // pass, or at the break. A for by value moves v, and the iterator is
    // dropped after the loop.
    Program {
        id: "arrow_tracks_1300",
        note: "no string `in` opt before; it is the content of its Some",
        says: &[
            ("v@L26:dot", Sometimes(&Ends("v", Shared))),
            ("t@L27:dot", Ends("t", Shared)),
            ("(temporary)@L52:dot", Drops("(temporary)")),
            ("third₂>v@L81:arrow", Ends("v", Shared)),
            ("third>third₂@L81:arrow", Anything),
        ],
        denies: &[("v@L53:dot", Drops("v"))],
        absent_marks: &["third>v@L81"],
        lines: &[ReadOnly("v", 24, 26), Unusable("v", 50, 53), Notch("s", 52), Notch("(temporary)", 52), Usable("third", 79, 84), Notch("v", 32), ReadOnly("r", 25, 26)],
        // Right: "String::from's result moves into opt's Some."
        ..PROGRAM
    },
    // The call inside assert! lends n and m through r1 and r2, until pred returns.
    Program {
        id: "assert_call_dot",
        says: &[("r1>n@L18:arrow", Ends("n", Shared))],
        denies: &[("n@L19:dot", Drops("n"))],
        lines: &[ReadOnly("n", 16, 18), Usable("n", 18, 19), ReadOnly("m", 17, 18), Unusable("r1", 18, 19)],
        ..PROGRAM
    },
    // r1 and r2 keep s borrowed through the last assertion that uses them; a
    // failed assertion drops s on its way out.
    Program {
        id: "assert_macro_args_817",
        note: "the source says debug_assert_eq!; and the same end is told twice",
        says: &[("s@L8-9:line", Lent("s", Shared)), ("r3>s@L14:arrow", Ends("s", Mutable))],
        denies: &[("s@L6:dot", Ends("s", Either))],
        lines: &[ReadOnly("s", 4, 6), ReadOnly("s", 10, 11), Usable("s", 11, 13), Unusable("s", 13, 14), ReadOnly("r2", 5, 11), Unusable("r1", 10, 15), Notch("s", 15)],
        ..PROGRAM
    },
    // r gets a copy of x, a reference into o: o stays borrowed up to r's last
    // use, and t too, for the None arm.
    Program {
        id: "assign_arm_ref_binding_1327",
        says: &[
            ("r@L8:dot", On("Some", &Gets("r"))),
            ("r@L8:dot", On("None", &Gets("r"))),
            ("o@L8:dot", On("None", &Ends("o", Shared))),
            ("t@L7:dot", Ends("t", Shared)),
        ],
        denies: &[("x@L8:dot", Drops("x")), ("o@L8:dot", On("Some", &Ends("o", Shared)))],
        lines: &[ReadOnly("o", 8, 9), ReadOnly("t", 6, 7), Usable("t", 7, 8), ReadOnly("t", 8, 9), Usable("o", 9, 10), Unusable("r", 7, 8)],
        ..PROGRAM
    },
    // What the block gives v is r's borrow of a: r goes out of scope at the
    // block's end, and a stays borrowed up to v's last use.
    Program {
        id: "assign_block_reborrow_1486",
        note: "r3 doesn't exist yet on L41",
        says: &[("v@L16:dot", Drops("v")), ("a@L17:dot", Ends("a", Mutable)), ("y>q@L45:arrow", On("Some", &Moves("y", "")))],
        denies: &[("r@L16:dot", Drops("r")), ("y@L49:dot", Drops("y")), ("a@L16:dot", Ends("a", Either)), ("y@L41:dot", Gets("y"))],
        lines: &[Unusable("a", 14, 17), Usable("a", 17, 23), Unusable("z", 11, 12), Usable("z", 12, 23), Unusable("d", 59, 62), Unusable("f", 69, 72), Notch("v", 16), Notch("v", 23), Unusable("y", 47, 48)],
        ..PROGRAM
    },
    // q may hold r2's reference to a, or one to b: both stay borrowed up to q's
    // last use. n's branches hold no reference.
    Program {
        id: "assign_branch_holder_1455",
        note: "q gets its value on L19, after the branches; and a copy isn't `prepared if the assignment is reached`",
        says: &[("a>r2@L15:arrow", Gets("r2")), ("b@L18:dot", Borrows("b", Shared)), ("v@L29:dot", Drops("v")), ("r@L26:dot", Anything)],
        denies: &[
            ("a@L17:dot", Ends("a", Either)),
            ("r2@L17:dot", Ends("r2", Either)),
            ("q@L14:dot", On("c is true", &Copies("r2", ""))),
            ("q@L14:dot", On("c is true", &Gets("q"))),
        ],
        lines: &[ReadOnly("a", 19, 20), ReadOnly("b", 19, 20), Usable("a", 20, 24), ReadOnly("a", 29, 30), Usable("b", 30, 41), Notch("v", 29), Usable("k", 35, 37), Unusable("r2", 16, 20)],
        ..PROGRAM
    },
    // In the branch that keeps best, its old loan goes on: so a stays borrowed
    // up to best's last use, and b and e with it.
    Program {
        id: "assign_branch_keeps_ref_1430",
        note: "best stays as it is in the else branch: nothing is copied for a reader to see, least of all before the len call",
        says: &[("e>best@L15:arrow", Sometimes(&Borrows("e", Shared))), ("t@L23:dot", Sometimes(&Borrows("t", Mutable)))],
        denies: &[("a@L14:dot", Ends("a", Either))],
        absent_marks: &["best>a@L14", "best>best@", "best>a@L13"],
        lines: &[ReadOnly("a", 12, 18), ReadOnly("b", 13, 18), ReadOnly("e", 15, 18), Usable("e", 11, 15), Usable("a", 18, 26), Unusable("s", 21, 24), Unusable("t", 23, 24)],
        ..PROGRAM
    },
    // w goes out of scope in its branch, but m holds what it lent: s and t are
    // given back at m's last use.
    Program {
        id: "assign_branch_mut_ref_arms_1393",
        says: &[
            ("s>w@L9:arrow", Sometimes(&Gets("w"))),
            ("t>m@L9:arrow", Borrows("t", Mutable)),
            ("m@L9:dot", Sometimes(&Gets("m"))),
            ("t@L8:dot", Ends("t", Mutable)),
        ],
        denies: &[("t@L9:dot", Ends("t", Either)), ("w@L9:dot", Drops("w"))],
        absent_marks: &["w@L10"],
        lines: &[Unusable("s", 9, 10), Unusable("t", 9, 10), Usable("s", 10, 11), Usable("t", 8, 9), Unusable("m", 8, 9)],
        ..PROGRAM
    },
    // The same where m, n are given the value by a let, by &mut *w2 and by a
    // match on take: the lenders are given back at the last use, never at the join.
    Program {
        id: "assign_branch_reborrow_arm_1431",
        note: "x's value is told twice, with two names for the same part",
        says: &[
            ("n@L16:dot", Sometimes(&Gets("n"))),
            ("s@L19:dot", Ends("s", Mutable)),
            ("o@L19:dot", Borrows("o", Mutable)),
            ("n@L19:dot", Gets("n")),
        ],
        denies: &[("t@L11:dot", Ends("t", Mutable)), ("u@L16:dot", Ends("u", Either))],
        absent_marks: &["w@L12", "w2@L17", "x@L20"],
        lines: &[Unusable("s", 11, 12), Unusable("t", 11, 12), Unusable("t", 16, 17), Unusable("u", 16, 17), Unusable("s", 18, 20), Unusable("u", 19, 20), Usable("o", 18, 21), Usable("s", 12, 18)],
        // Right: only the first sentence.
        ..PROGRAM
    },
    // Each r is lent to v, y, t.0 or w.o when its branch ends: a and b are given
    // back at the holder's last use, not at the join and not at r's end.
    Program {
        id: "assign_branch_reborrow_holder_1482",
        note: "L102's sentence is about t, not t.1; and L17 needn't say that r was declared on L17",
        says: &[
            ("v@L22:dot", Drops("v")),
            ("s1@L39:dot", Borrows("s1", Mutable)),
            ("t.1>k@L104:arrow", Copies("t.1", "")),
            ("w.o@L119:dot", Ends("w.o", Mutable)),
        ],
        denies: &[
            ("v@L22:dot", Ends("v", Either)),
            ("a@L22:dot", Ends("a", Either)),
            ("r2@L43:dot", Ends("s2", Either)),
            ("z@L106:dot", Borrows("z", Either)),
            ("t.1@L102:dot", Gets("t")),
            ("a>r@L17:arrow", On("c is true", &Gets("r"))),
        ],
        lines: &[
            Unusable("a", 22, 23), Unusable("b", 22, 23), Usable("a", 23, 30), Unusable("a", 62, 63), Unusable("b", 62, 63),
            Unusable("a", 102, 104), Unusable("b", 102, 104), Unusable("a", 146, 147), Usable("z", 95, 106), Unusable("y", 46, 48), Unusable("y", 85, 87),
            Notch("v", 22), Notch("w", 62),
        ],
        ..PROGRAM
    },
    // r gets what y or z refers to: a, b or c stay borrowed up to r's last use,
    // and y's end gives nothing back.
    Program {
        id: "assign_branch_ref_1335",
        says: &[("a>y@L9:arrow", Sometimes(&Gets("y"))), ("r@L9:dot", Sometimes(&Gets("r"))), ("x>z@L13:arrow", On("Some", &Copies("x", "")))],
        denies: &[("y@L9:dot", Ends("y", Either)), ("b@L9:dot", Ends("b", Either)), ("y@L9:dot", Drops("y"))],
        absent_marks: &["y@L10", "z@L14", "y>a@"],
        lines: &[ReadOnly("a", 9, 10), ReadOnly("b", 9, 10), Usable("a", 10, 15), ReadOnly("c", 12, 14), ReadOnly("b", 13, 14), Usable("b", 14, 15)],
        ..PROGRAM
    },
    // Each branch's reference goes into r in that branch, before y or x goes
    // out of scope; a, b and v are given back at r's last use.
    Program {
        id: "assign_branch_ref_arms_1393",
        says: &[
            ("a>y@L16:arrow", Sometimes(&Gets("y"))),
            ("v>r@L16:arrow", Sometimes(&Borrows("v", Shared))),
            ("b@L16:dot", Sometimes(&Ends("b", Shared))),
        ],
        denies: &[("y@L16:dot", Ends("y", Either)), ("v@L16:dot", Ends("v", Either))],
        absent_marks: &["y@L17", "x@L20"],
        lines: &[ReadOnly("a", 16, 17), ReadOnly("b", 16, 17), ReadOnly("v", 16, 17), Usable("v", 17, 21), ReadOnly("a", 18, 20), ReadOnly("b", 19, 20), Usable("b", 17, 19)],
        ..PROGRAM
    },
    // Each branch's borrow is told on its own lane; a and b are given back at
    // the last use of q, m and w.
    Program {
        id: "assign_branch_split_1463",
        says: &[
            ("a@L18:dot", Borrows("a", Shared)),
            ("b@L20:dot", Borrows("b", Shared)),
            ("a>r2@L28:arrow", Gets("r2")),
            ("b@L31:dot", Borrows("b", Shared)),
        ],
        denies: &[("r2@L30:dot", Ends("r2", Either)), ("r3@L40:dot", Ends("r3", Either)), ("m@L32:dot", Drops("m"))],
        absent_marks: &["w.o>a@L39", "r3>a@L39"],
        lines: &[ReadOnly("a", 21, 22), ReadOnly("b", 21, 22), Usable("a", 22, 26), ReadOnly("a", 32, 33), ReadOnly("b", 42, 43), Usable("b", 43, 44)],
        ..PROGRAM
    },
    // H and N have a Drop impl that reads the reference: a and b stay borrowed
    // until h, h2 or k is dropped. G, M and K have none: their last use ends it.
    Program {
        id: "assign_branch_struct_fields_1483",
        note: "the article is wrong",
        says: &[("h@L30:dot", Drops("h")), ("b@L30:dot", Ends("b", Shared)), ("b@L62:dot", Ends("b", Shared)), ("m@L118-120:line", NoUse("m"))],
        denies: &[("r@L30:dot", Ends("r", Either)), ("g@L69:dot", Drops("g")), ("g@L71:dot", Drops("g"))],
        absent_marks: &["r>H@", "h.0>b@L31"],
        lines: &[
            ReadOnly("a", 30, 37), ReadOnly("b", 30, 37), ReadOnly("a", 50, 52), ReadOnly("b", 50, 52), ReadOnly("a", 69, 70), Usable("a", 70, 71),
            ReadOnly("a", 97, 99), Unusable("a", 117, 118), Usable("a", 118, 120), ReadOnly("b", 137, 138), Usable("b", 138, 139),
            Notch("h", 30), Notch("h", 37), Notch("k", 97), NoNotch("g", 69), NoNotch("m", 117), NoNotch("q", 137),
        ],
        ..PROGRAM
    },
    // Only the branch that runs moves its String; the other's is still dropped
    // at the end, which a flag decides.
    Program {
        id: "assign_branch_value_1006",
        note: "f must have moved before the branches come together; and paths don't come `in`",
        says: &[
            ("v@L7:dot", Gets("v")),
            ("f@L9:dot", MayDrop("f")),
            ("p@L15:dot", Anything),
            ("x@L27:dot", Anything),
            ("a>x@L26:arrow", Moves("a", "x")),
            ("a>x@L26:arrow", Moves("a", "")),
        ],
        denies: &[("x@L28:dot", Drops("x")), ("f@L7:dot", MayBeGone("f"))],
        lines: &[Unusable("f", 7, 8), Unusable("g", 7, 8), Unusable("p", 17, 18), Unusable("q", 17, 18), Unusable("a", 30, 31), Unusable("b", 30, 31), NoNotch("f", 9), NoNotch("a", 32), Usable("v", 7, 8), Unusable("x", 27, 32)],
        // Right: "When c is true, f moved to v. After the if, you can't read f."
        ..PROGRAM
    },
    // v[0] refers to a or to b: both stay borrowed up to v's last use, and the
    // Vec that v held is dropped. y can only refer to s1.
    Program {
        id: "assign_branch_vec_holder_1477",
        note: "one move is told three times, the last time under a condition that never fails",
        says: &[
            ("a>r@L14:arrow", Gets("r")),
            ("b>r@L17:arrow", Gets("r")),
            ("v@L19:dot", Drops("v")),
            ("w@L34:dot", Drops("w")),
            ("r>s2@L52:arrow", Ends("s2", Mutable)),
        ],
        denies: &[("b@L19:dot", Ends("b", Either)), ("r@L16:dot", Ends("r", Either))],
        lines: &[ReadOnly("a", 19, 20), ReadOnly("b", 19, 20), ReadOnly("a", 34, 35), ReadOnly("b", 34, 35), Usable("b", 12, 13), Unusable("s1", 54, 55), Usable("s2", 52, 59), Notch("v", 19), Notch("w", 34)],
        // Right: "When c is true, r's value moves into Some. You can't use r after this."
        ..PROGRAM
    },
    // The right side never finishes, so nothing is assigned: the way out drops
    // the old value. process::exit drops nothing.
    Program {
        id: "assign_diverging_rhs_1142",
        note: "`diverges` is a compiler's word, and println! has nothing to do with the other branch",
        says: &[("a@L14:dot", Drops("a")), ("d@L32:dot", Ends("d", Shared)), ("p@L46:dot", Drops("p")), ("u@L55:dot", Drops("u"))],
        denies: &[("d@L31:dot", Drops("d"))],
        absent_marks: &["d@L30:dot"],
        lines: &[Notch("a", 14), Notch("a", 17), Notch("b", 22), NoNotch("e", 38), Notch("e", 41), Notch("p", 46), Notch("u", 55), Usable("d", 28, 33), Usable("u", 53, 54)],
        // Right: "When c is false, println! borrows b immutably for formatting."
        ..PROGRAM
    },
    // last_mut borrows v for the whole statement, and the write goes through
    // the reference it returns: v is dropped at the end as before.
    Program {
        id: "assign_field_of_method_result",
        note: "the write itself isn't told, only the borrow it goes through",
        says: &[("v@L10:call", Borrows("v", Mutable)), ("v@L12:dot", Drops("v"))],
        denies: &[("v@L10:dot", Moves("v", ""))],
        lines: &[Usable("v", 9, 12), Notch("v", 12), NoNotch("v", 10)],
        // Right: "This assignment writes a new value to field n of the element that last_mut found. ..."
        ..PROGRAM
    },
    // What is written to self.name, r.name or v[0] is moved there: a, b and c are
    // not dropped, but the old String of each place is.
    Program {
        id: "assign_unmodelled_place",
        says: &[
            ("a>self.name@L13:arrow", Moves("a", "self.name")),
            ("a>self.name@L13:arrow", Moves("a", "")),
            ("b>r.name@L24:arrow", Moves("b", "r.name")),
            ("b>r.name@L24:arrow", Moves("b", "")),
            ("self.visits@L14:dot", Gets("self.visits")),
        ],
        denies: &[("a@L15:dot", Drops("a")), ("b@L30:dot", Drops("b")), ("c@L30:dot", Drops("c"))],
        lines: &[Unusable("a", 13, 15), Unusable("b", 24, 30), Unusable("c", 28, 30), Notch("self.name", 13), Notch("r.name", 24), Notch("v", 30), NoNotch("c", 30), Unusable("u.name", 23, 24)],
        ..PROGRAM
    },
    // s is mut, so it can be given a new value after the move: the page says
    // that until then it can't be used.
    Program {
        id: "assigned_again_mut_join_841",
        says: &[
            ("s@L9:dot", NoUse("s")),
            ("s>takes_ownership@L9:arrow", Moves("s", "")),
            ("s@L11:dot", MayDrop("s")),
            ("s@L10-11:line", MayBeGone("s")),
        ],
        denies: &[("s@L9:dot", Drops("s"))],
        lines: &[Unusable("s", 10, 11), Usable("s", 4, 6), NoNotch("s", 11), Notch("some_string", 15), OtherLane("s", 7, 9)],
        ..PROGRAM
    },
    // s isn't mut, so nothing may promise it a new value after the move.
    Program {
        id: "assigned_again_nonmut_join_841",
        says: &[("s@L9:dot", NoUse("s")), ("s>takes_ownership@L9:arrow", Moves("s", "")), ("s@L11:dot", MayDrop("s"))],
        denies: &[("s@L9:dot", Drops("s"))],
        lines: &[Unusable("s", 10, 11), OtherLane("s", 7, 9), NoNotch("s", 11), Notch("some_string", 15)],
        ..PROGRAM
    },
    // p isn't mut and stays moved; m is, and could be given a new value.
    Program {
        id: "assigned_again_value_841",
        says: &[
            ("p>q@L9:arrow", Moves("p", "q")),
            ("p>q@L9:arrow", Moves("p", "")),
            ("p@L9:dot", NoUse("p")),
            ("m>n@L11:arrow", Moves("m", "n")),
            ("m>n@L11:arrow", Moves("m", "")),
            ("m@L11:dot", NoUse("m")),
        ],
        denies: &[("p@L13:dot", Drops("p")), ("q@L13:dot", Drops("q")), ("n@L13:dot", Drops("n"))],
        lines: &[Unusable("p", 9, 13), Unusable("m", 11, 13), Usable("q", 9, 13), Usable("n", 11, 13), NoNotch("q", 13)],
        ..PROGRAM
    },
    // The same after a branch: a plain value has nothing to drop, moved or not.
    Program {
        id: "assigned_again_value_join_841",
        says: &[
            ("p@L17:dot", NoUse("p")),
            ("p@L17:dot", Moves("p", "eat")),
            ("m@L18:dot", NoUse("m")),
            ("p@L19-20:line", MayBeGone("p")),
            ("p.a>caller@L7:arrow", Copies("p.a", "")),
        ],
        denies: &[("p@L20:dot", Drops("p")), ("m@L20:dot", Drops("m")), ("p@L8:dot", Drops("p"))],
        lines: &[Unusable("p", 19, 20), Unusable("m", 19, 20), Unusable("p.a", 19, 20), Usable("m", 16, 18), NoNotch("p", 20), NoNotch("m", 20)],
        ..PROGRAM
    },
    // Each assignment drops exactly what is still there: a's first new value on
    // L14, the rest of pair on L57, and nothing where all had moved out.
    Program {
        id: "edition2024/assignment_review_p4",
        note: "the arm is `0 | 1`, so `match arm 1` reads as the pattern 1",
        says: &[
            ("a@L14:dot", Gets("a")),
            ("d@L14:dot", Drops("d")),
            ("x@L26:dot", MayDrop("x")),
            ("boxed_array>first@L46:arrow", Anything),
            ("pair.right@L57:dot", Drops("pair.right")),
            ("ticket>drop@L71:arrow", Moves("ticket", "drop")),
            ("ticket>drop@L71:arrow", Moves("ticket", "")),
        ],
        denies: &[("b@L14:dot", Drops("b")), ("original@L68:dot", Drops("original")), ("c@L16:dot", Drops("c")), ("next@L59:dot", Drops("next"))],
        owed: &[("a@L14:dot", Drops("a"))],
        lines: &[Notch("a", 14), NoNotch("b", 14), NoNotch("exhausted", 63), NoNotch("original", 75), Notch("pair.right", 57), Notch("guarded", 82), Unusable("pair.left", 56, 57), Unusable("left", 33, 35), Unusable("next", 57, 59)],
        ..PROGRAM
    },
    // A tail call's result goes to the caller, also as a part of a tuple, a
    // struct or an array; log and drop give back nothing.
    Program {
        id: "bare_call_return_792",
        says: &[
            ("make>caller@L17:arrow", Anything),
            ("make>caller@L22:arrow", Anything),
            ("String::from>caller@L24:arrow", Anything),
            ("num>caller@L40:arrow", Anything),
        ],
        denies: &[("_f@L50:dot", Drops("_f")), ("s@L55:dot", Drops("s"))],
        absent_marks: &["log>caller", "drop>caller"],
        lines: &[Notch("_a", 50), Notch("_c", 50), Notch("_d", 50), NoNotch("_f", 50), Usable("_e", 48, 50)],
        ..PROGRAM
    },
    // Reading through c needs a, b and c; x is given back when println! returns.
    Program {
        id: "basic_alias",
        says: &[("a>b@L4:arrow", Gets("b")), ("b>c@L5:arrow", Gets("c")), ("x@L6:dot", Ends("x", Shared))],
        denies: &[("a@L7:dot", Drops("a")), ("x@L7:dot", Drops("x"))],
        lines: &[ReadOnly("x", 3, 6), ReadOnly("a", 4, 6), ReadOnly("b", 5, 6), Usable("x", 6, 7), NoNotch("x", 7)],
        ..PROGRAM
    },
    // c is a copy of x's reference: y stays borrowed up to c's last use, not x's.
    Program {
        id: "basic_deref2",
        says: &[("x>c@L4:arrow", Copies("x", "")), ("c>z@L5:arrow", Copies("*c", "")), ("y@L5:dot", Ends("y", Shared))],
        denies: &[("y@L6:dot", Drops("y"))],
        absent_marks: &["y@L4:dot"],
        lines: &[ReadOnly("y", 3, 5), Usable("y", 5, 6), Usable("z", 5, 6)],
        ..PROGRAM
    },
    // Three copies of one reference to x, all used last on L6.
    Program {
        id: "basic_deref3",
        says: &[("y>z@L4:arrow", Copies("y", "")), ("z>a@L5:arrow", Copies("z", "")), ("y>x@L6:arrow", Ends("x", Shared))],
        denies: &[("x@L7:dot", Drops("x"))],
        lines: &[ReadOnly("x", 3, 6), Usable("x", 6, 7), Usable("y", 3, 6), Usable("z", 4, 6), Usable("a", 5, 6)],
        ..PROGRAM
    },
    // A mutable reference moves: y is over on L4, and z keeps x borrowed.
    Program {
        id: "basic_deref4",
        says: &[("x@L3-4:line", Lent("x", Mutable)), ("x@L4-5:line", Lent("x", Mutable)), ("z@L5:call", Borrows("*z", Shared))],
        absent_marks: &["x@L4:dot"],
        lines: &[Unusable("x", 3, 5), Usable("x", 5, 6), Unusable("y", 4, 6), Usable("z", 4, 5)],
        ..PROGRAM
    },
    // y and z are used last on L5, so x may be changed on L6.
    Program {
        id: "basic_deref5",
        note: "x held 7 since L2; the page doesn't say that L6 changes it",
        says: &[("y>x@L5:arrow", Ends("x", Shared)), ("z>x@L5:arrow", Ends("x", Shared)), ("x@L4-5:line", Lent("x", Shared))],
        denies: &[("x@L6:dot", Borrows("x", Either))],
        lines: &[ReadOnly("x", 3, 5), Usable("x", 5, 8), Usable("c", 5, 8)],
        // Right: "x += 6 adds 6 to x."
        ..PROGRAM
    },
    // z's borrow ends on L5, y's only on L7.
    Program {
        id: "basic_deref6",
        says: &[("z>x@L5:arrow", Ends("x", Shared)), ("y>x@L7:arrow", Ends("x", Shared))],
        absent_marks: &["y>x@L5"],
        lines: &[ReadOnly("x", 3, 7), Usable("x", 7, 8), Usable("y", 3, 7), Usable("z", 4, 5)],
        ..PROGRAM
    },
    // i is a new i32 on each pass, and println! only borrows it.
    Program {
        id: "basic_for",
        says: &[("i@L2:dot", Gets("i")), ("i@L3:call", Borrows("i", Shared)), ("i@L4:dot", Scope("i"))],
        denies: &[("i@L4:dot", Drops("i"))],
        absent_marks: &["i@L5"],
        lines: &[Usable("i", 2, 4), NoNotch("i", 4)],
        ..PROGRAM
    },
    // The loop only borrows animals, up to its last pass.
    Program {
        id: "basic_for2",
        says: &[("animals>animal@L4:arrow", Gets("animal")), ("animals@L6:dot", Ends("animals", Shared)), ("animals@L7:dot", Drops("animals"))],
        denies: &[("animals@L6:dot", Drops("animals")), ("animal@L6:dot", Drops("animal"))],
        lines: &[ReadOnly("animals", 4, 6), Usable("animals", 6, 7), Notch("animals", 7), NoNotch("animal", 6)],
        ..PROGRAM
    },
    // The same with iter().enumerate(): index is a copied usize, animal a
    // reference, and animals is borrowed to the end of the loop.
    Program {
        id: "basic_for3",
        note: "animals is a Vec: `*animals` isn't in the program and nothing is reborrowed; and the arrow must say what animal gets",
        says: &[("animals@L4:dot", Borrows("animals", Shared)), ("index@L4:dot", Gets("index")), ("animals@L6:dot", Ends("animals", Shared))],
        denies: &[("index@L6:dot", Drops("index")), ("animals@L6:dot", Drops("animals")), ("animals>animal@L4:arrow", Borrows("animals", Shared))],
        absent_marks: &["animals>index"],
        lines: &[ReadOnly("animals", 4, 6), Usable("animals", 6, 7), Notch("animals", 7), NoNotch("index", 6)],
        ..PROGRAM
    },
];
