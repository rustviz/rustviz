//! Programs 401 to 480 of the old tests' list.
//!
//! Each entry's comment is the truth its texts are measured with; it holds
//! for the present texts and for those of `rustviz-plugin/src/account/`.

use crate::common::figures::{Line::*, Program, PROGRAM};

pub const PROGRAMS: &[Program] = &[
    // The u8 inside Some is copied to max, so config_max can still be used.
    Program {
        id: "book/c6_06_if_let_copy",
        must_contain: &[("max@L3:dot", "cop")],
        must_not_contain: &[("config_max@L3:dot", "moved"), ("config_max@L3:dot", "can't use")],
        lines: &[Usable("config_max", 2, 6), Usable("max", 3, 5)],
        ..PROGRAM
    },
    // The String in s moves to x when s is Some; when it is None there is nothing
    // to drop on the way out.
    Program {
        id: "book/c6_08_let_else",
        must_not_contain: &[("s@L3:dot", "String is dropped")],
        lines: &[Usable("s", 1, 2), Unusable("s", 4, 6), Usable("x", 4, 5), NoNotch("s", 6)],
        ..PROGRAM
    },
    // msg gets one of three &'static str when the match ends; nobody lends these
    // literals, and n is only read.
    Program {
        id: "book/c6_10_match_guard",
        must_not_contain: &[("msg@L8:dot", "borrow of n"), ("msg@L7-8:line", "to n"), ("n@L4:dot", "moved")],
        lines: &[Usable("n", 2, 9), Unusable("msg", 3, 4), ReadOnly("msg", 7, 8)],
        ..PROGRAM
    },
    // third refers to the element v[2]; v can only be read until third's last use
    // on L4.
    Program {
        id: "book/c8_02_vec_index_ref",
        must_not_contain: &[("third@L3-4:line", "to v."), ("v@L3:dot", "copied")],
        lines: &[ReadOnly("v", 3, 4), Usable("v", 4, 5), ReadOnly("third", 3, 4)],
        ..PROGRAM
    },
    // v stays borrowed only on the way to the Some arm: in the None arm it could
    // be changed or dropped.
    Program {
        id: "book/c8_03_vec_get_match",
        must_not_contain: &[("v@L6-7:line", "borrowed immutably")],
        lines: &[ReadOnly("v", 3, 4), Usable("v", 4, 8)],
        ..PROGRAM
    },
    // first gets a copy of the i32 v[0], so v isn't borrowed and push can change
    // it.
    Program {
        id: "book/c8_07_vec_index_copy",
        must_not_contain: &[("first@L3:dot", "copy of v."), ("v@L3:dot", "moved"), ("first@L3-5:line", "borrow")],
        lines: &[Solid("v", 3, 6), Usable("first", 3, 6)],
        ..PROGRAM
    },
    // count is a mutable reference to the i32 of word's entry; map is lent only
    // until *count += 1, and text is a literal nobody lends.
    Program {
        id: "book/c8_14_hashmap_entry",
        must_not_contain: &[("count@L7-8:line", "to map."), ("text@L4:dot", "borrow")],
        lines: &[Unusable("map", 7, 8), Solid("map", 8, 11), Usable("text", 4, 6)],
        ..PROGRAM
    },
    // The for loop takes v, and s owns one String per pass.
    Program {
        id: "book/c8_15_vec_for_by_value",
        must_contain: &[("v@L3:dot", "can't use v")],
        must_not_contain: &[("v@L6:dot", "Vec is dropped"), ("v@L6:dot", "resource is dropped"), ("s@L3:dot", "borrow")],
        lines: &[Usable("v", 2, 3), Unusable("v", 3, 6), Usable("s", 3, 5), NoNotch("v", 6)],
        ..PROGRAM
    },
    // When first returns Some, x gets the reference to v's first element; nothing
    // is moved out of v.
    Program {
        id: "book/c9_04_question_option",
        must_not_contain: &[("x@L2:dot", "moved"), ("v@L2:dot", "moved")],
        lines: &[Usable("v", 1, 3), ReadOnly("x", 2, 3), Usable("v", 7, 9), Notch("v", 9)],
        ..PROGRAM
    },
    // After the if, only the path that didn't panic goes on; v is dropped at the
    // end of main.
    Program {
        id: "book/c9_06_panic_branch",
        must_contain: &[("v@L7:dot", "is dropped")],
        must_not_contain: &[("v@L6:dot", "moved")],
        lines: &[Usable("v", 2, 4), Usable("v", 5, 7), Notch("v", 7)],
        ..PROGRAM
    },
    // r moves into unwrap_or_else, so main has nothing of r left to drop; the
    // closure drops the error e.
    Program {
        id: "book/c9_08_unwrap_or_else",
        must_contain: &[("r@L3:dot", "can't use r"), ("e@L3:dot", "drop")],
        must_not_contain: &[("r@L5:dot", "resource is dropped"), ("r@L5:dot", "Result is dropped")],
        lines: &[Usable("r", 2, 3), Unusable("r", 3, 5), NoNotch("r", 5), Usable("n", 3, 5)],
        ..PROGRAM
    },
    // calculate_length only borrows s1, so main still owns the String and drops
    // it; s has nothing to drop.
    Program {
        id: "calcLength",
        must_contain: &[("s1@L7:dot", "is dropped")],
        must_not_contain: &[("s1@L4:dot", "moved"), ("s1@L4:dot", "can't use")],
        lines: &[Usable("s1", 2, 7), Notch("s1", 7), NoNotch("s", 11), Usable("len", 4, 7)],
        ..PROGRAM
    },
    // s is put into take's argument before bar()? runs: when ? returns early, take
    // never runs and the waiting String is dropped.
    Program {
        id: "call_arg_before_try_1195",
        must_contain: &[("(temporary)@L14:dot", "drop")],
        must_not_contain: &[("s@L14:dot", "s moves into take"), ("w@L17:dot", "w moves into put")],
        lines: &[
            Usable("s", 13, 14), Unusable("s", 14, 20), Usable("w", 16, 17), Unusable("w", 17, 20), Usable("q", 17, 18),
            Unusable("q", 18, 20),
        ],
        ..PROGRAM
    },
    // Each arm moves its own variable into the argument, so after the call none of
    // them can be used, and the one that wasn't moved is dropped at the end.
    Program {
        id: "call_arg_branch_value_1174",
        must_not_contain: &[
            ("a@L15:dot", "a moves out of the if"),
            ("y@L18:dot", "String is dropped"),
            ("g@L25:dot", "g moves into take_opt"),
        ],
        lines: &[
            Usable("a", 13, 15), Dashed("a", 15, 28), Dashed("b", 15, 28), Dashed("e", 22, 28), Dashed("g", 25, 28),
            Usable("c", 12, 28), Usable("v", 19, 28),
        ],
        ..PROGRAM
    },
    // show gets a copy of the i32 v[0]: v stays with main, whole and usable.
    Program {
        id: "call_arg_element_copy_1170",
        must_not_contain: &[("v@L7:dot", "show borrows"), ("v@L7:dot", "moved")],
        absent_marks: &["v>show@L7:arrow"],
        lines: &[Usable("v", 6, 12), Usable("w", 8, 12)],
        ..PROGRAM
    },
    // config moves into run; its result goes to process::exit, which ends the
    // program before main's scope ends.
    Program {
        id: "call_arg_inner_call_1161",
        must_contain: &[("config@L20:dot", "can't use config")],
        must_not_contain: &[
            ("config@L20:dot", "into std::process::exit"),
            ("config@L20:dot", "into exit"),
            ("config@L20:dot", "is dropped"),
        ],
        absent_marks: &["config@L21:dot"],
        lines: &[Usable("config", 16, 20), Unusable("s", 19, 20), Usable("n", 18, 20)],
        ..PROGRAM
    },
    // len borrows v only for its own call, but the loop's iterator keeps v
    // borrowed up to the end of the loop.
    Program {
        id: "call_in_iter_loop",
        note: "only the borrow len took ends there; the loop's goes on, and drop(v) after L8 is E0505",
        must_not_contain: &[("v@L8:dot", "v is free")],
        lines: &[
            ReadOnly("v", 7, 9), Usable("v", 9, 26), ReadOnly("w", 11, 13), ReadOnly("s", 15, 17), ReadOnly("u", 19, 21),
            ReadOnly("t", 23, 25),
        ],
        // Right: "len's own borrow of v ends when len returns; the loop still borrows
        // v."
        known_wrong: &[("v@L8:dot", "On each pass, the immutable borrow of v ends when len returns.")],
        ..PROGRAM
    },
    // push(y) and first(y) borrow *y anew, first's borrow lives on in w; take(y)
    // moves y itself, and show(x) copies x.
    Program {
        id: "call_reborrow_kinds",
        must_contain: &[("y@L22:dot", "can't use y")],
        must_not_contain: &[("x@L26:dot", "moved"), ("x@L26:dot", "can't use x"), ("y@L19:dot", "moved")],
        lines: &[
            Unusable("s", 18, 22), Usable("s", 22, 27), Usable("y", 18, 20), Unusable("y", 20, 21), Usable("y", 21, 22),
            Unusable("y", 22, 27), ReadOnly("t", 25, 26), NoNotch("y", 27),
        ],
        ..PROGRAM
    },
    // u, a and b move into a tuple and an array that live only on their line; k,
    // len and m get plain values.
    Program {
        id: "call_result_len_and_tuple_field",
        must_not_contain: &[("a@L12:dot", "borrow of a"), ("len@L12:dot", "copy of a")],
        lines: &[
            Usable("u", 8, 9), Unusable("u", 9, 18), Unusable("a", 12, 18), Unusable("b", 12, 18), Usable("k", 9, 18),
            Usable("len", 12, 18), NoNotch("u", 18), NoNotch("a", 18),
        ],
        ..PROGRAM
    },
    // only_return and just_return store nothing in slot, they hand back their
    // second argument; store_second writes &q into second, not into first.
    Program {
        id: "known_bugs/call_slot_transfers_1898",
        must_not_contain: &[("returned@L39-40:line", "to a"), ("returned@L54-55:line", "to a"), ("slot@L56-57:line", "to r.")],
        absent_marks: &["b>slot@L39", "q>slot@L54", "q>first@L26"],
        lines: &[ReadOnly("q", 26, 28), ReadOnly("a", 38, 41), Usable("q", 26, 28), Usable("a", 41, 42), Usable("b", 41, 42)],
        ..PROGRAM
    },
    // A call of len doesn't end the borrow that r, the loop or it holds: v can be
    // changed only after their last use.
    Program {
        id: "call_while_shared",
        must_not_contain: &[("v@L7-8:line", "v owns its Vec"), ("v@L7:dot", "moved")],
        lines: &[
            ReadOnly("v", 6, 8), Usable("v", 8, 9), ReadOnly("v", 9, 12), Usable("v", 12, 13), ReadOnly("v", 13, 17),
            Usable("v", 17, 18),
        ],
        ..PROGRAM
    },
    // A cast makes a new value from a copy: n, b, c and e are numbers of their
    // own, and a and b stay usable.
    Program {
        id: "cast_let_binding",
        must_not_contain: &[
            ("n@L2:dot", "copy of len"),
            ("m@L3:dot", "copy of len"),
            ("e@L17:dot", "copy of d."),
            ("b@L14:dot", "borrow"),
        ],
        lines: &[
            Usable("n", 2, 6), Usable("m", 3, 8), Usable("b", 14, 19), Usable("a", 13, 19), ReadOnly("a", 16, 17),
            Usable("c", 15, 19),
        ],
        ..PROGRAM
    },
    // set changes the value inside c although r is a shared reference; r owns
    // nothing, and c is free again after L10.
    Program {
        id: "cell_ref_return",
        must_not_contain: &[("r@L9-10:line", "can't modify"), ("r@L9-10:line", "owns"), ("r@L10:dot", "only reads")],
        lines: &[Usable("c", 8, 12), Usable("r", 9, 10), NoNotch("c", 12), NoNotch("r", 12)],
        ..PROGRAM
    },
    // set and borrow_mut change what is inside the cell through a shared
    // reference; get only copies the value out.
    Program {
        id: "cell_through_ref_1149",
        must_not_contain: &[
            ("k@L10:dot", "get changes"),
            ("c@L6:dot", "only reads"),
            ("rc@L17:dot", "only reads"),
            ("rc@L18:dot", "moved"),
        ],
        lines: &[
            Usable("c", 13, 20), Usable("r", 14, 20), Usable("rc", 16, 18), Usable("k", 9, 10), NoNotch("c", 20),
            Notch("r", 20),
        ],
        ..PROGRAM
    },
    // In the else branch z holds its old String (y was None) or was moved into
    // take, so z can't be used there or after it.
    Program {
        id: "edition2024/chain_assign_then_move_603",
        must_not_contain: &[("z@L10-12:line", "z owns"), ("z@L12-13:line", "z owns"), ("z@L10-12:line", "z was moved")],
        lines: &[Usable("z", 7, 8), Unusable("z", 12, 13), Dashed("z", 12, 13), Dashed("y", 12, 13), NoNotch("z", 13)],
        ..PROGRAM
    },
    // In the else branch r refers to an element of v or to t: both stay borrowed
    // up to the println!, and are free after it.
    Program {
        id: "edition2024/chain_assigns_call_ref_1068",
        must_not_contain: &[("r@L12-13:line", "reference to v."), ("v@L13:dot", "v moves")],
        lines: &[
            Usable("v", 6, 17), Usable("t", 7, 17), ReadOnly("r", 9, 11), ReadOnly("r", 12, 13), ReadOnly("w", 36, 37),
            ReadOnly("u", 36, 37), Usable("w", 37, 38),
        ],
        ..PROGRAM
    },
    // In the else branch r refers to s or to t, so both stay borrowed up to the
    // println!, and are free after it.
    Program {
        id: "edition2024/chain_assigns_ref_603",
        must_not_contain: &[("r@L8-9:line", "reference to s."), ("r@L8-9:line", "reference to t.")],
        lines: &[ReadOnly("s", 8, 9), ReadOnly("t", 8, 9), Usable("s", 2, 11), Usable("t", 3, 11), ReadOnly("r", 8, 9)],
        ..PROGRAM
    },
    // r is read after the if and refers to s or to t: both are borrowed from the
    // join up to that println!.
    Program {
        id: "edition2024/chain_assigns_ref_after_603",
        must_not_contain: &[("r@L10-11:line", "reference to s."), ("r@L10-11:line", "reference to t.")],
        lines: &[ReadOnly("s", 10, 11), ReadOnly("t", 10, 11), Usable("s", 11, 12), Usable("t", 11, 12), ReadOnly("r", 10, 11)],
        ..PROGRAM
    },
    // longest's result may be either argument: q refers to c, d or t after the if,
    // so all three stay borrowed up to L29.
    Program {
        id: "edition2024/chain_assigns_ref_lenders_1068",
        must_not_contain: &[("q@L28-29:line", "reference to t."), ("r@L13-14:line", "reference to s.")],
        lines: &[
            ReadOnly("c", 28, 29), ReadOnly("d", 28, 29), ReadOnly("t", 28, 29), Usable("c", 29, 30), Usable("t", 29, 30),
            Usable("a", 15, 17), Usable("b", 15, 17), ReadOnly("r", 13, 14),
        ],
        ..PROGRAM
    },
    // s moves into take only when a > 2, inside the condition: after it s may be
    // gone, in both branches, so it can't be used.
    Program {
        id: "edition2024/chain_block_if_1287",
        must_not_contain: &[
            ("s@L18-19:line", "s owns"),
            ("s@L24-25:line", "s owns"),
            ("s@L41-42:line", "s owns"),
            ("s@L58-59:line", "s owns"),
        ],
        lines: &[
            Usable("s", 13, 14), Dashed("s", 18, 19), Dashed("s", 24, 25), Usable("s", 27, 33), Dashed("s", 41, 42),
            Dashed("s", 58, 59), NoNotch("s", 19), Notch("s", 33), Usable("w", 67, 69),
        ],
        ..PROGRAM
    },
    // r moves to wr only when o is Some, and wr's borrow of v ends when take
    // returns; when o is None r's borrow ends. v is free after the if either way.
    Program {
        id: "edition2024/chain_block_moves_ref_1262",
        must_not_contain: &[("v@L23-24:line", "borrowed"), ("v@L14-15:line", "borrowed")],
        lines: &[
            Unusable("v", 11, 12), Usable("v", 14, 15), Unusable("v", 18, 19), Usable("v", 23, 25), Unusable("r", 14, 15),
            Unusable("r", 23, 25),
        ],
        ..PROGRAM
    },
    // *r = a changes p through r before the test: the else branch still reads r,
    // whose String is the old or the new one.
    Program {
        id: "edition2024/chain_field_write_returns_1349",
        must_not_contain: &[("r@L9:dot", "previous resource or the new one"), ("p@L13-14:line", "borrowed")],
        lines: &[
            Unusable("p", 8, 9), Usable("p", 13, 14), Dashed("y", 13, 14), Usable("r", 8, 9), Usable("r.name", 22, 23),
            Unusable("p", 22, 23), Usable("p", 23, 24),
        ],
        ..PROGRAM
    },
    // The reference is last used inside the condition, so its borrow is over in
    // both branches, and the variable is free after the if.
    Program {
        id: "edition2024/chain_last_use_borrow_end_1279",
        must_not_contain: &[
            ("r@L6:dot", "r is copied"),
            ("r2@L21:dot", "moved"),
            ("a@L25-26:line", "borrowed"),
            ("e@L63-64:line", "borrowed"),
        ],
        lines: &[
            Unusable("a", 20, 21), Usable("a", 25, 27), ReadOnly("b", 32, 33), Usable("b", 31, 39), Unusable("d", 44, 45),
            Usable("d", 49, 51), Unusable("e", 56, 57), Usable("e", 63, 65),
        ],
        ..PROGRAM
    },
    // consume takes s inside the condition; the else branch gives s a new String,
    // and after the if s may hold nothing.
    Program {
        id: "edition2024/chain_move_then_reassign_247",
        must_not_contain: &[("s@L10-11:line", "s owns"), ("s@L11:dot", "its String is dropped")],
        lines: &[Usable("s", 3, 5), Usable("s", 8, 10), Dashed("s", 10, 11), NoNotch("s", 11)],
        ..PROGRAM
    },
    // In st, p was always moved before the assignment on L20, which so drops
    // nothing; in st2, p may have been moved, and L29 drops the old P only if it
    // wasn't.
    Program {
        id: "chain_wording_other_fn_1002",
        must_not_contain: &[
            ("p@L20:dot", "The old one is dropped"),
            ("p@L29:dot", "The old one is dropped."),
            ("p@L21:dot", "goes out of scope"),
        ],
        lines: &[
            Usable("p", 14, 16), Unusable("p", 16, 17), Usable("p", 20, 21), Dashed("p", 28, 29), Usable("p", 29, 31),
            NoNotch("p", 20), NoNotch("p", 29),
        ],
        ..PROGRAM
    },
    // x goes over a's elements and then b's, so both Vecs are lent for the whole
    // loop; f moves into chain, and y refers to d's elements.
    Program {
        id: "chain_writes_1082",
        must_not_contain: &[("x@L2-3:line", "to *a or *b"), ("y@L7-8:line", "to *c")],
        absent_marks: &["c@L8:dot"],
        lines: &[
            Unusable("a", 2, 4), Unusable("b", 2, 4), Unusable("c", 7, 9), Unusable("d", 7, 9), Unusable("e", 12, 14),
            Unusable("f", 12, 15), Unusable("p", 19, 21), Usable("p", 21, 25), Unusable("q", 19, 21),
        ],
        ..PROGRAM
    },
    // o.inner.x = 5 gives the i32 field a new value; nothing is moved, owned or
    // dropped.
    Program {
        id: "chained_field_assign",
        note: "the field held 0 since L17; the line changes it",
        must_not_contain: &[("o.inner.x@L18:dot", "owns"), ("o.inner.x@L18:dot", "moved"), ("o.inner.x@L18:dot", "dropped")],
        lines: &[Usable("o.inner.x", 17, 19), Usable("o", 17, 19), NoNotch("o", 19)],
        // Right: "o.inner.x changes to 5."
        known_wrong: &[("o.inner.x@L18:dot", "o.inner.x now holds an i32.")],
        ..PROGRAM
    },
    // s moves into p.name.first, and the String that was there is dropped; at the
    // end of main only p drops.
    Program {
        id: "chained_field_assign_move",
        must_contain: &[("s@L14:dot", "can't use s"), ("p.name.first@L14:dot", "drop")],
        must_not_contain: &[("s@L16:dot", "String is dropped"), ("s@L16:dot", "resource is dropped")],
        lines: &[Usable("s", 13, 14), Unusable("s", 14, 16), NoNotch("s", 16), Usable("p.name.first", 12, 16), Notch("p", 16)],
        ..PROGRAM
    },
    // s moved to old at the start; the code after `if true` never runs, but there
    // s may or may not get a new String.
    Program {
        id: "checked_only_join_1929",
        must_not_contain: &[("s@L67-68:line", "s owns"), ("old@L12:dot", "never")],
        lines: &[
            Usable("old", 2, 12), Unusable("old", 12, 13), Usable("old", 16, 24), Unusable("s", 16, 17),
            Usable("s", 56, 57), Dashed("s", 67, 68), Usable("owner", 70, 73),
        ],
        ..PROGRAM
    },
    // t lives in the closure's body: it is made and dropped at every call. f gets
    // its closure when the let ends on L9, and s is lent until the last call.
    Program {
        id: "clos1_body_local",
        must_contain: &[("t@L9:dot", "is dropped"), ("f@L6-10:line", "let ends")],
        must_not_contain: &[("f@L6:dot", "f now holds"), ("s@L6:dot", "moved")],
        lines: &[
            ReadOnly("s", 6, 11), Usable("s", 11, 12), Usable("f", 10, 12), Usable("t", 7, 9), Unusable("t", 9, 12),
            Notch("t", 9), Notch("s", 12),
        ],
        ..PROGRAM
    },
    // The move closures take v, s, p.name, w and t and are handed to the calls; n
    // is copied into its closure, and p.age stays with p.
    Program {
        id: "closure_arg_move_captures",
        must_contain: &[("v@L20:dot", "can't use v"), ("w@L35:dot", "can't use w")],
        must_not_contain: &[
            ("v@L20:dot", "v moves into thread::spawn"),
            ("n@L20:dot", "can't use n"),
            ("s@L40:dot", "String is dropped"),
        ],
        absent_marks: &["p.age@L30:dot"],
        lines: &[
            Usable("n", 19, 40), Usable("p.age", 29, 40), Unusable("v", 20, 40), Unusable("s", 26, 40),
            Unusable("p.name", 30, 40), Unusable("w", 35, 40), Unusable("t", 38, 40), NoNotch("v", 40), NoNotch("s", 40),
            NoNotch("t", 40),
        ],
        ..PROGRAM
    },
    // apply, run and map give back k and count when they return; keep hands the
    // closure back, so g keeps s borrowed until L27.
    Program {
        id: "closure_arg_ref_captures",
        must_not_contain: &[
            ("k@L20:dot", "moved"),
            ("count@L22:dot", "moved"),
            ("s@L26:dot", "only on this line"),
            ("g@L27-29:line", "borrows s"),
        ],
        lines: &[
            Usable("k", 19, 29), Usable("count", 21, 29), ReadOnly("s", 26, 27), Usable("s", 27, 29), Notch("s", 29),
            NoNotch("g", 29),
        ],
        ..PROGRAM
    },
    // f borrows s to print it: s can be read meanwhile, and is free after f's last
    // call. main drops s.
    Program {
        id: "closure_borrow_imm",
        must_contain: &[("s@L9:dot", "is dropped")],
        must_not_contain: &[("s@L6:dot", "moved"), ("s@L6:dot", "can't use"), ("f@L9:dot", "dropped")],
        lines: &[ReadOnly("s", 6, 7), Usable("s", 5, 9), Notch("s", 9), NoNotch("f", 9)],
        ..PROGRAM
    },
    // f borrows s mutably to change it: s can't be used until f's last call. main
    // drops s.
    Program {
        id: "closure_borrow_mut",
        must_contain: &[("s@L9:dot", "is dropped"), ("s@L6:dot", "mutabl")],
        must_not_contain: &[("s@L6:dot", "moved"), ("f@L9:dot", "dropped")],
        lines: &[Unusable("s", 6, 7), Usable("s", 7, 9), Notch("s", 9), NoNotch("f", 9)],
        ..PROGRAM
    },
    // 5 goes into the parameter x; add_one captures nothing.
    Program {
        id: "closure_call_copy_arg",
        must_not_contain: &[("add_one@L5:dot", "captur"), ("add_one@L6:dot", "moved"), ("add_one@L6:dot", "copy of")],
        lines: &[Usable("add_one", 5, 7), NoNotch("add_one", 7)],
        ..PROGRAM
    },
    // s is an argument: it moves into the call and is dropped there. consume
    // captured nothing.
    Program {
        id: "closure_call_move_arg",
        must_contain: &[("s@L8:dot", "can't use s")],
        must_not_contain: &[("s@L8:dot", "captur"), ("consume@L8:dot", "can't use consume"), ("consume@L9:dot", "dropped")],
        lines: &[Usable("s", 6, 8), Unusable("s", 8, 9), Usable("consume", 7, 9), NoNotch("s", 9), NoNotch("consume", 9)],
        ..PROGRAM
    },
    // push borrows s mutably for its call only; it captured nothing.
    Program {
        id: "closure_call_mutref_arg",
        must_contain: &[("s@L8:dot", "mutabl"), ("s@L10:dot", "is dropped")],
        must_not_contain: &[("s@L8:dot", "captur"), ("s@L8:dot", "moved")],
        lines: &[Usable("s", 6, 10), Usable("push", 7, 10), Notch("s", 10)],
        ..PROGRAM
    },
    // The call lends *ru to q for as long as it runs; g captured nothing, and ru
    // isn't moved.
    Program {
        id: "closure_call_mutref_var",
        note: "the program makes no new value there: g(ru) is a call",
        must_contain: &[("ru@L9:dot", "mutabl")],
        must_not_contain: &[("ru@L9:dot", "captur"), ("ru@L9:dot", "moved"), ("ru@L9:dot", "can't use ru")],
        lines: &[Unusable("s", 7, 9), Usable("s", 9, 10), Usable("ru", 7, 9), Usable("g", 8, 10)],
        // Right: "g(ru) borrows *ru mutably until the call returns."
        known_wrong: &[("ru@L9:dot", "The new value needs a mutable reference to *ru.")],
        ..PROGRAM
    },
    // y gets the number that the call of add_one returns, not a copy of the
    // closure.
    Program {
        id: "closure_call_result",
        must_not_contain: &[("add_one@L7:dot", "copied"), ("y@L7:dot", "copy of add_one"), ("y@L7:dot", "add_one() returns")],
        lines: &[Usable("add_one", 6, 9), Usable("y", 7, 9)],
        ..PROGRAM
    },
    // print borrows s for its call only, to read it; it captured nothing.
    Program {
        id: "closure_call_shared_ref_arg",
        must_contain: &[("s@L7:dot", "immutabl"), ("s@L9:dot", "is dropped")],
        must_not_contain: &[("s@L7:dot", "captur"), ("s@L7:dot", "moved"), ("t@L6:dot", "moved")],
        lines: &[Usable("s", 5, 9), Usable("print", 6, 9), Notch("s", 9)],
        ..PROGRAM
    },
    // The closure only borrows; the arm's last line moves the String out as the
    // value of the if. After it s, s4, s6 and s7 can't be used, and t, s5, t3 and
    // t4 own a String.
    Program {
        id: "closure_capture_arm_tail_1523",
        must_not_contain: &[("t@L8:dot", "t owns the String now"), ("s@L7:dot", "moved"), ("s4@L22-23:line", "s4 owns")],
        lines: &[
            Unusable("s", 11, 12), Dashed("s4", 22, 23), Dashed("s6", 32, 33), Dashed("s7", 44, 45), Usable("t", 11, 12),
            Usable("s5", 22, 23), Usable("t4", 44, 45), NoNotch("s4", 23),
        ],
        ..PROGRAM
    },
    // f holds only the reference r, so it drops nothing and s is free after its
    // call; g, h and n own a String and drop it.
    Program {
        id: "closure_capture_drops_1148",
        must_contain: &[("g@L21:dot", "dropped"), ("h@L29:dot", "dropped"), ("n@L44:dot", "dropped")],
        must_not_contain: &[("f@L13:dot", "dropped"), ("k@L37:dot", "dropped"), ("q.a@L35:dot", "as part of q")],
        lines: &[
            Unusable("s", 10, 12), Usable("s", 12, 15), Unusable("r", 11, 12), Dashed("t", 21, 22), Dashed("u", 31, 32),
            Dashed("m", 44, 45), NoNotch("f", 13), Notch("g", 21), Notch("h", 29), Notch("n", 44), NoNotch("k", 37),
        ],
        ..PROGRAM
    },
    // f, len and g borrow *r and *p, what the references point to; h borrows t
    // itself.
    Program {
        id: "closure_capture_through_ref",
        note: "Rust's word is a mutable borrow: the closure captures *r by mutable reference",
        must_not_contain: &[("r@L10:dot", "moved"), ("r@L13:dot", "mutable borrow of s"), ("p@L17:dot", "moved")],
        lines: &[
            Unusable("s", 9, 14), Unusable("r", 10, 11), Usable("r", 11, 13), ReadOnly("r", 13, 14), Unusable("n", 16, 18),
            Unusable("p", 17, 18), Unusable("t", 20, 21), Usable("s", 14, 23), Usable("t", 21, 23),
        ],
        // Right: "The closure borrows *r mutably."
        known_wrong: &[("r>f@L10:arrow", "The closure takes a unique borrow of *r.")],
        ..PROGRAM
    },
    // The closures only read r: show and the last one borrow r, len what it points
    // to. r and s stay readable all the time.
    Program {
        id: "closure_captures_ref_var_1180",
        must_not_contain: &[("r@L7:dot", "moved"), ("r@L8:dot", "resource"), ("r@L11:dot", "borrows s")],
        lines: &[
            ReadOnly("s", 6, 11), Usable("s", 11, 12), Usable("r", 6, 11), Usable("show", 7, 12), NoNotch("r", 12),
            Notch("s", 12),
        ],
        ..PROGRAM
    },
    // f takes only p.name, so p.nick stays with p and is dropped with it; g
    // borrows only q.nick, so q.name can move out.
    Program {
        id: "closure_disjoint_field_capture",
        must_contain: &[("p@L9:dot", "can't use p as a whole")],
        absent_marks: &["p.nick@L9:dot", "q.name@L12:dot", "p.name@L16:dot"],
        lines: &[
            Unusable("p.name", 9, 16), Usable("p.nick", 8, 16), ReadOnly("q.nick", 12, 13), Usable("q.nick", 13, 16),
            Usable("q.name", 11, 14), Unusable("q.name", 14, 16), Usable("r", 14, 16),
        ],
        ..PROGRAM
    },
    // The closure in w.f keeps s borrowed until its call on L21; t moves into
    // adder, whose closure is called at once, and m gets that call's result.
    Program {
        id: "closure_field_call",
        must_contain: &[("t@L24:dot", "can't use t")],
        must_not_contain: &[
            ("m@L24:dot", "that adder(t) returns"),
            ("t@L26:dot", "resource is dropped"),
            ("t@L26:dot", "String is dropped"),
        ],
        lines: &[
            ReadOnly("s", 20, 21), Usable("s", 21, 26), Unusable("t", 24, 26), NoNotch("t", 26), Usable("m", 24, 26),
            Usable("n", 21, 26),
        ],
        ..PROGRAM
    },
    // Calling h.f uses it up: it hands u's String to e, so only e has something to
    // drop.
    Program {
        id: "closure_field_call_once",
        must_contain: &[("e@L15:dot", "is dropped")],
        must_not_contain: &[("h.f@L13:dot", "into (h.f)"), ("h@L15:dot", "resource is dropped")],
        absent_marks: &["h.f@L15:dot"],
        lines: &[
            Usable("h.f", 12, 13), Unusable("h.f", 13, 15), Unusable("u", 12, 15), NoNotch("h", 15), NoNotch("u", 15),
            Notch("e", 15),
        ],
        ..PROGRAM
    },
    // The closure borrows only self.n, and iter only self.items: self.other can be
    // changed all the time.
    Program {
        id: "closure_field_capture_through_ref_1093",
        must_not_contain: &[
            ("x@L26-27:line", "let ends"),
            ("self@L30-31:line", "can't use self."),
            ("self.other@L21:dot", "self.n"),
            ("self.n@L20:dot", "iter borrows"),
        ],
        lines: &[
            ReadOnly("self.items", 20, 22), ReadOnly("self.n", 20, 22), Solid("self.other", 19, 23),
            Unusable("self.n", 26, 31), ReadOnly("self.items", 26, 31), Solid("self.other", 29, 32),
            ReadOnly("self.n", 35, 37), Solid("self.n", 37, 39), ReadOnly("self.n", 42, 44),
        ],
        ..PROGRAM
    },
    // c2 borrows s until its last use: that is its call in the else branch, and on
    // the other way the borrow is over when the inner if is decided, so s can be
    // assigned.
    Program {
        id: "closure_in_arm_nested_if_1528",
        must_contain: &[("s@L9:dot", "drop"), ("t@L9:dot", "can't use t"), ("s@L22:dot", "Some")],
        must_not_contain: &[("s@L13-14:line", "borrowed"), ("s@L9:dot", "borrowed")],
        absent_marks: &["c2>s@L22:arrow"],
        lines: &[
            Usable("s", 4, 14), ReadOnly("s", 24, 25), ReadOnly("s", 36, 37), Dashed("t", 13, 14), Dashed("t", 27, 28),
            Usable("s", 26, 28),
        ],
        ..PROGRAM
    },
    // Everything happens on one line: the pattern's borrow of v ends, then the
    // closure borrows v. After the line v is free.
    Program {
        id: "closure_in_one_line_arm_1420",
        must_contain: &[("v@L19:dot", "mutabl"), ("v@L9:dot", "is dropped")],
        must_not_contain: &[("v@L8:dot", "moved"), ("v@L25:dot", "still immutably borrowed")],
        lines: &[
            Usable("v", 7, 9), Usable("v", 12, 14), Solid("v", 17, 20), Usable("o", 18, 20), Usable("s", 24, 26),
            Notch("v", 9), Notch("s", 26),
        ],
        ..PROGRAM
    },
    // c reads the String behind r, so r's reference is used until c's last call;
    // in mutable, c borrows *r mutably and r can't be used until then.
    Program {
        id: "edition2024/closure_keeps_param_borrow_1419",
        note: "Rust's word is a mutable borrow: the closure captures *r by mutable reference",
        must_not_contain: &[("r@L12-13:line", "ended"), ("r@L12-13:line", "no value"), ("r@L12:dot", "can't use r")],
        lines: &[
            ReadOnly("r", 7, 13), ReadOnly("r", 16, 19), ReadOnly("r", 22, 27), Unusable("r", 36, 37), Usable("r", 37, 38),
            Usable("c", 12, 14), Dashed("o", 11, 14), Notch("s", 47),
        ],
        // Right: "The closure borrows *r mutably."
        known_wrong: &[("r>c@L36:arrow", "The closure takes a unique borrow of *r.")],
        ..PROGRAM
    },
    // keep hands the closure back, so g, h and k hold the closures' borrows until
    // their last call; m's closure owns v.
    Program {
        id: "closure_kept_by_callee",
        must_contain: &[("m@L29:dot", "dropped")],
        must_not_contain: &[
            ("s@L15:dot", "only on this line"),
            ("v@L27:dot", "v moves into keep"),
            ("h@L29:dot", "dropped"),
            ("v@L29:dot", "String is dropped"),
        ],
        lines: &[
            ReadOnly("s", 15, 16), Usable("s", 16, 29), Unusable("t", 19, 20), Usable("t", 20, 29), ReadOnly("u", 23, 25),
            Usable("u", 25, 29), Unusable("v", 27, 29), NoNotch("v", 29), Notch("m", 29), NoNotch("h", 29),
            NoNotch("g", 29),
        ],
        ..PROGRAM
    },
    // s and t move into the closure f, and are dropped with f at the end of main.
    Program {
        id: "closure_move_multi",
        must_contain: &[("s@L7:dot", "can't use s"), ("t@L7:dot", "can't use t"), ("f@L9:dot", "dropped")],
        must_not_contain: &[
            ("s@L9:dot", "String is dropped"),
            ("t@L9:dot", "String is dropped"),
            ("s@L7:dot", "borrows s mutably"),
            ("t@L7:dot", "borrows t mutably"),
        ],
        lines: &[
            Usable("s", 6, 7), Unusable("s", 7, 9), NoNotch("s", 9), Usable("t", 6, 7), Unusable("t", 7, 9),
            NoNotch("t", 9), Usable("f", 7, 9), Notch("f", 9),
        ],
        ..PROGRAM
    },
    // s moves into the closure f, and is dropped with f at the end of main.
    Program {
        id: "closure_move_single",
        must_contain: &[("s@L7:dot", "can't use s"), ("f@L9:dot", "dropped")],
        must_not_contain: &[("s@L9:dot", "String is dropped"), ("s@L7:dot", "borrows s mutably")],
        lines: &[Usable("s", 6, 7), Unusable("s", 7, 9), NoNotch("s", 9), Usable("f", 7, 9), Notch("f", 9)],
        ..PROGRAM
    },
    // f moves into v only when c is true; after the if it can't be used, and at
    // the end it is dropped only if it wasn't moved.
    Program {
        id: "closure_moved_in_branch_1158",
        must_contain: &[("f@L8:dot", "can't use f"), ("v@L11:dot", "is dropped"), ("f@L11:dot", "it still")],
        must_not_contain: &[("v@L11:dot", "{closure"), ("f@L11:dot", "closure is dropped."), ("f@L9-11:line", "f owns")],
        lines: &[
            Unusable("s", 5, 11), Usable("f", 5, 7), Dashed("f", 9, 11), NoNotch("f", 11), Notch("v", 11),
            Dashed("g", 17, 18), NoNotch("g", 18),
        ],
        ..PROGRAM
    },
    // g only holds &s, so h is a copy; g2 holds &mut t and g3 owns u, so h2 and h3
    // take them over. No assignment captures anything.
    Program {
        id: "closure_moved_or_copied",
        must_contain: &[
            ("h@L9:dot", "cop"),
            ("g2@L19:dot", "can't use g2"),
            ("g3@L28:dot", "can't use g3"),
            ("h3@L30:dot", "dropped"),
        ],
        must_not_contain: &[
            ("g@L9:dot", "captur"),
            ("g@L9:dot", "can't use g"),
            ("g2@L19:dot", "borrow of t ends"),
            ("h2@L22:dot", "dropped"),
        ],
        lines: &[
            ReadOnly("s", 8, 11), Usable("s", 11, 12), Usable("g", 8, 12), Unusable("t", 18, 20), Usable("t", 20, 22),
            Unusable("g2", 19, 22), Unusable("g3", 28, 30), Unusable("u", 27, 30), Notch("h3", 30), NoNotch("h2", 22),
            NoNotch("g3", 30),
        ],
        ..PROGRAM
    },
    // f takes m; apply only borrows f, and `let g = f` moves the closure to g. A
    // Mutex<i32> has nothing to drop.
    Program {
        id: "closure_mutex_795",
        must_contain: &[("f@L13:dot", "can't use f"), ("m@L9:dot", "can't use m"), ("f@L9-12:line", "let ends")],
        must_not_contain: &[
            ("f@L4:dot", "copied into f"),
            ("f@L9:dot", "f now holds"),
            ("g@L15:dot", "dropped"),
            ("f@L12:dot", "moved"),
            ("m@L10:dot", "ends when lock returns"),
        ],
        lines: &[
            Unusable("m", 9, 15), Usable("f", 12, 13), Unusable("f", 13, 15), Usable("g", 13, 15), NoNotch("g", 15),
            NoNotch("m", 15),
        ],
        ..PROGRAM
    },
    // The calls of f, q, w, g and m never return, so nothing after them runs: s4
    // and s5 never reach the end of their scope.
    Program {
        id: "closure_never_call_1562",
        must_contain: &[("h@L51:dot", "can't use h")],
        must_not_contain: &[("k@L43:dot", "moved"), ("t@L54:dot", "String is dropped"), ("s@L13:dot", "borrowed by f")],
        absent_marks: &["s4@L40:dot", "s5@L45:dot"],
        lines: &[
            Usable("s", 8, 11), Usable("s", 13, 19), Usable("s2", 21, 24), Usable("s2", 25, 27), Usable("s3", 29, 32),
            Usable("s3", 33, 35), Usable("s4", 37, 39), Unusable("t", 49, 54), Usable("h", 49, 50), Usable("h", 52, 54),
            NoNotch("t", 54), Notch("s", 19),
        ],
        ..PROGRAM
    },
    // own keeps t until main ends and drops it then; calling eat uses eat up,
    // because it hands u to drop.
    Program {
        id: "closure_owning_still_resource",
        must_contain: &[("own@L8:dot", "dropped"), ("eat@L7:dot", "can't use eat"), ("t@L3:dot", "can't use t")],
        must_not_contain: &[
            ("own@L4:dot", "can't use own"),
            ("eat@L8:dot", "resource is dropped"),
            ("t@L8:dot", "String is dropped"),
        ],
        lines: &[
            Unusable("t", 3, 8), Usable("own", 3, 8), Unusable("u", 6, 8), Usable("eat", 6, 7), Unusable("eat", 7, 8),
            Notch("own", 8), NoNotch("eat", 8), NoNotch("t", 8), NoNotch("u", 8),
        ],
        ..PROGRAM
    },
    // s and label move into the closure that goes to the caller, so adder and make
    // don't drop them; n is copied into it.
    Program {
        id: "closure_return_move",
        must_contain: &[("t@L17:dot", "can't use t"), ("n@L12:dot", "cop")],
        must_not_contain: &[
            ("s@L8:dot", "resource is dropped"),
            ("s@L8:dot", "String is dropped"),
            ("label@L13:dot", "String is dropped"),
            ("label@L13:dot", "resource is dropped"),
            ("n@L12:dot", "can't use n"),
            ("s@L7:dot", "s moves to the caller"),
        ],
        lines: &[
            Usable("s", 6, 7), Unusable("s", 7, 8), NoNotch("s", 8), Usable("label", 11, 12), Unusable("label", 12, 13),
            NoNotch("label", 13), Usable("n", 10, 13), Unusable("t", 17, 21), NoNotch("t", 21),
        ],
        ..PROGRAM
    },
    // The closures name the static COUNT, they don't capture or borrow it; COUNT
    // changes when they are called, and n gets a copy.
    Program {
        id: "closure_static_write_1203",
        must_not_contain: &[("f@L5:dot", "captur"), ("f@L5:dot", "borrow"), ("g@L7:dot", "borrow"), ("n@L9:dot", "moved")],
        lines: &[Usable("f", 5, 11), Usable("g", 7, 11), Usable("n", 9, 11), NoNotch("f", 11), NoNotch("n", 11)],
        ..PROGRAM
    },
    // f takes only t.0, so t.1 stays with t and is dropped with it; g borrows only
    // u.1, and u.0 moves to r after g's last call.
    Program {
        id: "closure_tuple_element_capture",
        must_contain: &[("t@L7:dot", "can't use t as a whole"), ("t.1@L14:dot", "dropped")],
        absent_marks: &["t.1@L7:dot", "u.0@L10:dot"],
        lines: &[
            Usable("t.1", 6, 14), Usable("t.0", 6, 7), Unusable("t.0", 7, 14), ReadOnly("u.1", 10, 11),
            Usable("u.1", 11, 14), Usable("u.0", 9, 12), Unusable("u.0", 12, 14), Notch("t.1", 14), Notch("u.1", 14),
            Usable("r", 12, 14),
        ],
        ..PROGRAM
    },
    // f, g, pr and push hold only references, so they drop nothing; their borrows
    // end at their last use.
    Program {
        id: "closure_value_not_resource",
        must_contain: &[("s@L15:dot", "is dropped"), ("v@L15:dot", "is dropped")],
        must_not_contain: &[
            ("f@L15:dot", "dropped"),
            ("pr@L15:dot", "dropped"),
            ("push@L15:dot", "dropped"),
            ("push@L14-15:line", "borrows v"),
            ("f@L7:dot", "moved"),
            ("pr@L10:dot", "moved"),
        ],
        lines: &[
            ReadOnly("s", 6, 8), ReadOnly("f", 7, 8), Usable("s", 8, 9), ReadOnly("s", 9, 10), Usable("s", 10, 15),
            Unusable("v", 12, 14), Usable("v", 14, 15), NoNotch("f", 15), NoNotch("g", 15), NoNotch("pr", 15),
            NoNotch("push", 15),
        ],
        ..PROGRAM
    },
    // f uses all of p, so p moves into it with both fields; calling f hands p on
    // to show, which drops it.
    Program {
        id: "closure_whole_struct_capture",
        must_contain: &[("p@L9:dot", "can't use p"), ("f@L10:dot", "can't use f")],
        must_not_contain: &[("p@L11:dot", "resource is dropped"), ("p@L11:dot", "P is dropped")],
        absent_marks: &["p.nick@L11:dot"],
        lines: &[
            Usable("p", 8, 9), Unusable("p", 9, 11), Unusable("p.name", 9, 11), Unusable("p.nick", 9, 11),
            Usable("f", 9, 10), Unusable("f", 10, 11), NoNotch("p", 11), NoNotch("f", 11),
        ],
        ..PROGRAM
    },
    // f borrows s and cond whichever branch its body takes; both are free after
    // the call, and main drops s.
    Program {
        id: "closure_with_cond",
        must_contain: &[("s@L18:dot", "is dropped"), ("f@L10-17:line", "let ends")],
        must_not_contain: &[("s@L18:dot", "may"), ("s@L10:dot", "moved"), ("f@L10:dot", "f now holds")],
        lines: &[ReadOnly("s", 10, 17), Usable("s", 17, 18), Usable("f", 17, 18), Notch("s", 18), NoNotch("f", 18)],
        ..PROGRAM
    },
    // get's borrow of v is over when the pattern doesn't match; p and q get their
    // references only when it does; only left goes into drop, right is dropped
    // with the tuple.
    Program {
        id: "cn1_census_producers",
        must_contain: &[("left@L27:dot", "can't use left"), ("right@L27:dot", "can't use right")],
        must_not_contain: &[
            ("y@L19-20:line", "to v."),
            ("x@L51-52:line", "to v."),
            ("pair@L32:dot", "Either way"),
            ("right@L27:dot", "moves into drop"),
            ("len@L56:dot", "moved"),
        ],
        lines: &[
            ReadOnly("v", 19, 20), Usable("v", 18, 22), ReadOnly("a", 31, 33), ReadOnly("b", 31, 33),
            Unusable("left", 27, 28), Unusable("right", 27, 28), ReadOnly("v", 51, 52), Usable("v", 52, 53),
            Dashed("c", 45, 46), NoNotch("left", 28), NoNotch("right", 28), NoNotch("c", 46),
        ],
        ..PROGRAM
    },
    // take(s) stands in an arm that n = 1 never takes, but the borrow checker
    // counts it: s can't be used after the match. L63 swaps t's two parts, and t
    // is whole again.
    Program {
        id: "edition2024/cn2w2_producers_batch_b",
        must_contain: &[("s@L24:dot", "can't use s"), ("t@L35:dot", "can't use t"), ("o@L44:dot", "can't use o")],
        must_not_contain: &[("t@L63:dot", "can't use t"), ("t@L63:dot", "old one is dropped"), ("s@L24:dot", "borrow")],
        lines: &[
            Usable("s", 21, 23), Dashed("s", 26, 27), Dashed("t", 37, 38), Unusable("n", 32, 33), Usable("n", 33, 38),
            Unusable("value", 42, 48), ReadOnly("text", 46, 47), Usable("t", 62, 70), Unusable("t", 70, 71),
            NoNotch("t", 71), Unusable("s", 78, 79),
        ],
        ..PROGRAM
    },
    // Destructuring moves p's two Strings to a and b, and they go on into arr;
    // first borrows arr[0] until f's last call. v moves into try_from.
    Program {
        id: "code_panel_colours_1189_1190",
        must_contain: &[("x@L9:dot", "can't use x"), ("v@L32:dot", "can't use v"), ("q@L21:dot", "can't use q as a whole")],
        must_not_contain: &[("v@L32:dot", "being built"), ("p@L17:dot", "resource is dropped"), ("o@L34:dot", "moved")],
        lines: &[
            Unusable("x", 9, 17), Unusable("p", 11, 17), ReadOnly("arr", 13, 15), Usable("arr", 15, 17),
            Usable("q.b", 20, 23), Unusable("q.b", 23, 25), Unusable("v", 32, 36), Usable("o", 27, 36), Usable("w", 32, 36),
            Notch("arr", 17), NoNotch("p", 17),
        ],
        ..PROGRAM
    },
];
