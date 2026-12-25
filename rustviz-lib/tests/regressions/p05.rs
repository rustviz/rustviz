//! Programs 321 to 400 of the old tests' list.
//!
//! Each entry's comment says in one plain sentence what is true. The facts are
//! meant to hold for any right wording: line states, names, and the short
//! false statement an old test (or a trial of new texts) was about.

use crate::common::facts::{Fact::*, How::*};
use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // *b = u drops the old String and moves u in; the Box stays. After
    // *b2 = o, b2.0 has a new String, which is dropped with b2.
    Program {
        id: "box_deref_write_1345",
        says: &[("u>b@L12:arrow", Anything), ("o>b2@L18:arrow", Anything), ("b@L12:dot", Drops("*b"))],
        lines: &[Notch("b", 12), Notch("b3", 14), Notch("b4", 21), NoNotch("b2", 18), Unusable("b2.0", 16, 18), Usable("b2.0", 18, 23), Notch("b2", 23), NoNotch("o", 23)],
        ..PROGRAM
    },
    // A Box<dyn Display> is one owner; its insides are no columns.
    Program {
        id: "box_dyn",
        says: &[("b@L8:dot", Anything), ("b@L9:call", Borrows("b", Either))],
        absent_marks: &["b.0", "b.1"],
        lines: &[Usable("b", 8, 10), Notch("b", 10)],
        ..PROGRAM
    },
    // Only b.name moves out of the Box: b.tag is dropped on b's dot at scope end.
    Program {
        id: "box_field_move",
        says: &[("b.name>take@L5:arrow", Anything), ("b@L6:dot", Drops("b.tag"))],
        denies: &[("b@L6:dot", Drops("b"))],
        lines: &[Unusable("b.name", 5, 6), Notch("b", 6)],
        ..PROGRAM
    },
    // The only field moved out: emptied Box has no drop mark at scope end.
    Program {
        id: "box_field_move_all",
        says: &[("b.name>take@L5:arrow", Anything)],
        denies: &[("b@L6:dot", Drops("b"))],
        lines: &[Unusable("b", 5, 6), Unusable("b.name", 5, 6), NoNotch("b", 6)],
        ..PROGRAM
    },
    // b.name is dropped at the end only when the if body didn't move it;
    // b.tag is dropped either way on b's dot.
    Program {
        id: "box_field_move_branch",
        says: &[("b@L8-9:line", Anything), ("b@L9:dot", Drops("b.tag")), ("b.name@L9:dot", MayDrop("b.name"))],
        lines: &[Unusable("b.name", 8, 9), NoNotch("b.name", 9), Notch("b", 9)],
        ..PROGRAM
    },
    // The same for a Box parameter: emptied Box has no drop mark at scope end.
    Program {
        id: "box_field_move_param",
        says: &[("b.name>take@L4:arrow", Anything)],
        denies: &[("b@L5:dot", Drops("b"))],
        lines: &[Arrow("b.name", "take", 4), Unusable("b", 4, 5), NoNotch("b.name", 5), NoNotch("b", 5)],
        ..PROGRAM
    },
    // push writes to the String through the reference in the Box: k1 needn't
    // be mut. The borrow goes with the Box, and dropping the Box leaves the
    // String alone. A Box isn't Copy: len gets no copy of k3.
    Program {
        id: "box_holds_mut_ref_1282",
        says: &[("k1@L14:call", Anything), ("k4>k5@L38:arrow", Anything)],
        lines: &[Unusable("s1", 12, 15), Usable("s1", 15, 16), Usable("s2", 22, 24), ReadOnly("s3", 29, 30), Unusable("s4", 36, 39), Unusable("s6", 46, 48), Unusable("s8", 66, 68), Notch("k1", 16), Notch("k5", 41), NoNotch("k4", 41), Notch("k7", 59)],
        ..PROGRAM
    },
    // On each pass n.next moves back to cur; n.val is dropped on its own column,
    // and the emptied Box n has no drop mark.
    Program {
        id: "box_list_while_let_2018",
        says: &[("n.next>cur@L10:arrow", Anything)],
        denies: &[("n@L11:dot", Drops("n"))],
        lines: &[Unusable("cur", 8, 10), Usable("cur", 10, 12), Usable("n.val", 8, 11), NoNotch("n", 11), Notch("n.val", 11), NoNotch("cur", 10), NoNotch("cur", 12)],
        ..PROGRAM
    },
    // Without other fields the emptied Box has no drop mark on each pass.
    Program {
        id: "box_list_while_let_link_only_2018",
        says: &[("n.next>cur@L6:arrow", Anything)],
        denies: &[("n@L7:dot", Drops("n"))],
        lines: &[Unusable("cur", 5, 6), Usable("cur", 6, 8), Unusable("n", 6, 7), NoNotch("cur", 6), NoNotch("n", 7)],
        ..PROGRAM
    },
    // The String may have moved out of the Box: conditional drop at scope end.
    Program {
        id: "box_maybe_moved_branch",
        says: &[("b>take@L11:arrow", Anything), ("b@L14-15:line", Anything), ("b@L15:dot", MayDrop("b"))],
        denies: &[("b@L15:dot", Drops("b"))],
        lines: &[Unusable("b", 14, 15), Usable("b", 8, 10)],
        ..PROGRAM
    },
    // A pattern on *b2 moves the String and copies the i32. What the pattern
    // leaves in the Box (bp.b) is dropped by name on bp's dot.
    Program {
        id: "box_partial_move_890",
        says: &[("b2.0>s@L22:arrow", Anything), ("b2.1>n@L22:arrow", Anything), ("bo.pair.0>s3@L38:arrow", Anything), ("bp@L40:dot", Drops("bp.b"))],
        denies: &[("b2@L40:dot", Drops("b2"))],
        lines: &[Usable("b2.1", 21, 40), Unusable("b2.0", 22, 40), Unusable("b4", 34, 40), Usable("bo.k", 37, 40), Notch("bp", 40), NoNotch("b2.1", 40), NoNotch("b2", 40)],
        ..PROGRAM
    },
    // The same in if let and match: both arms move b3.0, so it is gone after L26.
    Program {
        id: "box_partial_move_match_892",
        says: &[("b7.0>s7@L13:arrow", Anything), ("b7.1>n7@L13:arrow", Anything), ("bq.a>r@L34:arrow", Anything), ("bp@L37:dot", Drops("bp.b"))],
        denies: &[("b7@L37:dot", Drops("b7")), ("b7.0@L37:dot", Drops("b7.0")), ("b2.0@L37:dot", Drops("b2.0")), ("b3.0@L37:dot", Drops("b3.0"))],
        lines: &[Usable("b7.1", 12, 37), Unusable("b3.0", 26, 37), Notch("bp", 37), Notch("bq.a", 37), NoNotch("r", 36), NoNotch("b7", 37)],
        ..PROGRAM
    },
    // After s2 = bm.0, *bm = (..) fills the Box again: the new String is
    // dropped with bm. Of bp's old value only bp.b was left to drop on L34.
    Program {
        id: "box_payload_reassign_893",
        says: &[("o>b2@L24:arrow", Anything)],
        lines: &[Unusable("bm.0", 17, 18), Usable("bm.0", 18, 36), Usable("bp.b", 32, 36), NoNotch("bm", 18), NoNotch("bp.a", 34), Notch("bp.b", 34), Notch("bm", 36), Notch("bm.0", 36), Notch("b2.0", 36), Notch("b3.0", 36), Notch("bp.a", 36), NoNotch("o", 36)],
        ..PROGRAM
    },
    // Every way moves b1.0 (alone, or with *b1), so emptied b1 has no drop mark
    // at scope end. In b2's match the _ arm moves nothing: b2.0 may be left.
    Program {
        id: "box_payload_whole_move_898",
        says: &[("b1>x@L13:arrow", Anything), ("b1.0>s@L12:arrow", Anything), ("b4>take@L38:arrow", Anything)],
        denies: &[("b1@L40:dot", Drops("b1")), ("b1.0@L40:dot", Drops("b1.0")), ("b3.0@L40:dot", Drops("b3.0")), ("b4.0@L40:dot", Drops("b4.0"))],
        lines: &[Unusable("b1.0", 14, 40), Unusable("b1", 14, 40), Unusable("b1.1", 14, 40), Unusable("b2.0", 21, 40), NoNotch("b2.0", 40), NoNotch("b1", 40)],
        ..PROGRAM
    },
    // **rb = .. replaces the String in bx's Box and drops the old String; bx
    // keeps its Box.
    Program {
        id: "box_payload_write_through_ref_941",
        says: &[("rb@L16:dot", Anything), ("p@L10:dot", Anything)],
        lines: &[Unusable("bx", 15, 16), Solid("bx", 16, 28), Unusable("cx", 20, 22), Usable("cx", 22, 28), Unusable("rc", 21, 22), Notch("bx", 28), NoNotch("rb", 28)],
        ..PROGRAM
    },
    // P needs no drop, so nothing depends on the way taken: both Boxes are dropped.
    Program {
        id: "box_plain_contents_scope_end_929",
        says: &[("b>take@L15:arrow", Anything), ("b@L23-24:line", Anything)],
        lines: &[Unusable("b", 17, 24), Unusable("c", 23, 24), NoNotch("_p", 9)],
        ..PROGRAM
    },
    // After the branch f has either its emptied Box or a new, full one; b has
    // either its emptied Box or nothing.
    Program {
        id: "box_rebox_branch_1220",
        says: &[("f>_s@L17:arrow", Anything), ("b>drop@L11:arrow", Drops("b"))],
        lines: &[Unusable("b", 12, 13), NoNotch("b", 13), Unusable("f", 21, 22), Unusable("g", 37, 38), NoNotch("g", 38), Unusable("j", 45, 46), Usable("j", 46, 48), Notch("j", 48)],
        ..PROGRAM
    },
    // The String moves out of the old Box into the new one; the old, empty Box
    // is dropped at the assignment.
    Program {
        id: "box_rebox_contents_1423",
        says: &[("b>Box::new@L6:arrow", Anything)],
        denies: &[("s@L9:dot", Drops("s"))],
        lines: &[Usable("b", 5, 9), Unusable("s", 5, 9), Notch("b", 9), NoNotch("s", 9)],
        ..PROGRAM
    },
    // The new Box is whole again: moved away (a, d), nothing is left at the
    // end; emptied again (b), no drop mark at scope end; f may have its String.
    Program {
        id: "box_reboxed_after_deref_move_1145",
        says: &[("a>_s@L13:arrow", Anything), ("d>e@L29:arrow", Anything)],
        denies: &[("b@L23:dot", Drops("b"))],
        lines: &[NoNotch("a", 16), NoNotch("b", 23), NoNotch("d", 31), Notch("e", 31), Unusable("f", 39, 40), Usable("g", 45, 47), Notch("g", 47)],
        ..PROGRAM
    },
    // A Box<String> is one owner, not the fields inside the type Box.
    Program {
        id: "box_string",
        says: &[("Box::new>b@L7:arrow", Anything), ("b@L8:call", Borrows("b", Either))],
        absent_marks: &["b.0", "b.1"],
        lines: &[Usable("b", 7, 9), Notch("b", 9)],
        ..PROGRAM
    },
    // take owns the Box after L4 and drops it; main's b has nothing left at its end.
    Program {
        id: "box_whole_move",
        says: &[("b>take@L4:arrow", Anything), ("b@L1:dot", Drops("b"))],
        denies: &[("b@L5:dot", Drops("b"))],
        lines: &[Usable("b", 3, 4), Unusable("b", 4, 5), Notch("b", 1), NoNotch("b", 5)],
        ..PROGRAM
    },
    // Each *b = .. in a condition drops the old String, as anywhere else. The
    // truth for L18: k += 1 changes k; k had a value before.
    Program {
        id: "edition2024/box_write_in_condition_1391",
        note: "k += 1 is told like a first value: \"k now holds an i32\"",
        lines: &[Notch("b", 8), Notch("b", 13), NoNotch("a", 21), Solid("b", 7, 24), Notch("b", 24)],
        ..PROGRAM
    },
    // The Token may have left b; old's Token surely left it, so L16 drops no
    // Token. A Box of a Token has no memory of its own to give back.
    Program {
        id: "box_zst_drop_1608",
        says: &[("b>_t@L9:arrow", Anything), ("old>moved@L15:arrow", Anything), ("b@L10-11:line", Anything)],
        denies: &[("old@L16:dot", Drops("Token")), ("b@L11:dot", Drops("Token"))],
        lines: &[Unusable("b", 10, 11), Unusable("old", 15, 16), Usable("old", 16, 18), NoNotch("old", 19), Notch("_t", 10)],
        ..PROGRAM
    },
    // A boxed closure keeps what it borrows until the Box is dropped, not
    // until its last call. The closure on L54 borrows *r; it copies nothing.
    Program {
        id: "boxed_closure_borrow_1104",
        lines: &[ReadOnly("s", 28, 32), ReadOnly("t", 36, 38), Solid("t", 38, 41), Usable("r", 53, 54), Notch("g", 32), NoNotch("h", 41)],
        ..PROGRAM
    },
    // The same through a reference: w can change only after drop(d).
    Program {
        id: "boxed_closure_drop_1107",
        says: &[("d>drop@L31:arrow", Anything)],
        lines: &[ReadOnly("v", 12, 16), ReadOnly("w", 28, 31), Solid("w", 31, 34), Notch("m", 16), Notch("n", 24), NoNotch("d", 34)],
        ..PROGRAM
    },
    // x refers into t only when the if body ran; else it is the literal. Rust
    // keeps t borrowed until L6 either way.
    Program {
        id: "branch_call_ref_if",
        says: &[("first_word>x@L5:arrow", Anything)],
        lines: &[ReadOnly("t", 5, 6), Usable("x", 5, 6), Arrow("first_word", "x", 5), NoNotch("x", 7), Notch("t", 7)],
        ..PROGRAM
    },
    // Each arm borrows its own String; Rust keeps both borrowed until L11.
    Program {
        id: "branch_call_ref_match",
        says: &[("a@L8:dot", Borrows("a", Either))],
        lines: &[Arrow("first_word", "w", 8), Arrow("first_word", "w", 9), ReadOnly("a", 10, 11), ReadOnly("b", 10, 11), Usable("a", 11, 13), Usable("b", 11, 13)],
        ..PROGRAM
    },
    // f refers into v or to the constant 0; t into s or to the literal.
    Program {
        id: "branch_call_ref_method",
        lines: &[ReadOnly("v", 4, 6), ReadOnly("s", 5, 6), Usable("f", 4, 6), NoNotch("f", 7), NoNotch("t", 7)],
        ..PROGRAM
    },
    // When c is true, s moves away while r already refers to t; so after the
    // if s may be gone, and r refers to s or to t.
    Program {
        id: "branch_dead_loan_move_1178",
        says: &[("s>m@L11:arrow", Anything), ("u>drop@L22:arrow", Anything)],
        denies: &[("s@L15:dot", Drops("s"))],
        lines: &[Unusable("s", 13, 15), Unusable("u", 23, 25), NoNotch("s", 15), NoNotch("u", 25), Notch("t", 15), Usable("r", 13, 14)],
        ..PROGRAM
    },
    // Each reference taken out of the branch's value may refer to either
    // String, so Rust keeps both borrowed. When Some(y) fails, there is no y.
    Program {
        id: "branch_destructure_lenders_1405",
        lines: &[Arrow("s1", "a", 11), Arrow("s2", "a", 11), Arrow("t2", "b", 16), ReadOnly("s1", 11, 12), ReadOnly("s2", 11, 12), ReadOnly("w1", 32, 33), ReadOnly("h2", 37, 38), Usable("k", 16, 39)],
        ..PROGRAM
    },
    // The temporary is made on one way only and dropped only there. r refers
    // to it or to s. n, from a pattern, can be used in its own arm.
    Program {
        id: "branch_extended_temp_1397",
        denies: &[("n@L58-60:line", NoUse("n"))],
        lines: &[NoNotch("(temporary)", 32), NoNotch("(temporary)", 44), NoNotch("(temporary)", 197), Unusable("(temporary)", 31, 32), Arrow("s", "r", 30), Usable("n", 58, 60), ReadOnly("s", 42, 43), Unusable("s", 234, 236), NoNotch("s", 236)],
        ..PROGRAM
    },
    // A holder borrows on the ways that put a reference in it; Rust counts
    // each such borrow until the holder's last use.
    Program {
        id: "branch_holder_1435",
        says: &[("s@L35:dot", Borrows("s", Shared)), ("u@L37:dot", Borrows("u", Shared))],
        lines: &[Arrow("s", "a", 27), Arrow("u", "a", 27), Arrow("vec!", "v", 35), Arrow("vec!", "v", 37), ReadOnly("s", 20, 21), ReadOnly("u", 48, 49), ReadOnly("s", 125, 126), Usable("s", 126, 127), Notch("v", 40), NoNotch("t", 22)],
        ..PROGRAM
    },
    // Both Strings stay borrowed until the holder's last use. d.a refers to m1
    // on one way and to s2 on the other. The truth for L49: this is the else
    // if body; the else body gives None.
    Program {
        id: "branch_holder_lenders_1404",
        note: "the else if body is called the else arm",
        lines: &[ReadOnly("s1", 13, 14), ReadOnly("s2", 13, 14), ReadOnly("t1", 18, 19), ReadOnly("m1", 35, 36), ReadOnly("s2", 35, 36), Unusable("p1", 57, 58), Usable("p1", 60, 66), Usable("p2", 60, 66), Notch("v", 66), NoNotch("o", 66)],
        ..PROGRAM
    },
    // s is readable, not changeable, only from L11 to L12: the text on that
    // stretch is another than above and below it.
    Program {
        id: "branch_hover_per_segment",
        says: &[("s>r@L11:arrow", Anything), ("s@L11-12:line", Anything)],
        lines: &[Usable("s", 7, 18), ReadOnly("s", 11, 12), Usable("r", 11, 12), Unusable("r", 12, 14), Notch("s", 18), NoNotch("r", 14)],
        ..PROGRAM
    },
    // v stays borrowed until maybe's last use. r3 is never used, so s2 is free
    // on L28. m borrowed s mutably; r only reads through m, and keeps that borrow.
    Program {
        id: "branch_legs_table_review_1866",
        says: &[("v@L12:call", Borrows("v", Either))],
        denies: &[("s2@L28-29:line", Lent("s2", Either)), ("x@L42-44:line", Lent("x", Either))],
        lines: &[Usable("s2", 27, 29), ReadOnly("v", 10, 18), Unusable("s2", 24, 26), Unusable("s2", 29, 30), Unusable("x", 46, 47), Unusable("s", 57, 61), ReadOnly("m", 58, 61), Arrow("r", "_r2", 61)],
        ..PROGRAM
    },
    // Each branch's own reference is copied out; the borrows last until the
    // copy's last use, not until r, r1, p, q or t goes out of scope.
    Program {
        id: "branch_local_ref_value_1453",
        absent_marks: &["r>s", "r1>s", "r2>s", "p>s", "q>s", "t>s"],
        lines: &[Arrow("s1", "r", 12), Arrow("s2", "r₂", 16), Arrow("r", "y", 13), ReadOnly("s1", 19, 20), ReadOnly("s2", 19, 20), ReadOnly("s1", 42, 43), ReadOnly("s2", 63, 64), Usable("s1", 7, 65), NoNotch("y", 65)],
        ..PROGRAM
    },
    // Lent on one way and moved on the other: s, t and w can't be used after
    // the branches, also once r's last use is over. Only the new value on L36
    // brings w back.
    Program {
        id: "branch_mut_lend_move_1132",
        says: &[("s>drop@L11:arrow", Drops("s")), ("w@L36:dot", Anything)],
        denies: &[("s@L14:dot", Drops("s")), ("w@L36:dot", Drops("w"))],
        lines: &[Unusable("s", 12, 14), Unusable("s", 13, 14), NoNotch("s", 14), Unusable("t", 23, 25), NoNotch("t", 25), Unusable("w", 34, 36), NoNotch("w", 36), Solid("w", 36, 38), Notch("w", 38)],
        ..PROGRAM
    },
    // As in branch_call_ref_if: t stays borrowed until L6, and x may be the literal.
    Program {
        id: "branch_ref_bracket_if",
        lines: &[ReadOnly("t", 5, 6), Usable("x", 5, 6), Usable("t", 6, 7), Notch("t", 7)],
        ..PROGRAM
    },
    // r refers to a or to b, and Rust keeps both borrowed until r's last use.
    Program {
        id: "branch_ref_if_addr",
        says: &[("a@L4:call", Borrows("a", Either))],
        lines: &[Arrow("a", "r", 4), Arrow("b", "r", 4), Arrow("r", "a", 5), Arrow("r", "b", 5), ReadOnly("a", 4, 5), ReadOnly("b", 4, 5), Usable("a", 5, 6), Usable("b", 5, 6)],
        ..PROGRAM
    },
    // The branch's own variable moves its String into the let's variable, so
    // its end drops nothing. Until then x and d can be used in their branch.
    // y always matches, so h is never moved and L22 drops it.
    Program {
        id: "branch_value_local_994",
        says: &[
            ("x>v@L10:arrow", Anything),
            ("y>w@L20:arrow", Anything),
            ("z>u@L27:arrow", Anything),
            ("s>t@L36:arrow", Anything),
            ("k₂>m@L48:arrow", Anything),
            ("d>cnt@L60:arrow", Anything),
        ],
        denies: &[("x@L9-10:line", NoUse("x")), ("d@L59-60:line", NoUse("d")), ("d@L60-61:line", NoUse("d")), ("x@L11:dot", Drops("x"))],
        lines: &[Usable("x", 9, 10), Usable("d", 59, 61), NoNotch("x", 11), NoNotch("z", 28), NoNotch("k₂", 49), Unusable("h", 20, 22), Notch("h", 22), NoNotch("k", 54), NoNotch("g", 15), NoNotch("q", 40), Usable("cnt", 63, 65)],
        ..PROGRAM
    },
    // Only the pass that breaks moves the field out; there the rest is dropped.
    // Every other pass drops the whole value at the end of the body. The truth
    // for L59-61: p.name can still be used on L60 and L61.
    Program {
        id: "break_field_out_1280",
        note: "p.name's use is told as ending before L60",
        denies: &[("b@L60:dot", Gets("b"))],
        lines: &[Notch("l", 15), Notch("k", 23), NoNotch("k", 22), NoNotch("p", 59), Notch("p.name", 61), NoNotch("b", 60), Notch("j", 70), Notch("b", 85), Usable("p.name", 57, 61), NoNotch("r", 17)],
        ..PROGRAM
    },
    // _guard's drop ends its borrow of text. text may have moved on the way
    // to L35, so it is dropped there only if it is still there.
    Program {
        id: "break_join_boundaries_1966",
        note: "the drawing and rustc disagree there; the lines\' author has it",
        says: &[("text@L16-17:line", NoUse("text")), ("text>drop@L28:arrow", Drops("text"))],
        denies: &[("text@L35:dot", Drops("text"))],
        lines: &[Notch("_guard", 17), Unusable("text", 34, 35), NoNotch("text", 35), Solid("text", 38, 52), NoNotch("text", 53)],
        ..PROGRAM
    },
    // A pass that doesn't break moves k into take, so nothing is left at the
    // end of the body; m may be left there. k isn't mut: it never gets a new
    // value. The truth for L10: n += 1 changes n.
    Program {
        id: "break_out_after_move_1156",
        note: "n += 1 is told like a first value: \"n now holds an i32\"",
        says: &[("k>found@L13:arrow", Anything), ("k>take@L15:arrow", Anything), ("q>drop@L57:arrow", Drops("q"))],
        denies: &[("k@L16:dot", Drops("k")), ("q@L58:dot", Drops("q")), ("k@L15:dot", Gets("k")), ("q@L57:dot", Gets("q"))],
        lines: &[Usable("k", 14, 15), NoNotch("k", 16), Unusable("m", 30, 31), NoNotch("m", 31), Notch("p", 44), NoNotch("p", 42), NoNotch("q", 58), NoNotch("r", 70), Notch("found", 18), Solid("n", 8, 18)],
        ..PROGRAM
    },
    // The return on L21 leaves the function in the first pass, so v and g are
    // dropped there once, not on each pass. What a loop always leaves by its
    // return is dropped on that line; the closing line has no dot for it.
    Program {
        id: "breakless_loop_return_1041",
        says: &[("t@L12:dot", Drops("t")), ("g@L12:dot", Drops("g")), ("a@L35:dot", Drops("a")), ("v>the loop@L63:arrow", Anything)],
        denies: &[("t@L12:dot", NoDrop("t"))],
        absent_marks: &["t@L13", "g@L14", "a@L36", "a@L37", "u@L82", "u@L84"],
        lines: &[Notch("g", 12), Notch("t", 12), Notch("v", 21), Notch("g", 21), Notch("g", 23), Notch("a", 35), Notch("the temporary String", 35), Notch("b", 46), Notch("b", 49), Notch("h", 55), Notch("h", 59), Notch("e", 72), Notch("f", 84), ReadOnly("v", 20, 21)],
        ..PROGRAM
    },
    // largest refers into list's elements; only when item is larger does it
    // take item's reference. result keeps number_list borrowed until L14.
    Program {
        id: "book/c10_01_largest_generic",
        says: &[("item>largest@L5:arrow", Anything), ("largest>result@L13:arrow", Anything)],
        lines: &[Arrow("item", "largest", 5), Arrow("largest", "caller", 8), ReadOnly("number_list", 13, 14), Usable("list", 1, 3), Usable("largest", 2, 8), Notch("number_list", 15), NoNotch("list", 9)],
        ..PROGRAM
    },
    // format! only borrows the two fields. summarize's String is a temporary
    // value, dropped at the end of L18; t is dropped on L19.
    Program {
        id: "book/c10_03_trait_impl",
        says: &[
            ("self.username@L12:dot", Borrows("self.username", Either)),
            ("self.content@L12:dot", Borrows("self.content", Either)),
            ("t@L18:call", Borrows("t", Either)),
            ("the temporary String@L18:dot", Drops("the temporary String")),
        ],
        denies: &[("self.username@L12:dot", Moves("self.username", ""))],
        lines: &[Notch("the temporary String", 18), Notch("t", 19), Usable("t", 17, 19), NoNotch("self", 13)],
        ..PROGRAM
    },
    // The result may come from x or from y, so by the signature result refers
    // to string1's text or to the literal; only string1 is borrowed for it.
    Program {
        id: "book/c10_06_longest",
        says: &[("longest>result@L8:arrow", Anything), ("string1@L8:dot", Borrows("string1", Shared))],
        absent_marks: &["result>string2", "as_str>longest"],
        lines: &[Arrow("x", "caller", 2), Arrow("y", "caller", 2), Arrow("longest", "result", 8), ReadOnly("string1", 8, 9), Usable("string2", 7, 8), Notch("string1", 10), NoNotch("string2", 10)],
        ..PROGRAM
    },
    // The result may refer to either String: both stay borrowed until L10.
    Program {
        id: "book/c10_07_longest_inner_scope",
        says: &[("result@L9:dot", Anything), ("string1@L9:dot", Borrows("string1", Shared)), ("string2@L9:dot", Borrows("string2", Shared))],
        lines: &[Arrow("longest", "result", 9), ReadOnly("string1", 9, 10), ReadOnly("string2", 9, 10), Notch("string2", 11), Notch("string1", 12), Usable("string1", 10, 12)],
        ..PROGRAM
    },
    // show takes a String the first time and a copy of an i32 the second: a T
    // may have nothing to drop.
    Program {
        id: "book/c10_08_generic_by_value",
        says: &[("s>show@L9:arrow", Anything), ("n>show@L11:arrow", Anything)],
        denies: &[("n@L11:dot", NoUse("n"))],
        lines: &[Unusable("s", 9, 13), Usable("n", 10, 13), NoNotch("s", 13), NoNotch("n", 13)],
        ..PROGRAM
    },
    // Calling add_one borrows it for the call; y gets what the call returns.
    Program {
        id: "book/c13_01_closure_param",
        says: &[("the call>y@L3:arrow", Anything), ("add_one@L2:dot", Anything)],
        lines: &[Usable("add_one", 2, 5), Usable("y", 3, 5), NoNotch("add_one", 5)],
        ..PROGRAM
    },
    // s moves into the closure, f moves into its one call, and the call gives
    // the String to t, which drops it.
    Program {
        id: "book/c13_02_fnonce_move_return",
        says: &[("s>f@L3:arrow", Anything), ("the call>t@L4:arrow", Anything), ("f@L3-4:line", Anything), ("f@L4:dot", NoUse("f"))],
        lines: &[Unusable("s", 3, 6), Unusable("f", 4, 6), Usable("t", 4, 6), Notch("t", 6), NoNotch("s", 6), NoNotch("f", 6)],
        ..PROGRAM
    },
    // The closure holds a mutable reference to count until inc's last call;
    // each call changes inc's state, so inc is mut.
    Program {
        id: "book/c13_03_fnmut_counter",
        says: &[("inc@L3:dot", Anything)],
        lines: &[Unusable("count", 3, 5), Solid("count", 5, 7), Usable("inc", 3, 5), Arrow("count", "inc", 3), Arrow("inc", "count", 5), NoNotch("inc", 7)],
        ..PROGRAM
    },
    // list moves into the closure that the new thread gets, and is dropped there.
    Program {
        id: "book/c13_04_thread_spawn_move",
        says: &[("list>thread::spawn@L5:arrow", Anything), ("list@L5:dot", NoUse("list"))],
        lines: &[Arrow("list", "thread::spawn", 5), Unusable("list", 5, 8), NoNotch("list", 8)],
        ..PROGRAM
    },
    // apply gets a closure that borrows k. An F may have nothing to drop.
    Program {
        id: "book/c13_05_closure_to_fn",
        says: &[("k@L7:dot", Anything), ("apply>r@L7:arrow", Anything)],
        lines: &[Usable("k", 6, 9), Usable("r", 7, 9), NoNotch("k", 9)],
        ..PROGRAM
    },
    // iter only borrows v1; collect makes a new Vec for v2. assert_eq!'s own
    // Vec is dropped on L4, not v1 or v2.
    Program {
        id: "book/c13_06_iter_map_collect",
        says: &[("v1@L3:call", Anything), ("collect>v2@L3:arrow", Anything), ("v2@L4:dot", Borrows("v2", Either))],
        denies: &[("v2@L4:dot", Drops("v2"))],
        absent_marks: &["map>collect"],
        lines: &[Usable("v1", 2, 6), Usable("v2", 3, 6), Notch("v1", 6), Notch("v2", 6), NoNotch("v2", 4)],
        ..PROGRAM
    },
    // The loop keeps v borrowed mutably until it ends. Each x refers to an
    // element of v, and *x *= 2 changes that element.
    Program {
        id: "book/c13_08_iter_mut",
        says: &[("v@L3:call", Anything)],
        denies: &[("x@L4:dot", Ends("v", Either))],
        lines: &[Unusable("v", 3, 5), Solid("v", 5, 7), Usable("x", 3, 4), Notch("v", 7), NoNotch("x", 5)],
        ..PROGRAM
    },
    // next borrows v1_iter mutably for each call. v1 stays borrowed
    // immutably by v1_iter until its last use on L5.
    Program {
        id: "book/c13_10_iter_next",
        says: &[("v1_iter@L4:call", Borrows("v1_iter", Either)), ("v1@L3:call", Anything)],
        absent_marks: &["v1_iter>v1@L4"],
        lines: &[ReadOnly("v1", 3, 5), Usable("v1", 5, 6), Usable("v1_iter", 3, 5), Notch("v1", 6)],
        ..PROGRAM
    },
    // sort_by_key borrows list, and the closure passed to it borrows the
    // counter, both mutably and both until L7.
    Program {
        id: "book/c13_11_sort_by_key_fnmut",
        says: &[
            ("list@L4:dot", Anything),
            ("num_sort_operations@L4:call", Borrows("num_sort_operations", Either)),
            ("r>caller@L6:arrow", Anything),
        ],
        lines: &[Unusable("list", 4, 7), Unusable("num_sort_operations", 4, 7), Solid("list", 7, 9), Solid("num_sort_operations", 7, 9)],
        ..PROGRAM
    },
    // assert_eq! reads *y through y; it gets no copy of y. y keeps x borrowed
    // until then, and x can be read all the time.
    Program {
        id: "book/c15_03_ref_deref",
        says: &[("x@L4:dot", Anything)],
        lines: &[Arrow("x", "y", 3), Arrow("y", "x", 5), ReadOnly("x", 3, 5), Usable("x", 2, 6), Usable("y", 3, 5)],
        ..PROGRAM
    },
    // hello(&m) borrows m, and Rust gets the &str through MyBox's deref.
    // deref returns a reference into self.0.
    Program {
        id: "book/c15_04_mybox_deref_coercion",
        says: &[("m@L18:call", Anything), ("self.0>caller@L8:arrow", Anything)],
        lines: &[Arrow("self.0", "caller", 8), Usable("m", 17, 19), Notch("m", 19), NoNotch("self", 9)],
        ..PROGRAM
    },
    // borrow_mut and borrow only borrow c immutably; c needn't be mut. The
    // guard each returns is a temporary value, dropped on the same line.
    Program {
        id: "book/c15_07_refcell_borrow_mut",
        says: &[("c@L5:call", Anything), ("c@L6:call", Anything), ("the temporary RefMut<'_, Vec<i32>>@L5:dot", Anything)],
        lines: &[Usable("c", 4, 7), Notch("the temporary RefMut<'_, Vec<i32>>", 5), Notch("c", 7), NoNotch("c", 5)],
        ..PROGRAM
    },
    // clone makes a second Rc for the same RefCell. The write on L7 goes
    // through a temporary RefMut and drops no Rc.
    Program {
        id: "book/c15_08_rc_refcell",
        says: &[("value@L6:call", Anything), ("Rc::clone>a@L6:arrow", Anything), ("the temporary RefMut<'_, i32>@L7:dot", Anything)],
        lines: &[Usable("value", 5, 9), Usable("a", 6, 9), Notch("the temporary RefMut<'_, i32>", 7), Notch("value", 9), Notch("a", 9), NoNotch("value", 7)],
        ..PROGRAM
    },
    // A tuple of numbers is copied: p can still be used, and nothing is dropped.
    Program {
        id: "book/c4_02_copy_tuple",
        says: &[("p>q@L3:arrow", Anything)],
        lines: &[Usable("p", 2, 5), Usable("q", 3, 5), NoNotch("p", 5), NoNotch("q", 5)],
        ..PROGRAM
    },
    // s1's String moves to s2, so only s2 drops one.
    Program {
        id: "book/c4_04_move_let_plain",
        says: &[("s1>s2@L3:arrow", Anything), ("s1@L3:dot", NoUse("s1"))],
        denies: &[("s1@L5:dot", Drops("s1"))],
        lines: &[Usable("s1", 2, 3), Unusable("s1", 3, 5), Usable("s2", 3, 5), Notch("s2", 5), NoNotch("s1", 5)],
        ..PROGRAM
    },
    // The caller gets a copy of i, or what s.len() returns. s is borrowed all
    // the time: its line runs past the return to L8.
    Program {
        id: "book/c4_07_first_word_loop",
        says: &[("i>caller@L5:arrow", Anything), ("s@L13:call", Anything), ("i@L3-4:line", Anything), ("item@L3-4:line", Anything)],
        denies: &[("word@L13:dot", Borrows("word", Either))],
        lines: &[Usable("s", 1, 8), Usable("bytes", 2, 3), Usable("i", 3, 5), Usable("item", 3, 5), Usable("s", 12, 15), Notch("s", 15), NoNotch("i", 5), NoNotch("bytes", 9)],
        ..PROGRAM
    },
    // Both returns give a reference into s, so word keeps my_string borrowed
    // until L14. i is only read for the index.
    Program {
        id: "book/c4_09_first_word_str",
        says: &[("s@L5:dot", Borrows("*s", Shared)), ("s@L8:dot", Borrows("*s", Shared)), ("first_word>word@L13:arrow", Anything), ("i>[]@L5:arrow", Anything)],
        lines: &[Arrow("[]", "caller", 5), Arrow("[]", "caller", 8), Usable("s", 1, 8), ReadOnly("my_string", 13, 14), Usable("word", 13, 14), Notch("my_string", 15), NoNotch("word", 15)],
        ..PROGRAM
    },
    // s and t both refer to the literal: no variable is borrowed, no borrow ends.
    Program {
        id: "book/c4_10_str_literal_copy",
        says: &[("s>t@L3:arrow", Anything)],
        denies: &[("s@L3:dot", NoUse("s"))],
        absent_marks: &["t>s"],
        lines: &[Usable("s", 2, 4), Usable("t", 3, 4), NoNotch("s", 5), NoNotch("t", 5)],
        ..PROGRAM
    },
    // s's first String moves into takes, so L8 has nothing to drop; s then
    // owns a new String.
    Program {
        id: "book/c4_12_move_then_reassign",
        says: &[("s>takes@L7:arrow", Anything), ("s@L7:dot", NoUse("s")), ("s@L8:dot", Anything)],
        denies: &[("s@L8:dot", Drops("s"))],
        lines: &[Unusable("s", 7, 8), NoNotch("s", 8), Solid("s", 8, 10), Notch("s", 10), Notch("s", 3)],
        ..PROGRAM
    },
    // Only p.name moves: p.age stays usable, p as a whole doesn't, and
    // nothing of p needs a drop.
    Program {
        id: "book/c4_14_partial_move_field",
        says: &[("p.name>n@L8:arrow", Anything), ("p@L9-10:line", Anything)],
        denies: &[("p@L10:dot", Drops("Person"))],
        lines: &[Unusable("p.name", 8, 10), Usable("p.age", 7, 10), Notch("n", 10), NoNotch("p", 10), NoNotch("p.age", 10)],
        ..PROGRAM
    },
    // user1 and its fields have values from L14 on, when the struct is
    // complete, not from the line on which each field is written.
    Program {
        id: "book/c5_01_struct_field_read",
        says: &[("String::from>user1.username@L11:arrow", Anything), ("user1@L14:dot", Anything)],
        lines: &[Unusable("user1.active", 10, 14), Unusable("user1.username", 11, 14), Usable("user1", 14, 16), Usable("user1.active", 14, 16), Notch("user1", 16), Notch("user1.username", 16), NoNotch("user1.active", 16)],
        ..PROGRAM
    },
    // The new String replaces only user1.email's old one, which is dropped on L11.
    Program {
        id: "book/c5_02_struct_field_assign",
        says: &[("String::from>user1.email@L11:arrow", Anything), ("user1.email@L11:dot", Anything)],
        denies: &[("user1.email@L11:dot", NoDrop("user1.email")), ("user1.email@L11:dot", Drops("User"))],
        lines: &[Notch("user1.email", 11), Solid("user1.email", 10, 13), Usable("user1", 10, 13), Usable("user1.username", 10, 13), Notch("user1", 13)],
        ..PROGRAM
    },
    // Both parameters move into the User that the caller gets.
    Program {
        id: "book/c5_03_build_user_shorthand",
        says: &[("username>caller@L10:arrow", Anything), ("email>caller@L11:arrow", Anything), ("build_user>u@L16:arrow", Anything)],
        denies: &[("username@L10:dot", Drops("username"))],
        lines: &[Arrow("username", "caller", 10), Arrow("email", "caller", 11), Unusable("username", 10, 13), Unusable("email", 11, 13), Usable("u", 16, 18), Notch("u", 18), NoNotch("username", 13)],
        ..PROGRAM
    },
    // ..user1 copies active and moves username; user1.email stays and is
    // dropped with user1.
    Program {
        id: "book/c5_04_struct_update",
        says: &[
            ("user1.username>user2.username@L14:arrow", Anything),
            ("user1.active>user2.active@L14:arrow", Anything),
            ("user1@L18:dot", Anything),
        ],
        denies: &[("user1.active@L16:dot", NoUse("user1.active"))],
        absent_marks: &["user1.email>user2.email"],
        lines: &[Unusable("user1.username", 16, 18), Usable("user1.active", 12, 18), Usable("user1.email", 12, 18), Notch("user1.email", 18), Notch("user2", 18), NoNotch("user1.active", 18)],
        ..PROGRAM
    },
    // p moves into into_name as self, and self.name moves out to the caller,
    // so neither drops anything.
    Program {
        id: "book/c5_07_method_self_consume",
        says: &[("p>into_name@L13:arrow", Anything), ("self.name>caller@L7:arrow", Anything)],
        denies: &[("self@L8:dot", Drops("Person"))],
        lines: &[Usable("self.name", 6, 7), Unusable("p", 13, 15), Unusable("self", 7, 8), NoNotch("self", 8), NoNotch("p", 15), Notch("n", 15)],
        ..PROGRAM
    },
    // size is copied twice, once for each field of the Rectangle.
    Program {
        id: "book/c5_08_assoc_fn_square",
        says: &[("size>caller@L8:arrow", Anything)],
        denies: &[("size@L8:dot", NoUse("size"))],
        lines: &[Arrow("size", "caller", 8), Usable("size", 7, 9), Usable("sq", 13, 15), Usable("sq.width", 13, 15), NoNotch("size", 9), NoNotch("sq", 15)],
        ..PROGRAM
    },
    // can_hold borrows both rectangles for the call only.
    Program {
        id: "book/c5_09_can_hold",
        says: &[("rect1@L15:call", Anything), ("rect2@L15:call", Anything), ("self.width@L8:dot", Anything), ("other.width@L8:dot", Anything)],
        lines: &[Usable("self", 7, 8), Usable("other", 7, 8), Usable("rect1", 13, 16), Usable("rect2", 14, 16), NoNotch("rect1", 16), NoNotch("rect2", 16)],
        ..PROGRAM
    },
    // The caller gets a copy of the i32, no reference: c is free after L13.
    Program {
        id: "book/c5_10_one_field_getter",
        says: &[("self.n>caller@L7:arrow", Anything), ("c@L13:call", Anything), ("get>v@L13:arrow", Anything)],
        absent_marks: &["v>c", "c>v"],
        lines: &[Usable("c", 12, 15), Usable("v", 13, 15), Usable("self", 6, 7), NoNotch("c", 15)],
        ..PROGRAM
    },
    // An Option<i32> is copied into plus_one, so five can still be used.
    Program {
        id: "book/c6_03_plus_one",
        says: &[("five>plus_one@L10:arrow", Anything), ("x>i@L4:arrow", Anything), ("plus_one>none@L11:arrow", Anything)],
        denies: &[("five@L10:dot", NoUse("five"))],
        lines: &[Usable("five", 9, 13), Usable("six", 10, 13), Usable("x", 1, 6), NoNotch("x", 6), NoNotch("five", 13)],
        ..PROGRAM
    },
    // In the Some arm the String has surely moved to s, which drops it there.
    // After the match opt has nothing left to drop, whichever arm ran.
    Program {
        id: "book/c6_04_match_moves_string",
        says: &[("opt>s@L4:arrow", Anything)],
        denies: &[("opt@L7:dot", Drops("opt"))],
        lines: &[Unusable("opt", 6, 7), NoNotch("opt", 7), Notch("s", 4)],
        ..PROGRAM
    },
    // s refers to the String inside opt; opt is whole again after the match.
    // The None arm has no s.
    Program {
        id: "book/c6_05_match_on_ref",
        lines: &[Usable("opt", 2, 8), ReadOnly("opt", 3, 4), Usable("opt", 6, 8), Notch("opt", 8), NoNotch("s", 4)],
        ..PROGRAM
    },
];
