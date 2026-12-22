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
    // Two shared references to x at once; both end with the println!.
    Program {
        id: "basic_ref2",
        must_contain: &[("x@L3-4:line", "borrowed")],
        must_not_contain: &[("x@L4:dot", "ends")],
        lines: &[ReadOnly("x", 3, 5), ReadOnly("y", 3, 5), ReadOnly("z", 4, 5), Usable("x", 5, 6)],
        ..PROGRAM
    },
    // `let z = y` copies the shared reference: y stays usable, and x is borrowed
    // until the last use of either.
    Program {
        id: "basic_ref3",
        must_contain: &[("x@L3-5:line", "borrowed"), ("z@L4:dot", "cop")],
        must_not_contain: &[("y@L4:dot", "moved")],
        lines: &[ReadOnly("x", 3, 5), Usable("y", 3, 5), ReadOnly("z", 4, 5), Usable("x", 5, 6), Arrow("y", "z", 4)],
        ..PROGRAM
    },
    // s is a borrowed &str: the function drops nothing at its end.
    Program {
        id: "basic_ref4",
        must_not_contain: &[("s@L7:dot", "is dropped"), ("s@L6:dot", "moved")],
        lines: &[ReadOnly("s", 5, 6), NoNotch("s", 7)],
        ..PROGRAM
    },
    // z is never used, so its borrow of y ends on its own line, and with it the
    // borrow of x. c takes no part.
    Program {
        id: "basic_ref5",
        must_contain: &[("x@L4-5:line", "borrowed")],
        must_not_contain: &[("y@L6:dot", "is dropped")],
        lines: &[ReadOnly("x", 4, 5), Usable("x", 5, 6), Solid("c", 3, 6), NoNotch("y", 6)],
        ..PROGRAM
    },
    // c borrows all of z, so z can only be read while c is used. Apple holds only
    // numbers: nothing is dropped.
    Program {
        id: "basic_struct",
        must_contain: &[("z@L9-10:line", "borrowed")],
        must_not_contain: &[("c@L11:dot", "is dropped")],
        lines: &[ReadOnly("z", 9, 10), Usable("z", 10, 11), Usable("c.x", 9, 10), NoNotch("z", 11), NoNotch("c", 11)],
        ..PROGRAM
    },
    // c is never read, so neither `c = &x` nor `c = &y` keeps anything borrowed: x
    // can be changed in the loop.
    Program {
        id: "basic_while",
        must_not_contain: &[("x@L7:dot", "moved"), ("x@L9:dot", "moved")],
        lines: &[Solid("x", 3, 12), Usable("y", 4, 12)],
        ..PROGRAM
    },
    // An operator on i32s reads its operands: x, y, a.x and a.y stay usable. z is
    // a sum, not a copy of x.
    Program {
        id: "binop_operand_copies",
        must_contain: &[("d@L9:dot", "cop")],
        must_not_contain: &[("z@L6:dot", "copy of x"), ("x@L6:dot", "moved"), ("bigger@L11:dot", "copy of")],
        lines: &[Usable("x", 4, 13), Usable("y", 5, 13), Usable("a", 7, 13), Usable("a.x", 7, 13), Arrow("a.x", "d", 9)],
        ..PROGRAM
    },
    // get, len and clone only read; set, borrow_mut and lock can change what is
    // inside. A value moved into a closure is gone for the function. t.items stays
    // after t.label was moved out.
    Program {
        id: "bkfix3_review",
        note: "the hover box is HTML: two plain spaces are shown as one, so the literal reads \"a b\"",
        must_contain: &[("list@L51:dot", "move"), ("names@L53:dot", "move"), ("e@L42:dot", "dropped"), ("s@L43:dot", "dropped")],
        must_not_contain: &[
            ("c@L21:dot", "changes"), ("s.items@L71:dot", "Its resource is dropped"), ("cells@L24:dot", "changes"),
            ("shared@L29:dot", "changes"),
        ],
        lines: &[
            Usable("c", 20, 34), Usable("shared", 28, 34), Unusable("list", 51, 57), Unusable("names", 53, 57), Unusable("kept", 55, 57),
            Usable("t.items", 68, 71), Unusable("t.label", 69, 71), Unusable("text", 89, 92), Unusable("slot", 91, 92), Notch("e", 42),
            Notch("s", 43),
        ],
        // Right: the same words with a no-break space for each space of the literal.
        known_wrong: &[("s@L11:dot", "s == \"a  b\"")],
        ..PROGRAM
    },
    // Every way out of the block or loop moves the String, by `break` or on the
    // way to the end. So it is surely gone after the block, and nothing is dropped
    // at the function's end.
    Program {
        id: "block_break_and_tail_move_1504",
        must_not_contain: &[("s@L13:dot", "may have"), ("s2@L22:dot", "it still"), ("s3@L30:dot", "it still"), ("s4@L40:dot", "it still")],
        lines: &[
            Unusable("s", 11, 13), Unusable("s2", 19, 22), Unusable("s3", 28, 30), Unusable("s4", 37, 40), NoNotch("s", 13),
            NoNotch("s2", 22), NoNotch("s3", 30), NoNotch("s4", 40), Usable("t", 12, 13), Dashed("t4", 35, 39), Usable("t4", 39, 40),
        ],
        ..PROGRAM
    },
    // `break 'blk k` moves the block's local out. The other way to the block's end
    // drops it there. The local is gone after the block either way, so nobody has
    // to ask at run time whether it is still there.
    Program {
        id: "block_break_local_1288",
        must_contain: &[("k@L15:dot", "move"), ("v@L50:dot", "move"), ("x@L67:dot", "move")],
        must_not_contain: &[("k@L17:dot", "it still"), ("g.name@L25:dot", "it still"), ("t.0@L33:dot", "it still"), ("a@L44:dot", "it still")],
        lines: &[
            Arrow("g.name", "r", 23), Dashed("r", 15, 17), Usable("r", 17, 18), Unusable("k", 17, 19), Unusable("g", 25, 27),
            Unusable("v", 52, 53), Unusable("m", 58, 62), Unusable("x", 69, 71),
        ],
        ..PROGRAM
    },
    // The `break` skips the move, so after the block the value may still be there
    // or not: it can't be used, and it is dropped at the end only if it is still
    // there. In `both` every way moves b, so it is surely gone.
    Program {
        id: "block_break_skips_move_1286",
        must_contain: &[("s@L20:dot", "it still"), ("w@L83:dot", "it still"), ("p.name@L68:dot", "it still")],
        must_not_contain: &[("b@L114:dot", "it still")],
        lines: &[
            Dashed("s", 18, 20), Dashed("u", 29, 30), Dashed("a", 41, 43), Dashed("e", 54, 56), Dashed("p.name", 66, 68),
            Usable("p.bio", 59, 68), Dashed("w", 79, 83), Dashed("n", 99, 101), Unusable("b", 110, 114), NoNotch("b", 114),
        ],
        ..PROGRAM
    },
    // The block's last expression copies t to k, then t goes out of scope. An i32
    // isn't moved.
    Program {
        id: "block_tail_copy_order",
        must_contain: &[("k@L3:dot", "cop")],
        must_not_contain: &[("t@L3:dot", "moved"), ("t@L3:dot", "dropped")],
        lines: &[
            Usable("m", 2, 6), Usable("k", 3, 6), Usable("k2", 4, 6), Usable("q", 4, 6), Arrow("t", "k", 3), Arrow("u", "k2", 4),
            Arrow("m", "q", 4),
        ],
        ..PROGRAM
    },
    // The block moves z out as its value. outer has that value only once the block
    // is finished.
    Program {
        id: "blocks_basic",
        must_contain: &[("z@L8:dot", "move")],
        must_not_contain: &[("z@L9:dot", "is dropped."), ("inner@L9:dot", "is dropped")],
        lines: &[Dashed("outer", 8, 9), Usable("outer", 9, 11), Unusable("z", 8, 11), NoNotch("z", 9), Arrow("z", "outer", 8)],
        ..PROGRAM
    },
    // `&compute()` borrows the value the call returned, not compute. `&mut
    // v.iter()` borrows the iterator, and the iterator keeps v borrowed until its
    // last use.
    Program {
        id: "borrow_call_result_no_drop_1155",
        must_contain: &[("v@L17-18:line", "borrowed")],
        must_not_contain: &[
            ("r@L7:dot", "reference to compute."), ("r@L19:dot", "is dropped"), ("v@L18:dot", "by iter"),
            ("h.r@L13:dot", "reference to compute."),
        ],
        lines: &[ReadOnly("r", 7, 15), Usable("m", 8, 15), Usable("t.0", 14, 15), ReadOnly("v", 17, 18), Usable("v", 18, 19)],
        ..PROGRAM
    },
    // A reference to an element borrows the whole vector or array. `let s: &str =
    // tags[1]` copies the reference stored there, so tags isn't borrowed after it.
    Program {
        id: "borrow_elem_vec_of_refs_894",
        must_contain: &[("words@L5-6:line", "borrowed"), ("names@L12-13:line", "borrowed"), ("arr@L18-19:line", "immutabl")],
        must_not_contain: &[("s@L26:dot", "reference to tags"), ("tags@L26-28:line", "borrowed"), ("tags@L26:dot", "moved")],
        lines: &[Usable("words", 4, 7), Usable("names", 10, 14), Usable("arr", 17, 20), Usable("tags", 25, 28)],
        ..PROGRAM
    },
    // `&{}` is a reference to the unit value: there is nothing to drop.
    Program {
        id: "borrow_empty_block",
        must_not_contain: &[("_r@L7:dot", "resource"), ("_r@L8:dot", "is dropped")],
        lines: &[NoNotch("_r", 8)],
        ..PROGRAM
    },
    // r is declared in the if arm, so its borrow of s ends in that arm, at r's
    // last use.
    Program {
        id: "borrow_end_in_if_arm",
        must_contain: &[("s@L11:dot", "borrow")],
        must_not_contain: &[("s@L16:dot", " mutabl")],
        lines: &[Solid("s", 6, 10), Unusable("s", 10, 11), Solid("s", 11, 17), OtherLane("s", 6, 11)],
        ..PROGRAM
    },
    // Where the if arm runs, c gets a new reference and x is free from there.
    // Where the else arm runs, c still points to x until the println! there. After
    // the if, x can be changed.
    Program {
        id: "borrow_end_join_else",
        must_contain: &[("x@L7-9:line", "borrowed")],
        lines: &[ReadOnly("x", 7, 9), Solid("x", 9, 11), ReadOnly("x", 11, 12), Solid("x", 12, 15), Usable("y", 6, 15)],
        ..PROGRAM
    },
    // On the path that skips the if, c still points to x, so x stays borrowed
    // until the println!; in the if arm it is free.
    Program {
        id: "borrow_end_join_one_branch",
        must_contain: &[("x@L8-9:line", "borrowed")],
        lines: &[ReadOnly("x", 8, 9), Solid("x", 9, 11), ReadOnly("x", 11, 12), Solid("x", 12, 14), Usable("y", 7, 14)],
        ..PROGRAM
    },
    // A variable's type has one lifetime for every reference it ever holds. So the
    // first lender stays borrowed until the last use of either holder, though the
    // variable got a new reference in between.
    Program {
        id: "borrow_end_nll",
        must_not_contain: &[("p@L20:dot", "ends"), ("a@L32:dot", "ends"), ("c@L44:dot", "ends"), ("x@L59:dot", "ends"), ("w@L71:dot", "ends")],
        lines: &[
            ReadOnly("p", 17, 21), Solid("p", 21, 23), ReadOnly("a", 29, 33), Solid("a", 33, 35), Unusable("c", 41, 45), Solid("c", 45, 47),
            Unusable("x", 54, 60), Solid("x", 60, 62), Unusable("w", 69, 72), Solid("w", 72, 75), Unusable("u", 68, 72),
            Unusable("d", 43, 45),
        ],
        ..PROGRAM
    },
];
