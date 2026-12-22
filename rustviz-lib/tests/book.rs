//! The Rust Book corpus: `rustviz-plugin/tests/book/*.rs`, 127 short
//! programs in the style of The Rust Programming Language (chapters 4 to
//! 15, plus a few extras).
//!
//! The table says, per program, what its page must tell the reader and at
//! which mark. Every claim was reviewed by hand against Rust. Each entry has
//!
//!   * `says`: a mark (the start of its `data-rv-id`) and a sentence its
//!     tooltip must contain;
//!   * `no_drop`: a scope end where no destructor runs, so the tooltip must
//!     not say that one does;
//!   * `never`: a false sentence a page once showed, in today's words, with
//!     the part of the mark's id it is false on (`""`: anywhere in the
//!     figure);
//!   * `known_wrong`: a false sentence still shown. The test fails when it
//!     is gone: move it to `never`.
//!
//! See `rustviz-plugin/tests/book/README.md`.
//!
//! Environment:
//!   * `RV_BOOK_ONLY=c4_,m_1` runs only the programs whose id starts with
//!     one of the comma-separated prefixes.
//!   * `RV_BOOK_DUMP=<dir>` writes `<dir>/<id>.txt` with every tooltip as
//!     `L<line> <text>`.
//!   * `RV_BOOK_JOBS=<n>` sets the number of parallel plugin runs (default: the
//!     number of cores).
//!
//! Like `corpus.rs`, this runs the *installed* plugin (`cargo rv-plugin`).

mod common;

use common::svg::attr;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use rustviz_lib::Rustviz;

/// The start (`says`) or a part (`never`) of a `data-rv-id`, and a sentence.
type Claim = (&'static str, &'static str);

struct Snippet {
    /// File stem in `rustviz-plugin/tests/book/`; the prefix is the probe id.
    id: &'static str,
    says: &'static [Claim],
    no_drop: &'static [&'static str],
    never: &'static [Claim],
    known_wrong: &'static [Claim],
}

const E: Snippet = Snippet { id: "", says: &[], no_drop: &[], never: &[], known_wrong: &[] };

