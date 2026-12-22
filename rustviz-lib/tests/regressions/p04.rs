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
    // The same where the reference comes from a call, or where the new one is
    // written through `*w`: the first lender stays borrowed until o's last use,
    // though o points to the second one by then.
    Program {
        id: "borrow_end_nll_call_deref",
        must_contain: &[("p@L16-20:line", "borrowed"), ("a@L28-32:line", "borrowed")],
        must_not_contain: &[("p@L19:dot", "ends"), ("x@L58:dot", "ends")],
        lines: &[
            ReadOnly("p", 16, 20), Solid("p", 20, 22), ReadOnly("a", 28, 32), Solid("a", 32, 34), ReadOnly("c", 41, 46), Solid("c", 46, 48),
            ReadOnly("x", 54, 59), Solid("x", 59, 61), ReadOnly("s", 68, 72), Solid("s", 72, 74),
        ],
        ..PROGRAM
    },
    // The for loop keeps m and pairs borrowed until it ends. r and y get new
    // references before they are read again, so a and c are free before that.
    // `pick(w, &q)` still reads the old w: p's borrow ends there.
    Program {
        id: "borrow_end_nll_loop",
        note: "y is read once more on L48, after it got its value back",
        must_contain: &[("pairs@L21-24:line", "borrowed"), ("p@L70-71:line", "borrowed")],
        must_not_contain: &[("p@L71-73:line", "borrowed"), ("pairs@L22:dot", "ends")],
        lines: &[
            Unusable("m", 12, 15), Solid("m", 16, 17), ReadOnly("a", 31, 32), Solid("a", 32, 36), ReadOnly("c", 44, 45), Solid("c", 45, 50),
            Usable("y", 47, 48), Usable("p", 68, 73),
        ],
        // Right: "z borrows y mutably here"; y's last use is the println! on L48.
        known_wrong: &[("y@L43:dot", "This is the last direct use of y")],
        ..PROGRAM
    },
    // In the if arm c gets a new reference before it is read, so x can be changed
    // there. On the path that skips the if, x stays borrowed until the println!.
    Program {
        id: "borrow_end_other_path",
        must_contain: &[("x@L8-9:line", "borrowed")],
        lines: &[ReadOnly("x", 8, 9), Solid("x", 9, 12), ReadOnly("x", 12, 13), Solid("x", 13, 14), Usable("y", 7, 14)],
        ..PROGRAM
    },
    // r only reads n, and every arm of the macro's match ends n's borrow.
    Program {
        id: "borrow_end_same_display_successors_1869",
        must_contain: &[("n@L13-14:line", "borrowed")],
        must_not_contain: &[("n@L15:dot", "is dropped")],
        lines: &[Usable("n", 12, 15), ReadOnly("r", 13, 14)],
        ..PROGRAM
    },
    // r points to a or to b. Both are free after r's last read before `r = &c`.
    Program {
        id: "borrow_end_two_lenders",
        must_contain: &[("c@L13-14:line", "borrowed"), ("a@L9-10:line", "immutabl"), ("b@L9-10:line", "immutabl")],
        lines: &[ReadOnly("a", 9, 10), ReadOnly("b", 9, 10), Solid("a", 10, 15), Solid("b", 10, 15), Usable("c", 7, 15)],
        ..PROGRAM
    },
    // In the if arm c gets a new mutable reference, to b, that is never used; a is
    // free from there. In the else arm a stays borrowed until `*c += 1`.
    Program {
        id: "borrow_end_two_loans_mut",
        note: "c's line runs straight from the reference made on L9 to the use on L11, which are on different paths",
        must_contain: &[("a@L6-8:line", "borrowed")],
        lines: &[Unusable("a", 6, 8), Unusable("a", 10, 11), Solid("a", 11, 13), Solid("b", 5, 8), Solid("b", 9, 13)],
        // Right: c's line forks at the if, as the lines of a and b do.
        known_wrong_lines: &[OtherLane("c", 9, 11)],
        ..PROGRAM
    },
    // A borrow last used in an if's or match's condition ends there, on every
    // path, also where an arm returns.
    Program {
        id: "borrow_ends_at_condition_exit_1525",
        must_not_contain: &[("s@L48:dot", "it still"), ("s@L52:dot", "it still")],
        lines: &[
            Unusable("s", 6, 7), Solid("s", 7, 12), Unusable("s", 15, 16), Solid("s", 16, 21), Dashed("s2", 30, 32), Usable("s", 34, 44),
            Unusable("s", 48, 52), Usable("o", 63, 72), Unusable("s", 75, 77), Solid("s", 81, 82), Unusable("s", 85, 87), Solid("s", 87, 91),
        ],
        ..PROGRAM
    },
    // b's borrow of s starts before a's last use on the same line, so s stays
    // borrowed until b's last use. Each loop's x borrows its own vector. The copy
    // q keeps s borrowed after r's last use. w.len() only reads w while r borrows
    // it.
    Program {
        id: "borrow_ends_from_facts_review",
        must_contain: &[("s@L12-13:line", "borrowed"), ("s@L42-43:line", "borrowed"), ("w@L51-52:line", "borrowed")],
        must_not_contain: &[("s@L41:dot", "ends"), ("w@L52:dot", " mutabl"), ("s@L43:dot", "returns")],
        lines: &[
            Usable("s", 9, 14), Unusable("v", 22, 24), Usable("v", 24, 29), Usable("w", 21, 25), Unusable("w", 25, 27), Usable("w", 27, 29),
            Usable("w", 49, 59),
        ],
        ..PROGRAM
    },
    // Writing one field keeps the struct, and its type has one lifetime: s stays
    // borrowed with t until hold's last use, though hold.r points to t. A plain
    // reference variable that is overwritten lets go: x is free before `r = &y`.
    Program {
        id: "borrow_field_overwrite_direct",
        must_contain: &[
            ("s@L16-17:line", "borrowed"), ("t@L16-17:line", "borrowed"), ("a@L25-26:line", "borrowed"), ("b@L25-26:line", "borrowed"),
            ("x@L34-35:line", "borrowed"), ("y@L36-37:line", "borrowed"),
        ],
        must_not_contain: &[("x@L35-38:line", "borrowed"), ("s@L16:dot", "ends"), ("a@L25:dot", "ends")],
        lines: &[Usable("s", 13, 18), Usable("t", 14, 18), Leads("hold.r", 16, 17), Usable("x", 32, 38)],
        ..PROGRAM
    },
    // A reference stored in a vector's element borrows until the vector's last
    // use. c owns its String all along and can be used again after that. The
    // references point stores in h.r and in hs outlive the functions.
    Program {
        id: "borrow_into_element",
        must_contain: &[
            ("s@L17-19:line", "borrowed"), ("u@L18-19:line", "borrowed"), ("u@L27-28:line", "borrowed"), ("s@L26-28:line", "borrowed"),
            ("c@L23-24:line", "borrowed"),
        ],
        must_not_contain: &[("u@L18:dot", "Anonymous"), ("c@L23:dot", "moved"), ("y@L12:dot", "is dropped")],
        lines: &[Unusable("c", 23, 24), Usable("c", 24, 29), Unusable("c0", 22, 24), Usable("c0", 24, 29), Usable("s", 15, 29), Usable("u", 16, 29)],
        ..PROGRAM
    },
    // In the if arm c is read, so x stays borrowed until there. In the else arm
    // c's old reference isn't used again.
    Program {
        id: "borrow_made_in_arm_else",
        must_contain: &[("x@L4-6:line", "borrowed")],
        must_not_contain: &[("y@L7:dot", "borrow")],
        lines: &[Usable("x", 3, 11), Usable("y", 2, 11), ReadOnly("c", 4, 6)],
        ..PROGRAM
    },
    // c still points to x only in the arm that reads it; the other arms give it a
    // reference that is never used.
    Program {
        id: "borrow_made_in_arm_match",
        must_contain: &[("x@L5-7:line", "borrowed")],
        must_not_contain: &[("y@L10:dot", "borrow"), ("z@L8:dot", "borrow")],
        lines: &[Usable("x", 4, 12), Usable("y", 2, 12), Usable("z", 3, 12), ReadOnly("c", 5, 7)],
        ..PROGRAM
    },
    // `let z = y` moves the mutable reference and `let b = a` copies the shared
    // one. Either way the lender stays borrowed until the new holder's last use.
    Program {
        id: "borrow_moved_on",
        must_contain: &[
            ("s@L7-8:line", "borrowed"), ("s@L8-9:line", "borrowed"), ("t@L12-13:line", "borrowed"), ("t@L13-14:line", "borrowed"),
            ("y@L8:dot", "move"), ("b@L13:dot", "cop"),
        ],
        must_not_contain: &[("s@L8:dot", "ends"), ("a@L13:dot", "moved")],
        lines: &[Unusable("s", 7, 9), Solid("s", 9, 15), Unusable("y", 8, 15), Usable("t", 11, 15), Arrow("y", "z", 8), Arrow("a", "b", 13)],
        ..PROGRAM
    },
    // (), 5, 7 and Appy hold nothing that needs a drop.
    Program {
        id: "borrow_nodrop_referent",
        must_not_contain: &[
            ("r@L9:dot", "resource"), ("n@L10:dot", "resource"), ("k@L11:dot", "resource"), ("z@L12:dot", "resource"),
            ("m@L13:dot", "resource"),
        ],
        lines: &[NoNotch("r", 15), NoNotch("n", 15), NoNotch("k", 15), NoNotch("z", 15), NoNotch("m", 15)],
        ..PROGRAM
    },
    // r and m hold references to values without a name. Neither is used again, but
    // both lines say what was borrowed.
    Program {
        id: "borrow_of_temporary_same_line",
        must_contain: &[("r@L9:dot", "reference"), ("m@L10:dot", "mutabl")],
        must_not_contain: &[("r@L9:dot", "owns")],
        lines: &[Told("r", 9), Told("m", 10), Usable("add_one", 11, 14), Usable("y", 12, 14)],
        ..PROGRAM
    },
    // In the if arm x stays borrowed until the println!. In the else arm c's old
    // reference isn't used again, so x is free there.
    Program {
        id: "borrow_read_in_arm_repoint_else",
        must_contain: &[("x@L7-9:line", "borrowed")],
        must_not_contain: &[("y@L10:dot", "borrow")],
        lines: &[Usable("x", 6, 14), Usable("y", 5, 14), ReadOnly("c", 7, 9)],
        ..PROGRAM
    },
    // point, set and put may store their second argument, by their signatures: it
    // stays borrowed until the holder's last use. look can't store u, so u is free
    // after that call.
    Program {
        id: "borrow_stored_by_call",
        must_contain: &[
            ("s@L20-23:line", "borrowed"), ("t@L22-23:line", "borrowed"), ("u@L24-26:line", "borrowed"), ("s@L25-26:line", "borrowed"),
            ("a@L35-37:line", "borrowed"), ("b@L36-37:line", "borrowed"),
        ],
        must_not_contain: &[("u@L21-24:line", "borrowed"), ("t@L22:dot", "ends"), ("b@L36:dot", "ends")],
        lines: &[Usable("u", 19, 27), Unusable("a", 35, 37), Usable("a", 37, 39), Unusable("b", 36, 37), Usable("b", 37, 39)],
        ..PROGRAM
    },
    // `rh.r = &t` writes hold.r. hold's type has one lifetime, so s and t both
    // stay borrowed until hold's last use.
    Program {
        id: "borrow_stored_through_local_ref",
        must_contain: &[("s@L18-19:line", "borrowed"), ("t@L18-19:line", "borrowed"), ("a@L28-29:line", "borrowed"), ("b@L28-29:line", "borrowed")],
        must_not_contain: &[("s@L18:dot", "ends"), ("a@L28:dot", "ends")],
        lines: &[
            Unusable("hold", 17, 18), Usable("hold", 18, 20), Usable("s", 14, 20), Usable("t", 15, 20), Unusable("o.inner", 27, 28),
            Usable("o.inner", 28, 30),
        ],
        ..PROGRAM
    },
    // Writing o.inner keeps o, and its type has one lifetime: the first lender
    // stays borrowed with the second until o's last use.
    Program {
        id: "borrow_struct_field_overwrite_call",
        must_contain: &[
            ("s@L28-30:line", "borrowed"), ("t@L29-30:line", "borrowed"), ("u@L39-42:line", "borrowed"), ("v@L40-42:line", "borrowed"),
            ("a@L50-52:line", "borrowed"), ("w@L51-52:line", "borrowed"), ("b@L58-59:line", "borrowed"),
        ],
        must_not_contain: &[("s@L29:dot", "ends"), ("u@L40:dot", "ends"), ("a@L51:dot", "ends")],
        lines: &[
            ReadOnly("s", 28, 30), Solid("s", 30, 32), Usable("t", 27, 32), Unusable("u", 39, 42), Solid("u", 42, 44), Unusable("v", 40, 42),
            Solid("v", 42, 44),
        ],
        ..PROGRAM
    },
    // The same with another variable as the new value: other is moved into o.inner
    // with its reference, and the Copy struct c is copied.
    Program {
        id: "borrow_struct_field_overwrite_var",
        must_contain: &[
            ("s@L20-23:line", "borrowed"), ("u@L32-36:line", "borrowed"), ("a@L44-47:line", "borrowed"), ("b@L45-47:line", "borrowed"),
            ("f@L55-57:line", "borrowed"), ("other@L22:dot", "move"),
        ],
        must_not_contain: &[("s@L22:dot", "ends"), ("u@L34:dot", "ends"), ("a@L46:dot", "ends"), ("c@L56:dot", "moved")],
        lines: &[
            ReadOnly("s", 20, 23), Solid("s", 23, 25), Unusable("other", 22, 25), Unusable("m", 34, 38), Unusable("u", 32, 36),
            Solid("u", 36, 38), Unusable("v", 33, 36), Usable("c", 55, 58),
        ],
        ..PROGRAM
    },
];
