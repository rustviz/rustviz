//! Programs 321 to 400 of the old tests' list.
//!
//! Each entry's comment says in one plain sentence what is true. The facts are
//! meant to hold for any right wording: line states, names, and the short
//! false statement an old test (or a trial of new texts) was about.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // *b = u drops the old String and moves u in; the Box stays. After
    // *b2 = o, b2.0 has a new String, which is dropped with b2.
    Program {
        id: "box_deref_write_1345",
        must_contain: &[("u>b@L12:arrow", "*b"), ("o>b2@L18:arrow", "*b2"), ("b@L12:dot", "drop")],
        must_not_contain: &[("b2.0@L23:dot", "isn't dropped"), ("b2.0@L23:dot", "moved out"), ("b2@L18:dot", "no value left")],
        lines: &[Notch("b", 12), Notch("b3", 14), Notch("b4", 21), NoNotch("b2", 18), Unusable("b2.0", 16, 18), Usable("b2.0", 18, 23), Notch("b2", 23), NoNotch("o", 23)],
        ..PROGRAM
    },
    // A Box<dyn Display> is one owner; its insides are no columns.
    Program {
        id: "box_dyn",
        must_contain: &[("b@L8:dot", "Box"), ("b@L9:call", "immutably")],
        absent_marks: &["b.0", "b.1"],
        lines: &[Usable("b", 8, 10), Notch("b", 10)],
        ..PROGRAM
    },
    // Only b.name moves out of the Box: b.tag and the Box are dropped at the end.
    Program {
        id: "box_field_move",
        must_contain: &[("b.name>take@L5:arrow", "b.name"), ("b@L5-6:line", "as a whole")],
        must_not_contain: &[("b@L6:dot", "only the empty"), ("b@L6:dot", "othing is dropped")],
        lines: &[Usable("b.tag", 4, 6), Unusable("b.name", 5, 6), Notch("b", 6), Notch("b.tag", 6)],
        ..PROGRAM
    },
    // The only field moved out, but the Box itself is still dropped.
    Program {
        id: "box_field_move_all",
        must_contain: &[("b.name>take@L5:arrow", "b.name"), ("b@L5-6:line", "as a whole")],
        must_not_contain: &[("b@L6:dot", "othing is dropped"), ("b@L6:dot", "no resource")],
        lines: &[Unusable("b", 5, 6), Unusable("b.name", 5, 6), Notch("b", 6)],
        ..PROGRAM
    },
    // b.name is dropped at the end only when the if body didn't move it;
    // b.tag and the Box are dropped either way.
    Program {
        id: "box_field_move_branch",
        must_contain: &[("b.name@L9:dot", "f it still"), ("b@L8-9:line", "may have")],
        must_not_contain: &[("b.tag@L9:dot", "if it"), ("b@L9:dot", "only the empty")],
        lines: &[Dashed("b.name", 8, 9), NoNotch("b.name", 9), Notch("b.tag", 9), Notch("b", 9), Usable("b.tag", 4, 9)],
        ..PROGRAM
    },
    // The same for a Box parameter: one arrow for the move, and f drops the Box.
    Program {
        id: "box_field_move_param",
        must_contain: &[("b.name>take@L4:arrow", "b.name")],
        must_not_contain: &[("b@L5:dot", "othing is dropped")],
        lines: &[Arrow("b.name", "take", 4), Unusable("b", 4, 5), Notch("b", 5), NoNotch("b.name", 5)],
        ..PROGRAM
    },
    // push writes to the String through the reference in the Box: k1 needn't
    // be mut. The borrow goes with the Box, and dropping the Box leaves the
    // String alone. A Box isn't Copy: len gets no copy of k3.
    Program {
        id: "box_holds_mut_ref_1282",
        must_contain: &[("k1@L14:call", "**k1 mutably"), ("k4>k5@L38:arrow", "k5")],
        must_not_contain: &[("k1@L14:call", "mut on k1"), ("k3@L30:dot", "copied"), ("s1@L13-15:line", "by r1")],
        lines: &[Unusable("s1", 12, 15), Usable("s1", 15, 16), Usable("s2", 22, 24), ReadOnly("s3", 29, 30), Unusable("s4", 36, 39), Unusable("s6", 46, 48), Unusable("s8", 66, 68), Notch("k1", 16), Notch("k5", 41), NoNotch("k4", 41), Notch("k7", 59)],
        ..PROGRAM
    },
    // On each pass n.next moves back to cur; n.val and the Box are dropped.
    Program {
        id: "box_list_while_let_2018",
        must_contain: &[("n.next>cur@L10:arrow", "n.next")],
        must_not_contain: &[("n@L11:dot", "only the empty"), ("n@L11:dot", "othing is dropped")],
        lines: &[Dashed("cur", 8, 10), Usable("cur", 10, 12), Usable("n.val", 8, 11), Notch("n", 11), Notch("n.val", 11), NoNotch("cur", 10), NoNotch("cur", 12)],
        ..PROGRAM
    },
    // Without other fields only the emptied Box is dropped on each pass.
    Program {
        id: "box_list_while_let_link_only_2018",
        must_contain: &[("n.next>cur@L6:arrow", "n.next")],
        must_not_contain: &[("n@L7:dot", "othing is dropped")],
        lines: &[Dashed("cur", 5, 6), Usable("cur", 6, 8), Unusable("n", 6, 7), Notch("n", 7), NoNotch("cur", 6)],
        ..PROGRAM
    },
    // The String may have moved out of the Box; the Box is dropped either way.
    Program {
        id: "box_maybe_moved_branch",
        must_contain: &[("b>take@L11:arrow", "*b"), ("b@L14-15:line", "may have")],
        must_not_contain: &[("b@L15:dot", "othing is dropped"), ("b@L15:dot", "only the empty")],
        lines: &[Dashed("b", 14, 15), Usable("b", 8, 10), Notch("b", 15)],
        ..PROGRAM
    },
    // A pattern on *b2 moves the String and copies the i32. What the pattern
    // leaves in the Box (bp.b) is dropped with it.
    Program {
        id: "box_partial_move_890",
        must_contain: &[("b2.0>s@L22:arrow", "b2.0"), ("b2.1>n@L22:arrow", "cop"), ("bo.pair.0>s3@L38:arrow", "bo.pair.0"), ("b2@L22-40:line", "as a whole")],
        must_not_contain: &[("b2.1>n@L22:arrow", "ove from"), ("bp@L40:dot", "only the empty"), ("b2@L40:dot", "othing is dropped")],
        lines: &[Usable("b2.1", 21, 40), Unusable("b2.0", 22, 40), Usable("bp.b", 25, 40), Unusable("b4", 34, 40), Usable("bo.k", 37, 40), Notch("b2", 40), Notch("bp", 40), Notch("bp.b", 40), Notch("bq", 40), Notch("b4", 40), Notch("bo", 40), NoNotch("b2.1", 40)],
        ..PROGRAM
    },
    // The same in if let and match: both arms move b3.0, so it is gone after L26.
    Program {
        id: "box_partial_move_match_892",
        must_contain: &[("b7.0>s7@L13:arrow", "b7.0"), ("b7.1>n7@L13:arrow", "cop"), ("bq.a>r@L34:arrow", "immutabl")],
        must_not_contain: &[("b3@L26-34:line", "may have"), ("bp@L37:dot", "only the empty"), ("bq@L37:dot", "only the empty"), ("b7@L37:dot", "othing is dropped")],
        absent_marks: &["b7.0@L37", "b2.0@L37", "b3.0@L37"],
        lines: &[Usable("b7.1", 12, 37), Unusable("b3.0", 26, 37), Usable("bp.b", 28, 37), Notch("b7", 37), Notch("b3", 37), Notch("bp.b", 37), Notch("bq.a", 37), NoNotch("r", 36)],
        ..PROGRAM
    },
    // After s2 = bm.0, *bm = (..) fills the Box again: the new String is
    // dropped with bm. Of bp's old value only bp.b was left to drop on L34.
    Program {
        id: "box_payload_reassign_893",
        must_contain: &[("o>b2@L24:arrow", "*b2")],
        must_not_contain: &[("bm.0@L36:dot", "isn't dropped"), ("b2.0@L36:dot", "isn't dropped"), ("b3.0@L36:dot", "isn't dropped"), ("bp.a@L36:dot", "isn't dropped"), ("bm@L18:dot", "no value left"), ("bm@L18:dot", "through")],
        lines: &[Unusable("bm.0", 17, 18), Usable("bm.0", 18, 36), Usable("bp.b", 32, 36), NoNotch("bm", 18), NoNotch("bp.a", 34), Notch("bp.b", 34), Notch("bm", 36), Notch("bm.0", 36), Notch("b2.0", 36), Notch("b3.0", 36), Notch("bp.a", 36), NoNotch("o", 36)],
        ..PROGRAM
    },
    // Every way moves b1.0 (alone, or with *b1), so only b1's Box is dropped
    // at the end. In b2's match the _ arm moves nothing: b2.0 may be left.
    Program {
        id: "box_payload_whole_move_898",
        must_contain: &[("b1>x@L13:arrow", "*b1"), ("b1.0>s@L12:arrow", "b1.0"), ("b2.0@L40:dot", "f it still"), ("b4>take@L38:arrow", "*b4")],
        must_not_contain: &[("b1.0>s@L12:arrow", "*b1"), ("b1@L40:dot", "othing is dropped")],
        absent_marks: &["b1.0@L40", "b3.0@L40", "b4.0@L40"],
        lines: &[Unusable("b1.0", 14, 40), Dashed("b1", 14, 40), Dashed("b1.1", 14, 40), Dashed("b2.0", 21, 40), NoNotch("b2.0", 40), Notch("b1", 40), Notch("b2", 40), Notch("b3", 40), Notch("b4", 40)],
        ..PROGRAM
    },
    // **rb = .. replaces the String in bx's Box and drops the old String; bx
    // keeps its Box.
    Program {
        id: "box_payload_write_through_ref_941",
        must_contain: &[("rb@L16:dot", "**rb"), ("p@L10:dot", "**p")],
        must_not_contain: &[("bx@L16:dot", "new Box"), ("cx@L22:dot", "new Box"), ("rb@L16:dot", "new Box")],
        lines: &[Unusable("bx", 15, 16), Solid("bx", 16, 28), Unusable("cx", 20, 22), Usable("cx", 22, 28), Unusable("rc", 21, 22), Notch("bx", 28), NoNotch("rb", 28)],
        ..PROGRAM
    },
    // P needs no drop, so nothing depends on the way taken: both Boxes are dropped.
    Program {
        id: "box_plain_contents_scope_end_929",
        must_contain: &[("b>take@L15:arrow", "*b"), ("b@L23-24:line", "may have")],
        must_not_contain: &[("b@L24:dot", "f it still"), ("c@L24:dot", "f it still"), ("b@L24:dot", "drop flag")],
        lines: &[Dashed("b", 17, 24), Dashed("c", 23, 24), Notch("b", 24), Notch("c", 24), NoNotch("_p", 9)],
        ..PROGRAM
    },
    // After the branch f has either its emptied Box or a new, full one; b has
    // either its emptied Box or nothing.
    Program {
        id: "box_rebox_branch_1220",
        must_contain: &[("f>_s@L17:arrow", "*f"), ("b>drop@L11:arrow", "drop")],
        must_not_contain: &[("f@L22:dot", "only the empty"), ("f@L21-22:line", "*f moved out,"), ("j@L45-46:line", "*j moved out,")],
        lines: &[Dashed("b", 12, 13), NoNotch("b", 13), Dashed("f", 21, 22), Notch("f", 22), Dashed("g", 37, 38), NoNotch("g", 38), Dashed("j", 45, 46), Notch("j", 46), Usable("j", 46, 48), Notch("j", 48)],
        ..PROGRAM
    },
    // The String moves out of the old Box into the new one; the old, empty Box
    // is dropped at the assignment.
    Program {
        id: "box_rebox_contents_1423",
        must_contain: &[("b>Box::new@L6:arrow", "*b")],
        must_not_contain: &[("b@L6:dot", "othing is dropped"), ("s@L9:dot", "its String is dropped")],
        lines: &[Usable("b", 5, 9), Unusable("s", 5, 9), Notch("b", 9), NoNotch("s", 9)],
        ..PROGRAM
    },
    // The new Box is whole again: moved away (a, d), nothing is left at the
    // end; emptied again (b), the Box is; and f may have either Box.
    Program {
        id: "box_reboxed_after_deref_move_1145",
        must_contain: &[("a>_s@L13:arrow", "*a"), ("d>e@L29:arrow", "e")],
        must_not_contain: &[("a@L16:dot", "empty Box"), ("d@L31:dot", "empty Box"), ("f@L40:dot", "only the empty"), ("f@L39-40:line", "*f moved out,"), ("b@L23:dot", "othing is dropped")],
        lines: &[Notch("a", 14), NoNotch("a", 16), Notch("b", 21), Notch("b", 23), NoNotch("d", 31), Notch("e", 31), Dashed("f", 39, 40), Notch("f", 40), Usable("g", 45, 47), Notch("g", 47)],
        ..PROGRAM
    },
    // A Box<String> is one owner, not the fields inside the type Box.
    Program {
        id: "box_string",
        must_contain: &[("Box::new>b@L7:arrow", "Box::new"), ("b@L8:call", "immutably")],
        absent_marks: &["b.0", "b.1"],
        lines: &[Usable("b", 7, 9), Notch("b", 9)],
        ..PROGRAM
    },
    // take owns the Box after L4 and drops it; main's b has nothing left at its end.
    Program {
        id: "box_whole_move",
        must_contain: &[("b>take@L4:arrow", "b"), ("b@L1:dot", "drop")],
        must_not_contain: &[("b@L5:dot", "resource is dropped"), ("b@L5:dot", "String is dropped")],
        lines: &[Usable("b", 3, 4), Unusable("b", 4, 5), Notch("b", 1), NoNotch("b", 5)],
        ..PROGRAM
    },
    // Each *b = .. in a condition drops the old String, as anywhere else. The
    // truth for L18: k += 1 changes k; k had a value before.
    Program {
        id: "edition2024/box_write_in_condition_1391",
        note: "k += 1 is told like a first value: \"k now holds an i32\"",
        known_wrong: &[("k@L18:dot", "now holds")],
        lines: &[Notch("b", 8), Notch("b", 13), Notch("b", 17), Notch("b", 21), NoNotch("a", 21), Solid("b", 7, 24), Notch("b", 24)],
        ..PROGRAM
    },
    // The Token may have left b; old's Token surely left it, so L16 drops no
    // Token. A Box of a Token has no memory of its own to give back.
    Program {
        id: "box_zst_drop_1608",
        must_contain: &[("b>_t@L9:arrow", "*b"), ("old>moved@L15:arrow", "*old"), ("b@L10-11:line", "may have")],
        must_not_contain: &[("old@L16:dot", "allocation is freed"), ("old@L16:dot", "Token is dropped"), ("b@L11:dot", "the Token is dropped")],
        lines: &[Dashed("b", 10, 11), Dashed("old", 15, 16), Usable("old", 16, 18), NoNotch("old", 19), Notch("_t", 10)],
        ..PROGRAM
    },
    // A boxed closure keeps what it borrows until the Box is dropped, not
    // until its last call. The closure on L54 borrows *r; it copies nothing.
    Program {
        id: "boxed_closure_borrow_1104",
        must_contain: &[("t@L38:dot", "borrow")],
        must_not_contain: &[("r@L54:dot", "copied to")],
        lines: &[ReadOnly("s", 28, 32), ReadOnly("t", 36, 38), Solid("t", 38, 41), Usable("r", 53, 54), Notch("g", 32), NoNotch("h", 41)],
        ..PROGRAM
    },
    // The same through a reference: w can change only after drop(d).
    Program {
        id: "boxed_closure_drop_1107",
        must_contain: &[("d>drop@L31:arrow", "d"), ("w@L31:dot", "borrow")],
        must_not_contain: &[("r@L13:dot", "copied to"), ("q@L21:dot", "copied to"), ("p@L29:dot", "copied to"), ("w@L29-31:line", "owns")],
        lines: &[ReadOnly("v", 12, 16), ReadOnly("w", 28, 31), Solid("w", 31, 34), Notch("m", 16), Notch("n", 24), NoNotch("d", 34)],
        ..PROGRAM
    },
    // x refers into t only when the if body ran; else it is the literal. Rust
    // keeps t borrowed until L6 either way.
    Program {
        id: "branch_call_ref_if",
        must_contain: &[("first_word>x@L5:arrow", "first_word"), ("t@L6:dot", "borrow of t")],
        must_not_contain: &[("x@L5-6:line", "into t."), ("x@L5-6:line", "reference to t."), ("first_word>x@L5:arrow", "copied")],
        lines: &[ReadOnly("t", 5, 6), Usable("x", 5, 6), Arrow("first_word", "x", 5), NoNotch("x", 7), Notch("t", 7)],
        ..PROGRAM
    },
    // Each arm borrows its own String; Rust keeps both borrowed until L11.
    Program {
        id: "branch_call_ref_match",
        must_contain: &[("a@L11:dot", "borrow of a"), ("b@L11:dot", "borrow of b"), ("a@L8:dot", "borrow")],
        must_not_contain: &[("w@L8:dot", "borrows b"), ("w@L9:dot", "borrows a")],
        lines: &[Arrow("first_word", "w", 8), Arrow("first_word", "w", 9), ReadOnly("a", 10, 11), ReadOnly("b", 10, 11), Usable("a", 11, 13), Usable("b", 11, 13)],
        ..PROGRAM
    },
    // f refers into v or to the constant 0; t into s or to the literal.
    Program {
        id: "branch_call_ref_method",
        must_contain: &[("v@L6:dot", "borrow of v"), ("s@L6:dot", "borrow of s")],
        must_not_contain: &[("f@L4-5:line", "reference to v."), ("f@L5-6:line", "reference to v."), ("t@L5-6:line", "into s.")],
        lines: &[ReadOnly("v", 4, 6), ReadOnly("s", 5, 6), Usable("f", 4, 6), NoNotch("f", 7), NoNotch("t", 7)],
        ..PROGRAM
    },
    // When c is true, s moves away while r already refers to t; so after the
    // if s may be gone, and r refers to s or to t.
    Program {
        id: "branch_dead_loan_move_1178",
        must_contain: &[("s>m@L11:arrow", "s"), ("u>drop@L22:arrow", "u")],
        must_not_contain: &[("r@L13-14:line", "reference to t."), ("s@L15:dot", "String is dropped.")],
        lines: &[Dashed("s", 13, 15), Dashed("u", 23, 25), NoNotch("s", 15), NoNotch("u", 25), Notch("t", 15), Usable("r", 13, 14)],
        ..PROGRAM
    },
    // Each reference taken out of the branch's value may refer to either
    // String, so Rust keeps both borrowed. When Some(y) fails, there is no y.
    Program {
        id: "branch_destructure_lenders_1405",
        must_contain: &[("s1@L12:dot", "borrow of s1"), ("s2@L12:dot", "borrow of s2"), ("t1@L17:dot", "borrow of t1"), ("u2@L26:dot", "borrow of u2"), ("h1@L38:dot", "borrow of h1")],
        must_not_contain: &[("w1@L30:dot", "y isn't used"), ("w2@L30:dot", "y isn't used")],
        lines: &[Arrow("s1", "a", 11), Arrow("s2", "a", 11), Arrow("t2", "b", 16), ReadOnly("s1", 11, 12), ReadOnly("s2", 11, 12), ReadOnly("w1", 32, 33), ReadOnly("h2", 37, 38), Usable("k", 16, 39)],
        ..PROGRAM
    },
    // The temporary is made on one way only and dropped only there. r refers
    // to it or to s. n, from a pattern, can be used in its own arm.
    Program {
        id: "branch_extended_temp_1397",
        must_contain: &[("s@L31:dot", "borrow of s"), ("s@L236:dot", "f it still")],
        must_not_contain: &[("r@L42-43:line", "reference to s."), ("t.0@L142-143:line", "reference to s."), ("w.r@L91-92:line", "reference to s."), ("(temporary)@L32:dot", "temporary String is dropped"), ("n@L58-60:line", "can't use n")],
        lines: &[NoNotch("(temporary)", 32), NoNotch("(temporary)", 44), NoNotch("(temporary)", 197), Dashed("(temporary)", 31, 32), Arrow("s", "r", 30), Arrow("s", "r", 39), Usable("n", 58, 60), ReadOnly("s", 42, 43), Dashed("s", 234, 236), NoNotch("s", 236)],
        ..PROGRAM
    },
    // A holder borrows on the ways that put a reference in it; Rust counts
    // each such borrow until the holder's last use.
    Program {
        id: "branch_holder_1435",
        must_contain: &[("s@L21:dot", "borrow of s"), ("s@L28:dot", "borrow of s"), ("u@L28:dot", "borrow of u"), ("s@L126:dot", "borrow of s"), ("u@L126:dot", "borrow of u")],
        must_not_contain: &[("t@L19:dot", "borrows s"), ("k@L122:dot", "borrows u"), ("k@L124:dot", "borrows s")],
        lines: &[Arrow("s", "a", 27), Arrow("u", "a", 27), Arrow("s", "v", 35), Arrow("u", "v", 37), ReadOnly("s", 20, 21), ReadOnly("u", 48, 49), ReadOnly("s", 125, 126), Usable("s", 126, 127), Notch("v", 40), NoNotch("t", 22)],
        ..PROGRAM
    },
    // Both Strings stay borrowed until the holder's last use. d.a refers to m1
    // on one way and to s2 on the other. The truth for L49: this is the else
    // if body; the else body gives None.
    Program {
        id: "branch_holder_lenders_1404",
        note: "the else if body is called the else arm",
        must_contain: &[("s1@L14:dot", "borrow of s1"), ("s2@L14:dot", "borrow of s2"), ("t1@L19:dot", "borrow of t1"), ("m1@L36:dot", "borrow of m1"), ("p2@L59:dot", "borrow of p2")],
        must_not_contain: &[("d.a@L35-36:line", "reference to s2.")],
        known_wrong: &[("w@L49:dot", "In the else arm")],
        lines: &[ReadOnly("s1", 13, 14), ReadOnly("s2", 13, 14), ReadOnly("t1", 18, 19), ReadOnly("m1", 35, 36), ReadOnly("s2", 35, 36), Unusable("p1", 57, 58), Usable("p1", 60, 66), Usable("p2", 60, 66), Notch("v", 66), NoNotch("o", 66)],
        ..PROGRAM
    },
    // s is readable, not changeable, only from L11 to L12: the text on that
    // stretch is another than above and below it.
    Program {
        id: "branch_hover_per_segment",
        must_contain: &[("s>r@L11:arrow", "r"), ("s@L11-12:line", "borrowed immutably"), ("s@L12:dot", "borrow of s")],
        must_not_contain: &[("s@L11-12:line", "owns")],
        lines: &[Usable("s", 7, 18), ReadOnly("s", 11, 12), Usable("r", 11, 12), Unusable("r", 12, 14), Notch("s", 18), NoNotch("r", 14)],
        ..PROGRAM
    },
    // v stays borrowed until maybe's last use. r3 is never used, so s2 is free
    // on L28. m borrowed s mutably; r only reads through m, and keeps that borrow.
    Program {
        id: "branch_legs_table_review_1866",
        must_contain: &[("v@L12:call", "immutably"), ("v@L18:dot", "borrow of v"), ("x@L42:dot", "borrow of x")],
        must_not_contain: &[("s2@L27-29:line", "by r3"), ("s2@L27-29:line", "borrowed"), ("x@L42-44:line", "borrowed"), ("s@L63-64:line", "mutably by r")],
        lines: &[ReadOnly("v", 10, 18), Unusable("s2", 24, 26), Unusable("s2", 29, 30), Unusable("x", 46, 47), Unusable("s", 57, 61), ReadOnly("m", 58, 61), Arrow("r", "_r2", 61)],
        ..PROGRAM
    },
    // Each branch's own reference is copied out; the borrows last until the
    // copy's last use, not until r, r1, p, q or t goes out of scope.
    Program {
        id: "branch_local_ref_value_1453",
        must_contain: &[("s1@L20:dot", "borrow of s1"), ("s2@L20:dot", "borrow of s2"), ("s1@L30:dot", "borrow of s1"), ("s2@L43:dot", "borrow of s2"), ("s1@L53:dot", "borrow of s1"), ("s2@L64:dot", "borrow of s2")],
        absent_marks: &["r>s", "r1>s", "r2>s", "p>s", "q>s", "t>s"],
        lines: &[Arrow("s1", "r", 12), Arrow("s2", "r", 16), Arrow("r", "y", 13), ReadOnly("s1", 19, 20), ReadOnly("s2", 19, 20), ReadOnly("s1", 42, 43), ReadOnly("s2", 63, 64), Usable("s1", 7, 65), NoNotch("y", 65)],
        ..PROGRAM
    },
    // Lent on one way and moved on the other: s, t and w can't be used after
    // the branches, also once r's last use is over. Only the new value on L36
    // brings w back.
    Program {
        id: "branch_mut_lend_move_1132",
        must_contain: &[("s>drop@L11:arrow", "drop"), ("w@L36:dot", "String"), ("other@L13:dot", "borrow of other")],
        must_not_contain: &[("s@L14:dot", "String is dropped."), ("w@L36:dot", "nothing is dropped")],
        lines: &[Unusable("s", 12, 14), Dashed("s", 13, 14), NoNotch("s", 14), Unusable("t", 23, 25), NoNotch("t", 25), Unusable("w", 34, 36), NoNotch("w", 36), Solid("w", 36, 38), Notch("w", 38)],
        ..PROGRAM
    },
    // As in branch_call_ref_if: t stays borrowed until L6, and x may be the literal.
    Program {
        id: "branch_ref_bracket_if",
        must_contain: &[("t@L6:dot", "borrow of t")],
        must_not_contain: &[("x@L5-6:line", "into t."), ("x@L5-6:line", "reference to t.")],
        lines: &[ReadOnly("t", 5, 6), Usable("x", 5, 6), Usable("t", 6, 7), Notch("t", 7)],
        ..PROGRAM
    },
    // r refers to a or to b, and Rust keeps both borrowed until r's last use.
    Program {
        id: "branch_ref_if_addr",
        must_contain: &[("a@L5:dot", "borrow of a"), ("b@L5:dot", "borrow of b"), ("a@L4:call", "immutably")],
        must_not_contain: &[("r@L4-5:line", "reference to a."), ("r@L4-5:line", "reference to b.")],
        lines: &[Arrow("a", "r", 4), Arrow("b", "r", 4), Arrow("r", "a", 5), Arrow("r", "b", 5), ReadOnly("a", 4, 5), ReadOnly("b", 4, 5), Usable("a", 5, 6), Usable("b", 5, 6)],
        ..PROGRAM
    },
    // The branch's own variable moves its String into the let's variable, so
    // its end drops nothing. Until then x and d can be used in their branch.
    // y always matches, so h is never moved and L22 drops it.
    Program {
        id: "branch_value_local_994",
        must_contain: &[("x>v@L10:arrow", "x"), ("y>w@L20:arrow", "y"), ("z>u@L27:arrow", "z"), ("s>t@L36:arrow", "s"), ("k₂>m@L48:arrow", "k"), ("d>cnt@L60:arrow", "cop")],
        must_not_contain: &[("x@L9-10:line", "can't use x yet"), ("d@L59-60:line", "can't use d yet"), ("d@L60-61:line", "can't use d yet"), ("x@L11:dot", "String is dropped"), ("h@L22:dot", "f it still")],
        lines: &[Usable("x", 9, 10), Usable("d", 59, 61), NoNotch("x", 11), NoNotch("z", 28), NoNotch("k₂", 49), Unusable("h", 20, 22), Notch("h", 22), NoNotch("k", 54), NoNotch("g", 15), NoNotch("q", 40), Usable("cnt", 63, 65)],
        ..PROGRAM
    },
    // Only the pass that breaks moves the field out; there the rest is dropped.
    // Every other pass drops the whole value at the end of the body. The truth
    // for L59-61: p.name can still be used on L60 and L61.
    Program {
        id: "break_field_out_1280",
        note: "p.name's use is told as ending before L60",
        must_contain: &[("l.name>r@L15:arrow", "l.name"), ("k>r@L23:arrow", "k"), ("b.name>r@L85:arrow", "b.name"), ("l.bio@L14:dot", "drop")],
        must_not_contain: &[("l.name@L15:dot", "othing is dropped"), ("b@L84:dot", "only the empty"), ("b@L60:dot", "until it gets a new value")],
        known_wrong: &[("p@L59-61:line", "Before L60")],
        lines: &[Notch("l", 14), Notch("l.bio", 14), Notch("l", 15), Notch("k", 23), NoNotch("k", 22), Notch("t.1", 31), Notch("o.note", 39), NoNotch("p", 59), Notch("p", 61), NoNotch("b", 60), Notch("j", 70), Notch("b.bio", 84), Notch("b", 85), Usable("p.name", 57, 61), NoNotch("r", 17)],
        ..PROGRAM
    },
    // _guard's drop ends its borrow of text. text may have moved on the way
    // to L35, so it is dropped there only if it is still there.
    Program {
        id: "break_join_boundaries_1966",
        must_contain: &[("text>drop@L28:arrow", "drop"), ("text@L17:dot", "borrow of text"), ("text@L16-17:line", "can't use text")],
        must_not_contain: &[("text@L35:dot", "String is dropped.")],
        lines: &[Notch("_guard", 17), Dashed("text", 34, 35), NoNotch("text", 35), Solid("text", 38, 52), NoNotch("text", 53)],
        ..PROGRAM
    },
    // A pass that doesn't break moves k into take, so nothing is left at the
    // end of the body; m may be left there. k isn't mut: it never gets a new
    // value. The truth for L10: n += 1 changes n.
    Program {
        id: "break_out_after_move_1156",
        note: "n += 1 is told like a first value: \"n now holds an i32\"",
        must_contain: &[("k>found@L13:arrow", "k"), ("k>take@L15:arrow", "take"), ("m@L31:dot", "f it still"), ("q>drop@L57:arrow", "drop")],
        must_not_contain: &[("k@L16:dot", "String is dropped"), ("q@L58:dot", "String is dropped"), ("k@L15:dot", "until it gets a new value"), ("q@L57:dot", "until it gets a new value"), ("k@L14-15:line", "moved out")],
        known_wrong: &[("n@L10:dot", "now holds")],
        lines: &[Usable("k", 14, 15), NoNotch("k", 16), Dashed("m", 30, 31), NoNotch("m", 31), Notch("p", 44), NoNotch("p", 42), NoNotch("q", 58), NoNotch("r", 70), Notch("found", 18), Solid("n", 8, 18)],
        ..PROGRAM
    },
    // The return on L21 leaves the function in the first pass, so v and g are
    // dropped there once, not on each pass. What a loop always leaves by its
    // return is dropped on that line; the closing line has no dot for it.
    Program {
        id: "breakless_loop_return_1041",
        must_contain: &[("t@L12:dot", "drop"), ("g@L12:dot", "drop"), ("a@L35:dot", "drop"), ("v>(temporary)@L63:arrow", "loop")],
        must_not_contain: &[("v@L21:dot", "each pass"), ("g@L21:dot", "each pass"), ("s>v@L21:arrow", "each pass"), ("t@L12:dot", "othing is dropped"), ("(temporary)@L82:dot", "out of scope")],
        absent_marks: &["t@L13", "g@L14", "a@L36", "a@L37", "u@L82", "u@L84"],
        lines: &[Notch("g", 12), Notch("t", 12), Notch("v", 21), Notch("g", 21), Notch("g", 23), Notch("a", 35), Notch("(temporary)", 35), Notch("b", 46), Notch("b", 49), Notch("h", 55), Notch("h", 59), Notch("e", 72), Notch("(temporary)", 82), Notch("f", 84), ReadOnly("v", 20, 21)],
        ..PROGRAM
    },
    // largest refers into list's elements; only when item is larger does it
    // take item's reference. result keeps number_list borrowed until L14.
    Program {
        id: "book/c10_01_largest_generic",
        must_contain: &[("item>largest@L5:arrow", "item"), ("largest>result@L13:arrow", "largest"), ("number_list@L14:dot", "borrow of number_list")],
        must_not_contain: &[("largest@L4:dot", "borrow of an element of list ends"), ("number_list@L13:dot", "moves")],
        lines: &[Arrow("item", "largest", 5), Arrow("largest", "caller", 8), ReadOnly("number_list", 13, 14), Usable("list", 1, 3), Usable("largest", 2, 8), Notch("number_list", 15), NoNotch("list", 9)],
        ..PROGRAM
    },
    // format! only borrows the two fields. summarize's String is a temporary
    // value, dropped at the end of L18; t is dropped on L19.
    Program {
        id: "book/c10_03_trait_impl",
        must_contain: &[("self.username@L12:dot", "immutably"), ("self.content@L12:dot", "immutably"), ("self@L12:dot", "self"), ("t@L18:call", "immutably"), ("(temporary)@L18:dot", "drop")],
        must_not_contain: &[("self.username@L12:dot", "move"), ("(temporary)@L18:dot", "out of scope")],
        lines: &[Notch("(temporary)", 18), Notch("t", 19), Notch("t.username", 19), Usable("t", 17, 19), NoNotch("self", 13)],
        ..PROGRAM
    },
    // The result may come from x or from y, so by the signature result refers
    // to string1's text or to the literal; only string1 is borrowed for it.
    Program {
        id: "book/c10_06_longest",
        must_contain: &[("string1@L9:dot", "borrow of string1"), ("longest>result@L8:arrow", "longest")],
        must_not_contain: &[("result@L8-9:line", "into string1."), ("result@L8-9:line", "reference to string1.")],
        absent_marks: &["result>string2", "as_str>longest"],
        lines: &[Arrow("x", "caller", 2), Arrow("y", "caller", 2), Arrow("string1", "result", 8), ReadOnly("string1", 8, 9), Usable("string2", 7, 8), Notch("string1", 10), NoNotch("string2", 10)],
        ..PROGRAM
    },
    // The result may refer to either String: both stay borrowed until L10.
    Program {
        id: "book/c10_07_longest_inner_scope",
        must_contain: &[("string1@L10:dot", "borrow of string1"), ("string2@L10:dot", "borrow of string2"), ("result@L9:dot", "string1"), ("result@L9:dot", "string2")],
        must_not_contain: &[("result@L9-10:line", "to string1."), ("result@L9-10:line", "to string2."), ("result@L9-10:line", "into string1.")],
        lines: &[Arrow("string1", "result", 9), Arrow("string2", "result", 9), ReadOnly("string1", 9, 10), ReadOnly("string2", 9, 10), Notch("string2", 11), Notch("string1", 12), Usable("string1", 10, 12)],
        ..PROGRAM
    },
    // show takes a String the first time and a copy of an i32 the second: a T
    // may have nothing to drop.
    Program {
        id: "book/c10_08_generic_by_value",
        must_contain: &[("s>show@L9:arrow", "show"), ("n>show@L11:arrow", "n")],
        must_not_contain: &[("t@L5:dot", "resource"), ("t@L5:dot", "String is dropped"), ("n@L11:dot", "can't use n")],
        lines: &[Unusable("s", 9, 13), Usable("n", 10, 13), NoNotch("s", 13), NoNotch("n", 13)],
        ..PROGRAM
    },
    // Calling add_one borrows it for the call; y gets what the call returns.
    Program {
        id: "book/c13_01_closure_param",
        must_contain: &[("add_one>y@L3:arrow", "add_one"), ("add_one@L2:dot", "closure")],
        must_not_contain: &[("add_one@L3:dot", "moves"), ("y@L3:dot", "closure")],
        lines: &[Usable("add_one", 2, 5), Usable("y", 3, 5), NoNotch("add_one", 5)],
        ..PROGRAM
    },
    // s moves into the closure, f moves into its one call, and the call gives
    // the String to t, which drops it.
    Program {
        id: "book/c13_02_fnonce_move_return",
        must_contain: &[("s>f@L3:arrow", "s"), ("f>t@L4:arrow", "f"), ("f@L3-4:line", "closure"), ("f@L4:dot", "can't use f")],
        must_not_contain: &[("s@L3:dot", "is dropped here"), ("s@L3:dot", "copied")],
        lines: &[Unusable("s", 3, 6), Unusable("f", 4, 6), Usable("t", 4, 6), Notch("t", 6), NoNotch("s", 6), NoNotch("f", 6)],
        ..PROGRAM
    },
    // The closure holds a mutable reference to count until inc's last call;
    // each call changes inc's state, so inc is mut.
    Program {
        id: "book/c13_03_fnmut_counter",
        must_contain: &[("count@L5:dot", "borrow of count"), ("inc@L3:dot", "closure")],
        must_not_contain: &[("count@L3:dot", "copied"), ("inc@L3:dot", "owns count")],
        lines: &[Unusable("count", 3, 5), Solid("count", 5, 7), Usable("inc", 3, 5), Arrow("count", "inc", 3), Arrow("inc", "count", 5), NoNotch("inc", 7)],
        ..PROGRAM
    },
    // list moves into the closure that the new thread gets, and is dropped there.
    Program {
        id: "book/c13_04_thread_spawn_move",
        must_contain: &[("list>thread::spawn@L5:arrow", "list"), ("list@L5:dot", "can't use list")],
        must_not_contain: &[("list>thread::spawn@L5:arrow", "copied")],
        lines: &[Arrow("list", "thread::spawn", 5), Unusable("list", 5, 8), NoNotch("list", 8)],
        ..PROGRAM
    },
    // apply gets a closure that borrows k. An F may have nothing to drop.
    Program {
        id: "book/c13_05_closure_to_fn",
        must_contain: &[("k@L7:dot", "k immutably"), ("apply>r@L7:arrow", "apply")],
        must_not_contain: &[("f@L3:dot", "resource"), ("k@L7:dot", "closure apply")],
        lines: &[Usable("k", 6, 9), Usable("r", 7, 9), NoNotch("k", 9)],
        ..PROGRAM
    },
    // iter only borrows v1; collect makes a new Vec for v2. assert_eq!'s own
    // Vec is dropped on L4, not v1 or v2.
    Program {
        id: "book/c13_06_iter_map_collect",
        must_contain: &[("v1@L3:call", "v1 immutably"), ("collect>v2@L3:arrow", "collect"), ("v2@L4:dot", "immutably")],
        must_not_contain: &[("v1@L3:dot", "moves"), ("v2@L4:dot", "v2 is dropped")],
        absent_marks: &["map>collect"],
        lines: &[Usable("v1", 2, 6), Usable("v2", 3, 6), Notch("v1", 6), Notch("v2", 6), NoNotch("v2", 4)],
        ..PROGRAM
    },
    // The loop keeps v borrowed mutably until it ends. Each x refers to an
    // element of v, and *x *= 2 changes that element.
    Program {
        id: "book/c13_08_iter_mut",
        must_contain: &[("v@L3:call", "v mutably"), ("v@L5:dot", "borrow of v"), ("v@L4:dot", "through x")],
        must_not_contain: &[("x@L4:dot", "borrow of v ends"), ("v@L3:call", "immutably")],
        lines: &[Unusable("v", 3, 5), Solid("v", 5, 7), Usable("x", 3, 4), Notch("v", 7), NoNotch("x", 5)],
        ..PROGRAM
    },
    // next borrows v1_iter mutably for each call. v1 stays borrowed
    // immutably by v1_iter until its last use on L5.
    Program {
        id: "book/c13_10_iter_next",
        must_contain: &[("v1_iter@L4:call", "mutably"), ("v1@L5:dot", "immutable borrow of v1"), ("v1@L3:call", "v1 immutably")],
        must_not_contain: &[("v1@L5:dot", "mutable borrow of v1_iter"), ("v1@L3:call", "v1 mutably")],
        absent_marks: &["v1_iter>v1@L4"],
        lines: &[ReadOnly("v1", 3, 5), Usable("v1", 5, 6), Usable("v1_iter", 3, 5), Notch("v1", 6)],
        ..PROGRAM
    },
    // sort_by_key borrows list, and the closure passed to it borrows the
    // counter, both mutably and both until L7.
    Program {
        id: "book/c13_11_sort_by_key_fnmut",
        must_contain: &[("list@L4:dot", "list mutably"), ("num_sort_operations@L4:call", "mutably"), ("num_sort_operations@L7:dot", "borrow of num_sort_operations"), ("r>caller@L6:arrow", "*r")],
        must_not_contain: &[("num_sort_operations@L4:call", "closure sort_by_key"), ("num_sort_operations@L4:dot", "passed to num")],
        lines: &[Unusable("list", 4, 7), Unusable("num_sort_operations", 4, 7), Solid("list", 7, 9), Solid("num_sort_operations", 7, 9)],
        ..PROGRAM
    },
    // assert_eq! reads *y through y; it gets no copy of y. y keeps x borrowed
    // until then, and x can be read all the time.
    Program {
        id: "book/c15_03_ref_deref",
        must_contain: &[("x@L4:call", "x immutably"), ("x@L5:dot", "borrow of x")],
        must_not_contain: &[("y@L5:dot", "y is copied"), ("y@L5:dot", "out of scope"), ("x@L4:dot", "moves")],
        lines: &[Arrow("x", "y", 3), Arrow("y", "x", 5), ReadOnly("x", 3, 5), Usable("x", 2, 6), Usable("y", 3, 5)],
        ..PROGRAM
    },
    // hello(&m) borrows m, and Rust gets the &str through MyBox's deref.
    // deref returns a reference into self.0.
    Program {
        id: "book/c15_04_mybox_deref_coercion",
        must_contain: &[("m@L18:call", "m immutably"), ("self.0>caller@L8:arrow", "self.0")],
        must_not_contain: &[("m@L18:dot", "moves"), ("m.0@L18:dot", "copied")],
        lines: &[Arrow("self.0", "caller", 8), Usable("m", 17, 19), Usable("m.0", 17, 19), Notch("m", 19), Notch("m.0", 19), NoNotch("self", 9)],
        ..PROGRAM
    },
    // borrow_mut and borrow only borrow c immutably; c needn't be mut. The
    // guard each returns is a temporary value, dropped on the same line.
    Program {
        id: "book/c15_07_refcell_borrow_mut",
        must_contain: &[("c@L5:call", "c immutably"), ("c@L6:call", "c immutably"), ("(temporary)@L5:dot", "RefMut")],
        must_not_contain: &[("c@L5:call", "c mutably"), ("c@L5:call", "mut on c"), ("(temporary)@L5:dot", "out of scope")],
        lines: &[Usable("c", 4, 7), Notch("(temporary)", 5), Notch("c", 7), NoNotch("c", 5)],
        ..PROGRAM
    },
    // clone makes a second Rc for the same RefCell. The write on L7 goes
    // through a temporary RefMut and drops no Rc.
    Program {
        id: "book/c15_08_rc_refcell",
        must_contain: &[("value@L6:call", "value immutably"), ("Rc::clone>a@L6:arrow", "a"), ("(temporary)@L7:dot", "RefMut"), ("value@L9:dot", "Rc is dropped")],
        must_not_contain: &[("value@L7:dot", "value mutably"), ("value@L9:dot", "RefCell is dropped"), ("a@L9:dot", "RefCell is dropped")],
        lines: &[Usable("value", 5, 9), Usable("a", 6, 9), Notch("(temporary)", 7), Notch("value", 9), Notch("a", 9), NoNotch("value", 7)],
        ..PROGRAM
    },
    // A tuple of numbers is copied: p can still be used, and nothing is dropped.
    Program {
        id: "book/c4_02_copy_tuple",
        must_contain: &[("p>q@L3:arrow", "p")],
        must_not_contain: &[("p>q@L3:arrow", "moves"), ("p>q@L3:arrow", "Move from")],
        lines: &[Usable("p", 2, 5), Usable("q", 3, 5), NoNotch("p", 5), NoNotch("q", 5)],
        ..PROGRAM
    },
    // s1's String moves to s2, so only s2 drops one.
    Program {
        id: "book/c4_04_move_let_plain",
        must_contain: &[("s1>s2@L3:arrow", "s1"), ("s1@L3:dot", "can't use s1")],
        must_not_contain: &[("s1@L5:dot", "String is dropped"), ("s1>s2@L3:arrow", "copied")],
        lines: &[Usable("s1", 2, 3), Unusable("s1", 3, 5), Usable("s2", 3, 5), Notch("s2", 5), NoNotch("s1", 5)],
        ..PROGRAM
    },
    // The caller gets a copy of i, or what s.len() returns. s is borrowed all
    // the time: its line runs past the return to L8.
    Program {
        id: "book/c4_07_first_word_loop",
        must_contain: &[("i>caller@L5:arrow", "i"), ("s@L13:call", "s immutably"), ("i@L3-4:line", "usize"), ("item@L3-4:line", "u8")],
        must_not_contain: &[("i@L3-4:line", "may have"), ("i>caller@L5:arrow", "moves"), ("word@L13:dot", "borrow")],
        lines: &[Usable("s", 1, 8), Usable("bytes", 2, 3), Usable("i", 3, 5), Usable("item", 3, 5), Usable("s", 12, 15), Notch("s", 15), NoNotch("i", 5), NoNotch("bytes", 9)],
        ..PROGRAM
    },
    // Both returns give a reference into s, so word keeps my_string borrowed
    // until L14. i is only read for the index.
    Program {
        id: "book/c4_09_first_word_str",
        must_contain: &[("my_string@L14:dot", "borrow of my_string"), ("s@L8:dot", "s"), ("first_word>word@L13:arrow", "first_word"), ("i>index@L5:arrow", "i")],
        must_not_contain: &[("i>index@L5:arrow", "moves"), ("word@L13-14:line", "owns")],
        lines: &[Arrow("s", "caller", 5), Arrow("s", "caller", 8), Usable("s", 1, 8), ReadOnly("my_string", 13, 14), Usable("word", 13, 14), Notch("my_string", 15), NoNotch("word", 15)],
        ..PROGRAM
    },
    // s and t both refer to the literal: no variable is borrowed, no borrow ends.
    Program {
        id: "book/c4_10_str_literal_copy",
        must_contain: &[("s>t@L3:arrow", "s")],
        must_not_contain: &[("s>t@L3:arrow", "moves"), ("t@L3:dot", "borrows s"), ("s@L3:dot", "can't use s")],
        absent_marks: &["t>s"],
        lines: &[Usable("s", 2, 4), Usable("t", 3, 4), NoNotch("s", 5), NoNotch("t", 5)],
        ..PROGRAM
    },
    // s's first String moves into takes, so L8 has nothing to drop; s then
    // owns a new String.
    Program {
        id: "book/c4_12_move_then_reassign",
        must_contain: &[("s>takes@L7:arrow", "takes"), ("s@L7:dot", "can't use s"), ("s@L8:dot", "String")],
        must_not_contain: &[("s@L8:dot", "old one is dropped"), ("s@L8:dot", "drops the old")],
        lines: &[Unusable("s", 7, 8), NoNotch("s", 8), Solid("s", 8, 10), Notch("s", 10), Notch("s", 3)],
        ..PROGRAM
    },
    // Only p.name moves: p.age stays usable, p as a whole doesn't, and
    // nothing of p needs a drop.
    Program {
        id: "book/c4_14_partial_move_field",
        must_contain: &[("p.name>n@L8:arrow", "p.name"), ("p@L9-10:line", "as a whole"), ("p@L9-10:line", "p.age"), ("p@L10:dot", "othing is left to drop")],
        must_not_contain: &[("p@L10:dot", "Person is dropped"), ("p.name@L7-8:line", "Person")],
        lines: &[Unusable("p.name", 8, 10), Usable("p.age", 7, 10), Notch("n", 10), NoNotch("p", 10), NoNotch("p.age", 10)],
        ..PROGRAM
    },
    // user1 and its fields have values from L14 on, when the struct is
    // complete, not from the line on which each field is written.
    Program {
        id: "book/c5_01_struct_field_read",
        must_contain: &[("String::from>user1.username@L11:arrow", "user1.username"), ("user1@L14:dot", "User")],
        must_not_contain: &[("user1.active@L10:dot", "now holds"), ("user1@L15-16:line", "no value")],
        lines: &[Unusable("user1.active", 10, 14), Unusable("user1.username", 11, 14), Usable("user1", 14, 16), Usable("user1.active", 14, 16), Notch("user1", 16), Notch("user1.username", 16), NoNotch("user1.active", 16)],
        ..PROGRAM
    },
    // The new String replaces only user1.email's old one, which is dropped on L11.
    Program {
        id: "book/c5_02_struct_field_assign",
        must_contain: &[("String::from>user1.email@L11:arrow", "user1.email"), ("user1.email@L11:dot", "old")],
        must_not_contain: &[("user1.email@L11:dot", "nothing to drop"), ("user1.email@L11:dot", "User is dropped")],
        lines: &[Notch("user1.email", 11), Solid("user1.email", 10, 13), Usable("user1", 10, 13), Usable("user1.username", 10, 13), Notch("user1", 13)],
        ..PROGRAM
    },
    // Both parameters move into the User that the caller gets.
    Program {
        id: "book/c5_03_build_user_shorthand",
        must_contain: &[("username>caller@L10:arrow", "username"), ("email>caller@L11:arrow", "email"), ("build_user>u@L16:arrow", "build_user")],
        must_not_contain: &[("username@L10:dot", "String is dropped"), ("username>caller@L10:arrow", "copied")],
        lines: &[Arrow("username", "caller", 10), Arrow("email", "caller", 11), Unusable("username", 10, 13), Unusable("email", 11, 13), Usable("u", 16, 18), Notch("u", 18), NoNotch("username", 13)],
        ..PROGRAM
    },
    // ..user1 copies active and moves username; user1.email stays and is
    // dropped with user1.
    Program {
        id: "book/c5_04_struct_update",
        must_contain: &[("user1.username>user2.username@L16:arrow", "user1.username"), ("user1.active>user2.active@L16:arrow", "user1.active"), ("user1@L17-18:line", "as a whole"), ("user1@L18:dot", "user1.username")],
        must_not_contain: &[("user1.active@L16:dot", "can't use user1.active"), ("user1.active@L16:dot", "moves"), ("user1@L18:dot", "othing is left")],
        absent_marks: &["user1.email>user2.email"],
        lines: &[Unusable("user1.username", 16, 18), Usable("user1.active", 12, 18), Usable("user1.email", 12, 18), Notch("user1.email", 18), Notch("user2", 18), NoNotch("user1.active", 18)],
        ..PROGRAM
    },
    // p moves into into_name as self, and self.name moves out to the caller,
    // so neither drops anything.
    Program {
        id: "book/c5_07_method_self_consume",
        must_contain: &[("p>into_name@L13:arrow", "into_name"), ("self.name>caller@L7:arrow", "self.name"), ("self@L8:dot", "othing is left to drop")],
        must_not_contain: &[("self@L8:dot", "Person is dropped"), ("self@L7:dot", "copied")],
        lines: &[Usable("self.name", 6, 7), Unusable("p", 13, 15), Unusable("self", 7, 8), NoNotch("self", 8), NoNotch("p", 15), Notch("n", 15)],
        ..PROGRAM
    },
    // size is copied twice, once for each field of the Rectangle.
    Program {
        id: "book/c5_08_assoc_fn_square",
        must_contain: &[("size>caller@L8:arrow", "size"), ("Rectangle::square>sq@L13:arrow", "Rectangle::square")],
        must_not_contain: &[("size@L8:dot", "moves"), ("size@L8:dot", "can't use size")],
        lines: &[Arrow("size", "caller", 8), Usable("size", 7, 9), Usable("sq", 13, 15), Usable("sq.width", 13, 15), NoNotch("size", 9), NoNotch("sq", 15)],
        ..PROGRAM
    },
    // can_hold borrows both rectangles for the call only.
    Program {
        id: "book/c5_09_can_hold",
        must_contain: &[("rect1@L15:call", "rect1 immutably"), ("rect2@L15:call", "rect2 immutably"), ("self@L8:dot", "self.width"), ("other@L8:dot", "other")],
        must_not_contain: &[("self@L8:dot", "moves"), ("rect1@L15:call", "mutably borrows")],
        lines: &[Usable("self", 7, 8), Usable("other", 7, 8), Usable("rect1", 13, 16), Usable("rect2", 14, 16), NoNotch("rect1", 16), NoNotch("rect2", 16)],
        ..PROGRAM
    },
    // The caller gets a copy of the i32, no reference: c is free after L13.
    Program {
        id: "book/c5_10_one_field_getter",
        must_contain: &[("self.n>caller@L7:arrow", "self.n"), ("c@L13:call", "c immutably"), ("get>v@L13:arrow", "get")],
        must_not_contain: &[("self@L7:dot", "stays borrowed"), ("self.n>caller@L7:arrow", "reference"), ("c@L13:dot", "keeps this borrow")],
        absent_marks: &["v>c", "c>v"],
        lines: &[Usable("c", 12, 15), Usable("v", 13, 15), Usable("self", 6, 7), NoNotch("c", 15)],
        ..PROGRAM
    },
    // An Option<i32> is copied into plus_one, so five can still be used.
    Program {
        id: "book/c6_03_plus_one",
        must_contain: &[("five>plus_one@L10:arrow", "plus_one"), ("x>i@L4:arrow", "x"), ("plus_one>none@L11:arrow", "plus_one")],
        must_not_contain: &[("five@L10:dot", "moves"), ("five@L10:dot", "can't use five"), ("x@L4:dot", "as a whole")],
        lines: &[Usable("five", 9, 13), Usable("six", 10, 13), Usable("x", 1, 6), NoNotch("x", 6), NoNotch("five", 13)],
        ..PROGRAM
    },
    // In the Some arm the String has surely moved to s, which drops it there.
    // After the match opt has nothing left to drop, whichever arm ran.
    Program {
        id: "book/c6_04_match_moves_string",
        must_contain: &[("opt>s@L4:arrow", "opt"), ("opt@L6-7:line", "as a whole")],
        must_not_contain: &[("opt@L4-5:line", "may have"), ("opt@L7:dot", "String is dropped"), ("opt@L7:dot", "f it still")],
        lines: &[Dashed("opt", 6, 7), NoNotch("opt", 7), Notch("s", 4)],
        ..PROGRAM
    },
    // s refers to the String inside opt; opt is whole again after the match.
    // The None arm has no s.
    Program {
        id: "book/c6_05_match_on_ref",
        must_contain: &[("s>opt@L4:arrow", "borrow of opt"), ("s@L4:dot", "immutable reference"), ("opt@L5:dot", "borrow of opt")],
        must_not_contain: &[("opt@L5:dot", "s isn't used"), ("opt@L5-6:line", "by s"), ("s@L4:dot", "moves to s")],
        lines: &[Usable("opt", 2, 8), ReadOnly("opt", 3, 4), Usable("opt", 6, 8), Notch("opt", 8), NoNotch("s", 4)],
        ..PROGRAM
    },
];
