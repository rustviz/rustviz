//! Programs 241 to 320 of the old tests' list.
//!
//! Each entry's comment says what is true, and what the old tests of
//! `corpus.rs` were about.

use crate::common::facts::{Fact::*, How::*};
use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // x is an i32 that each arm and the line after the if change in place: it
    // stays usable and changeable throughout, and nothing is moved.
    Program {
        id: "basic_if",
        denies: &[("x@L5:dot", Moves("x", "")), ("x@L9:dot", Moves("x", ""))],
        lines: &[Solid("x", 2, 13)],
        ..PROGRAM
    },
    // Every nested arm changes x in place; no path moves it.
    Program {
        id: "basic_if10",
        denies: &[("x@L6:dot", Moves("x", "")), ("x@L15:dot", Moves("x", ""))],
        lines: &[Solid("x", 2, 16)],
        ..PROGRAM
    },
    // An i32 is copied: y, z, c and b get copies, and x, y and c stay usable after
    // them.
    Program {
        id: "basic_if11",
        says: &[("y@L5:dot", Anything)],
        denies: &[("x@L5:dot", Moves("x", "")), ("c@L10:dot", Moves("c", ""))],
        lines: &[Usable("x", 2, 14), Usable("y", 5, 13), Usable("z", 7, 12), Usable("c", 8, 12), Arrow("x", "y", 5), Arrow("c", "b", 10)],
        ..PROGRAM
    },
    // Where the outer if runs, c points away from x at L8, so x can be changed on
    // L9. Where it doesn't, c still points to x until the println!. After the if,
    // c may point to x or to s, not to y or z.
    Program {
        id: "basic_if12",
        says: &[("x@L6-7:line", Lent("x", Either))],
        lines: &[ReadOnly("x", 6, 7), Solid("x", 7, 17), ReadOnly("x", 17, 19), ReadOnly("s", 17, 19), Solid("y", 17, 20), Solid("z", 17, 20), Solid("s", 19, 20)],
        ..PROGRAM
    },
    // println! only reads x, in the if and after it.
    Program {
        id: "basic_if2",
        denies: &[("x@L4:dot", Moves("x", ""))],
        lines: &[Usable("x", 2, 8)],
        ..PROGRAM
    },
    // x is moved into take_ownership only where the if arm runs; the else arm
    // still owns it and changes it. After the if it may be gone, so it can't be
    // used, and it is dropped at the end only if it is still there.
    Program {
        id: "basic_if3",
        says: &[("x@L6:dot", Moves("x", "")), ("x@L14:dot", Anything)],
        lines: &[Unusable("x", 6, 7), Unusable("x", 11, 14), Arrow("x", "take_ownership", 6)],
        ..PROGRAM
    },
    // y gets a copy of x, so x stays usable in both arms and after them.
    Program {
        id: "basic_if4",
        says: &[("y@L6:dot", Anything)],
        denies: &[("x@L6:dot", Moves("x", ""))],
        lines: &[Usable("x", 2, 14), Arrow("x", "y", 6)],
        ..PROGRAM
    },
    // Each path changes x in place.
    Program {
        id: "basic_if5",
        denies: &[("x@L19:dot", Moves("x", ""))],
        lines: &[Solid("x", 2, 22)],
        ..PROGRAM
    },
    // Each println! only reads a; a stays usable.
    Program {
        id: "basic_if6",
        denies: &[("a@L5:dot", Moves("a", "")), ("a@L9:dot", Moves("a", ""))],
        lines: &[Usable("a", 2, 13)],
        ..PROGRAM
    },
    // x points to c until the if arm makes it point to y. From there c is free on
    // that path, so `c += 7` compiles. After the if, x may point to c or to y:
    // both stay borrowed until the println!.
    Program {
        id: "basic_if7",
        says: &[("c@L4-5:line", Lent("c", Either))],
        denies: &[("c@L8:dot", Moves("c", ""))],
        lines: &[ReadOnly("c", 4, 5), Solid("c", 5, 9), ReadOnly("c", 9, 13), ReadOnly("y", 7, 13), Solid("c", 13, 14), Solid("y", 13, 14)],
        ..PROGRAM
    },
    // x and y are i32s: each arm copies one into the other, and both stay usable.
    Program {
        id: "basic_if8",
        denies: &[("y@L6:dot", Moves("y", "")), ("x@L9:dot", Moves("x", ""))],
        lines: &[Usable("x", 2, 12), Usable("y", 3, 12), Arrow("y", "x", 6), Arrow("x", "y", 9)],
        ..PROGRAM
    },
    // The same with nested ifs: every arm copies.
    Program {
        id: "basic_if9",
        denies: &[("y@L7:dot", Moves("y", "")), ("x@L18:dot", Moves("x", ""))],
        lines: &[Usable("x", 2, 22), Usable("y", 3, 22), Arrow("y", "x", 7), Arrow("x", "y", 10), Arrow("y", "x", 15), Arrow("x", "y", 18)],
        ..PROGRAM
    },
    // z is a copy of the u32 in x. `Fruit::Apple(z)` builds a new Fruit from it,
    // so y isn't a copy of z. Nothing in a Fruit needs a drop.
    Program {
        id: "basic_match",
        denies: &[("y@L11:dot", Copies("z", "")), ("x@L10:dot", Moves("x", ""))],
        lines: &[Usable("z", 10, 12), Solid("y", 8, 17), Usable("x", 7, 17), NoNotch("x", 17), NoNotch("y", 17)],
        ..PROGRAM
    },
    // y is moved into the tuple the match looks at, before any arm is chosen. x is
    // only borrowed for the match, and usable after it.
    Program {
        id: "basic_match2",
        says: &[("y@L16:dot", Moves("y", ""))],
        lines: &[Unusable("y", 16, 27), NoLooseDot("y", 16), Unusable("x", 17, 19), Solid("x", 24, 27), Unusable("h", 10, 11)],
        ..PROGRAM
    },
    // As basic_match, with an arm per variant: each writes a new Fruit to y.
    Program {
        id: "basic_match3",
        denies: &[("y@L15:dot", Copies("z", ""))],
        lines: &[Usable("z", 14, 16), Solid("y", 12, 33), Usable("x", 11, 33), NoNotch("y", 33)],
        ..PROGRAM
    },
    // z and c are copies of the u32 in x, so x can be read and overwritten in the
    // arms.
    Program {
        id: "basic_match4",
        denies: &[("x@L14:dot", Copies("z", "")), ("x@L13:dot", Moves("x", ""))],
        lines: &[Solid("x", 11, 31), Usable("z", 13, 23), Usable("c", 16, 18)],
        ..PROGRAM
    },
    // y is a mutable reference to x, not an owner of the 7; x can't be used until
    // y's last use.
    Program {
        id: "basic_mutref",
        says: &[("x@L3-5:line", Lent("x", Either))],
        denies: &[("y@L6:dot", Drops("y"))],
        lines: &[Unusable("x", 3, 5), Usable("x", 5, 6), Usable("y", 3, 5)],
        ..PROGRAM
    },
    // `let z = y` moves the mutable reference: y is gone, and x stays borrowed
    // until z's last use.
    Program {
        id: "basic_mutref2",
        says: &[("x@L3-5:line", Lent("x", Either)), ("x@L5-6:line", Lent("x", Either)), ("y@L5:dot", Moves("y", ""))],
        lines: &[Unusable("x", 3, 6), Usable("x", 6, 7), Unusable("y", 5, 7), Arrow("y", "z", 5)],
        ..PROGRAM
    },
    // `let z = y` moves the mutable reference: x stays borrowed until z's last
    // use, not y's.
    Program {
        id: "basic_mutref3",
        says: &[("y@L5:dot", Moves("y", ""))],
        denies: &[("x@L5:dot", Ends("x", Either))],
        lines: &[Unusable("x", 3, 6), Usable("x", 6, 7), Unusable("y", 5, 7), Arrow("y", "z", 5)],
        ..PROGRAM
    },
    // y is a shared reference to x: x can be read while y is used, and y owns
    // nothing.
    Program {
        id: "basic_ref",
        says: &[("x@L3-4:line", Lent("x", Either))],
        denies: &[("y@L5:dot", Drops("y"))],
        lines: &[ReadOnly("x", 3, 4), ReadOnly("y", 3, 4), Usable("x", 4, 5), NoNotch("y", 5)],
        ..PROGRAM
    },
    // Two shared references to x at once; both end with the println!.
    Program {
        id: "basic_ref2",
        says: &[("x@L3-4:line", Lent("x", Either))],
        denies: &[("x@L4:dot", Ends("x", Either))],
        lines: &[ReadOnly("x", 3, 5), ReadOnly("y", 3, 5), ReadOnly("z", 4, 5), Usable("x", 5, 6)],
        ..PROGRAM
    },
    // `let z = y` copies the shared reference: y stays usable, and x is borrowed
    // until the last use of either.
    Program {
        id: "basic_ref3",
        says: &[("x@L3-5:line", Lent("x", Either)), ("z@L4:dot", Anything)],
        denies: &[("y@L4:dot", Moves("y", ""))],
        lines: &[ReadOnly("x", 3, 5), Usable("y", 3, 5), ReadOnly("z", 4, 5), Usable("x", 5, 6), Arrow("y", "z", 4)],
        ..PROGRAM
    },
    // s is a borrowed &str: the function drops nothing at its end.
    Program {
        id: "basic_ref4",
        denies: &[("s@L7:dot", Drops("s")), ("s@L6:dot", Moves("s", ""))],
        lines: &[ReadOnly("s", 5, 6), NoNotch("s", 7)],
        ..PROGRAM
    },
    // z is never used, so its borrow of y ends on its own line, and with it the
    // borrow of x. c takes no part.
    Program {
        id: "basic_ref5",
        says: &[("x@L4-5:line", Lent("x", Either))],
        denies: &[("y@L6:dot", Drops("y"))],
        lines: &[ReadOnly("x", 4, 5), Usable("x", 5, 6), Solid("c", 3, 6), NoNotch("y", 6)],
        ..PROGRAM
    },
    // c borrows all of z, so z can only be read while c is used. Apple holds only
    // numbers: nothing is dropped.
    Program {
        id: "basic_struct",
        says: &[("z@L9-10:line", Lent("z", Either))],
        denies: &[("c@L11:dot", Drops("c"))],
        lines: &[ReadOnly("z", 9, 10), Usable("z", 10, 11), Usable("c.x", 9, 10), NoNotch("z", 11), NoNotch("c", 11)],
        ..PROGRAM
    },
    // c is never read, so neither `c = &x` nor `c = &y` keeps anything borrowed: x
    // can be changed in the loop.
    Program {
        id: "basic_while",
        denies: &[("x@L7:dot", Moves("x", "")), ("x@L9:dot", Moves("x", ""))],
        lines: &[Solid("x", 3, 12), Usable("y", 4, 12)],
        ..PROGRAM
    },
    // An operator on i32s reads its operands: x, y, a.x and a.y stay usable. z is
    // a sum, not a copy of x.
    Program {
        id: "binop_operand_copies",
        says: &[("d@L9:dot", Anything)],
        denies: &[("x@L6:dot", Moves("x", ""))],
        lines: &[Usable("x", 4, 13), Usable("y", 5, 13), Usable("a", 7, 13), Usable("a.x", 7, 13), Arrow("a.x", "d", 9)],
        ..PROGRAM
    },
    // get, len and clone only read; set, borrow_mut and lock can change what is
    // inside. A value moved into a closure is gone for the function. t.items stays
    // after t.label was moved out.
    Program {
        id: "bkfix3_review",
        note: "the hover box is HTML: two plain spaces are shown as one, so the literal reads \"a b\"",
        says: &[("list@L51:dot", Moves("list", "")), ("names@L53:dot", Moves("names", "")), ("e@L42:dot", Drops("e")), ("s@L43:dot", Drops("s"))],
        lines: &[
            Usable("c", 20, 34), Usable("shared", 28, 34), Unusable("list", 51, 57), Unusable("names", 53, 57), Unusable("kept", 55, 57),
            Usable("t.items", 68, 71), Unusable("t.label", 69, 71), Unusable("text", 89, 92), Unusable("slot", 91, 92), Notch("e", 42),
            Notch("s", 43),
        ],
        // Right: the same words with a no-break space for each space of the literal.
        ..PROGRAM
    },
    // Every way out of the block or loop moves the String, by `break` or on the
    // way to the end. So it is surely gone after the block, and nothing is dropped
    // at the function's end.
    Program {
        id: "block_break_and_tail_move_1504",
        lines: &[
            Unusable("s", 11, 13), Unusable("s2", 19, 22), Unusable("s3", 28, 30), Unusable("s4", 37, 40), NoNotch("s", 13),
            NoNotch("s2", 22), NoNotch("s3", 30), NoNotch("s4", 40), Usable("t", 12, 13), Unusable("t4", 35, 39), Usable("t4", 39, 40),
        ],
        ..PROGRAM
    },
    // `break 'blk k` moves the block's local out. The other way to the block's end
    // drops it there. The local is gone after the block either way, so nobody has
    // to ask at run time whether it is still there.
    Program {
        id: "block_break_local_1288",
        says: &[("k@L15:dot", Moves("k", "")), ("v@L50:dot", Moves("v", "")), ("x@L67:dot", Moves("x", ""))],
        lines: &[
            Arrow("g.name", "r", 23), Unusable("r", 15, 17), Usable("r", 17, 18), Unusable("k", 17, 19), Unusable("g", 25, 27),
            Unusable("v", 52, 53), Unusable("m", 58, 62), Unusable("x", 69, 71),
        ],
        ..PROGRAM
    },
    // The `break` skips the move, so after the block the value may still be there
    // or not: it can't be used, and it is dropped at the end only if it is still
    // there. In `both` every way moves b, so it is surely gone.
    Program {
        id: "block_break_skips_move_1286",
        says: &[("s@L20:dot", Anything), ("w@L83:dot", Anything), ("p.name@L68:dot", Anything)],
        lines: &[
            Unusable("s", 18, 20), Unusable("u", 29, 30), Unusable("a", 41, 43), Unusable("e", 54, 56), Unusable("p.name", 66, 68),
            Usable("p.bio", 59, 68), Unusable("w", 79, 83), Unusable("n", 99, 101), Unusable("b", 110, 114), NoNotch("b", 114),
        ],
        ..PROGRAM
    },
    // The block's last expression copies t to k, then t goes out of scope. An i32
    // isn't moved.
    Program {
        id: "block_tail_copy_order",
        says: &[("k@L3:dot", Anything)],
        denies: &[("t@L3:dot", Moves("t", "")), ("t@L3:dot", Drops("t"))],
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
        says: &[("z@L8:dot", Moves("z", ""))],
        denies: &[("z@L9:dot", Drops("z")), ("inner@L9:dot", Drops("inner"))],
        lines: &[Unusable("outer", 8, 9), Usable("outer", 9, 11), Unusable("z", 8, 11), NoNotch("z", 9), Arrow("z", "outer", 8)],
        ..PROGRAM
    },
    // `&compute()` borrows the value the call returned, not compute. `&mut
    // v.iter()` borrows the iterator, and the iterator keeps v borrowed until its
    // last use.
    Program {
        id: "borrow_call_result_no_drop_1155",
        says: &[("v@L17-18:line", Lent("v", Either))],
        denies: &[("r@L19:dot", Drops("r"))],
        lines: &[ReadOnly("r", 7, 15), Usable("m", 8, 15), Usable("t.0", 14, 15), ReadOnly("v", 17, 18), Usable("v", 18, 19)],
        ..PROGRAM
    },
    // A reference to an element borrows the whole vector or array. `let s: &str =
    // tags[1]` copies the reference stored there, so tags isn't borrowed after it.
    Program {
        id: "borrow_elem_vec_of_refs_894",
        says: &[("words@L5-6:line", Lent("words", Either)), ("names@L12-13:line", Lent("names", Either)), ("arr@L18-19:line", Anything)],
        denies: &[("tags@L26-28:line", Lent("tags", Either)), ("tags@L26:dot", Moves("tags", ""))],
        lines: &[Usable("words", 4, 7), Usable("names", 10, 14), Usable("arr", 17, 20), Usable("tags", 25, 28)],
        ..PROGRAM
    },
    // `&{}` is a reference to the unit value: there is nothing to drop.
    Program {
        id: "borrow_empty_block",
        denies: &[("_r@L8:dot", Drops("_r"))],
        lines: &[NoNotch("_r", 8)],
        ..PROGRAM
    },
    // r is declared in the if arm, so its borrow of s ends in that arm, at r's
    // last use.
    Program {
        id: "borrow_end_in_if_arm",
        lines: &[Solid("s", 6, 10), Unusable("s", 10, 11)],
        ..PROGRAM
    },
    // Where the if arm runs, c gets a new reference and x is free from there.
    // Where the else arm runs, c still points to x until the println! there. After
    // the if, x can be changed.
    Program {
        id: "borrow_end_join_else",
        says: &[("x@L7-9:line", Lent("x", Either))],
        lines: &[ReadOnly("x", 7, 9), Solid("x", 12, 15), Usable("y", 6, 15)],
        ..PROGRAM
    },
    // On the path that skips the if, c still points to x, so x stays borrowed
    // until the println!; in the if arm it is free.
    Program {
        id: "borrow_end_join_one_branch",
        says: &[("x@L8-9:line", Lent("x", Either))],
        lines: &[ReadOnly("x", 8, 9), Solid("x", 9, 11), ReadOnly("x", 11, 12), Solid("x", 12, 14), Usable("y", 7, 14)],
        ..PROGRAM
    },
    // A variable's type has one lifetime for every reference it ever holds. So the
    // first lender stays borrowed until the last use of either holder, though the
    // variable got a new reference in between.
    Program {
        id: "borrow_end_nll",
        denies: &[
            ("p@L20:dot", Ends("p", Either)),
            ("a@L32:dot", Ends("a", Either)),
            ("c@L44:dot", Ends("c", Either)),
            ("x@L59:dot", Ends("x", Either)),
            ("w@L71:dot", Ends("w", Either)),
        ],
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
        says: &[("p@L16-20:line", Lent("p", Either)), ("a@L28-32:line", Lent("a", Either))],
        denies: &[("p@L19:dot", Ends("p", Either)), ("x@L58:dot", Ends("x", Either))],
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
        says: &[("pairs@L21-24:line", Lent("pairs", Either)), ("p@L70-71:line", Lent("p", Either))],
        denies: &[("p@L71-73:line", Lent("p", Either)), ("pairs@L22:dot", Ends("pairs", Either))],
        lines: &[
            Unusable("m", 12, 15), Solid("m", 16, 17), ReadOnly("a", 31, 32), Solid("a", 32, 36), ReadOnly("c", 44, 45), Solid("c", 45, 50),
            Usable("y", 47, 48), Usable("p", 68, 73),
        ],
        // Right: "z borrows y mutably here"; y's last use is the println! on L48.
        ..PROGRAM
    },
    // In the if arm c gets a new reference before it is read, so x can be changed
    // there. On the path that skips the if, x stays borrowed until the println!.
    Program {
        id: "borrow_end_other_path",
        says: &[("x@L8-9:line", Lent("x", Either))],
        lines: &[ReadOnly("x", 8, 9), Solid("x", 9, 12), ReadOnly("x", 12, 13), Solid("x", 13, 14), Usable("y", 7, 14)],
        ..PROGRAM
    },
    // r only reads n, and every arm of the macro's match ends n's borrow.
    Program {
        id: "borrow_end_same_display_successors_1869",
        says: &[("n@L13-14:line", Lent("n", Either))],
        denies: &[("n@L15:dot", Drops("n"))],
        lines: &[Usable("n", 12, 15), ReadOnly("r", 13, 14)],
        ..PROGRAM
    },
    // r points to a or to b. Both are free after r's last read before `r = &c`.
    Program {
        id: "borrow_end_two_lenders",
        says: &[("c@L13-14:line", Lent("c", Either)), ("a@L9-10:line", Anything), ("b@L9-10:line", Anything)],
        lines: &[ReadOnly("a", 9, 10), ReadOnly("b", 9, 10), Solid("a", 10, 15), Solid("b", 10, 15), Usable("c", 7, 15)],
        ..PROGRAM
    },
    // In the if arm c gets a new mutable reference, to b, that is never used; a is
    // free from there. In the else arm a stays borrowed until `*c += 1`.
    Program {
        id: "borrow_end_two_loans_mut",
        note: "c's line runs straight from the reference made on L9 to the use on L11, which are on different paths",
        says: &[("a@L6-8:line", Lent("a", Either))],
        lines: &[Unusable("a", 6, 8), Unusable("a", 10, 11), Solid("a", 11, 13), Solid("b", 5, 8), Solid("b", 9, 13)],
        // Right: c's line forks at the if, as the lines of a and b do.
        known_wrong_lines: &[OtherLane("c", 9, 11)],
        ..PROGRAM
    },
    // A borrow last used in an if's or match's condition ends there, on every
    // path, also where an arm returns.
    Program {
        id: "borrow_ends_at_condition_exit_1525",
        lines: &[Unusable("s", 6, 7), Unusable("s", 15, 16), Solid("s", 16, 21), Unusable("s2", 30, 32), Usable("s", 34, 44), Unusable("s", 48, 52), Usable("o", 63, 72), Unusable("s", 75, 77), Solid("s", 81, 82), Unusable("s", 85, 87), Solid("s", 87, 91)],
        ..PROGRAM
    },
    // b's borrow of s starts before a's last use on the same line, so s stays
    // borrowed until b's last use. Each loop's x borrows its own vector. The copy
    // q keeps s borrowed after r's last use. w.len() only reads w while r borrows
    // it.
    Program {
        id: "borrow_ends_from_facts_review",
        says: &[("s@L12-13:line", Lent("s", Either)), ("s@L42-43:line", Lent("s", Either)), ("w@L51-52:line", Lent("w", Either))],
        denies: &[("s@L41:dot", Ends("s", Either))],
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
        says: &[
            ("s@L16-17:line", Lent("s", Either)),
            ("t@L16-17:line", Lent("t", Either)),
            ("a@L25-26:line", Lent("a", Either)),
            ("b@L25-26:line", Lent("b", Either)),
            ("x@L34-35:line", Lent("x", Either)),
            ("y@L36-37:line", Lent("y", Either)),
        ],
        denies: &[("x@L35-38:line", Lent("x", Either)), ("s@L16:dot", Ends("s", Either)), ("a@L25:dot", Ends("a", Either))],
        lines: &[Usable("s", 13, 18), Usable("t", 14, 18), Usable("x", 32, 38)],
        ..PROGRAM
    },
    // A reference stored in a vector's element borrows until the vector's last
    // use. c owns its String all along and can be used again after that. The
    // references point stores in h.r and in hs outlive the functions.
    Program {
        id: "borrow_into_element",
        says: &[
            ("s@L17-19:line", Lent("s", Either)),
            ("u@L18-19:line", Lent("u", Either)),
            ("u@L27-28:line", Lent("u", Either)),
            ("s@L26-28:line", Lent("s", Either)),
            ("c@L23-24:line", Lent("c", Either)),
        ],
        denies: &[("c@L23:dot", Moves("c", "")), ("y@L12:dot", Drops("y"))],
        lines: &[Unusable("c", 23, 24), Usable("c", 24, 29), Unusable("c0", 22, 24), Usable("c0", 24, 29), Usable("s", 15, 29), Usable("u", 16, 29)],
        ..PROGRAM
    },
    // In the if arm c is read, so x stays borrowed until there. In the else arm
    // c's old reference isn't used again.
    Program {
        id: "borrow_made_in_arm_else",
        says: &[("x@L4-6:line", Lent("x", Either))],
        denies: &[("y@L7:dot", Borrows("y", Either))],
        lines: &[Usable("x", 3, 11), Usable("y", 2, 11), ReadOnly("c", 4, 6)],
        ..PROGRAM
    },
    // c still points to x only in the arm that reads it; the other arms give it a
    // reference that is never used.
    Program {
        id: "borrow_made_in_arm_match",
        says: &[("x@L5-7:line", Lent("x", Either))],
        denies: &[("y@L10:dot", Borrows("y", Either)), ("z@L8:dot", Borrows("z", Either))],
        lines: &[Usable("x", 4, 12), Usable("y", 2, 12), Usable("z", 3, 12), ReadOnly("c", 5, 7)],
        ..PROGRAM
    },
    // `let z = y` moves the mutable reference and `let b = a` copies the shared
    // one. Either way the lender stays borrowed until the new holder's last use.
    Program {
        id: "borrow_moved_on",
        says: &[
            ("s@L7-8:line", Lent("s", Either)),
            ("s@L8-9:line", Lent("s", Either)),
            ("t@L12-13:line", Lent("t", Either)),
            ("t@L13-14:line", Lent("t", Either)),
            ("y@L8:dot", Moves("y", "")),
            ("b@L13:dot", Anything),
        ],
        denies: &[("s@L8:dot", Ends("s", Either)), ("a@L13:dot", Moves("a", ""))],
        lines: &[Unusable("s", 7, 9), Solid("s", 9, 15), Unusable("y", 8, 15), Usable("t", 11, 15), Arrow("y", "z", 8), Arrow("a", "b", 13)],
        ..PROGRAM
    },
    // (), 5, 7 and Appy hold nothing that needs a drop.
    Program {
        id: "borrow_nodrop_referent",
        lines: &[NoNotch("r", 15), NoNotch("n", 15), NoNotch("k", 15), NoNotch("z", 15), NoNotch("m", 15)],
        ..PROGRAM
    },
    // r and m hold references to values without a name. Neither is used again, but
    // both lines say what was borrowed.
    Program {
        id: "borrow_of_temporary_same_line",
        says: &[("r@L9:dot", Anything), ("m@L10:dot", Anything)],
        lines: &[Told("r", 9), Told("m", 10), Usable("add_one", 11, 14), Usable("y", 12, 14)],
        ..PROGRAM
    },
    // In the if arm x stays borrowed until the println!. In the else arm c's old
    // reference isn't used again, so x is free there.
    Program {
        id: "borrow_read_in_arm_repoint_else",
        says: &[("x@L7-9:line", Lent("x", Either))],
        denies: &[("y@L10:dot", Borrows("y", Either))],
        lines: &[Usable("x", 6, 14), Usable("y", 5, 14), ReadOnly("c", 7, 9)],
        ..PROGRAM
    },
    // point, set and put may store their second argument, by their signatures: it
    // stays borrowed until the holder's last use. look can't store u, so u is free
    // after that call.
    Program {
        id: "borrow_stored_by_call",
        says: &[
            ("s@L20-23:line", Lent("s", Either)),
            ("t@L22-23:line", Lent("t", Either)),
            ("u@L24-26:line", Lent("u", Either)),
            ("s@L25-26:line", Lent("s", Either)),
            ("a@L35-37:line", Lent("a", Either)),
            ("b@L36-37:line", Lent("b", Either)),
        ],
        denies: &[("u@L21-24:line", Lent("u", Either)), ("t@L22:dot", Ends("t", Either)), ("b@L36:dot", Ends("b", Either))],
        lines: &[Usable("u", 19, 27), Unusable("a", 35, 37), Usable("a", 37, 39), Unusable("b", 36, 37), Usable("b", 37, 39)],
        ..PROGRAM
    },
    // `rh.r = &t` writes hold.r. hold's type has one lifetime, so s and t both
    // stay borrowed until hold's last use.
    Program {
        id: "borrow_stored_through_local_ref",
        says: &[
            ("s@L18-19:line", Lent("s", Either)),
            ("t@L18-19:line", Lent("t", Either)),
            ("a@L28-29:line", Lent("a", Either)),
            ("b@L28-29:line", Lent("b", Either)),
        ],
        denies: &[("s@L18:dot", Ends("s", Either)), ("a@L28:dot", Ends("a", Either))],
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
        says: &[
            ("s@L28-30:line", Lent("s", Either)),
            ("t@L29-30:line", Lent("t", Either)),
            ("u@L39-42:line", Lent("u", Either)),
            ("v@L40-42:line", Lent("v", Either)),
            ("a@L50-52:line", Lent("a", Either)),
            ("w@L51-52:line", Lent("w", Either)),
            ("b@L58-59:line", Lent("b", Either)),
        ],
        denies: &[("s@L29:dot", Ends("s", Either)), ("u@L40:dot", Ends("u", Either)), ("a@L51:dot", Ends("a", Either))],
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
        says: &[
            ("s@L20-23:line", Lent("s", Either)),
            ("u@L32-36:line", Lent("u", Either)),
            ("a@L44-47:line", Lent("a", Either)),
            ("b@L45-47:line", Lent("b", Either)),
            ("f@L55-57:line", Lent("f", Either)),
            ("other@L22:dot", Moves("other", "")),
        ],
        denies: &[
            ("s@L22:dot", Ends("s", Either)),
            ("u@L34:dot", Ends("u", Either)),
            ("a@L46:dot", Ends("a", Either)),
            ("c@L56:dot", Moves("c", "")),
        ],
        lines: &[
            ReadOnly("s", 20, 23), Solid("s", 23, 25), Unusable("other", 22, 25), Unusable("m", 34, 38), Unusable("u", 32, 36),
            Solid("u", 36, 38), Unusable("v", 33, 36), Usable("c", 55, 58),
        ],
        ..PROGRAM
    },
    // A struct takes its borrow along when it is moved: the lender stays borrowed
    // until the new holder's last use, and is free after it. hold's first value is
    // dropped unread, so a is free at once.
    Program {
        id: "borrow_struct_moved_holder",
        says: &[("other@L19:dot", Moves("other", "")), ("c2@L68:dot", Anything)],
        denies: &[("t@L19:dot", Ends("t", Either)), ("p@L83:dot", Ends("p", Either)), ("c1@L68:dot", Moves("c1", ""))],
        lines: &[
            ReadOnly("t", 18, 20), Solid("t", 20, 22), Unusable("other", 19, 22), Solid("a", 27, 35), ReadOnly("b", 30, 33),
            Solid("b", 33, 35), Unusable("u", 40, 42), Solid("u", 42, 44), ReadOnly("e", 49, 51), Solid("e", 51, 53), ReadOnly("f", 58, 60),
            Solid("f", 60, 62), ReadOnly("g", 67, 69), Solid("g", 69, 71), ReadOnly("p", 80, 84), Solid("p", 84, 87), ReadOnly("q", 82, 84),
            Solid("q", 84, 87), ReadOnly("w", 94, 95), Solid("w", 98, 100), Usable("c1", 67, 70),
        ],
        ..PROGRAM
    },
    // `hold = other` drops hold's old value, so a is free. hold.r holds other's
    // reference from there to the println!.
    Program {
        id: "borrow_struct_moved_over",
        says: &[("b@L15-17:line", Lent("b", Either)), ("other@L15:dot", Moves("other", ""))],
        denies: &[("b@L15:dot", Ends("b", Either))],
        lines: &[Solid("a", 11, 18), Unusable("other", 15, 18), ReadOnly("hold.r", 15, 17)],
        ..PROGRAM
    },
    // Overwriting the whole struct drops the old value and its reference: s, a, c
    // and u are free from there. In same_lender the new value borrows x again, and
    // in field_struct only a field is written, so x and e stay borrowed.
    Program {
        id: "borrow_struct_overwrite_call",
        says: &[
            ("t@L22-25:line", Lent("t", Either)),
            ("b@L35-38:line", Lent("b", Either)),
            ("c@L46-47:line", Lent("c", Either)),
            ("d@L48-49:line", Lent("d", Either)),
            ("x@L68-70:line", Lent("x", Either)),
            ("e@L81-83:line", Lent("e", Either)),
            ("f@L82-83:line", Lent("f", Either)),
        ],
        denies: &[("x@L69:dot", Ends("x", Either)), ("e@L82:dot", Ends("e", Either))],
        lines: &[Solid("s", 21, 23), Unusable("s", 23, 24), Solid("s", 24, 26), Solid("a", 33, 36), Unusable("a", 36, 37), Unusable("u", 57, 58), Solid("u", 58, 62), Unusable("v", 59, 61), ReadOnly("e", 81, 83), Solid("e", 83, 85), Unusable("other", 35, 39)],
        ..PROGRAM
    },
    // `hold = H { r: &t }` replaces the whole struct: the old reference is gone,
    // and s, u, x and y are free.
    Program {
        id: "borrow_struct_overwrite_whole",
        says: &[
            ("t@L16-19:line", Lent("t", Either)),
            ("a@L27-28:line", Lent("a", Either)),
            ("b@L29-30:line", Lent("b", Either)),
            ("z@L51-52:line", Lent("z", Either)),
        ],
        denies: &[("a@L28-31:line", Lent("a", Either)), ("u@L41-43:line", Lent("u", Either))],
        lines: &[Solid("s", 13, 17), Unusable("s", 17, 18), Solid("s", 18, 20), Unusable("u", 38, 39), Solid("u", 39, 43), Unusable("v", 40, 42), Usable("x", 47, 53), Usable("y", 48, 53)],
        ..PROGRAM
    },
    // rr points to r in slot, so r can't be changed until rr's last use, and the
    // new reference is to other. In referent rr is a reborrow of *r: n stays
    // borrowed. In unique the closure keeps r borrowed until its last call.
    Program {
        id: "borrow_target_types_q_occ",
        says: &[("n@L7-9:line", Lent("n", Either)), ("other@L11-12:line", Lent("other", Either)), ("n@L16-18:line", Lent("n", Either))],
        denies: &[("r@L18:dot", Moves("r", "")), ("n@L18:dot", Ends("n", Either))],
        lines: &[
            Usable("n", 5, 13), Usable("other", 6, 13), Unusable("n", 16, 19), Usable("n", 19, 21), Unusable("r", 18, 19),
            Unusable("n", 24, 27), Usable("n", 27, 29), Unusable("r", 25, 27), Usable("y", 35, 37),
        ],
        ..PROGRAM
    },
    // A reference that a call returns inside a struct, a tuple, an array or an
    // Option, or through `?`, keeps the lender borrowed until the result's last
    // use. In the callee the shared reference is copied and the mutable one moved.
    Program {
        id: "borrow_through_aggregate_1340",
        says: &[
            ("s1@L93-94:line", Lent("s1", Either)),
            ("s2@L96-97:line", Lent("s2", Either)),
            ("s3@L101-102:line", Lent("s3", Either)),
            ("s4@L104-105:line", Lent("s4", Either)),
            ("s6@L109-110:line", Lent("s6", Either)),
            ("s9@L113-114:line", Lent("s9", Either)),
            ("t7@L119-120:line", Lent("t7", Either)),
            ("u7@L121-122:line", Lent("u7", Either)),
            ("v@L73-74:line", Lent("v", Either)),
            ("s8@L135-137:line", Lent("s8", Either)),
            ("v@L76-77:line", Anything),
        ],
        denies: &[("t7@L120-123:line", Lent("t7", Either)), ("x@L10:dot", Moves("x", "")), ("s1@L93:dot", Ends("s1", Either))],
        lines: &[
            Usable("s1", 92, 98), Unusable("s6", 109, 110), Solid("s6", 110, 115), Unusable("s9", 113, 114), Usable("s9", 114, 115),
            Unusable("y", 41, 42), Unusable("z", 44, 45), Usable("t7", 117, 123), Usable("s8", 125, 138),
        ],
        ..PROGRAM
    },
    // The first call of the chain borrows (last_mut, as_str, iter, as_mut); the
    // rest works on its result. The lender stays borrowed until the last use of
    // what the chain returned.
    Program {
        id: "borrow_through_chain_1266",
        says: &[
            ("s@L9-15:line", Lent("s", Either)),
            ("v@L11-15:line", Lent("v", Either)),
            ("o@L13-14:line", Lent("o", Either)),
            ("w@L6-7:line", Anything),
        ],
        lines: &[Unusable("w", 6, 7), Solid("w", 7, 16), Unusable("o", 13, 14), Solid("o", 14, 16), Usable("s", 8, 16), Usable("v", 10, 16)],
        ..PROGRAM
    },
    // r's borrow of a ends at r's last use, so a can be changed on L17. held may
    // refer to a or to b, by choose's signature: both stay borrowed until its last
    // use.
    Program {
        id: "borrow_wording_1909",
        says: &[("a@L15-16:line", Lent("a", Either)), ("a@L19-20:line", Lent("a", Either)), ("b@L19-20:line", Lent("b", Either))],
        lines: &[ReadOnly("a", 15, 16), Solid("a", 16, 19), ReadOnly("a", 19, 20), Solid("a", 20, 23), ReadOnly("b", 19, 20), Solid("b", 20, 23)],
        ..PROGRAM
    },
    // held may refer to left or right, so both stay lent until its last use.
    // `restricted` may return a or b. write! takes dst by value here, so dst is
    // gone.
    Program {
        id: "borrow_wording_review_1909",
        says: &[
            ("left@L52-53:line", Lent("left", Either)),
            ("right@L52-53:line", Lent("right", Either)),
            ("left@L54-55:line", Lent("left", Either)),
            ("right@L55-56:line", Lent("right", Either)),
            ("left@L74-75:line", Lent("left", Either)),
            ("right@L74-75:line", Lent("right", Either)),
            ("dst@L73:dot", Moves("dst", "")),
        ],
        denies: &[("counter@L64:dot", Ends("counter", Either))],
        lines: &[
            Unusable("left", 52, 53), Unusable("right", 52, 53), Solid("left", 56, 74), Solid("right", 56, 74), Solid("left", 75, 76),
            Unusable("counter", 62, 65), Solid("counter", 65, 76), Unusable("n", 68, 69), Solid("n", 69, 76), Unusable("dst", 73, 76),
            Usable("c", 70, 76),
        ],
        ..PROGRAM
    },
    // b owns the box and is dropped at the end; println! only reads it.
    Program {
        id: "box",
        says: &[("b@L4:dot", Drops("b"))],
        denies: &[("b@L3:dot", Moves("b", ""))],
        lines: &[Usable("b", 2, 4), Notch("b", 4)],
        ..PROGRAM
    },
    // `*e` moves the String out only if the arm ran. After the join it can't be
    // used, and the end drops it only if it is still there. A new value for *f, or
    // a new Box for g, makes the variable usable again.
    Program {
        id: "box_contents_maybe_moved_join_921",
        says: &[("e@L48:dot", Anything)],
        lines: &[
            Unusable("e", 20, 48), Unusable("f", 28, 29), Solid("f", 29, 35), Unusable("g", 38, 39), Solid("g", 39, 44), Unusable("b", 47, 48),
            Usable("w", 16, 17),
        ],
        ..PROGRAM
    },
    // take(*b) moves the P out of the box. b still owns the empty box, which is
    // freed at the end; the P isn't dropped again.
    Program {
        id: "box_contents_move",
        denies: &[("b@L6:dot", Drops("b"))],
        lines: &[Unusable("b", 5, 6), Usable("b", 4, 5), Arrow("b", "take", 5)],
        ..PROGRAM
    },
    // The pattern moves the Box out of pair.0 and copies the number. take(*b) then
    // moves the String out of the box.
    Program {
        id: "box_contents_move_pattern",
        denies: &[("b@L7:dot", Drops("b"))],
        lines: &[Usable("b", 4, 5), Unusable("b", 5, 7), Unusable("pair.0", 4, 7), Usable("n", 4, 7), Usable("pair.1", 3, 7)],
        ..PROGRAM
    },
    // `let s = *b` moves the String out of the box: s owns it, and b can't be
    // read.
    Program {
        id: "box_contents_move_string",
        denies: &[("b@L5:dot", Drops("b"))],
        lines: &[Usable("b", 2, 3), Unusable("b", 3, 5), Usable("s", 3, 5), Notch("s", 5)],
        ..PROGRAM
    },
    // `*b` moves the String out to the caller, not the box; the box is freed as
    // the function ends. An i32 is copied out, so b stays whole.
    Program {
        id: "box_contents_returned_1191",
        denies: &[("b@L7:dot", Drops("b")), ("b@L26:dot", Drops("b")), ("b@L21:dot", Moves("b", ""))],
        lines: &[
            Unusable("b", 6, 7), Unusable("b", 12, 13), Unusable("b", 15, 16), Unusable("b", 18, 19), Usable("b", 21, 22), Unusable("b", 25, 26),
            Unusable("b", 32, 33), Unusable("b", 35, 36),
        ],
        ..PROGRAM
    },
    // *e was surely moved out, so writing *e drops nothing. *f may be gone, so the
    // write drops the old String only if it is still there. Both boxes are whole
    // again after it.
    Program {
        id: "box_contents_write_after_move_928",
        says: &[("f@L20:dot", Anything)],
        lines: &[Unusable("e", 10, 11), Solid("e", 11, 22), Unusable("f", 19, 20), Solid("f", 20, 22), Usable("w", 10, 22)],
        ..PROGRAM
    },
    // `*b += 1` changes the number in the box; b keeps the same box.
    Program {
        id: "box_deref_assign",
        denies: &[("b@L3:dot", Moves("b", "")), ("b@L3:dot", Drops("b"))],
        lines: &[Solid("b", 2, 5)],
        ..PROGRAM
    },
    // What id, first and holder return keeps b borrowed until its last use, also
    // in the loop and in the let-else. The for loop's hidden into_iter has no part
    // in it.
    Program {
        id: "box_deref_call_lender_1505",
        says: &[
            ("b@L27-28:line", Lent("b", Either)),
            ("b@L28-29:line", Lent("b", Either)),
            ("b@L39-40:line", Lent("b", Either)),
            ("b@L47-48:line", Lent("b", Either)),
        ],
        denies: &[("b@L31:dot", Moves("b", ""))],
        lines: &[ReadOnly("b", 27, 29), ReadOnly("b", 30, 32), Solid("b", 32, 34), Usable("b", 37, 42), Usable("b", 45, 49), Usable("b", 50, 52)],
        ..PROGRAM
    },
    // `*e` and `*e2` are moved out only if the arm runs: after the if they can't
    // be used, and the end drops a String only if it is still there.
    Program {
        id: "box_deref_move_if_no_else_905",
        lines: &[Unusable("e", 15, 20), Unusable("e2", 19, 20), Usable("w", 13, 14)],
        ..PROGRAM
    },
    // `&b` used as an &i32 borrows what is in the box, so the box stays borrowed
    // as long as the holder (p.1, t.b, u.b, r, q.1) is used.
    Program {
        id: "box_deref_reborrow_holders",
        says: &[
            ("b@L13-14:line", Lent("b", Either)),
            ("b@L20-21:line", Lent("b", Either)),
            ("c@L27-28:line", Lent("c", Either)),
            ("d@L33-34:line", Lent("d", Either)),
            ("s@L13-14:line", Lent("s", Either)),
            ("e@L39-40:line", Anything),
        ],
        lines: &[Usable("b", 12, 15), Usable("c", 26, 29), Usable("d", 32, 35), Unusable("e", 39, 40), Solid("e", 40, 42), Usable("s", 11, 15)],
        ..PROGRAM
    },
];
