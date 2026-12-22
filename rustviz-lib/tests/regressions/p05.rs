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
];
