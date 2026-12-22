//! The 24 Book programs that only V1's table (`book.rs`) tested. Every row
//! is what Rust does at that mark, written down from the source before the
//! drawing was read. Moves, copies, borrow ends and drops are those of the
//! borrowck MIR: a value that moved out has no drop left, an i32 has none.
use super::*;

enum Fact {
    /// Mark (start of its id), phrase in Explain, phrase in Brief.
    Says(&'static str, &'static str, &'static str),
    /// The place goes out of scope here and its destructor runs.
    Dropped(&'static str),
    /// The place goes out of scope here with nothing to drop.
    NotDropped(&'static str),
}
use Fact::*;

fn holds(program: &str, facts: &[Fact]) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render(dir.path(), program);
    let doc = Document::parse(&svg).unwrap();
    let marks = |id: &str| -> Vec<(&str, &str)> {
        let found: Vec<_> = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-id").is_some_and(|s| s.starts_with(id)))
            .filter_map(|n| Some((n.attribute(replay::TEXT)?, n.attribute(replay::BRIEF)?)))
            .collect();
        assert!(!found.is_empty(), "{program}: no mark {id}");
        found
    };
    for fact in facts {
        match fact {
            Says(id, full, brief) => {
                let found = marks(id);
                assert!(found.iter().any(|(f, b)| f.contains(full) && b.contains(brief)), "{program} {id}: {found:?}");
            }
            Dropped(end) => {
                for (full, brief) in marks(end) {
                    assert!(full.contains("goes out of scope. Its resource is dropped."), "{program} {end}: {full}");
                    assert!(brief.contains("Resource dropped."), "{program} {end}: {brief}");
                }
            }
            NotDropped(end) => {
                for (full, brief) in marks(end) {
                    assert!(full.contains("goes out of scope"), "{program} {end}: {full}");
                    for text in [full, brief] {
                        let text = text.to_lowercase();
                        assert!(!text.contains("is dropped") || text.contains("nothing is dropped"), "{program} {end}: {text}");
                        assert!(!text.contains("resource dropped"), "{program} {end}: {text}");
                    }
                }
            }
        }
    }
}

#[test]
fn whole_values_move() {
    holds("c15_10_box_string_move", &[
        Says("b>c@L3:arrow", "Move from b to c.", "Move from b to c."),
        Says("b@L3:dot", "You can’t use b after this.", "b"),
        Dropped("c@L5:dot"),
        NotDropped("b@L5:dot"),
    ]);
    holds("c4_03_move_inner_block", &[
        Says("s1>s2@L4:arrow", "Move from s1 to s2.", "Move from s1 to s2."),
        Says("s1@L4:dot", "You can’t use s1 after this.", "s1"),
        Dropped("s2@L6:dot"),
        NotDropped("s1@L9:dot"),
        NotDropped("x@L9:dot"),
    ]);
    for list in ["x07_cons_qualified", "x12_cons_qualified_nested"] {
        holds(list, &[
            Says("list>_l@L8:arrow", "Move from list to _l.", "Move from list to _l."),
            Says("list@L8:dot", "You can’t use list after this.", "list"),
            Dropped("_l@L9:dot"),
            NotDropped("list@L9:dot"),
        ]);
    }
}

#[test]
fn values_move_into_and_out_of_calls() {
    holds("c4_05_gives_ownership", &[
        Says("some_string>", "Move from some_string to the return value.", "some_string"),
        Says("some_string@L3:dot", "You can’t use some_string.", "some_string"),
        NotDropped("some_string@L4:dot"),
        Says("s1@L7:dot", "s1 now owns a String.", "s1"),
        Dropped("s1@L9:dot"),
    ]);
    // Coin has no Copy impl and no payload: the call takes c, the match
    // only reads coin, and neither end runs a destructor.
    holds("c6_02_match_coin", &[
        Says("c@L19:dot", "You can’t use c. This Coin value isn’t Copy.", "c"),
        Says("v@L19:dot", "v now holds a u8.", "v"),
        NotDropped("coin@L15:dot"),
        NotDropped("c@L21:dot"),
    ]);
    holds("c9_03_expect_string", &[
        Says("maybe>", "Move from maybe to expect.", "maybe"),
        Says("maybe@L3:dot", "You can’t use maybe. This Option value isn’t Copy.", "maybe"),
        Says("s@L3:dot", "s now owns a String.", "s"),
        NotDropped("maybe@L5:dot"),
        Dropped("s@L5:dot"),
    ]);
}

/// `return s` runs on one path only, so s is dropped on the other only.
#[test]
fn an_early_return_moves_on_its_path_only() {
    holds("m_08_early_return_string", &[
        Says("s@b3_p0@L3:dot", "When flag is true, s’s resource has moved.", "When flag is true"),
        Says("s@b3_p0@L6:dot", "When flag is false, s goes out of scope. Its resource is dropped.", "When flag is false"),
        Says("s@b4_p1@L10:dot", "s’s resource has moved into pick. You can’t use s.", "s"),
        Says("r@L10:dot", "r now owns a String.", "r"),
        NotDropped("s@b4_p1@L12:dot"),
        Dropped("r@L12:dot"),
    ]);
}

/// The String leaves opt in the Some arm. None holds no String, so opt has
/// nothing left to drop on either path.
#[test]
fn a_payload_moves_out_in_its_arm() {
    holds("x16_match_arm_block_body", &[
        Says("opt@L4:dot", "In the Some arm, moving the String in opt out means you can’t use opt as a whole.", "In the Some arm"),
        Says("s@L4:dot", "In the Some arm, s now holds a String moved from the String in opt.", "In the Some arm"),
        Says("s@L6:dot", "In the Some arm, s goes out of scope. Its resource is dropped.", "In the Some arm"),
        NotDropped("opt@L9:dot"),
    ]);
    holds("x17_match_arm_fn_call_body", &[
        Says("s@b4_p1@L8:dot", "In the Some arm, s’s resource has moved into show.", "In the Some arm"),
        NotDropped("s@b4_p1@L8:dot"),
        Dropped("s@b3_p0@L3:dot"),
        NotDropped("opt@L11:dot"),
    ]);
}

#[test]
fn copies_leave_the_source_usable() {
    holds("m_06_tuple_index", &[
        Says("tup.0>x@L3:arrow", "Copy from tup.0 to x.", "tup.0"),
        Says("tup.1>y@L3:arrow", "you can still use tup.1.", "tup.1"),
        Says("tup.2>z@L3:arrow", "you can still use tup.2.", "tup.2"),
        Says("tup.0>five_hundred@L4:arrow", "you can still use tup.0.", "tup.0"),
        NotDropped("tup@L6:dot"),
    ]);
    holds("m_09_struct_destructure", &[
        Says("p.x>x@L8:arrow", "Copy from p.x to x.", "p.x"),
        Says("p.y>y@L8:arrow", "Copy from p.y to y.", "p.y"),
        NotDropped("p@L10:dot"),
    ]);
    holds("x04_tuple_field_simple", &[
        Says("t.0>a@L3:arrow", "Copy from t.0 to a. t.0’s type is Copy, so you can still use t.0.", "t.0"),
        NotDropped("t@L5:dot"),
    ]);
    // Option<i32> is Copy: unwrap_or takes a copy, is_some then borrows x.
    holds("c6_09_option_unwrap_or", &[
        Says("x>", "Copy from x to unwrap_or.", "x"),
        Says("x@L4:dot", "The immutable borrow of x ends when is_some returns.", "is_some"),
        NotDropped("x@L6:dot"),
    ]);
}

/// Two-phase or not, a method's borrow of its receiver ends when the call
/// returns, if the result holds no reference. `trim`'s does, and `len`
/// reads it last; `iter`'s does, and `sum` consumes it.
#[test]
fn a_receiver_is_free_again_after_the_call() {
    holds("c8_08_string_push_char", &[
        Says("s@L3:dot", "push borrows s mutably (requires mut on s) until the call returns.", "push"),
        Dropped("s@L5:dot"),
    ]);
    holds("c5_10_one_field_getter", &[
        Says("self.n>", "Copy from self.n to the return value.", "self.n"),
        Says("c@L13:dot", "The immutable borrow of c ends when get returns.", "get"),
        NotDropped("c@L15:dot"),
    ]);
    holds("m_12_method_chain_trim_len", &[
        Says("s@L3:dot", "trim borrows s immutably. The immutable borrow of s ends when len returns.", "len"),
        Dropped("s@L5:dot"),
    ]);
    holds("c13_09_iter_sum", &[
        Says("v1@L3:dot", "iter borrows v1 immutably. The immutable borrow of v1 ends when sum returns.", "sum"),
        Dropped("v1@L5:dot"),
        NotDropped("total@L5:dot"),
    ]);
}

/// A borrow ends at the last use of the reference, not at its scope's end.
#[test]
fn a_borrow_lasts_until_the_last_use() {
    holds("m_03_nested_block_borrow", &[
        Says("a@L5:dot", "r receives an immutable reference to a.", "a borrowed for r"),
        Says("a@L6:dot", "The immutable borrow of a created for r ends", "borrow of a"),
        Dropped("b@L7:dot"),
        NotDropped("r@L7:dot"),
        Dropped("a@L9:dot"),
    ]);
    holds("m_13_return_ref_from_vec", &[
        Says("f@L7:dot", "Rust keeps v borrowed through the last direct use of f.", "f"),
        Says("v@b5_p1@L8:dot", "borrow of v", "v"),
        NotDropped("v@b3_p0@L3:dot"),
        Dropped("v@b5_p1@L9:dot"),
    ]);
    holds("x08_mut_ref_deref_compound_main", &[
        Says("n@L3:dot", "r receives a mutable reference to n (requires mut on n).", "n"),
        Says("n@L4:dot", "This writes a new value to n through r. The mutable borrow of n created for r ends here.", "n"),
        Says("n@L5:dot", "The immutable borrow of n ends", "n"),
        NotDropped("n@L6:dot"),
    ]);
}

#[test]
fn computed_values_move_nothing() {
    for (program, mark, end) in [
        ("c9_02_parse_unwrap", "n@L2:dot", "n@L4:dot"),
        ("x06_const_in_expr", "x@L4:dot", "x@L6:dot"),
        ("m_16_match_range", "n@L2:dot", "n@L7:dot"),
    ] {
        holds(program, &[Says(mark, "now holds an i32.", "an i32"), NotDropped(end)]);
    }
}