const BOOK: &[Snippet] = &[
    // Chapter 4: ownership, references, slices
    Snippet {
        id: "c4_01_clone",
        says: &[
            ("s1@L3:dot", "The immutable borrow of s1 ends when clone returns."),
            ("s1@L5:dot", "s1 goes out of scope. Its resource is dropped."),
            ("s2@L5:dot", "s2 goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c4_02_copy_tuple",
        says: &[
            ("p>q@L3:arrow", "Copy from p to q."),
        ],
        ..E
    },
    Snippet {
        id: "c4_03_move_inner_block",
        says: &[
            ("s1>s2@L4:arrow", "Move from s1 to s2."),
            ("s2@L6:dot", "s2 goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s1@L9:dot"],
        ..E
    },
    Snippet {
        id: "c4_04_move_let_plain",
        says: &[
            ("s1>s2@L3:arrow", "Move from s1 to s2."),
            ("s2@L5:dot", "s2 goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s1@L5:dot"],
        ..E
    },
    Snippet {
        id: "c4_05_gives_ownership",
        says: &[
            ("some_string>caller@L3:arrow", "Move from some_string to the return value."),
            ("gives_ownership>s1@L7:arrow", "s1 receives the value returned by gives_ownership."),
        ],
        no_drop: &["some_string@L4:dot"],
        ..E
    },
    Snippet {
        id: "c4_06_nll_shared_then_mut",
        says: &[
            ("s>r1@L3:arrow", "r1 receives an immutable reference to s."),
            ("s>r2@L4:arrow", "r2 receives an immutable reference to s."),
            ("s>r3@L6:arrow", "r3 receives a mutable reference to s (requires mut on s)."),
            ("r3@L6-7:line", "r3 holds a mutable reference here."),
            ("r1>s@L5:arrow", "The immutable borrow of s created for r1 ends when the call in println! returns."),
            ("s@L9:dot", "s goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "r3 now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c4_07_first_word_loop",
        says: &[
            ("s@b3_p0@L1:dot", "s receives an immutable reference from the caller."),
            ("first_word>word@L13:arrow", "word receives the value returned by first_word."),
            ("item@L4:dot", "On each pass, this copies the value in item."),
        ],
        never: &[
            ("", "Copy from item to =="),
            ("", "bytes now owns"),
            ("", "Copy from as_bytes to bytes."),
            ("@L2:", "The immutable borrow of s ends"),
        ],
        ..E
    },
    Snippet {
        id: "c4_08_string_slices",
        says: &[
            ("s>hello@L3:arrow", "hello now holds an immutable reference into s."),
            ("s>world@L4:arrow", "world now holds an immutable reference into s."),
            ("hello>s@L5:arrow", "The immutable borrow of s used for hello ends when the call in println! returns."),
            ("world>s@L5:arrow", "The immutable borrow of s used for world ends when the call in println! returns."),
        ],
        never: &[
            ("", "hello now owns"),
            ("", "world now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c4_09_first_word_str",
        says: &[
            ("s>caller@L8:arrow", "When the loop runs out of items, this function returns an immutable reference into s."),
            ("s@L1:dot", "s receives an immutable reference from the caller."),
            ("word@L13-14:line", "word holds an immutable reference here."),
            ("word>my_string@L14:arrow", "The immutable borrow of my_string ends when the call in println! returns."),
            ("my_string@L15:dot", "my_string goes out of scope. Its resource is dropped."),
            ("item@L4:dot", "On each pass, this copies the value in item."),
        ],
        never: &[
            ("", "Copy from item to =="),
            ("", "bytes now owns"),
            ("", "word now owns"),
            ("", "s’s resource has moved"),
            ("", "Move from s to the return value."),
            ("", "The immutable borrow of *word created for word ends"),
            ("", "Copy from first_word to word."),
            ("@L13:", "The immutable borrow of my_string ends"),
        ],
        ..E
    },
    Snippet {
        id: "c4_10_str_literal_copy",
        says: &[
            ("s>t@L3:arrow", "Copy from the immutable reference in s to t."),
        ],
        never: &[
            ("", "s now owns"),
            ("", "The immutable borrow of *s created for s ends"),
            ("", "The immutable borrow of *t created for t ends"),
        ],
        ..E
    },
    Snippet {
        id: "c4_11_array_slice",
        says: &[
            ("a>slice@L3:arrow", "slice now holds an immutable reference into a."),
            ("a@L5:dot", "a goes out of scope."),
        ],
        never: &[
            ("", "a goes out of scope. Nothing is left to drop."),
        ],
        ..E
    },
    Snippet {
        id: "c4_12_move_then_reassign",
        says: &[
            ("s@b3_p0@L1:dot", "s receives a value from the caller."),
            ("s@b4_p1>takes@L7:arrow", "Move from s to s in takes."),
            ("String::from>s@b4_p1@L8:arrow", "The String returned by String::from moves to s, reinitializing it."),
            ("s@b4_p1@L10:dot", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c4_13_change_then_use",
        says: &[
            ("some_string@L1:dot", "some_string receives a mutable reference from the caller."),
            ("some_string@L1-2:line", "some_string holds a mutable reference here."),
            ("some_string@L2:dot", "push_str borrows *some_string mutably until the call returns."),
            ("s@L7:dot", "change borrows s mutably (requires mut on s) until the call returns."),
            ("s@L9:dot", "s goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "some_string now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c4_14_partial_move_field",
        says: &[
            ("p.name>n@L8:arrow", "Move from p.name to n."),
            ("n@L10:dot", "n goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c4_15_mutate_copy_int",
        says: &[
            ("x>caller@L3:arrow", "Copy from x to the return value."),
            ("a>add_one@L8:arrow", "Copy from a to x in add_one."),
            ("add_one>b@L8:arrow", "b receives the value returned by add_one."),
        ],
        never: &[
            ("", "x’s resource has moved"),
            ("", "Move from x to the return value."),
        ],
        ..E
    },
    // Chapter 5: structs and methods
    Snippet {
        id: "c5_01_struct_field_read",
        says: &[
            ("String::from>user1.username@L11:arrow", "The value returned by String::from moves to user1.username."),
            ("String::from>user1.email@L12:arrow", "The value returned by String::from moves to user1.email."),
            ("user1.username@L16:dot", "user1.username goes out of scope with user1."),
            ("user1.email@L16:dot", "user1.email goes out of scope with user1."),
        ],
        ..E
    },
    Snippet {
        id: "c5_02_struct_field_assign",
        says: &[
            ("user1.email@L11:dot", "Rust drops the old value in user1.email before replacing it."),
            ("user1.username@L13:dot", "user1.username goes out of scope with user1."),
            ("user1.email@L13:dot", "user1.email goes out of scope with user1."),
        ],
        ..E
    },
    Snippet {
        id: "c5_03_build_user_shorthand",
        says: &[
            ("email@L7:dot", "email receives a value from the caller."),
            ("username>caller@L10:arrow", "Move from username to field username of the return value."),
            ("email>caller@L11:arrow", "Move from email to field email of the return value."),
            ("build_user>u@L16:arrow", "u receives build_user’s return value, with separate String::from results moved into parameters 1 and 2."),
            ("u.username@L18:dot", "u.username goes out of scope with u."),
            ("u.email@L18:dot", "u.email goes out of scope with u."),
        ],
        no_drop: &["email@L13:dot", "username@L13:dot"],
        never: &[
            ("", "email goes out of scope. Its resource is dropped."),
            ("", "username goes out of scope. Its resource is dropped."),
            ("", "u.username goes out of scope. Nothing is left to drop."),
            ("", "u.email goes out of scope. Nothing is left to drop."),
        ],
        ..E
    },
    Snippet {
        id: "c5_04_struct_update",
        says: &[
            ("String::from>user2.email@L14:arrow", "The value returned by String::from moves to user2.email."),
            ("user1.username>user2.username@L16:arrow", "Move from user1.username to user2.username."),
            ("user2.username@L18:dot", "user2.username goes out of scope with user2."),
            ("user1.email@L18:dot", "The value in user1.email is dropped here."),
            ("user2.email@L18:dot", "user2.email goes out of scope with user2."),
            ("user1@L18:dot", "user1.username was moved out, so only user1.email is dropped."),
        ],
        never: &[
            ("", "user1.username goes out of scope. Its resource is dropped."),
            ("", "user2.username goes out of scope. Nothing is left to drop."),
            ("", "user1 goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c5_05_tuple_struct",
        says: &[
            ("black.0>r@L5:arrow", "Copy from black.0 to r."),
            ("black.2@L6:dot", "println! borrows black.2 immutably for formatting."),
            ("black@L7:dot", "black goes out of scope."),
        ],
        never: &[
            ("", "black goes out of scope. Its resource is dropped."),
            ("", "Move from Color to black."),
        ],
        ..E
    },
    Snippet {
        id: "c5_06_method_mut_self",
        says: &[
            ("self.n@L7:dot", "This assignment writes a new value to self.n."),
            ("self@L6:dot", "self receives a mutable reference from the caller."),
            ("self@L6-7:line", "self holds a mutable reference here."),
            ("c@L13:dot", "inc borrows c mutably (requires mut on c) until the call returns."),
            ("c@L16:dot", "c goes out of scope."),
        ],
        never: &[
            ("", "c goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c5_07_method_self_consume",
        says: &[
            ("self@L6:dot", "self receives a value from the caller."),
            ("self.name>caller@L7:arrow", "Move from self.name to the return value."),
            ("self@L7:dot", "self.name moved out, so you can’t use self after this."),
            ("self@L8:dot", "Nothing is left to drop."),
        ],
        no_drop: &["p@L15:dot"],
        never: &[
            ("", "p goes out of scope. Its resource is dropped."),
            ("", "p.name goes out of scope. Its resource is dropped."),
            ("", "self goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c5_08_assoc_fn_square",
        says: &[
            ("Rectangle::square>sq@L13:arrow", "sq receives the value returned by Rectangle::square."),
            ("sq@L15:dot", "sq goes out of scope."),
        ],
        never: &[
            ("", "sq goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c5_09_can_hold",
        says: &[
            ("self@L8:dot", "The function won’t use self directly after either branch."),
            ("other@L8:dot", "The function won’t use other directly after either branch."),
            ("self@L7:dot", "self receives an immutable reference from the caller."),
            ("other@L7:dot", "other receives an immutable reference from the caller."),
            ("rect1@L15:dot", "The immutable borrow of rect1 ends when can_hold returns."),
            ("rect2@L15:dot", "The immutable borrow of rect2 ends when can_hold returns."),
        ],
        never: &[
            ("", "self now owns"),
            ("", "other now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c5_10_one_field_getter",
        says: &[
            ("self@L6:dot", "self receives an immutable reference from the caller."),
            ("c@L13:dot", "The immutable borrow of c ends when get returns."),
        ],
        never: &[
            ("", "self now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c5_11_derive_debug",
        says: &[
            ("rect1@L9:call", "println! borrows rect1 immutably for formatting."),
            ("rect1@L11:dot", "rect1 goes out of scope."),
        ],
        never: &[
            ("", "rect1 goes out of scope. Its resource is dropped."),
            ("", "self receives an immutable reference from the caller."),
            ("", "f receives a mutable reference from the caller."),
        ],
        ..E
    },
    Snippet {
        id: "c5_12_dbg_macro",
        says: &[
            ("scale@L8:dot", "scale now holds a u32."),
            ("rect1@L13:dot", "dbg! receives an immutable reference to rect1."),
            ("rect1@L14:dot", "rect1 goes out of scope."),
        ],
        never: &[
            ("", "rect1 goes out of scope. Its resource is dropped."),
            ("", "self receives an immutable reference from the caller."),
            ("", "f receives a mutable reference from the caller."),
        ],
        ..E
    },
    // Chapter 6: enums and matching
    Snippet {
        id: "c6_01_enum_data",
        says: &[
            ("home>_a@L9:arrow", "Move from home to _a."),
            ("loopback>_b@L10:arrow", "Move from loopback to _b."),
            ("_a@L11:dot", "No field of V4 needs dropping."),
            ("_b@L11:dot", "_b goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["loopback@L11:dot"],
        never: &[
            ("", "Move from IpAddr::V4 to home."),
        ],
        ..E
    },
    Snippet {
        id: "c6_02_match_coin",
        says: &[
            ("c>value_in_cents@L19:arrow", "Move from c to coin in value_in_cents."),
            ("coin@L15:dot", "Parameter coin goes out of scope when the function returns."),
            ("value_in_cents>v@L19:arrow", "v receives the value returned by value_in_cents."),
            ("c@L21:dot", "c goes out of scope."),
        ],
        never: &[
            ("", "Move from Coin::Dime to c."),
            ("", "c goes out of scope. Nothing is left to drop."),
            ("", "coin goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c6_03_plus_one",
        says: &[
            ("five>plus_one@L10:arrow", "Copy from five to x in plus_one."),
            ("plus_one>six@L10:arrow", "six receives the value returned by plus_one."),
        ],
        ..E
    },
    Snippet {
        id: "c6_04_match_moves_string",
        says: &[
            ("s@L4:dot", "s goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["opt@L7:dot"],
        ..E
    },
    Snippet {
        id: "c6_05_match_on_ref",
        says: &[
            ("s>opt@L4:arrow", "In the Some arm, the immutable borrow of opt ends when the call in println! returns."),
            ("s@L4:dot", "In the Some arm, s holds an immutable reference to the String in opt’s Some variant."),
            ("opt@L8:dot", "opt goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "The immutable borrow of opt created for s ends"),
        ],
        ..E
    },
    Snippet {
        id: "c6_06_if_let_copy",
        says: &[
            ("config_max>max@L3:arrow", "In the Some arm, copy from the Some part of config_max to max."),
            ("max@L4:dot", "In the Some arm, the immutable borrow of max ends when the call in println! returns."),
        ],
        no_drop: &["max@L5:dot", "config_max@L6:dot"],
        never: &[
            ("", "max now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c6_07_if_let_else_string",
        says: &[
            ("n@L5:dot", "In the Some arm, n goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["name@L8:dot"],
        ..E
    },
    Snippet {
        id: "c6_08_let_else",
        says: &[
            ("s@L4:dot", "When Rust matches Some, moving the String in s out means you can’t use s as a whole."),
            ("s>x@L4:arrow", "When Rust matches Some, move from the String in s to x."),
            ("x@L4:dot", "When Rust matches Some, x now holds a String moved from the String in s."),
            ("x>caller@L5:arrow", "When Rust matches Some, move from x to the return value."),
            ("describe>d@L9:arrow", "d receives the value returned by describe."),
            ("d@L11:dot", "d goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s@L6:dot", "x@L6:dot"],
        never: &[
            ("@L3:", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c6_09_option_unwrap_or",
        says: &[
            ("x@L4:dot", "The immutable borrow of x ends when is_some returns."),
        ],
        ..E
    },
    Snippet {
        id: "c6_10_match_guard",
        says: &[
            ("n@L4:dot", "The guard borrows n immutably."),
            ("n>x@L4:arrow", "In the x if x < 0 arm, copy from n to x."),
        ],
        never: &[
            ("", "msg now owns"),
            ("", "The immutable borrow of *msg created for msg ends"),
        ],
        ..E
    },
    Snippet {
        id: "c6_11_enum_method",
        says: &[
            ("s@L10:dot", "The immutable borrow of s ends when the call in println! returns."),
            ("self@L10:dot", "The immutable borrow of the Write part of *self created for s ends when the call in println! returns."),
            ("m@L17:dot", "The immutable borrow of m ends when call returns."),
            ("q@L20:dot", "Quit has no fields to drop."),
            ("m@L20:dot", "m goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("@L10:", "The immutable borrow of self ends"),
            ("", "Move from Message::Quit to q."),
        ],
        ..E
    },
    // Chapter 8: collections
    Snippet {
        id: "c8_01_vec_new_push",
        says: &[
            ("Vec::new>v@L2:arrow", "v receives the value returned by Vec::new."),
            ("v@L3:dot", "push(5) borrows v mutably (requires mut on v) until the call returns."),
            ("v@L6:dot", "v goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c8_02_vec_index_ref",
        says: &[
            ("v>third@L3:arrow", "third now holds an immutable reference into v."),
            ("third>v@L4:arrow", "The immutable borrow of v used for third ends when the call in println! returns."),
        ],
        never: &[
            ("", "third now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c8_03_vec_get_match",
        says: &[
            ("v@L6:dot", "In the None arm, the immutable borrow of v ends here."),
            ("v>third@L3:arrow", "get borrows v immutably."),
            ("v@L8:dot", "v goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "The immutable borrow of third created for third ends"),
            ("@L3:", "The immutable borrow of v ends"),
            ("@L5:", "third₂ now owns"),
            ("@L5:", "third goes out of scope. Nothing is left to drop."),
            ("@L8:", "third goes out of scope. Nothing is left to drop."),
            ("@L5:", "The immutable borrow of v ends"),
        ],
        ..E
    },
    Snippet {
        id: "c8_04_vec_for_ref",
        says: &[
            ("v>i@L3:arrow", "On each pass, i gets an immutable reference to the next element of v."),
            ("i@L4:dot", "On each pass, this is the last direct use of the reference in i."),
            ("v@L5:dot", "After the loop, the immutable borrow of v ends here."),
            ("v@L6:dot", "v goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "i now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c8_05_vec_for_mut",
        says: &[
            ("v@L4:dot", "On each pass, this writes through i, a mutable reference yielded by the loop over v."),
            ("v>i@L3:arrow", "On each pass, i gets a mutable reference to the next element of v."),
            ("i@L3-4:line", "i holds a mutable reference here."),
        ],
        never: &[
            ("", "i now owns"),
            ("", "*i now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c8_06_vec_push_string",
        says: &[
            ("s>push@L4:arrow", "Move from s to push."),
            ("v@L4:dot", "push borrows v mutably (requires mut on v) until the call returns."),
            ("v@L6:dot", "v goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s@L6:dot"],
        ..E
    },
    Snippet {
        id: "c8_07_vec_index_copy",
        says: &[
            ("v@L4:dot", "push(6) borrows v mutably (requires mut on v) until the call returns."),
            ("first@L6:dot", "first goes out of scope."),
        ],
        never: &[
            ("", "first goes out of scope. Nothing is left to drop."),
        ],
        ..E
    },
    Snippet {
        id: "c8_08_string_push_char",
        says: &[
            ("s@L3:dot", "push borrows s mutably (requires mut on s) until the call returns."),
            ("s@L5:dot", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c8_09_string_add",
        says: &[
            ("s1>+@L4:arrow", "Move from s1 to +."),
            ("s2@L6:dot", "s2 goes out of scope. Its resource is dropped."),
            ("s3@L6:dot", "s3 goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s1@L6:dot"],
        never: &[
            ("", "s1 goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c8_10_format_macro",
        says: &[
            ("s@L5:dot", "s now holds the string that format! creates."),
            ("s1@L7:dot", "s1 goes out of scope. Its resource is dropped."),
            ("s@L7:dot", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c8_11_string_chars",
        says: &[
            ("s@L3:dot", "chars borrows s immutably."),
            ("s@L5:dot", "After the loop, the immutable borrow of s ends here."),
            ("s@L6:dot", "s goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("@L3:", "The immutable borrow of s ends"),
        ],
        ..E
    },
    Snippet {
        id: "c8_12_hashmap_insert_get",
        says: &[
            ("scores@L5:dot", "insert borrows scores mutably (requires mut on scores) until the call returns."),
            ("scores@L7:call", "get borrows scores immutably."),
            ("team_name@L7:dot", "The immutable borrow of team_name ends when get returns."),
        ],
        ..E
    },
    Snippet {
        id: "c8_13_hashmap_moves_keys",
        says: &[
            ("field_name>insert@L7:arrow", "Move from field_name to the key in insert."),
            ("field_value>insert@L7:arrow", "Move from field_value to the value in insert."),
            ("map@L9:dot", "map goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["field_name@L9:dot"],
        ..E
    },
    Snippet {
        id: "c8_14_hashmap_entry",
        says: &[
            ("text@L6:call", "split_whitespace reborrows *text immutably."),
            ("map@L11:dot", "map goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "text now owns"),
            ("", "*count now owns"),
            ("", "map goes out of scope. Nothing is left to drop."),
            ("", "The immutable borrow of *text created for text ends"),
            ("", "The immutable borrow of split_whitespace created for word ends"),
        ],
        ..E
    },
    Snippet {
        id: "c8_15_vec_for_by_value",
        says: &[
            ("s@L3:dot", "On each pass, s now owns the String moved from the iterator’s next item."),
        ],
        no_drop: &["v@L6:dot"],
        never: &[
            ("", "Move from v to s."),
        ],
        ..E
    },
    Snippet {
        id: "c8_16_as_str",
        says: &[
            ("s>t@L3:arrow", "as_str borrows s immutably."),
            ("t>s@L4:arrow", "The immutable borrow of s ends when the call in println! returns."),
        ],
        never: &[
            ("", "t now owns"),
            ("@L3:", "The immutable borrow of s ends"),
        ],
        ..E
    },
    // Chapter 9: errors
    Snippet {
        id: "c9_01_result_match",
        says: &[
            ("e@L5:dot", "e goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["r@L7:dot"],
        never: &[
            ("", "Move from Ok to r."),
        ],
        ..E
    },
    Snippet {
        id: "c9_02_parse_unwrap",
        says: &[
            ("n@L2:dot", "n now holds an i32."),
        ],
        no_drop: &["n@L4:dot"],
        ..E
    },
    Snippet {
        id: "c9_03_expect_string",
        says: &[
            ("s@L5:dot", "s goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["maybe@L5:dot"],
        never: &[
            ("", "maybe goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c9_04_question_option",
        says: &[
            ("v@b3_p0@L3:dot", "By the end of this reborrow, the function has finished using parameter v directly."),
            ("v@b3_p0@L1:dot", "v receives an immutable reference from the caller."),
            ("v@b3_p0@L2:dot", "first borrows *v immutably."),
            ("x@L2-3:line", "x is an immutable reference."),
            ("x@L3:dot", "This is the last direct use of the reference in x."),
            ("v@b4_p1@L8:dot", "The immutable borrow of v ends when first_plus_one returns."),
            ("v@b4_p1@L9:dot", "v goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "x now owns"),
            ("", "The immutable borrow of *x created for x ends"),
            ("@L2:", "The immutable borrow of v ends"),
        ],
        ..E
    },
    Snippet {
        id: "c9_05_early_err_return",
        says: &[
            ("String::from>caller@L3:arrow", "When x < 0, the value returned by String::from moves to the Err payload of the return value."),
        ],
        never: &[
            ("", "to Err."),
            ("", "Move from String::from to the caller."),
        ],
        ..E
    },
    Snippet {
        id: "c9_06_panic_branch",
        says: &[
            ("v@L3:dot", "The immutable borrow of v ends when len returns."),
            ("v@L7:dot", "When (v.len() > 100) is false, v goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c9_07_question_result_string",
        says: &[
            ("n@L3:dot", "The caller gets the product inside Ok, computed with a copy of n."),
            ("s@L1:dot", "s receives an immutable reference from the caller."),
            ("s@L2:call", "parse reborrows *s immutably."),
            ("double>r@L7:arrow", "r receives the value returned by double."),
            ("r@L9:dot", "r goes out of scope."),
        ],
        never: &[
            ("", "r goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c9_08_unwrap_or_else",
        says: &[
            ("caller>e@L3:arrow", "e receives a value from the caller."),
            ("e@L3:dot", "e goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["r@L5:dot"],
        never: &[
            ("", "r goes out of scope. Its resource is dropped."),
            ("", "Move from Err to r."),
            ("", "to Err."),
        ],
        ..E
    },
    // Chapter 10: generics, traits, lifetimes
    Snippet {
        id: "c10_01_largest_generic",
        says: &[
            ("largest@L5:dot", "On each pass where item > largest, largest now holds an immutable reborrow through item."),
            ("list>largest@L2:arrow", "largest receives an immutable reference to the indexed element of *list."),
            ("largest>caller@L8:arrow", "Copy from largest to the return value."),
            ("list@L1:dot", "list receives an immutable reference from the caller."),
            ("number_list>result@L13:arrow", "largest borrows number_list immutably."),
            ("result@L13-14:line", "result holds an immutable reference here."),
            ("result>number_list@L14:arrow", "The immutable borrow of number_list ends when the call in println! returns."),
            ("number_list@L15:dot", "number_list goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("@L3:", "item now owns"),
            ("", "result now owns"),
            ("", "largest receives an immutable reference to list."),
            ("", "The immutable borrow of *result created for result ends"),
            ("@L5:", "largest now owns"),
            ("", "Copy from largest to result."),
            ("@L13:", "The immutable borrow of number_list ends"),
        ],
        ..E
    },
    Snippet {
        id: "c10_02_generic_struct_method",
        says: &[
            ("self@L7:dot", "self receives an immutable reference from the caller."),
            ("p@L14:call", "x borrows p immutably."),
        ],
        never: &[
            ("", "self now owns"),
            ("", "println! borrows p immutably"),
        ],
        ..E
    },
    Snippet {
        id: "c10_03_trait_impl",
        says: &[
            ("self@L11:dot", "self receives an immutable reference from the caller."),
            ("t@L18:dot", "The immutable borrow of t ends when summarize returns."),
            ("t.username@L19:dot", "t.username goes out of scope with t."),
        ],
        ..E
    },
    Snippet {
        id: "c10_04_trait_default",
        says: &[
            ("a@L15:dot", "The immutable borrow of a ends when summarize returns."),
            ("a.title@L17:dot", "a.title goes out of scope with a."),
        ],
        ..E
    },
    Snippet {
        id: "c10_05_impl_trait_param",
        says: &[
            ("item@L3:dot", "item receives an immutable reference from the caller."),
            ("s@L9:dot", "The immutable borrow of s ends when notify returns."),
        ],
        ..E
    },
    Snippet {
        id: "c10_06_longest",
        says: &[
            ("string2@L8:dot", "This is the last direct use of the reference in string2."),
            ("result>string1@L9:arrow", "The immutable borrow of string1 ends when the call in println! returns."),
            ("x@L1-2:line", "x is an immutable reference."),
            ("y@L1-2:line", "y is an immutable reference."),
            ("x@L1:dot", "x receives an immutable reference from the caller."),
            ("string1>result@L8:arrow", "as_str borrows string1 immutably."),
        ],
        never: &[
            ("", "string2 now owns"),
            ("", "The immutable borrow of *string2 created for string2 ends"),
            ("", "The immutable borrow of *result created for result ends"),
            ("@L8:", "The immutable borrow of string1 ends"),
        ],
        ..E
    },
    Snippet {
        id: "c10_07_longest_inner_scope",
        says: &[
            ("x@L1-2:line", "x is an immutable reference."),
            ("y@L1-2:line", "y is an immutable reference."),
            ("string1>result@L9:arrow", "longest borrows string1 immutably."),
            ("string2>result@L9:arrow", "longest borrows string2 immutably."),
            ("result@L9-10:line", "result holds an immutable reference here."),
            ("result>string1@L10:arrow", "The immutable borrow of string1 ends when the call in println! returns."),
            ("result>string2@L10:arrow", "The immutable borrow of string2 ends when the call in println! returns."),
            ("string2@L11:dot", "string2 goes out of scope. Its resource is dropped."),
            ("result@L9:dot", "Rust keeps string1 and string2 borrowed through the last direct use of result."),
        ],
        never: &[
            ("", "result now owns"),
            ("", "The immutable borrow of *result created for result ends"),
            ("@L9:", "The immutable borrow of string1 ends"),
            ("@L9:", "The immutable borrow of string2 ends"),
        ],
        ..E
    },
    Snippet {
        id: "c10_08_generic_by_value",
        says: &[
            ("s>show@L9:arrow", "Move from s to t in show."),
            ("n>show@L11:arrow", "Copy from n to t in show."),
        ],
        no_drop: &["s@L13:dot"],
        ..E
    },
    // Chapter 13: closures and iterators
    Snippet {
        id: "c13_01_closure_param",
        says: &[
            ("add_one@L2:dot", "add_one now holds a closure."),
            ("add_one>y@L3:arrow", "y receives the value returned by add_one."),
        ],
        never: &[
            ("", "add_one borrows add_one immutably"),
        ],
        ..E
    },
    Snippet {
        id: "c13_02_fnonce_move_return",
        says: &[
            ("f@L4:dot", "f’s resource has moved. You can’t use f."),
            ("s>f@L3:arrow", "Move from s to the closure in f."),
            ("t@L6:dot", "t goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s@L6:dot", "f@L6:dot"],
        never: &[
            ("", "f goes out of scope. Its"),
            ("", "Move from f to t."),
        ],
        ..E
    },
    Snippet {
        id: "c13_03_fnmut_counter",
        says: &[
            ("count>inc@L3:arrow", "The closure in inc captures a mutable reference to count."),
            ("inc>count@L5:arrow", "The mutable borrow of count ends when inc returns."),
        ],
        never: &[
            ("", "inc borrows inc mutably"),
        ],
        ..E
    },
    Snippet {
        id: "c13_04_thread_spawn_move",
        says: &[
            ("list@L4:dot", "list now owns the new Vec and its 3 elements."),
            ("list>thread::spawn@L5:arrow", "Move from list to the closure passed to spawn, which requires a 'static closure."),
            ("list@L5:dot", "Inside the closure, Rust drops the captured list as part of the closure."),
        ],
        no_drop: &["list@L8:dot"],
        never: &[
            ("", "list goes out of scope. Its resource is dropped."),
            ("", "Move from list to thread::spawn."),
        ],
        ..E
    },
    Snippet {
        id: "c13_05_closure_to_fn",
        says: &[
            ("k@L7:dot", "The closure borrows k immutably and is passed to apply."),
            ("f@L1:dot", "f receives a value from the caller."),
            ("apply>r@L7:arrow", "r receives the value returned by apply."),
        ],
        never: &[
            ("", "f now owns"),
            ("", "f goes out of scope. Its resource is dropped."),
            ("", "f borrows f immutably"),
        ],
        ..E
    },
    Snippet {
        id: "c13_06_iter_map_collect",
        says: &[
            ("v2@L4:dot", "Rust drops the temporary used as the right operand of assert_eq!."),
            ("v1@L3:dot", "iter borrows v1 immutably."),
            ("v1@L6:dot", "v1 goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c13_07_into_iter_filter",
        says: &[
            ("shoes@b7_p1>shoes_in_size@L11:arrow", "Move from shoes to shoes in shoes_in_size."),
            ("shoes_in_size>mine@L11:arrow", "mine receives the value returned by shoes_in_size."),
        ],
        no_drop: &["shoes@b5_p0@L7:dot"],
        never: &[
            ("@L7:", "shoes goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c13_08_iter_mut",
        says: &[
            ("v@L4:dot", "On each pass, this writes through x, a mutable reference yielded by the loop over v."),
            ("v@L3:dot", "iter_mut borrows v mutably."),
            ("v@L5:dot", "After the loop, the mutable borrow of v ends here."),
            ("v@L7:dot", "v goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "*x now owns"),
            ("", "The mutable borrow of iter_mut created for x ends"),
            ("@L3:", "The mutable borrow of v ends"),
        ],
        ..E
    },
    Snippet {
        id: "c13_09_iter_sum",
        says: &[
            ("v1@L3:dot", "iter borrows v1 immutably."),
        ],
        ..E
    },
    Snippet {
        id: "c13_10_iter_next",
        says: &[
            ("v1_iter>v1@L5:arrow", "The immutable borrow of v1 ends here."),
            ("v1>v1_iter@L3:arrow", "iter borrows v1 immutably."),
            ("v1_iter@L4:dot", "next borrows v1_iter mutably (requires mut on v1_iter)."),
        ],
        never: &[
            ("@L3:", "The immutable borrow of v1 ends"),
        ],
        ..E
    },
    Snippet {
        id: "c13_11_sort_by_key_fnmut",
        says: &[
            ("num_sort_operations@L4:dot", "The closure borrows num_sort_operations mutably and is passed to sort_by_key (requires mut on num_sort_operations)."),
            ("list@L4:dot", "sort_by_key borrows list mutably, as a slice (requires mut on list)."),
            ("list@L9:dot", "list goes out of scope."),
        ],
        never: &[
            ("", "list goes out of scope. Nothing is left to drop."),
        ],
        ..E
    },
    Snippet {
        id: "c13_12_closure_borrow_then_use",
        says: &[
            ("list>only_borrows@L3:arrow", "The closure in only_borrows captures an immutable reference to list."),
            ("only_borrows>list@L5:arrow", "The immutable borrow of list ends when only_borrows returns."),
            ("list@L7:dot", "list goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "only_borrows borrows only_borrows immutably"),
        ],
        ..E
    },
    // Chapter 15: smart pointers
    Snippet {
        id: "c15_01_box_deref",
        says: &[
            ("x>Box::new@L3:arrow", "Copy from x to Box::new."),
            ("Box::new>y@L3:arrow", "y receives the value returned by Box::new."),
            ("y@L6:dot", "y goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c15_02_cons_list",
        says: &[
            ("list@L9:dot", "list now holds the Cons variant with 2 fields."),
            ("list>_l@L10:arrow", "Move from list to _l."),
            ("_l@L11:dot", "_l goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["list@L11:dot"],
        never: &[
            ("", "Move from Cons to list."),
            ("", "moves to Cons."),
        ],
        ..E
    },
    Snippet {
        id: "c15_03_ref_deref",
        says: &[
            ("x>y@L3:arrow", "y receives an immutable reference to x."),
        ],
        never: &[
            ("", "y now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c15_04_mybox_deref_coercion",
        says: &[
            ("self.0>caller@L8:arrow", "This function takes an immutable reference to self.0 and returns an immutable reborrow."),
            ("self@L7:dot", "self receives an immutable reference from the caller."),
            ("name@L12:dot", "name receives an immutable reference from the caller."),
            ("m@L18:dot", "The immutable borrow of m ends when hello returns."),
            ("m.0@L19:dot", "m.0 goes out of scope with m."),
        ],
        ..E
    },
    Snippet {
        id: "c15_05_rc_strong_count",
        says: &[
            ("a@L5:dot", "The immutable borrow of a ends when clone returns."),
            ("Rc::new>a@L4:arrow", "a receives the value returned by Rc::new."),
            ("a@L7:dot", "a goes out of scope. Its Rc is dropped."),
            ("b@L7:dot", "b goes out of scope. Its Rc is dropped."),
        ],
        never: &[
            ("", "b goes out of scope. Its resource is dropped."),
            ("", "Move from Rc::clone to b."),
        ],
        ..E
    },
    Snippet {
        id: "c15_06_rc_method_clone",
        says: &[
            ("a@L5:dot", "The immutable borrow of a ends when clone returns."),
            ("Rc::new>a@L4:arrow", "a receives Rc::new’s return value, with String::from’s result moved into Rc::new."),
            ("b@L7:dot", "b goes out of scope. Its Rc is dropped."),
        ],
        never: &[
            ("", "b goes out of scope. Its resource is dropped."),
            ("", "Move from clone to b."),
        ],
        ..E
    },
    Snippet {
        id: "c15_07_refcell_borrow_mut",
        says: &[
            ("c@L5:call", "borrow_mut borrows c immutably."),
            ("c@L6:call", "borrow borrows c immutably."),
            ("c@L7:dot", "c goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c15_08_rc_refcell",
        says: &[
            ("value@L7:dot", "This writes through the mutable RefCell borrow obtained via value."),
            ("Rc::new>value@L5:arrow", "value receives Rc::new’s return value, with RefCell::new’s result moved into Rc::new."),
            ("value@L6:dot", "The immutable borrow of value ends when clone returns."),
            ("value@L7:dot", "borrow_mut borrows value immutably."),
            ("a@L8:call", "println! borrows a immutably for formatting."),
            ("a@L9:dot", "a goes out of scope. Its Rc is dropped."),
            ("value@L9:dot", "value goes out of scope. Its Rc is dropped."),
        ],
        never: &[
            ("", "Move from Rc::clone to a."),
            ("", "a goes out of scope. Its resource is dropped."),
            ("", "value goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "c15_09_drop_early",
        says: &[
            ("self@L6:dot", "self receives a mutable reference from the caller."),
            ("self@L6-7:line", "self holds a mutable reference here."),
            ("c>drop@L13:arrow", "Move from c to drop."),
        ],
        no_drop: &["c@L15:dot"],
        never: &[
            ("", "c.data goes out of scope. Its resource is dropped."),
            ("", "self now owns"),
        ],
        ..E
    },
    Snippet {
        id: "c15_10_box_string_move",
        says: &[
            ("b>c@L3:arrow", "Move from b to c."),
            ("c@L5:dot", "c goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["b@L5:dot"],
        ..E
    },
    // More programs
    Snippet {
        id: "m_01_shadow_type_change",
        says: &[
            ("spaces@L3:call", "len reborrows *spaces immutably."),
            ("spaces₂@L5:dot", "spaces₂ goes out of scope."),
            ("spaces@L2:dot", "spaces now holds an immutable reference to a string literal."),
        ],
        never: &[
            ("", "spaces now owns"),
            ("", "The immutable borrow of *spaces created for spaces ends"),
        ],
        ..E
    },
    Snippet {
        id: "m_02_shadow_inner_block",
        says: &[
            ("String::from>x@L2:arrow", "x receives the value returned by String::from."),
            ("String::from>x₂@L4:arrow", "x₂ receives the value returned by String::from."),
            ("x₂@L6:dot", "x₂ goes out of scope. Its resource is dropped."),
            ("x@L8:dot", "x goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("@L4:", "Move from String::from to x."),
        ],
        ..E
    },
    Snippet {
        id: "m_03_nested_block_borrow",
        says: &[
            ("a>r@L5:arrow", "r receives an immutable reference to a."),
            ("r>a@L6:arrow", "The immutable borrow of a created for r ends when the call in println! returns."),
            ("b@L7:dot", "b goes out of scope. Its resource is dropped."),
            ("a@L9:dot", "a goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "m_04_loop_break_string",
        says: &[
            ("counter@L2:dot", "counter now holds an i32."),
            ("s@L10:dot", "After the loop, s goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "s goes out of scope. Nothing is left to drop."),
        ],
        ..E
    },
    Snippet {
        id: "m_05_while_let_pop",
        says: &[
            ("stack@L3:dot", "pop borrows stack mutably (requires mut on stack) until the call returns."),
            ("stack@L6:dot", "stack goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "m_06_tuple_index",
        says: &[
            ("tup.1@L2:dot", "tup.1 now holds an f64."),
            ("tup.0>x@L3:arrow", "Copy from tup.0 to x."),
            ("tup.0>five_hundred@L4:arrow", "Copy from tup.0 to five_hundred."),
            ("five_hundred@L5:dot", "println! borrows five_hundred immutably for formatting."),
        ],
        ..E
    },
    Snippet {
        id: "m_07_tuple_var_destructure_move",
        says: &[
            ("pair.0>a@L3:arrow", "Move from pair.0 to a."),
            ("pair.1>b@L3:arrow", "Move from pair.1 to b."),
            ("pair@L5:dot", "Nothing is left to drop."),
            ("a@L5:dot", "a goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "m_08_early_return_string",
        says: &[
            ("String::from>caller@L5:arrow", "When flag is false, the call to String::from supplies this function’s return value."),
            ("s@b3_p0>caller@L3:arrow", "When flag is true, move from s to the return value."),
            ("s@b3_p0@L6:dot", "When flag is false, s goes out of scope. Its resource is dropped."),
            ("s@b4_p1>pick@L10:arrow", "Move from s to s in pick."),
            ("pick>r@L10:arrow", "r receives the value returned by pick."),
        ],
        no_drop: &["s@b4_p1@L12:dot"],
        never: &[
            ("@L3:", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "m_09_struct_destructure",
        says: &[
            ("p.x>x@L8:arrow", "Copy from p.x to x."),
            ("p.y>y@L8:arrow", "Copy from p.y to y."),
        ],
        never: &[
            ("", "Copy from p to x."),
            ("", "Copy from p to y."),
        ],
        ..E
    },
    Snippet {
        id: "m_10_for_range_break",
        says: &[
            ("s@L9:dot", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "m_11_unreachable_arm",
        says: &[
            ("s@L9:dot", "s goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("@L6:", "s now owns"),
        ],
        ..E
    },
    Snippet {
        id: "m_12_method_chain_trim_len",
        says: &[
            ("s@L3:dot", "trim borrows s immutably."),
        ],
        ..E
    },
    Snippet {
        id: "m_13_return_ref_from_vec",
        says: &[
            ("v@b3_p0>caller@L2:arrow", "This function returns an immutable reference into v."),
            ("v@b3_p0@L1:dot", "v receives an immutable reference from the caller."),
            ("v@b5_p1>f@L7:arrow", "Rust borrows v immutably, then reborrows it for v in first."),
            ("f@L7-8:line", "f holds an immutable reference here."),
            ("f>v@b5_p1@L8:arrow", "The immutable borrow of v ends when the call in println! returns."),
            ("v@b5_p1@L9:dot", "v goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "v’s resource has moved"),
            ("", "Move from v to the return value."),
            ("", "f now owns"),
            ("", "The immutable borrow of *f created for f ends"),
            ("@L7:", "The immutable borrow of v ends"),
        ],
        ..E
    },
    Snippet {
        id: "m_14_while_counter",
        says: &[
            ("number@L2:dot", "number now holds an i32."),
        ],
        ..E
    },
    Snippet {
        id: "m_15_struct_vec_field_method",
        says: &[
            ("self@L6:dot", "self receives a mutable reference from the caller."),
            ("self@L6-7:line", "self holds a mutable reference here."),
            ("s.items@L13:dot", "The mutable borrow of s ends when push returns."),
            ("s.items@L14:dot", "The immutable borrow of s.items ends when len returns."),
            ("s.items@L15:dot", "s.items goes out of scope with s."),
        ],
        never: &[
            ("", "self now owns"),
            ("", "s.items goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "m_16_match_range",
        says: &[
            ("n@L2:dot", "n now holds an i32."),
        ],
        ..E
    },
    Snippet {
        id: "m_17_borrow_mut_then_read",
        says: &[
            ("x>r@L3:arrow", "r receives a mutable reference to x (requires mut on x)."),
            ("r@L3-4:line", "r holds a mutable reference here."),
            ("r>x@L4:arrow", "The mutable borrow of x created for r ends here."),
            ("x>y@L5:arrow", "Copy from x to y."),
        ],
        never: &[
            ("", "r now owns"),
            ("", "*r now owns"),
        ],
        ..E
    },
    Snippet {
        id: "m_18_const",
        says: &[
            ("x@L4:dot", "x now holds a copy of MAX_POINTS."),
        ],
        no_drop: &["x@L6:dot"],
        never: &[
            ("", "MAX_POINTS goes out of scope"),
        ],
        ..E
    },
    // Crash minimizations and controls
    Snippet {
        id: "x01_field_compound_assign_main",
        says: &[
            ("c.n@L6:dot", "c.n now holds a u32."),
            ("c.n@L7:dot", "This assignment changes c.n and requires mut on c."),
            ("c@L9:dot", "The scope for c ends here."),
        ],
        never: &[
            ("", "c goes out of scope. Its resource is dropped."),
            ("", "c.n now owns"),
        ],
        ..E
    },
    Snippet {
        id: "x02_mut_self_field_assign_plain",
        says: &[
            ("self.n@L7:dot", "This assignment writes a new value to self.n."),
            ("self@L6:dot", "self receives a mutable reference from the caller."),
            ("c.n@L13:dot", "The mutable borrow of c ends when reset returns."),
            ("c@L13:dot", "reset borrows c mutably (requires mut on c) until the call returns."),
            ("c.n@L14:call", "println! borrows c.n immutably for formatting."),
        ],
        ..E
    },
    Snippet {
        id: "x03_free_fn_mut_ref_field_compound",
        says: &[
            ("c@b5_p0.n@L6:dot", "This assignment writes a new value to c.n."),
            ("c@b5_p0@L5:dot", "c receives a mutable reference from the caller."),
            ("c@b6_p1.n@L11:dot", "The mutable borrow of c ends when inc returns."),
            ("c@b6_p1@L11:dot", "inc borrows c mutably (requires mut on c) until the call returns."),
            ("c@b5_p0@L7:dot", "Parameter c goes out of scope when the function returns."),
        ],
        never: &[
            ("", "c goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "x04_tuple_field_simple",
        says: &[
            ("t.0>a@L3:arrow", "Copy from t.0 to a."),
            ("a@L4:call", "println! borrows a immutably for formatting."),
        ],
        ..E
    },
    Snippet {
        id: "x05_refcell_deref_assign",
        says: &[
            ("c@L5:dot", "This writes through the mutable RefCell borrow obtained via c."),
            ("c@L5:call", "borrow_mut borrows c immutably."),
            ("RefCell::new>c@L4:arrow", "c receives the value returned by RefCell::new."),
            ("c@L6:call", "println! borrows c immutably for formatting."),
            ("c@L7:dot", "c goes out of scope."),
        ],
        never: &[
            ("", "c goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "x06_const_in_expr",
        says: &[
            ("x@L4:dot", "x now holds an i32."),
        ],
        ..E
    },
    Snippet {
        id: "x07_cons_qualified",
        says: &[
            ("list@L7:dot", "list now holds the Cons variant with 2 fields."),
            ("list>_l@L8:arrow", "Move from list to _l."),
            ("_l@L9:dot", "_l goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("", "Move from List::Cons to list."),
            ("", "moves to Cons."),
        ],
        ..E
    },
    Snippet {
        id: "x08_mut_ref_deref_compound_main",
        says: &[
            ("n>r@L3:arrow", "r receives a mutable reference to n (requires mut on n)."),
            ("r@L3-4:line", "r holds a mutable reference here."),
            ("r>n@L4:arrow", "The mutable borrow of n created for r ends here."),
        ],
        never: &[
            ("", "*r now owns"),
            ("", "r now owns"),
        ],
        ..E
    },
    Snippet {
        id: "x09_static_item",
        says: &[
            ("GREETING@b3_p0@L1:dot", "GREETING holds an immutable reference to a string literal."),
            ("g@L4:dot", "g now holds a copy of the immutable reference in the static GREETING."),
            ("g@L5:call", "println! borrows g immutably for formatting."),
        ],
        never: &[
            ("", "The immutable borrow of *g created for g ends"),
            ("", "GREETING goes out of scope"),
        ],
        ..E
    },
    Snippet {
        id: "x10_existing_question_mark",
        says: &[
            ("parse>n@L2:arrow", "When ? succeeds, copy from the success value from ? to n."),
            ("n>caller@L3:arrow", "Copy from n to the Ok payload of the return value."),
        ],
        no_drop: &["n@L4:dot"],
        never: &[
            ("", "Copy from n to Ok."),
        ],
        ..E
    },
    Snippet {
        id: "x11_existing_shadowing_basic",
        says: &[
            ("String::from>s@L6:arrow", "s receives the value returned by String::from."),
            ("String::from>s₂@L7:arrow", "s₂ receives the value returned by String::from."),
            ("s@L9:dot", "s goes out of scope. Its resource is dropped."),
            ("s₂@L9:dot", "s₂ goes out of scope. Its resource is dropped."),
        ],
        never: &[
            ("@L7:", "Move from String::from to s."),
        ],
        ..E
    },
    Snippet {
        id: "x12_cons_qualified_nested",
        says: &[
            ("list@L7:dot", "list now holds the Cons variant with 2 fields."),
            ("list>_l@L8:arrow", "Move from list to _l."),
            ("_l@L9:dot", "_l goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["list@L9:dot"],
        never: &[
            ("", "Move from List::Cons to list."),
            ("", "moves to Cons."),
        ],
        ..E
    },
    Snippet {
        id: "x13_nested_same_fn_call",
        says: &[
            ("add>x@L6:arrow", "x receives add’s return value, with another add result passed to a in add."),
        ],
        ..E
    },
    Snippet {
        id: "x14_nested_string_fn",
        says: &[
            ("s@b3_p0@L1:dot", "s receives a value from the caller."),
            ("s@b3_p0>+@L2:arrow", "Move from s to +."),
            ("shout>s@b4_p1@L6:arrow", "s receives shout’s return value, with another shout result moved into s in shout."),
            ("s@b4_p1@L8:dot", "s goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["s@b3_p0@L3:dot"],
        never: &[
            ("@L3:", "s goes out of scope. Its resource is dropped."),
        ],
        ..E
    },
    Snippet {
        id: "x15_question_in_main_style",
        says: &[
            ("x@L6:dot", "The caller gets the sum inside Ok, computed with a copy of x."),
            ("b@L4:dot", "When ? takes the early exit, no further direct use of the reference parameter b is needed."),
            ("a@L3:dot", "a receives an immutable reference from the caller."),
            ("a@L4:call", "parse reborrows *a immutably."),
            ("b@L5:call", "parse reborrows *b immutably."),
        ],
        ..E
    },
    Snippet {
        id: "x16_match_arm_block_body",
        says: &[
            ("s@L6:dot", "In the Some arm, s goes out of scope. Its resource is dropped."),
        ],
        no_drop: &["opt@L9:dot"],
        ..E
    },
    Snippet {
        id: "x17_match_arm_fn_call_body",
        says: &[
            ("s@b4_p1>show@L8:arrow", "In the Some arm, move from s to s in show."),
        ],
        no_drop: &["s@b4_p1@L8:dot", "opt@L11:dot"],
        ..E
    },
];

// ─── Harness ───────────────────────────────────────────────────────────

fn book_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("rustviz-plugin")
        .join("tests")
        .join("book")
}

fn ensure_plugin_installed() {
    let ok = Command::new("cargo")
        .args(["rv-plugin", "--help"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(
        ok,
        "`cargo rv-plugin` not on PATH. Run `cargo install --path rustviz-plugin --locked` \
         (or `./setup.sh`) before `cargo test`."
    );
}

enum Outcome {
    Rendered { code: String, timeline: String },
    /// A panic, a compile error or bad output: always a failure.
    Error(String),
}

fn run(id: &str) -> Outcome {
    let path = book_dir().join(format!("{}.rs", id));
    let src = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => return Outcome::Error(format!("read {:?}: {}", path, e)),
    };
    match Rustviz::new(&src) {
        Ok(rv) => Outcome::Rendered {
            code: rv.code_panel_string(),
            timeline: rv.timeline_panel_string(),
        },
        Err(e) => Outcome::Error(e.to_string().chars().take(600).collect()),
    }
}

fn leading_number(s: &str) -> Option<(f64, &str)> {
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    s[..end].parse().ok().map(|n| (n, &s[end..]))
}

/// The y coordinate an element is drawn at, by the same priority as the
/// probe's driver: `cy`, `y1`, second number of `points`, start of a path
/// `d`, then `y`.
fn element_y(own: &str) -> Option<f64> {
    if let Some(v) = attr(own, "cy").or_else(|| attr(own, "y1")) {
        return leading_number(v).map(|(n, _)| n);
    }
    if let Some(v) = attr(own, "points") {
        let (_, rest) = leading_number(v)?;
        return leading_number(rest.strip_prefix([' ', ','])?).map(|(n, _)| n);
    }
    if let Some(v) = attr(own, "d") {
        let v = v.strip_prefix('M')?.trim_start();
        let (_, rest) = leading_number(v)?;
        return leading_number(rest.strip_prefix([' ', ','])?).map(|(n, _)| n);
    }
    attr(own, "y").and_then(leading_number).map(|(n, _)| n)
}

/// Code-panel rows as (y, line label). Rows without a printed line number
/// (wrapped or blank continuation rows) are labelled `<prev>+`.
fn code_rows(code_svg: &str) -> Vec<(f64, String)> {
    const OPEN: &str = "<text class=\"code\" x=\"";
    let mut rows = Vec::new();
    let mut last = "0".to_string();
    for chunk in code_svg.split(OPEN).skip(1) {
        let Some(after_x) = chunk.find("\" y=\"").map(|i| &chunk[i + 5..]) else { continue };
        let Some((y, rest)) = leading_number(after_x) else { continue };
        // (Past the tag's other attributes: `data-rv-*`, docs/element-ids.md.)
        let Some(rest) = rest.find('>').map(|i| &rest[i + 1..]) else { continue };
        let Some(rest) = rest.strip_prefix(" <tspan class=\"line-number\">") else { continue };
        let digits: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        last = if digits.is_empty() {
            format!("{}+", last.trim_end_matches('+'))
        } else {
            digits
        };
        rows.push((y, last.clone()));
    }
    rows
}

fn decode(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// A tooltip's HTML as the browser shows it: tags go first, then entities
/// are decoded, so `x &lt; 0` keeps its `<`.
fn clean_tooltip(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    // (Runs of whitespace collapse, but a `&nbsp;`, which the plugin writes
    // for a string literal's spaces, doesn't; bkfix3.)
    decode(&text.split_ascii_whitespace().collect::<Vec<_>>().join(" ").replace("&nbsp;", " "))
}

/// Every tooltip in the timeline as (line label, text). The label is the
/// code row nearest the element's y ("hdr" for column headers, "?" if the
/// element has no y).
fn tooltips(code_svg: &str, timeline_svg: &str) -> Vec<(String, String)> {
    const ATTR: &str = "data-tooltip-text=\"";
    let rows = code_rows(code_svg);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = timeline_svg[from..].find(ATTR) {
        let attr_start = from + i;
        let value_start = attr_start + ATTR.len();
        let Some(len) = timeline_svg[value_start..].find('"') else { break };
        let value_end = value_start + len;
        from = value_end + 1;

        let start = timeline_svg[..attr_start].rfind('<').unwrap_or(0);
        let tag_end = timeline_svg[start..].find(' ').map_or(start, |j| start + j);
        let is_group = &timeline_svg[start..tag_end] == "<g";
        let end = if is_group {
            timeline_svg[from..].find("</g>")
        } else {
            timeline_svg[from..].find('>')
        }
        .map_or(timeline_svg.len(), |j| from + j);
        let own = format!("{}{}", &timeline_svg[start..attr_start], &timeline_svg[from..end]);

        let line = match element_y(&own) {
            Some(y) if y <= 70.0 => "hdr".to_string(),
            Some(y) => rows
                .iter()
                .min_by(|a, b| (a.0 - 5.0 - y).abs().total_cmp(&(b.0 - 5.0 - y).abs()))
                .map_or("?".to_string(), |r| r.1.clone()),
            None => "?".to_string(),
        };
        // Events on one line of a column share one dot (#309); its
        // tooltip has one bulleted line per event. Match each separately.
        for part in timeline_svg[value_start..value_end].split("&lt;br&gt;") {
            let text = clean_tooltip(&decode(part));
            let text = text.strip_prefix("• ").map(str::to_owned).unwrap_or(text);
            out.push((line.clone(), text));
        }
    }
    out
}

/// y coordinates outside `0..=height` of the panel's root `<svg>`:
/// elements drawn there are never visible.
fn off_canvas_ys(svg: &str) -> Vec<String> {
    let num = |v: &str| v.trim_end_matches("px").parse::<f64>().ok();
    let root = &svg[..svg.find('>').unwrap_or(svg.len())];
    let Some(height) = attr(root, "height").and_then(num) else {
        return vec!["<svg> has no height".to_string()];
    };
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(eq) = rest.find("=\"") {
        let name_start = rest[..eq]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .map_or(0, |i| i + 1);
        let name = &rest[name_start..eq];
        let after = &rest[eq + 2..];
        let end = after.find('"').unwrap_or(after.len());
        let value = &after[..end];
        let ys: Vec<f64> = match name {
            "y" | "y1" | "y2" | "cy" => num(value).into_iter().collect(),
            "points" => value
                .split([' ', ','])
                .filter(|t| !t.is_empty())
                .filter_map(num)
                .skip(1)
                .step_by(2)
                .collect(),
            _ => Vec::new(),
        };
        for y in ys {
            if !(0.0..=height).contains(&y) {
                out.push(format!("{}={} (height {})", name, y, height));
            }
        }
        rest = &after[end.min(after.len())..];
    }
    out
}

fn line_sort_key(label: &str) -> (u32, u32) {
    match label {
        "hdr" => (0, 0),
        "?" => (u32::MAX, 0),
        l => {
            let n = l.trim_end_matches('+').parse().unwrap_or(u32::MAX - 1);
            (n, l.ends_with('+') as u32)
        }
    }
}

fn dump(dir: &str, id: &str, outcome: &Outcome) {
    let mut text = String::new();
    match outcome {
        Outcome::Rendered { code, timeline } => {
            text.push_str("RENDERED\n");
            let set: BTreeSet<_> = tooltips(code, timeline)
                .into_iter()
                .map(|(l, t)| (line_sort_key(&l), l, t))
                .collect();
            for (_, l, t) in set {
                text.push_str(&format!("L{} {}\n", l, t));
            }
            for (panel, svg) in [("code", code), ("timeline", timeline)] {
                for off in off_canvas_ys(svg) {
                    text.push_str(&format!("off-canvas ({}): {}\n", panel, off));
                }
            }
        }
        Outcome::Error(e) => text.push_str(&format!("ERROR {}\n", e)),
    }
    let _ = fs::create_dir_all(dir);
    let _ = fs::write(PathBuf::from(dir).join(format!("{}.txt", id)), text);
}

fn timeline_dot<'a, 'input>(
    doc: &'a roxmltree::Document<'input>,
    var: &str,
    line: &str,
    event: &str,
) -> ((f64, f64), roxmltree::Node<'a, 'input>) {
    let mut dots = doc.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("dot")
            && n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")) == Some(var)
            && n.attribute("data-rv-line") == Some(line)
            && n.attribute("data-rv-event")
                .is_some_and(|events| events.split_whitespace().any(|e| e == event))
    });
    let dot = dots.next().unwrap_or_else(|| panic!("missing {var} {event} dot on L{line}"));
    assert!(dots.next().is_none(), "repeated {var} {event} dot on L{line}");
    let circle = dot.descendants().find(|n| n.has_tag_name("circle")).expect("dot has a circle");
    let coordinate = |attr| circle.attribute(attr).unwrap().parse().unwrap();
    ((coordinate("cx"), coordinate("cy")), dot)
}

fn check_book_paths(id: &str, timeline: &str) {
    use common::geometry::{near, parse};

    let tooltip = |n: roxmltree::Node| clean_tooltip(n.attribute("data-tooltip-text").unwrap_or_default());
    match id {
        "c6_08_let_else" => {
            // The None edge returns without moving a payload. On the
            // continuing edge, the pattern move precedes the partial state.
            let doc = roxmltree::Document::parse(timeline).unwrap();
            let geo = parse(&doc);
            let (moved, _) = timeline_dot(&doc, "s", "4", "move");
            let partial = "The String in s was moved out, so you can’t use s as a whole.";
            assert!(doc.descendants().any(|n| tooltip(n).contains(partial)), "{id}: nothing shows the partial value");
            for line in doc.descendants().filter(|n| tooltip(*n).contains(partial)) {
                assert_eq!(line.attribute("data-rv-kind"), Some("line"), "{id}: only the continuation can show the partial value");
                assert_eq!(line.attribute("data-rv-var"), Some("s"));
                assert_eq!(line.attribute("data-rv-line"), Some("4"));
            }
            // (bkcrop1: drawn as the payload-moved value it is, dashed, not
            // in the owner's style: `owner-style-after-payload-moved`.)
            assert!(geo.main_segments("s", "full_privilege_uninit").any(|(from, _)| near(from, moved)),
                "{id}: the partial span starts at the payload move");
        }
        "c10_07_longest_inner_scope" => {
            // MIR initializes result on the normal return of longest.
            // The argument borrows may share the call's display row.
            let doc = roxmltree::Document::parse(timeline).unwrap();
            let geo = parse(&doc);
            // D39: migrated (Book c10_07, listed for the Book pass): single's
            // receipt is result's acquire dot (it receives the reference
            // longest returns, D17), not a static_borrow (single renderer).
            let (receipt, _) = timeline_dot(&doc, "result", "9", "acquire");
            let spans: Vec<_> = geo.main_segments("result", "partial_privilege").collect();
            assert!(spans.iter().any(|(from, _)| near(*from, receipt)),
                "{id}: the reference span starts at receipt");
            assert!(spans.iter().all(|(from, _)| from.1 >= receipt.1),
                "{id}: result has no reference before receipt");
        }
        "c6_11_enum_method" => {
            // MIR switches on the discriminant of *self. Only Write borrows
            // its payload through self. Quit prints without using self again.
            let doc = roxmltree::Document::parse(timeline).unwrap();
            let geo = parse(&doc);
            // D10 (single): the two one-line arms don't change self, so there is no fork and no per-arm leg: one
            // lane L7-10. Quit's end is the hold-end dot on L9 (self was last used at L8); Write's lend, hold
            // end and give-back are one dot on L10 with s's borrow and its end; the borrow arrow and the return
            // arrow are drawn between them.
            assert!(!doc.descendants().any(|n| n.attribute("data-rv-kind") == Some("dot") && n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")) == Some("self")
                && n.attribute("data-rv-event").is_some_and(|e| e.split_whitespace().any(|e| e == "branch"))), "{id}: no fork dot for self");
            assert!(!doc.descendants().any(|n| n.attribute("data-rv-kind") == Some("branch_line") && n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")) == Some("self")),
                "{id}: no per-arm leg for self");
            let (quit_end, _) = timeline_dot(&doc, "self", "9", "hold_end");
            let (write_lend, give_back_dot) = timeline_dot(&doc, "self", "10", "static_lend");
            let (give_back, _) = timeline_dot(&doc, "self", "10", "static_reacquire");
            assert!(near(write_lend, give_back), "{id}: Write's lend and give-back share one dot");
            // (bkfix 6: the part is named, never "A projected place of self".)
            assert!(tooltip(give_back_dot).contains("borrow of the Write part of *self created for s"), "{id}");
            assert!(!tooltip(give_back_dot).contains("A projected place"), "{id}");
            let (payload_borrow, _) = timeline_dot(&doc, "s", "10", "static_borrow");
            let (payload_end, _) = timeline_dot(&doc, "s", "10", "static_die");
            assert!(near(payload_borrow, payload_end) && payload_borrow.0 != write_lend.0, "{id}: s's borrow and its end are one dot beside self's");
            let lane = |to: (f64, f64)| geo.main_segments("self", "partial_privilege").any(|(_, end)| near(end, to));
            assert!(lane(quit_end) && lane(write_lend), "{id}: one self lane reaches Quit's end and Write's lend");
            assert!(geo.arrow_connects("self", "s", "10", (write_lend, payload_borrow), |tip| {
                clean_tooltip(tip) == "In the Write arm, s receives an immutable reference to the Write part of *self."
            }), "{id}: the borrow arrow connects self's dot to the s borrow dot");
            // (The end has no arrow of its own: both dots are on one row, and self's says it.)
            assert!(tooltip(give_back_dot).contains("created for s ends when the call in println! returns."), "{id}: self's dot says when s's borrow ends");
        }
        "m_08_early_return_string" => {
            // D39: migrated (Book m_08, listed for the Book pass): single
            // doesn't fork s at `if flag`; the returning path's move and
            // scope end are a D10 exit dot on the `return` row, the stroke
            // goes on to the end of the `if` and says the branch that moved
            // s returned, and the scope end drops s (single renderer).
            let doc = roxmltree::Document::parse(timeline).unwrap();
            let geo = parse(&doc);
            let (ret, ret_dot) = timeline_dot(&doc, "s", "3", "exit_path_move");
            let (drop, drop_dot) = timeline_dot(&doc, "s", "6", "owner_go_out_of_scope");
            let returned = tooltip(ret_dot);
            assert!(
                returned.contains("When flag is true, s’s resource has moved.")
                    && !returned.contains("Its resource is dropped"),
                "{id}: the return dot describes moving s to the caller without dropping it"
            );
            assert!(
                !doc.descendants().any(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")) == Some("s")
                        && n.attribute("data-rv-line") == Some("3")
                        && n.attribute("data-rv-drop") == Some("true")
                }),
                "{id}: s has no drop mark on the return row"
            );
            assert!(ret.1 < drop.1 && geo.main_segments("s", "full_privilege").any(|(_, to)| near(to, drop))
                    && drop_dot.attribute("data-rv-drop") == Some("true"),
                "{id}: the continuing ownership line reaches the drop");
            // The contract's Return arrow, "m_08 L3 Move from s to the
            // caller" (teaching contract, arrows table; DoD 5).
            assert!(doc.descendants().any(|n| common::svg::id_starts_with(n, "s>caller@L3:arrow:")),
                "{id}: no s -> caller return arrow at L3");
        }
        _ => {}
    }
}

/// Checks one program's page against its entry, pushing to `failures`.
fn check(s: &Snippet, outcome: &Outcome, failures: &mut Vec<String>) {
    let (code, timeline) = match outcome {
        Outcome::Error(e) => return failures.push(format!("{}: did not compile or run: {}", s.id, e)),
        Outcome::Rendered { code, timeline } => (code, timeline),
    };
    for (panel, svg) in [("code", code), ("timeline", timeline)] {
        if !svg.trim_start().starts_with("<svg") {
            return failures.push(format!("{}: the {} panel is not SVG", s.id, panel));
        }
        if let Some(e) = common::svg::xml_error(svg) {
            return failures.push(format!("{}: {} panel is not well-formed XML (#1049): {}", s.id, panel, e));
        }
        // Every hover target has a unique, structured `data-rv-id`
        // (docs/element-ids.md in rustviz-plugin).
        let problems = common::svg::rv_problems(svg);
        if !problems.is_empty() {
            return failures.push(format!("{}: {} panel's data-rv-* attributes: {:?}", s.id, panel, problems));
        }
        let off = off_canvas_ys(svg);
        if !off.is_empty() {
            failures.push(format!("{}: {} element(s) of the {} panel drawn outside it: {:?}", s.id, off.len(), panel, &off[..off.len().min(5)]));
        }
    }

    let doc = roxmltree::Document::parse(timeline).expect("validated SVG");
    let marks: Vec<(&str, String)> = doc
        .descendants()
        .filter_map(|n| Some((n.attribute("data-rv-id").unwrap_or(""), clean_tooltip(n.attribute("data-tooltip-text")?))))
        .collect();
    if marks.is_empty() {
        failures.push(format!("{}: the timeline has no tooltips", s.id));
    }
    // Every tooltip says something (#919: a join dot's was empty).
    for (id, _) in marks.iter().filter(|(_, text)| text.is_empty()) {
        failures.push(format!("{}: {id} has an empty tooltip", s.id));
    }
    let at = |mark: &str| marks.iter().filter(|(id, _)| id.starts_with(mark)).map(|(_, text)| text.as_str()).collect::<Vec<_>>();
    for &(mark, sentence) in s.says {
        let texts = at(mark);
        if !texts.iter().any(|t| t.contains(sentence)) {
            failures.push(format!("{}: {mark} must say {sentence:?}, has {texts:?}", s.id));
        }
    }
    for &mark in s.no_drop {
        let texts = at(mark);
        if !texts.iter().any(|t| t.contains("goes out of scope")) || texts.iter().any(|t| claims_drop(t)) {
            failures.push(format!("{}: {mark} is a scope end without a drop, has {texts:?}", s.id));
        }
    }
    let shown = |(part, sentence): Claim| marks.iter().find(|(id, t)| id.contains(part) && t.contains(sentence));
    for &claim in s.never {
        if let Some((id, _)) = shown(claim) {
            failures.push(format!("{}: a false sentence is back at {id}: {:?}", s.id, claim.1));
        }
    }
    for &claim in s.known_wrong {
        if shown(claim).is_none() {
            failures.push(format!("{}: {:?} is gone. Move it to `never` and add what the page says now.", s.id, claim.1));
        }
    }
    check_book_paths(s.id, timeline);
}

/// "nothing is dropped" and "Nothing is left to drop" claim no drop.
fn claims_drop(text: &str) -> bool {
    text.to_lowercase().replace("nothing is dropped", "").contains("is dropped")
}

/// The table itself must be consistent with the files on disk.
fn check_table() -> Vec<String> {
    let mut problems = Vec::new();
    let mut on_disk: BTreeSet<String> = BTreeSet::new();
    for entry in fs::read_dir(book_dir()).expect("read tests/book") {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".rs") {
            on_disk.insert(stem.to_string());
        }
    }
    let mut seen = BTreeSet::new();
    for s in BOOK {
        if !seen.insert(s.id.to_string()) {
            problems.push(format!("{}: listed twice", s.id));
        }
        if !on_disk.contains(s.id) {
            problems.push(format!("{}: no file tests/book/{}.rs", s.id, s.id));
        }
        if s.says.is_empty() {
            problems.push(format!("{}: an entry must say something", s.id));
        }
    }
    problems.extend(on_disk.difference(&seen).map(|stem| format!("tests/book/{stem}.rs has no entry in BOOK")));
    problems
}

#[test]
fn a_claimed_drop_is_recognised() {
    assert!(claims_drop("s goes out of scope. Its resource is dropped."));
    assert!(claims_drop("user1 goes out of scope. user1.username was moved out, so only user1.email is dropped."));
    assert!(!claims_drop("opt goes out of scope. Any String it held was moved out, so nothing is dropped."));
    assert!(!claims_drop("Parameter s goes out of scope when the function returns. Nothing is left to drop."));
}

#[test]
fn book_corpus() {
    let table_problems = check_table();
    assert!(table_problems.is_empty(), "BOOK table:\n  {}", table_problems.join("\n  "));

    ensure_plugin_installed();
    env::set_var("RV_RUNNER", "local");
    common::use_render_cache();

    let only: Vec<String> = env::var("RV_BOOK_ONLY")
        .map(|v| v.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect())
        .unwrap_or_default();
    let selected: Vec<&Snippet> = BOOK
        .iter()
        .filter(|s| only.is_empty() || only.iter().any(|p| s.id.starts_with(p.as_str())))
        .collect();
    let jobs = env::var("RV_BOOK_JOBS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or_else(common::workers::limit)
        .max(1);
    let dump_dir = env::var("RV_BOOK_DUMP").ok();

    let next = AtomicUsize::new(0);
    let outcomes: Mutex<Vec<Option<Outcome>>> = Mutex::new((0..selected.len()).map(|_| None).collect());
    common::workers::run(jobs.min(selected.len()), || loop {
        let i = next.fetch_add(1, Ordering::SeqCst);
        let Some(s) = selected.get(i) else { break };
        let outcome = run(s.id);
        if let Some(dir) = &dump_dir {
            dump(dir, s.id, &outcome);
        }
        outcomes.lock().unwrap()[i] = Some(outcome);
    });
    let outcomes = outcomes.into_inner().unwrap();

    let mut failures = Vec::new();
    for (s, outcome) in selected.iter().zip(&outcomes) {
        check(s, outcome.as_ref().expect("every program ran"), &mut failures);
    }
    assert!(
        failures.is_empty(),
        "{} failure(s) in {} Book programs:\n  {}\n(RV_BOOK_DUMP=<dir> writes what the plugin printed)",
        failures.len(),
        selected.len(),
        failures.join("\n  ")
    );
}
