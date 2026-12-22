//! Programs 241 to 320 of the old tests' list.
//!
//! Each entry's comment says what is true, and what the old tests of
//! `corpus.rs` were about.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // x is an i32 that each arm and the line after the if change in place: it
    // stays usable and changeable throughout, and nothing is moved.
    Program {
        id: "basic_if",
        must_not_contain: &[("x@L5:dot", "moved"), ("x@L9:dot", "moved")],
        lines: &[Solid("x", 2, 13)],
        ..PROGRAM
    },
    // Every nested arm changes x in place; no path moves it.
    Program {
        id: "basic_if10",
        must_not_contain: &[("x@L6:dot", "moved"), ("x@L15:dot", "moved")],
        lines: &[Solid("x", 2, 16)],
        ..PROGRAM
    },
    // An i32 is copied: y, z, c and b get copies, and x, y and c stay usable after
    // them.
    Program {
        id: "basic_if11",
        must_contain: &[("y@L5:dot", "cop")],
        must_not_contain: &[("x@L5:dot", "moved"), ("x@L5:dot", "Move from"), ("c@L10:dot", "moved")],
        lines: &[Usable("x", 2, 14), Usable("y", 5, 13), Usable("z", 7, 12), Usable("c", 8, 12), Arrow("x", "y", 5), Arrow("c", "b", 10)],
        ..PROGRAM
    },
    // Where the outer if runs, c points away from x at L8, so x can be changed on
    // L9. Where it doesn't, c still points to x until the println!. After the if,
    // c may point to x or to s, not to y or z.
    Program {
        id: "basic_if12",
        must_contain: &[("x@L6-7:line", "borrowed")],
        lines: &[
            ReadOnly("x", 6, 7), Solid("x", 7, 17), ReadOnly("x", 17, 19), ReadOnly("s", 17, 19), Solid("y", 17, 20), Solid("z", 17, 20),
            Solid("s", 19, 20), Leads("c", 15, 19),
        ],
        ..PROGRAM
    },
    // println! only reads x, in the if and after it.
    Program {
        id: "basic_if2",
        must_not_contain: &[("x@L4:dot", "moved"), ("x@L4:dot", " mutably")],
        lines: &[Usable("x", 2, 8)],
        ..PROGRAM
    },
    // x is moved into take_ownership only where the if arm runs; the else arm
    // still owns it and changes it. After the if it may be gone, so it can't be
    // used, and it is dropped at the end only if it is still there.
    Program {
        id: "basic_if3",
        must_contain: &[("x@L6:dot", "move"), ("x@L14:dot", "it still")],
        must_not_contain: &[("x@L10:dot", "take_ownership")],
        lines: &[Solid("x", 8, 11), Unusable("x", 6, 7), Dashed("x", 11, 14), Arrow("x", "take_ownership", 6)],
        ..PROGRAM
    },
    // y gets a copy of x, so x stays usable in both arms and after them.
    Program {
        id: "basic_if4",
        must_contain: &[("y@L6:dot", "cop")],
        must_not_contain: &[("x@L6:dot", "moved"), ("x@L6:dot", "Move from")],
        lines: &[Usable("x", 2, 14), Arrow("x", "y", 6)],
        ..PROGRAM
    },
    // Each path changes x in place.
    Program {
        id: "basic_if5",
        must_not_contain: &[("x@L19:dot", "moved")],
        lines: &[Solid("x", 2, 22)],
        ..PROGRAM
    },
    // Each println! only reads a; a stays usable.
    Program {
        id: "basic_if6",
        must_not_contain: &[("a@L5:dot", "moved"), ("a@L9:dot", "moved")],
        lines: &[Usable("a", 2, 13)],
        ..PROGRAM
    },
    // x points to c until the if arm makes it point to y. From there c is free on
    // that path, so `c += 7` compiles. After the if, x may point to c or to y:
    // both stay borrowed until the println!.
    Program {
        id: "basic_if7",
        must_contain: &[("c@L4-5:line", "borrowed")],
        must_not_contain: &[("c@L8:dot", "moved")],
        lines: &[
            ReadOnly("c", 4, 5), Solid("c", 5, 9), ReadOnly("c", 9, 13), ReadOnly("y", 7, 13), Solid("c", 13, 14), Solid("y", 13, 14),
            Leads("x", 7, 13),
        ],
        ..PROGRAM
    },
    // x and y are i32s: each arm copies one into the other, and both stay usable.
    Program {
        id: "basic_if8",
        must_not_contain: &[("y@L6:dot", "moved"), ("x@L9:dot", "moved")],
        lines: &[Usable("x", 2, 12), Usable("y", 3, 12), Arrow("y", "x", 6), Arrow("x", "y", 9)],
        ..PROGRAM
    },
    // The same with nested ifs: every arm copies.
    Program {
        id: "basic_if9",
        must_not_contain: &[("y@L7:dot", "moved"), ("x@L18:dot", "moved")],
        lines: &[Usable("x", 2, 22), Usable("y", 3, 22), Arrow("y", "x", 7), Arrow("x", "y", 10), Arrow("y", "x", 15), Arrow("x", "y", 18)],
        ..PROGRAM
    },
    // z is a copy of the u32 in x. `Fruit::Apple(z)` builds a new Fruit from it,
    // so y isn't a copy of z. Nothing in a Fruit needs a drop.
    Program {
        id: "basic_match",
        must_not_contain: &[("y@L11:dot", "y now holds a copy of z"), ("y@L17:dot", "resource"), ("x@L10:dot", "moved")],
        lines: &[Usable("z", 10, 12), Solid("y", 8, 17), Usable("x", 7, 17), NoNotch("x", 17), NoNotch("y", 17)],
        ..PROGRAM
    },
    // y is moved into the tuple the match looks at, before any arm is chosen. x is
    // only borrowed for the match, and usable after it.
    Program {
        id: "basic_match2",
        must_contain: &[("y@L16:dot", "move")],
        must_not_contain: &[("y@L16:dot", "into c")],
        lines: &[Unusable("y", 16, 27), NoLooseDot("y", 16), Unusable("x", 17, 19), Solid("x", 24, 27), Unusable("h", 10, 11)],
        ..PROGRAM
    },
    // As basic_match, with an arm per variant: each writes a new Fruit to y.
    Program {
        id: "basic_match3",
        must_not_contain: &[("y@L15:dot", "y now holds a copy of z"), ("y@L33:dot", "resource")],
        lines: &[Usable("z", 14, 16), Solid("y", 12, 33), Usable("x", 11, 33), NoNotch("y", 33)],
        ..PROGRAM
    },
    // z and c are copies of the u32 in x, so x can be read and overwritten in the
    // arms.
    Program {
        id: "basic_match4",
        must_not_contain: &[("x@L14:dot", "x now holds a copy of z"), ("x@L13:dot", "moved")],
        lines: &[Solid("x", 11, 31), Usable("z", 13, 23), Usable("c", 16, 18)],
        ..PROGRAM
    },
    // y is a mutable reference to x, not an owner of the 7; x can't be used until
    // y's last use.
    Program {
        id: "basic_mutref",
        must_contain: &[("x@L3-5:line", "borrowed")],
        must_not_contain: &[("y@L3:dot", "owns"), ("y@L6:dot", "is dropped")],
        lines: &[Unusable("x", 3, 5), Usable("x", 5, 6), Usable("y", 3, 5)],
        ..PROGRAM
    },
    // `let z = y` moves the mutable reference: y is gone, and x stays borrowed
    // until z's last use.
    Program {
        id: "basic_mutref2",
        must_contain: &[("x@L3-5:line", "borrowed"), ("x@L5-6:line", "borrowed"), ("y@L5:dot", "move")],
        must_not_contain: &[("z@L5:dot", "owns")],
        lines: &[Unusable("x", 3, 6), Usable("x", 6, 7), Unusable("y", 5, 7), Arrow("y", "z", 5)],
        ..PROGRAM
    },
    // `let z = y` moves the mutable reference: x stays borrowed until z's last
    // use, not y's.
    Program {
        id: "basic_mutref3",
        must_contain: &[("y@L5:dot", "move")],
        must_not_contain: &[("x@L5:dot", "ends")],
        lines: &[Unusable("x", 3, 6), Usable("x", 6, 7), Unusable("y", 5, 7), Arrow("y", "z", 5)],
        ..PROGRAM
    },
    // y is a shared reference to x: x can be read while y is used, and y owns
    // nothing.
    Program {
        id: "basic_ref",
        must_contain: &[("x@L3-4:line", "borrowed")],
        must_not_contain: &[("y@L3:dot", "owns"), ("y@L5:dot", "is dropped")],
        lines: &[ReadOnly("x", 3, 4), ReadOnly("y", 3, 4), Usable("x", 4, 5), NoNotch("y", 5)],
        ..PROGRAM
    },
];
