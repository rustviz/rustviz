//! Two tests of `corpus.rs` and two entries of its table that stopped passing when the lanes of let
//! chains and match guards changed (17:08 UTC, 2026-12-22). They
//! pin V1's sentences and go with it; what they were about stands here.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // s4fix1, class 1: the chain's `a` exists only where y matched Some(a),
    // so it goes out of scope only there. Its String has moved to z (w): no
    // drop on any path. z was moved before the condition, so after a failed one
    // it holds the new String or nothing: it can't be used until it is
    // assigned again.
    Program {
        id: "edition2024/chain_assigns_moved_603",
        must_contain: &[
            ("a@L7:dot", "When matching Some and (z.len() > 5) is false, a goes out of scope."),
            ("a@L7:dot", "When matching Some and z.len() > 5, a goes out of scope."),
            ("a@L18:dot", "When matching Some and (w.len() > 5) is false, a goes out of scope."),
            ("a@L18:dot", "When matching Some and w.len() > 5, a goes out of scope."),
        ],
        must_not_contain: &[
            ("a@L7:dot", "resource is dropped"), ("a@L18:dot", "resource is dropped"), ("a@L7:dot", "None"),
            ("z@L7-9:line", "z owns"), ("w@L18-19:line", "w owns"), ("w@L19:dot", "previous"),
        ],
        lines: &[
            NoNotch("a", 7), NoNotch("a", 18), Unusable("z", 4, 5), Dashed("z", 7, 10), NoNotch("z", 10),
            Unusable("w", 15, 16), Dashed("w", 18, 19), Usable("w", 19, 21), Notch("w", 21),
        ],
        ..PROGRAM
    },
    // s4fix1, class 1: here `a₂` still owns the String it took from p, on
    // the path where n > 0 is false too.
    Program {
        id: "edition2024/if_let_chain_shadowing_binding",
        must_contain: &[
            ("a₂@L11:dot", "When matching Some and n > 0, a₂ goes out of scope. Its resource is dropped."),
            ("a₂@L11:dot", "When matching Some and (n > 0) is false, a₂ goes out of scope. Its resource is dropped."),
            ("a@L15:dot", "a goes out of scope. Its resource is dropped."),
        ],
        must_not_contain: &[("a₂@L11:dot", "None")],
        lines: &[Notch("a₂", 11), Notch("a", 15)],
        ..PROGRAM
    },
    // txfix2, class 1: two bindings called `a`, one after the other. Each
    // ends where it was bound; the chain's never exists when p is None.
    Program {
        id: "edition2024/if_let_chain_reused_name",
        must_contain: &[
            ("a@L11:dot", "In the Some arm, a goes out of scope. Its resource is dropped."),
            ("a@L14:dot", "When matching Some and n > 0, a goes out of scope. Its resource is dropped."),
            ("a@L14:dot", "When matching Some and (n > 0) is false, a goes out of scope. Its resource is dropped."),
        ],
        must_not_contain: &[("a@L14:dot", "None")],
        lines: &[Notch("a", 11), Notch("a", 14)],
        ..PROGRAM
    },
    // #1291: the same with the condition over several lines (moved_binding):
    // x owns a String on both paths where o matched, whatever c is. Each part
    // of a condition runs only after the one before it; when it fails, the
    // borrows of c and d are over in the else branch.
    Program {
        id: "edition2024/chain_multiline_split_1291",
        note: "where x is an i32 (L21, L33, L46, L60, L90) its end names no path, though x exists only where o matched",
        must_contain: &[
            ("x@L70:dot", "When matching Some and c is true, x goes out of scope. Its resource is dropped."),
            ("x@L70:dot", "When matching Some and c is false, x goes out of scope. Its resource is dropped."),
            ("x@L78:dot", "In the Some arm, x goes out of scope. Its resource is dropped."),
        ],
        must_not_contain: &[
            ("x@L70:dot", "None"), ("x@L21:dot", "resource is dropped"), ("d@L42-44:line", "can't use d"),
            ("c@L23-24:line", "borrowed"), ("v@L90-91:line", "borrowed"),
        ],
        lines: &[
            Notch("x", 70), Notch("x", 78), NoNotch("x", 21), Unusable("c", 16, 17), Usable("c", 23, 25),
            Usable("c", 33, 35), Unusable("d", 40, 41), Usable("c", 48, 50), Usable("d", 48, 50), Usable("c", 62, 64),
            Dashed("o", 72, 73), Dashed("o", 80, 81), Usable("v", 90, 91), Usable("c", 102, 104),
        ],
        ..PROGRAM
    },
    // #1167: a guard's temporary is dropped once the guard has run, whether
    // it was true or false, before the arm's body.
    Program {
        id: "match_guard_temporary_1167",
        note: "value's guard (L26) says \"On this path\" twice, without naming the path",
        must_contain: &[
            ("(temporary)@L8:dot", "When matching Some and the comparison is false, Rust drops this temporary here."),
            ("(temporary)@L8:dot", "When matching Some and the comparison is true, Rust drops this temporary here."),
            ("(temporary)@L16:dot", "When matching Some and (x.to_string().len() > 1) is false, Rust drops this temporary here."),
            ("(temporary)@L16:dot", "When matching Some and x.to_string().len() > 1, Rust drops this temporary here."),
            ("(temporary)@L26:dot", "Rust drops this temporary here."),
        ],
        ..PROGRAM
    },
];
