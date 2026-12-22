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
];
