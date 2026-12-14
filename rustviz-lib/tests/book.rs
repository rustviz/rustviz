//! Rust Book–style regression corpus: `rustviz-plugin/tests/book/*.rs`.
//!
//! 127 short programs in the style of The Rust Programming Language
//! (chapters 4–15, plus a few extras), each reviewed by hand against real
//! Rust semantics. The table below records, per snippet, what the plugin
//! on `main` gets right and what it gets wrong, so that
//!
//!   * a snippet that renders today keeps rendering (well-formed SVG, every
//!     element inside the canvas), and keeps the correct tooltips listed in
//!     `must_contain`;
//!   * a false tooltip that a fix removed stays removed (`must_not_contain`);
//!   * a fix is *noticed*: when a `known_wrong` tooltip disappears, a
//!     known crash starts rendering, or an `off_canvas` snippet is back on
//!     canvas, the test fails and asks you to update the table (chk1: it
//!     used to print a note, so the table could go stale silently).
//!
//! See `rustviz-plugin/tests/book/README.md` for the categories and how to
//! update the table when a fix lands.
//!
//! Tooltip strings are compared after stripping markup and collapsing
//! whitespace. A string written as `"L13 text"` only matches a tooltip
//! drawn on source line 13 (`"L4+ text"` for the unnumbered row after
//! line 4); use it when the same text is right on one line and wrong on
//! another.
//!
//! Environment:
//!   * `RV_BOOK_ONLY=c4_,m_1` runs only snippets whose id starts with one
//!     of the comma-separated prefixes.
//!   * `RV_BOOK_DUMP=<dir>` writes `<dir>/<id>.txt` with every tooltip as
//!     `L<line> <text>`, the format used in this file.
//!   * `RV_BOOK_JOBS=<n>` sets the number of parallel plugin runs (default: the
//!     number of cores).
//!
//! Like `corpus.rs`, this runs the *installed* plugin (`cargo rv-plugin`).

mod common;

use common::svg::attr;
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use rustviz_lib::Rustviz;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    /// Renders, and every tooltip reviewed is true.
    Correct,
    /// Renders, but shows something false about Rust (`known_wrong`).
    Wrong,
    /// Renders and nothing shown is false, but an event is missing or drawn
    /// off-canvas.
    Missing,
    /// The plugin panics on this snippet today. (No snippet crashes on main
    /// right now; the variant stays for the next one that does.)
    #[allow(dead_code)]
    Crash,
}
use Status::*;

struct Snippet {
    /// File stem in `rustviz-plugin/tests/book/`; the prefix is the probe id.
    id: &'static str,
    status: Status,
    /// What's wrong or missing, and where it's tracked.
    note: &'static str,
    /// Correct tooltips that must stay. Missing one fails the test.
    must_contain: &'static [&'static str],
    /// False tooltips that a fix removed. Seeing one again fails the test.
    must_not_contain: &'static [&'static str],
    /// False tooltips that main still prints. When one disappears the test
    /// prints a note: move it to `must_not_contain`, and add the corrected
    /// text to `must_contain`.
    known_wrong: &'static [&'static str],
    /// Some elements are drawn below the SVG's height today. When they come
    /// back on canvas the test prints a note asking to clear this flag.
    off_canvas: bool,
}

const E: Snippet = Snippet {
    id: "",
    status: Correct,
    note: "",
    must_contain: &[],
    must_not_contain: &[],
    known_wrong: &[],
    off_canvas: false,
};

/// Old branch-merge wording: Rust drops at the end of the enclosing scope
/// (with a runtime drop flag), not at the end of the branch (#179). A fix
/// removed it; it must not come back.
const JOIN_OPT: &str = "opt was moved in at least one branch above; in branches where it was not, its resource is dropped at the branch's end.";

const BOOK: &[Snippet] = &[
    // ─── Chapter 4: ownership, references, slices ─────────────────────
    Snippet {
        id: "c4_01_clone",
        must_contain: &[
            "s1 is passed to clone by shared reference (as self, implicitly borrowed). clone may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "Move from clone to s2"
            "s1 goes out of scope. Its resource is dropped.",
            "s2 goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c4_02_copy_tuple",
        must_contain: &[
            "Copy from p to q",
            // D39/D57: retired (Book pass list); optional: the whole-tuple copy "Copy from p to q" states it (COPY.R1-R3; single draws no field columns here): "Copy from p.0 to q.0"
            // D39/D57: retired (Book pass list); optional: the whole-tuple copy "Copy from p to q" states it (COPY.R1-R3; single draws no field columns here): "Copy from p.1 to q.1"
        ],
        ..E
    },
    Snippet {
        id: "c4_03_move_inner_block",
        must_contain: &[
            "Move from s1 to s2",
            "L6 s2 goes out of scope. Its resource is dropped.",
            "s1 goes out of scope. No resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c4_04_move_let_plain",
        must_contain: &[
            "Move from s1 to s2",
            "s1 goes out of scope. No resource is dropped.",
            "s2 goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c4_05_gives_ownership",
        must_contain: &[
            "some_string's resource is moved to the caller",
            "some_string goes out of scope. No resource is dropped.",
            "Move from gives_ownership to s1",
        ],
        ..E
    },
    Snippet {
        id: "c4_06_nll_shared_then_mut",
        must_contain: &[
            "Immutable borrow from s to r1",
            "Immutable borrow from s to r2",
            "Mutable borrow from s to r3",
            "r3 holds a mutable reference; it can read and write the borrowed resource",
            "r3's mutable borrow of s ends. This borrow no longer restricts access to s. Ending the borrow doesn't move the resource",
            "s goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["r3 is the owner of the resource", "Return mutably borrowed resource from r3 to s"],
        ..E
    },
    Snippet {
        id: "c4_07_first_word_loop",
        must_contain: &[
            // (bkfix2 6: the path named)
            "L3 When the iterator runs out of items, the shared borrow of the data behind bytes ends, so that loan no longer restricts access. Ending the borrow does not move the borrowed data.",
            "s is an immutable borrow from the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3): "L2 Immutable borrow from s to bytes: as_bytes's signature gives the reference it returns the same lifetime as the reference passed as its receiver"
            // The loop's iterator reads through bytes until the loop's
            // `}` (#1081).
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L3 the value bytes points to is immutably borrowed by the `for` loop's iterator, through a copy of bytes, until the loop ends"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/G3/REL.C2/REL.C3/REL.H1/REL.H2/REL.R1/REL.R2): "L7 the `for` loop's iterator no longer borrows the value bytes points to"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.C2/REL.C3): "L7 If bytes holds a shared borrow affecting the data behind s, that borrow ends here. It no longer restricts access to the data behind s"
            // D39/D57: migrated (template D17-returns); was "word receives the value first_word() returns"
            "word receives the value returned by first_word",
            // `==` on u8 copies item; it isn't an actor (#908).
            "L4 item's value is copied",
        ],
        must_not_contain: &[
            // (bkfix2 6)
            "On an alternative control-flow path from this row, the shared borrow of the data behind bytes",
            // (bkfix 3)
            "=!L3 The data behind s stays borrowed.",
            "Copy from item to ==",
            "===",
            "bytes is the owner of the resource",
            "Copy from as_bytes to bytes",
            "L2 s's resource is no longer immutably borrowed",
            "L2 as_bytes no longer borrows the resource s points to",
            "the resource bytes points to",
            "L3 iter no longer borrows the value bytes points to",
            "L3 bytes's shared borrow of the data behind s ends",
            "L3 bytes's immutable borrow ends",
        ],
        ..E
    },
    Snippet {
        id: "c4_08_string_slices",
        must_contain: &[
            "Immutable borrow from s to hello",
            "Immutable borrow from s to world",
            // lfG1 (K10): migrated from the hedge "If hello holds …": hello's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "hello's shared borrow of s ends. This borrow no longer restricts access to s",
            // was "If hello holds a shared borrow affecting s, that borrow ends here. It no longer restricts access to s"
            // lfG1 (K10): migrated from the hedge "If world holds …": world's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "world's shared borrow of s ends. This borrow no longer restricts access to s",
            // was "If world holds a shared borrow affecting s, that borrow ends here. It no longer restricts access to s"
        ],
        must_not_contain: &["hello is the owner of the resource", "world is the owner of the resource"],
        ..E
    },
    Snippet {
        id: "c4_09_first_word_str",
        must_contain: &[
            // (bkfix2 6: the path named)
            "L3 When the iterator runs out of items, the shared borrow of the data behind bytes ends, so that loan no longer restricts access. Ending the borrow does not move the borrowed data.",
            // (bkfix 3, 7)
            "L8 A reference into *s (from the indexing s[..]), reborrowed through s, is returned to the caller; the data it points to is not copied",
            "s is an immutable borrow from the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "a reference to s[0..i], reborrowed through s, is returned to the caller; the data it points to is not copied"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "a reference to s[..], reborrowed through s, is returned to the caller; the data it points to is not copied"
            "L13 word holds an immutable reference",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L13 Immutable borrow from my_string to word: first_word's signature gives the reference it returns the same lifetime as its argument"
            // lfG1 (K10): migrated from the hedge "If word holds …": word's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "L14 word's shared borrow of my_string ends. This borrow no longer restricts access to my_string",
            // was "L14 If word holds a shared borrow affecting my_string, that borrow ends here. It no longer restricts access to my_string"
            "my_string goes out of scope. Its resource is dropped.",
            // `==` on u8 copies item; it isn't an actor (#908).
            "L4 item's value is copied",
            // The loop's iterator reads through bytes until the loop's
            // `}` (#1081).
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L3 the value bytes points to is immutably borrowed by the `for` loop's iterator, through a copy of bytes, until the loop ends"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/G3/REL.C2/REL.C3/REL.H1/REL.R1): "L7 the `for` loop's iterator no longer borrows the value bytes points to"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.C2/REL.C3): "L7 If bytes holds a shared borrow affecting the data behind s, that borrow ends here. It no longer restricts access to the data behind s"
        ],
        must_not_contain: &[
            // (bkfix2 8: no arm assigns these columns)
            "A branch exits without reaching this join; it contributes no value here",
            // (bkfix2 6)
            "On an alternative control-flow path from this row, the shared borrow of the data behind bytes",
            // (bkfix 3, 7)
            "=!L3 The data behind s stays borrowed.",
            "(from [])",
            "Copy from item to ==",
            "===",
            "bytes is the owner of the resource",
            "word is the owner of the resource",
            "s's resource is moved to the caller",
            "word's shared borrow of *word ends",
            "the resource word points to",
            "Copy from first_word to word",
            "L13 my_string's resource is no longer immutably borrowed",
            // `&s[0..i]` is a reference to part of the str s points to,
            // reborrowed through s, not s's reference (#1071).
            "a reference from s is returned to the caller",
            "L3 iter no longer borrows the value bytes points to",
            "L3 bytes's shared borrow of the data behind s ends",
            "L3 bytes's immutable borrow ends",
        ],
        ..E
    },
    Snippet {
        id: "c4_10_str_literal_copy",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "s is bound to an immutable reference"
            "Copy from s to t",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "t is initialized with a copy of s"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/COPY.R1/COPY.R3/INIT.R1): "s's reference is copied (not the value it points to)"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.R1/REL.R2): "s's borrow of the string literal ends (string literals live for the whole program)"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.C3/REL.R1/REL.R2): "t's borrow of the string literal ends (string literals live for the whole program)"
        ],
        must_not_contain: &[
            "s's immutable borrow ends (what it borrows from isn't shown)",
            "t's immutable borrow ends (what it borrows from isn't shown)",
            "s is the owner of the resource",
            "s acquires ownership of a resource",
            "s's resource is copied",
            "s's shared borrow of *s ends",
            "t's shared borrow of *t ends",
        ],
        ..E
    },
    Snippet {
        id: "c4_11_array_slice",
        status: Correct,
        must_contain: &[
            "Immutable borrow from a to slice",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.H1/REL.R1/REL.R2): "If slice holds a shared borrow affecting a, that borrow ends here. It no longer restricts access to a"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/INIT.R1): "L2 a is bound to a copyable value"
            "a goes out of scope",
        ],
        must_not_contain: &["a goes out of scope. No resource is dropped.", "Return immutably borrowed resource from slice to a"],
        ..E
    },
    Snippet {
        id: "c4_12_move_then_reassign",
        must_contain: &[
            "s acquires ownership from the caller",
            "Move from s to takes",
            "L8 Move from String::from to s",
            "L10 s goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c4_13_change_then_use",
        must_contain: &[
            "some_string is a mutable borrow from the caller",
            "some_string holds a mutable reference; it can read and write the borrowed resource",
            "A mutable reference through some_string is passed to push_str (as self). push_str may read or write through it (mutable reborrow — some_string can't be used until push_str returns)",
            "s is passed to change by mutable reference. change may read or write it",
            "s goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["some_string is the owner of the resource"],
        ..E
    },
    Snippet {
        id: "c4_14_partial_move_field",
        note: "nit: \"p.age is the owner of the resource\" for a u32 field",
        must_contain: &[
            "Move from p.name to n",
            "n goes out of scope. Its resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R1/DROP.R2): "p.name goes out of scope. No resource is dropped."
        ],
        ..E
    },
    Snippet {
        id: "c4_15_mutate_copy_int",
        must_contain: &[
            "x's value is copied to the caller",
            "Copy from a to add_one",
            // D39/D57: migrated (template D17-returns); was "b receives the value add_one() returns"
            "b receives the value returned by add_one",
        ],
        must_not_contain: &["x's resource is moved to the caller", "x's resource is copied to the caller"],
        ..E
    },
    // ─── Chapter 5: structs and methods ───────────────────────────────
    Snippet {
        id: "c5_01_struct_field_read",
        note: "nit: bool/u64 fields \"acquire ownership of a resource\"",
        must_contain: &[
            "Move from String::from to the value being prepared for user1.username",
            "Move from String::from to the value being prepared for user1.email",
            "user1.username goes out of scope. Its resource is dropped as part of user1.",
            "user1.email goes out of scope. Its resource is dropped as part of user1.",
        ],
        ..E
    },
    Snippet {
        id: "c5_02_struct_field_assign",
        must_contain: &[
            "user1.email acquires ownership of a new resource; its previous resource is dropped",
            "user1.username goes out of scope. Its resource is dropped as part of user1.",
            "user1.email goes out of scope. Its resource is dropped as part of user1.",
        ],
        ..E
    },
    Snippet {
        id: "c5_03_build_user_shorthand",
        must_contain: &[
            "email acquires ownership from the caller",
            "username's resource is moved to the caller",
            "email's resource is moved to the caller",
            "email goes out of scope. No resource is dropped.",
            "username goes out of scope. No resource is dropped.",
            "Move from build_user to u",
            "u.username goes out of scope. Its resource is dropped as part of u.",
            "u.email goes out of scope. Its resource is dropped as part of u.",
        ],
        must_not_contain: &[
            // (bkfix 4)
            "The value previously taken from email",
            "The value previously taken from username",
            "=email goes out of scope. Its resource is dropped.",
            "=username goes out of scope. Its resource is dropped.",
            "u.username goes out of scope. No resource is dropped.",
            "u.email goes out of scope. No resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c5_04_struct_update",
        must_contain: &[
            "Move from String::from to the value being prepared for user2.email",
            "Move from user1.username to user2.username",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.DROP/DROP.R1/DROP.R2): "user1.username goes out of scope. No resource is dropped."
            "user2.username goes out of scope. Its resource is dropped as part of user2.",
            "user1.email goes out of scope. Its resource is dropped as part of user1.",
            "user2.email goes out of scope. Its resource is dropped as part of user2.",
            "user1 goes out of scope. user1.username was moved out earlier, so only user1.email is dropped.",
        ],
        must_not_contain: &[
            "user1.username goes out of scope. Its resource is dropped.",
            "user2.username goes out of scope. No resource is dropped.",
            "user1 goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c5_05_tuple_struct",
        note: "was a crash at c2037dd (`black.0`)",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/INIT.R1): "black is initialized with a Color value"
            "Copy from black.0 to r",
            "println! borrows black.2 for formatting through an implicit shared reference",
            "black goes out of scope",
        ],
        // #873: `Color(0, 0, 0)` builds a new value; the constructor is
        // not an actor.
        must_not_contain: &["black goes out of scope. Its resource is dropped.", "Move from Color to black", "=Color"],
        ..E
    },
    Snippet {
        id: "c5_06_method_mut_self",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "self.n is modified through self (at self.n) in the caller's value",
            "self is a mutable borrow from the caller",
            "self holds a mutable reference; it can read and write the borrowed value",
            "c is passed to inc by mutable reference (as self, implicitly borrowed). inc may read or write it",
            "c goes out of scope",
        ],
        must_not_contain: &[
            "c goes out of scope. Its resource is dropped.",
            "self holds a mutable reference; it can read and write the borrowed resource",
        ],
        ..E
    },
    Snippet {
        id: "c5_07_method_self_consume",
        must_contain: &[
            "self acquires ownership from the caller",
            "self.name's resource is moved to the caller",
            "self.name goes out of scope. No resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/MOVE.R1/MOVE.R3): "Move from p to into_name"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "Move from into_name to n"
            "p goes out of scope. No resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (MOVE.R3): "p.name goes out of scope. No resource is dropped."
            "self goes out of scope. self.name was moved out earlier, so no resource is dropped.",
        ],
        must_not_contain: &[
            "p goes out of scope. Its resource is dropped.",
            "p.name goes out of scope. Its resource is dropped.",
            "self goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c5_08_assoc_fn_square",
        must_contain: &["Move from Rectangle::square to sq", "sq goes out of scope"],
        must_not_contain: &[
            "sq goes out of scope. Its resource is dropped.",
            // (bkfix 4)
            "The value previously taken from size",
        ],
        ..E
    },
    Snippet {
        id: "c5_09_can_hold",
        must_contain: &[
            // (bkfix2 3: both paths of the && end self's and other's use here: one bullet, no path)
            "L8 self's last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns",
            "L8 other's last use of the caller's shared reference in this function; the caller's borrow continues at least until the call returns",
            "self is an immutable borrow from the caller",
            "other is an immutable borrow from the caller",
            "rect1 is passed to can_hold by shared reference (as self, implicitly borrowed). can_hold may read it",
            "rect2 is passed to can_hold by shared reference. can_hold may read it",
        ],
        must_not_contain: &[
            // (bkfix2 3)
            "On an outgoing branch, self's last use",
            "If self.width > other.width is true: self's last use",
            "On an outgoing branch, other's last use",
            "If self.width > other.width is true: other's last use",
            "self is the owner of the resource", "other is the owner of the resource"],
        ..E
    },
    Snippet {
        id: "c5_10_one_field_getter",
        must_contain: &[
            "self is an immutable borrow from the caller",
            "c is passed to get by shared reference (as self, implicitly borrowed). get may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "v receives the value get() returns"
        ],
        must_not_contain: &["self is the owner of the resource"],
        ..E
    },
    Snippet {
        id: "c5_11_derive_debug",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/INIT.R1): "rect1 is bound to a value"
            "println! borrows rect1 for formatting through an implicit shared reference, so rect1 isn't moved",
            "rect1 goes out of scope",
        ],
        must_not_contain: &[
            "rect1 goes out of scope. Its resource is dropped.",
            "rect1 acquires ownership of a resource",
            "self is an immutable borrow from the caller",
            "f holds a mutable reference",
            "f is a mutable borrow from the caller",
        ],
        ..E
    },
    Snippet {
        id: "c5_12_dbg_macro",
        must_contain: &[
            "scale is bound to a copyable value",
            "rect1 is passed to dbg! by shared reference. dbg! may read it",
            "rect1 goes out of scope",
        ],
        must_not_contain: &[
            "rect1 goes out of scope. Its resource is dropped.",
            "self is an immutable borrow from the caller",
            "f holds a mutable reference",
            "f is a mutable borrow from the caller",
        ],
        ..E
    },
    // ─── Chapter 6: enums and match ───────────────────────────────────
    Snippet {
        id: "c6_01_enum_data",
        must_contain: &[
            "Move from home to _a",
            "Move from loopback to _b",
            "loopback goes out of scope. No resource is dropped.",
            "_b goes out of scope. Its resource is dropped (including the String it holds, if any).",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/INIT.R1): "home acquires ownership of a resource"
        ],
        // #873: `IpAddr::V4(127, 0, 0, 1)` builds a new value; the
        // constructor is not an actor.
        must_not_contain: &["Move from IpAddr::V4 to home", "=IpAddr::V4"],
        ..E
    },
    Snippet {
        id: "c6_02_match_coin",
        must_contain: &[
            "Move from c to value_in_cents",
            "coin goes out of scope",
            // D39/D57: migrated (template D17-returns); was "v receives the value value_in_cents() returns"
            "v receives the value returned by value_in_cents",
            "c goes out of scope",
            // D39/D57: retired (Book pass list); covered by the contract census (INIT.R1): "c is initialized with a Dime value"
        ],
        must_not_contain: &[
            // (bkfix2 10: the call as its arrow names it)
            "moved to value_in_cents()",
            // #873: the constructor is not an actor.
            "Move from Coin::Dime to c",
            "=Coin::Dime",
            "c goes out of scope. No resource is dropped.",
            "coin goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c6_03_plus_one",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "Partial copy from x to i"
            "Copy from five to plus_one",
            // D39/D57: migrated (template D17-returns); was "six receives the value plus_one() returns"
            "six receives the value returned by plus_one",
        ],
        ..E
    },
    Snippet {
        id: "c6_04_match_moves_string",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/PART.R1/PART.R2/PART.R3): "Partial move from opt to s"
            "s goes out of scope. Its resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R2/INIT.R1/JOIN.R1/JOIN.R2): "opt may be partially moved above, so it can't be used as a whole after the branches. If execution reaches the end of opt's scope while it still holds its resource (including the String it holds, if any), it is dropped there."
            // intR5 D39: migrated; lfE's tooltip_merge (intR4) drops a sentence the drop note already states (the payload-moved and nothing-dropped sentences cover it); every remaining sentence is the old judged text
            "opt goes out of scope. No resource is dropped. None carries no payload. For Some, the String payload was moved out.",
        ],
        must_not_contain: &["payload was moved out. Rust tracks the move with a runtime drop flag.", JOIN_OPT, "opt was moved in at least one branch above,"],
        ..E
    },
    Snippet {
        id: "c6_05_match_on_ref",
        must_contain: &[
            // (bkfix 2)
            "L4 s's shared borrow of the Some payload of opt ends",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "Partial immutable borrow from opt to s"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.H1/REL.R1/REL.R2): "s's shared borrow of the value inside opt ends. This borrow no longer restricts access to opt"
            "opt goes out of scope. Its resource is dropped (including the String it holds, if any).",
            // D39/D57: migrated (the end is stated on the call row, "This borrow ends when println! returns" (D40.2)); was "L4+ s's immutable borrow ends"
            // D39/D57: migrated (D20 note with its specifier)
            "L4 s's immutable borrow ends; this is the borrow of opt",
            // D39/D57: migrated (the end is stated on the call row, "This borrow ends when println! returns" (D40.2)); was "L4+ opt's resource is no longer immutably borrowed"
            "L4 opt's resource is no longer immutably borrowed",
        ],
        must_not_contain: &[
            // (bkfix 2)
            "If s holds a shared borrow affecting opt",
            "s's shared borrow of opt ends",
            // D39/D57: forbid removed (Book pass list), the text is true: s's borrow ends on L4 when println! returns, stated on that row's one dot (D40.2); the old pin wanted it a row below (witness: opt is read at L7 after the arm): "L4 s's immutable borrow ends"
            // D39/D57: forbid removed (Book pass list), the text is true: s's borrow ends on L4 when println! returns, stated on that row's one dot (D40.2); the old pin wanted it a row below (witness: opt is read at L7 after the arm): "L4 opt's resource is no longer immutably borrowed"
        ],
        ..E
    },
    Snippet {
        id: "c6_06_if_let_copy",
        // max copies the u8 inside config_max, not all of it (#866).
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "Partial copy from config_max to max"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "max is initialized with a copy of a value inside config_max"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/COPY.R1/COPY.R2/COPY.R3/INIT.R1): "a value inside config_max is copied"
        ],
        must_not_contain: &[
            "max is initialized with a copy of config_max",
            "config_max's value is copied",
        ],
        ..E
    },
    Snippet {
        id: "c6_07_if_let_else_string",
        note: "the None path has no payload, and the Some path moves its payload to n",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/MOVEIN.R1/MOVEIN.R2): "Move from name to n"
            "n goes out of scope. Its resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R2/INIT.R1/JOIN.R1/JOIN.R2): "name may be partially moved above, so it can't be used as a whole after the branches. If execution reaches the end of name's scope while it still holds its resource (including the String it holds, if any), it is dropped there."
            // intR5 D39: migrated; lfE's tooltip_merge (intR4) drops a sentence the drop note already states (the payload-moved and nothing-dropped sentences cover it); every remaining sentence is the old judged text
            "name goes out of scope. No resource is dropped. None carries no payload. For Some, the String payload was moved out.",
        ],
        must_not_contain: &["payload was moved out. Rust tracks the move with a runtime drop flag.",
            "name was moved in at least one branch above,",
            "name was moved in at least one branch above; in branches where it was not, its resource is dropped at the branch's end.",
            // intR5: narrowed to the bare sentence: nothing is dropped at name's scope end on either path, and the drop note now says it first, then why (witness: intR5 probes/c6_07_name_drop.rs prints no drop at name's scope end for Some or None)
            "=!name goes out of scope. No resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c6_08_let_else",
        must_contain: &[
            // ElaborateDrops emits only discriminant checks for s at these exits.
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.C1/DROP.R1/DROP.R2): "L3 s goes out of scope. No value inside s remains to drop here. No resource is dropped. None carries no payload."
            // intR5 D39: migrated; lfE's tooltip_merge (intR4) drops a sentence the drop note already states (the payload-moved and nothing-dropped sentences cover it); every remaining sentence is the old judged text
            "L6 s goes out of scope. No resource is dropped. For Some, the String payload was moved out.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.C1/INIT.R2): "The following applies only if the pattern matches. Move from s to x"
            // D39/D57: retired (Book pass list); covered by the contract census (NOTE.CHECKED): "The following applies only if the pattern matches. x acquires ownership of a resource"
            "L4 Part of s was moved out, so s can't be used as a whole",
            // (txp1 class 1: which part, as its own sentence.)
            // (vfix14c: the move runs at the pattern, L2 (MIR `_3 = move
            // ((_1 as Some).0)` at 2:14); rule 4 draws it on the `};` row.)
            "L4 At L2, the Some payload of s was moved to x",
            "The pattern is matched at L2; this is drawn here, where the `let … else` statement ends.",
            "x is the owner of the resource",
            "x's resource is moved to the caller",
            "x goes out of scope. No resource is dropped.",
            "Move from describe to d",
            "d goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            "L3 s goes out of scope. Its resource is dropped",
            "runtime drop flag",
            "The following applies only if the pattern matches. x is the owner of the resource",
            "The following applies only if the pattern matches. x's resource is moved to the caller",
            "The following applies only if the pattern matches. x goes out of scope",
            // (vfix14c: named on the `};` row before.)
            "At L4, the Some payload of s was moved to x",
        ],
        ..E
    },
    Snippet {
        id: "c6_09_option_unwrap_or",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "y receives the value unwrap_or() returns"
            "x is passed to is_some by shared reference (as self, implicitly borrowed). is_some may read it",
        ],
        ..E
    },
    Snippet {
        id: "c6_10_match_guard",
        must_contain: &[
            // (bkfix2 3)
            "L4 n's value is no longer immutably borrowed on either path out of the guard x &lt; 0.",
            "Copy from n to x",
            // D39/D57: retired (Book pass list); covered by the contract census (INIT.R1/JOIN.R1): "msg is bound to an immutable reference (in all branches above)"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.C3/REL.R1/REL.R2): "L8 msg's borrow of the string literal ends (string literals live for the whole program)"
        ],
        must_not_contain: &[
            // (bkfix2 3: stated once with no path)
            "L4 If the guard x &lt; 0 is false: n's value is no longer immutably borrowed",
            "L8 msg's immutable borrow ends (what it borrows from isn't shown)",
            "msg is the owner of the resource",
            "msg acquires ownership of a resource",
            "msg acquired ownership of a resource (in all branches above)",
            "msg's shared borrow of *msg ends",
        ],
        ..E
    },
    Snippet {
        id: "c6_11_enum_method",
        must_contain: &[
            // (bkfix2 9: s exists only on the Write path)
            "L10 s's shared borrow of the data behind self ends. This borrow no longer restricts access to the data behind self",
            // (bkfix 6, 10)
            "L10 The Write payload of *self is immutably borrowed by s; the borrowed place is read-only while the borrow is live",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C2/REL.C3/REL.H1/REL.R1/REL.R2): "L9 self's immutable borrow ends"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "L10 Partial immutable borrow from self to s"
            "m is passed to call by shared reference (as self, implicitly borrowed). call may read it",
            "m goes out of scope. Its resource is dropped (including the String it holds, if any).",
            // D39/D57: migrated (the end is stated on the call row, "This borrow ends when println! returns" (D40.2)); was "L10+ s no longer borrows the resource self points to"
            "L10 s no longer borrows the resource self points to",
            // D39/D57: migrated (the end is stated on the call row, "This borrow ends when println! returns" (D40.2)); was "L10+ s's immutable borrow ends"
            // D39/D57: migrated (D20 note with its specifier)
            "L10 s's immutable borrow ends; this is the borrow of the data behind self",
            // D39/D57: migrated (the end is stated on the call row, "This borrow ends when println! returns" (D40.2)); was "L10+ self's immutable borrow ends"
            // D39/D57: retired (Book pass list); false under D14: self is a reference parameter, so its last use is a hold end and the caller's borrow goes on until the call returns (single: "self stops using its shared reference; the caller's value stays borrowed"): "L10 self's immutable borrow ends"
        ],
        must_not_contain: &[
            // (bkfix2 9)
            "On this path, s's shared borrow",
            // (bkfix 6, 10)
            "A projected place of self",
            "L10 A reference here is no longer used, but the borrow goes on through another reference. The caller's borrow continues at least until the call returns. For the caller's shared borrow: self uses this borrow",
            "L10 self's resource is no longer immutably borrowed",
            // D39/D57: forbid removed (Book pass list), the text is true: s's borrow ends on L10 when println! returns, stated on that row's one dot (D40.2) (witness: as c6_05): "L10 s's immutable borrow ends"
            // D39/D57: forbid removed (Book pass list), the text is true: s's borrow ends on L10 when println! returns, stated on that row's one dot (D40.2) (witness: as c6_05): "L10 s no longer borrows the resource self points to"
            // #873: `Message::Quit` builds a new value; not an actor.
            "Move from Message::Quit to q",
            "=Message::Quit",
        ],
        ..E
    },
    // ─── Chapter 8: collections ───────────────────────────────────────
    Snippet {
        id: "c8_01_vec_new_push",
        must_contain: &[
            "Move from Vec::new to v",
            "v is passed to push by mutable reference (as self, implicitly borrowed). push may read or write it",
            "v goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c8_02_vec_index_ref",
        must_contain: &[
            "Immutable borrow from v to third",
            // lfG1 (K10): migrated from the hedge "If third holds …": third's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "third's shared borrow of v ends. This borrow no longer restricts access to v",
            // was "If third holds a shared borrow affecting v, that borrow ends here. It no longer restricts access to v"
        ],
        must_not_contain: &["third is the owner of the resource"],
        ..E
    },
    Snippet {
        id: "c8_03_vec_get_match",
        status: Correct,
        must_contain: &[
            // (bkfix2 1: the holder's own dot says when its borrow ended.)
            "L6 On the None path: third's shared borrow ended after its last use at L4 on this path.",
            // (bkfix 9, 13)
            "L6 On the None path:",
            "L6 The borrow ended after third's last use at L4 on this path",
            "get takes a shared reference (as self, implicitly borrowed). It may read through that reference",
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "L3 Immutable borrow from v to third: get's signature gives the value it returns the same lifetime as the reference passed as its receiver; third's value can hold a reference (third isn't a reference itself)"
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "L5 third₂ is initialized with a copy of a value inside third"
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "L5 a value inside third is copied"
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "L5 Immutable borrow from v to third₂: third₂ is a reference copied out of third"
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "L5 After the reference is copied out of third, the shared borrow of v continues in third₂"
            // The None successor does not copy a reference out of third.
            // Its connector starts before the join's source row.
            "This segment leads from the None branch to where the branches join. v is the owner of the resource",
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "This segment leads from the None branch to where the branches join. third owns a value that can hold references (third isn't a reference itself). third holds a copyable value"
            // One line for the end and the copy's borrow (#1450).
            // D39/D57: retired (Book pass list); optional (contract §2: route narration); the state after the join is stated: "L5 v's resource is no longer borrowed by third, but is still immutably borrowed by third₂; v is read-only while the borrow is live"
            "v goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            // (bkfix2 1: third's borrow ended after its last use at L4 on the None path, not at L6)
            "L6 This shared borrow ends here",
            // (bkfix 9, 13)
            // (L3 only: the L4-6 strokes don't name third's referent, so they keep the hedge.)
            "L3 this does not establish which references it contains",
            "it was last used at L4 by its holder third",
            "third's shared borrow of third ends",
            "L6 Return immutably borrowed resource from third to v",
            "After the reference is copied out of third, the borrow continues in third₂",
            "Return immutably borrowed resource from third to third",
            "third isn't a reference, but its value holds one",
            "L3 v's resource is no longer immutably borrowed",
            "=L5 Partial copy from third to third",
            // third₂ copies the reference inside third, not third (#866).
            "L5 third₂ is initialized with a copy of third",
            "L5 third's value is copied",
            "L5 third goes out of scope. No resource is dropped.",
            "L8 third goes out of scope. No resource is dropped.",
            "L5 third₂'s immutable borrow ends (what it borrows from isn't shown)",
            // The lend repeated the end's "still immutably borrowed by third₂" (#1450).
            "L5 v's resource is immutably borrowed by third₂",
        ],
        ..E
    },
    Snippet {
        id: "c8_04_vec_for_ref",
        must_contain: &[
            "Immutable borrow from v to i",
            // (nrfix5 3)
            "L4 i is no longer immutably borrowed. This borrow ends when println! returns.",
            // (lfG2: the iterator's exhaustion end, stated where the loop ends, L5.)
            "L5 When the iterator runs out of items, the `for` loop's borrow of v ends. This borrow no longer restricts access to v",
            "v goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            "i is the owner of the resource",
            // (bkfix 3)
            "=!L4 v stays borrowed while the `for` loop's iterator is in use.",
            // (nrfix5 3: one note, not two bullets.)
            "=!L4 This borrow ends when println! returns.",
        ],
        ..E
    },
    Snippet {
        id: "c8_05_vec_for_mut",
        must_contain: &[
            // (bkfix2 7)
            "L4 An element of v is modified through i (at *i).",
            "Mutable borrow from v to i",
            "i holds a mutable reference; it can read and write the borrowed value",
            // D39/D57: retired (Book pass list); covered by the contract census (WRITE.R1/WRITE.R2): "the value i points to is modified through *i"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.R1/REL.R2): "When the iterator runs out of items, the `for` loop's borrow of v ends. This borrow no longer restricts access to v"
        ],
        must_not_contain: &[
            // (bkfix2 7)
            "v[_] is modified through i",
            "=!L4 i is a mutable reference to an element of v.",
            "i is the owner of the resource", "*i acquires ownership of a resource",
            // (bkfix 3)
            "=!L4 v stays borrowed while the `for` loop's iterator is in use.",
        ],
        ..E
    },
    Snippet {
        id: "c8_06_vec_push_string",
        must_contain: &[
            "Move from s to push",
            "v is passed to push by mutable reference (as self, implicitly borrowed). push may read or write it",
            "s goes out of scope. No resource is dropped.",
            "v goes out of scope. Its resource is dropped (including every String it holds).",
        ],
        must_not_contain: &[
            // (bkfix2 10: the call as its arrow names it)
            "moved to push()",
        ],
        ..E
    },
    Snippet {
        id: "c8_07_vec_index_copy",
        must_contain: &[
            "v is passed to push by mutable reference (as self, implicitly borrowed). push may read or write it",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "first is initialized with a copy of v[0]"
            "L6 first goes out of scope",
        ],
        must_not_contain: &["first goes out of scope. No resource is dropped."],
        ..E
    },
    Snippet {
        id: "c8_08_string_push_char",
        must_contain: &["s is passed to push by mutable reference (as self, implicitly borrowed). push may read or write it", "s goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "c8_09_string_add",
        note: "s3 is drawn getting s1's String back from + (was: s3's value came from nowhere, #1351)",
        must_contain: &[
            "Move from s1 to +",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "Move from + to s3"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3): "s2 is passed to + by shared reference. + may read it"
            "s1 goes out of scope. No resource is dropped.",
            "s2 goes out of scope. Its resource is dropped.",
            "s3 goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["s1 goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "c8_10_format_macro",
        must_contain: &[
            "s acquires ownership of a resource",
            "s1 goes out of scope. Its resource is dropped.",
            "s goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c8_11_string_chars",
        note: "the Chars iterator borrows s until the loop ends (was: s unborrowed again on the for line, #868; its segment names the loop's iterator, #871)",
        must_contain: &[
            "chars takes a shared reference (as self, implicitly borrowed). It may read through that reference",
            "L5 s's resource is no longer immutably borrowed",
            "s's resource is immutably borrowed by the `for` loop's iterator; s is read-only until the loop ends",
            "s goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            "L3 s's resource is no longer immutably borrowed",
            // c is a char: no variable shares s, the iterator does (#871).
            // D39/D57: forbid removed (Book pass list), the text is true: the `for` loop's iterator (Chars) holds a shared borrow of s (witness: probes/fh/for_iter_borrow.rs, E0502): "s's resource is being shared by one or more variables"
        ],
        ..E
    },
    Snippet {
        id: "c8_12_hashmap_insert_get",
        must_contain: &[
            "scores is passed to insert by mutable reference (as self, implicitly borrowed). insert may read or write it",
            "scores is passed to get by shared reference (as self, implicitly borrowed). get may read it",
            "team_name is passed to get by shared reference. get may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "score receives the value unwrap_or() returns"
        ],
        ..E
    },
    Snippet {
        id: "c8_13_hashmap_moves_keys",
        must_contain: &[
            "Move from field_name to insert",
            "Move from field_value to insert",
            "field_name goes out of scope. No resource is dropped.",
            "map goes out of scope. Its resource is dropped (including every key and value it holds).",
        ],
        must_not_contain: &[
            // (bkfix2 10: the call as its arrow names it)
            "moved to insert()",
        ],
        ..E
    },
    Snippet {
        id: "c8_14_hashmap_entry",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R3/REF.R1/REF.R2): "text is bound to an immutable reference"
            "split_whitespace takes a shared reference (as self). It may read through that reference",
            // The loop's iterator reads through text until the loop's
            // `}` (#1081).
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R3/REF.R1/REF.R2): "L6 the value text points to is immutably borrowed by the `for` loop's iterator, through a copy of text, until the loop ends"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER): "L9 the `for` loop's iterator no longer borrows the value text points to"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER): "L9 text's borrow of the string literal ends (string literals live for the whole program)"
            // #1266: the borrow of map comes from `entry`; `or_insert`
            // passes it on (it named `or_insert` before).
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "L7 Mutable borrow from map to count: entry's signature gives the value it returns the same lifetime as the reference passed as its receiver and its argument (the other is a value with no column here), so map stays borrowed while count is in use; or_insert passes the borrow on"
            // D39/D57: retired (Book pass list); covered by the contract census (WRITE.R1): "the value count points to is modified through *count"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.H1): "If count holds a mutable borrow affecting map, that borrow ends here. It no longer restricts access to map"
            "map goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            "text is the owner of the resource",
            "text acquires ownership of a resource",
            "*count acquires ownership of a resource",
            "map goes out of scope. No resource is dropped.",
            "text's shared borrow of *text ends",
            "text's immutable borrow ends (what it borrows from isn't shown)",
            // split_whitespace is a method, not a lender (#868).
            "word's shared borrow of split_whitespace ends",
            "L6 split_whitespace no longer borrows the value text points to",
            "L6 text's borrow of the string literal ends (string literals live for the whole program)",
        ],
        ..E
    },
    Snippet {
        id: "c8_15_vec_for_by_value",
        // The loop is drawn once; its first dot (s's, on the `for` line)
        // says so (#853).
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/INIT.R1): "Move of each element of v to s"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1): "s takes ownership of an element of v"
            "(RustViz draws one pass through this loop, which may run many times; the variables declared inside it are new on each pass.)",
            "v goes out of scope. No resource is dropped.",
        ],
        // #850: was "Move from v to s", as if `s` took the whole Vec.
        must_not_contain: &[
            "Move from v to s",
            // (bkfix 4)
            "The value previously taken from v",
        ],
        ..E
    },
    Snippet {
        id: "c8_16_as_str",
        must_contain: &[
            "s is passed to as_str by shared reference (as self, implicitly borrowed). as_str may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "Immutable borrow from s to t: as_str's signature gives the reference it returns the same lifetime as the reference passed as its receiver"
            "t's shared borrow of s ends. This borrow no longer restricts access to s. Ending the borrow doesn't move the resource",
        ],
        must_not_contain: &["t is the owner of the resource", "L3 s's resource is no longer immutably borrowed",
            "If t holds a shared borrow affecting s"],
        ..E
    },
    // ─── Chapter 9: errors ────────────────────────────────────────────
    Snippet {
        id: "c9_01_result_match",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "Partial copy from r to n"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/PART.R1/PART.R2/PART.R3): "Partial move from r to e"
            "e goes out of scope. Its resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R2/INIT.R1/JOIN.R1/JOIN.R2): "r may be partially moved above, so it can't be used as a whole after the branches. If execution reaches the end of r's scope while it still holds its resource (including the String it holds, if any), it is dropped there."
            // intR5 D39: migrated; lfE's tooltip_merge (intR4) drops a sentence the drop note already states (the payload-moved and nothing-dropped sentences cover it); every remaining sentence is the old judged text
            "r goes out of scope. No resource is dropped. Ok holds a value of type i32 that needs no drop. For Err, the String payload was moved out.",
        ],
        must_not_contain: &["payload was moved out. Rust tracks the move with a runtime drop flag.",
            "r was moved in at least one branch above,",
            "r was moved in at least one branch above; in branches where it was not, its resource is dropped at the branch's end.",
            // #873: `Ok(3)` builds a new value; `Ok` is not an actor.
            "Move from Ok to r",
            "=Ok",
        ],
        ..E
    },
    Snippet {
        id: "c9_02_parse_unwrap",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "n receives the value unwrap() returns"
        ],
        ..E
    },
    Snippet {
        id: "c9_03_expect_string",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/MOVE.R1/MOVE.R3): "Move from maybe to expect"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "Move from expect to s"
            "maybe goes out of scope. No resource is dropped.",
            "s goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["maybe goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "c9_04_question_option",
        status: Correct,
        note: "renders since #155 (was a crash in the probe). x (from v.first()?) borrows *v until L3: the `?` passes first's borrow on, as unwrap does (#1352)",
        must_contain: &[
            // (bkfix2 3)
            "L3 v was last used at L2 on this path; the caller's borrow continues at least until the call returns",
            "v is an immutable borrow from the caller",
            "first takes a shared reference (as self). It may read through that reference",
            "x holds an immutable reference; it can read the borrowed value",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3): "L2 Immutable borrow from v to x: first's signature gives the value it returns the same lifetime as the reference passed as its receiver; the `?` passes the borrow on"
            // lfG1 (K10): migrated from the hedge "If x holds …": x's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "L3 x's shared borrow of the data behind v ends. This borrow no longer restricts access to the data behind v",
            // was "L3 If x holds a shared borrow affecting the data behind v, that borrow ends here. It no longer restricts access to the data behind v"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/G3/REL.C2/REL.C3/REL.H1/REL.H2/REL.R1/REL.R2): "L3 v's immutable borrow ends"
            "v is passed to first_plus_one by shared reference. first_plus_one may read it",
            "v goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            // (bkfix2 3, 4: one stop per path; one phrasing for the ? path)
            "L3 v stops using its reference derived from the caller's borrow",
            "early-return path through the `?` expression",
            // (bkfix 10, 14)
            "L3 This borrow was last used at L2 by v",
            "L2:C13",
            "x is the owner of the resource",
            "x's shared borrow of *x ends",
            "L2 v's resource is no longer immutably borrowed",
            "L2 v's immutable borrow ends",
            "x's immutable borrow ends (what it borrows from isn't shown)",
            "L2 first no longer borrows the resource v points to",
            "Copy of the value inside the Some that first() returns to x",
        ],
        ..E
    },
    Snippet {
        id: "c9_05_early_err_return",
        must_contain: &[
            // (bkfix 4, 16)
            // (bkfix2 5: L3 is inside the `if` body: no path label.)
            "L3 String::from: The value returned by String::from is returned to the Err payload of the return value for the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "x's value is copied to the caller"
            // `return Err(String::from(..))`: the call's result goes to the caller (#783),
            // inside the Err value (txfix19: MIR builds `Err(move _x)` into the return
            // place; the caller receives the Result, not the String).
            "The resource returned by String::from becomes part of the value returned to the caller",
            "Move from check to r",
            "r goes out of scope. Its resource is dropped (including the String it holds, if any).",
        ],
        must_not_contain: &[
            // (bkfix2 5)
            "String::from: On the If path",
            // (bkfix2 8: no arm assigns these columns)
            "A branch exits without reaching this join; it contributes no value here",
            "Move from Err to", "to Err",
            // (bkfix 4, 16)
            "the value previously taken from x",
            "At L3: on the If path: the value returned by String::from is returned",
            // (txfix19: the String is a part of the returned Err value)
            "Move from String::from to the caller",
        ],
        ..E
    },
    Snippet {
        id: "c9_06_panic_branch",
        must_contain: &["v is passed to len by shared reference (as self, implicitly borrowed). len may read it", "v goes out of scope. Its resource is dropped."],
        must_not_contain: &[
            // (bkfix2 8: no arm assigns these columns)
            "A branch exits without reaching this join; it contributes no value here",
        ],
        ..E
    },
    Snippet {
        id: "c9_07_question_result_string",
        // txp1: the tail's value is now stated as returned to the caller (MIR: `_0 = Result::Ok(move _k)`, `_k` the checked operator's result); every tooltip reviewed.
        must_contain: &[
            "The value computed from n * 2 is returned to the Ok payload of the return value for the caller",
            "s is an immutable borrow from the caller",
            "A shared reference through s is passed to parse (as self). parse may read through it",
            "Move from double to r",
            "r goes out of scope",
        ],
        must_not_contain: &[
            // (bkfix2 4)
            "early-return path through the `?` expression",
            "r goes out of scope. Its resource is dropped.",
            // (bkfix 14)
            "L2:C13",
        ],
        ..E
    },
    Snippet {
        id: "c9_08_unwrap_or_else",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1): "Move from String::from to r"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/MOVE.R1/MOVE.R3): "Move from r to unwrap_or_else"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "n receives the value unwrap_or_else() returns"
            "r goes out of scope. No resource is dropped.",
            // (bkfix3: where e's String comes from. clos1: the closure's
            // body is drawn inline, so it is said on e's own column, with
            // e's drop, not on n's line.)
            "When unwrap_or_else calls the closure, its parameter e takes ownership of the Err payload of r.",
            "e goes out of scope. Its resource is dropped.",
        ],
        // #768: `Err` is a constructor, never an actor.
        must_not_contain: &["r goes out of scope. Its resource is dropped.", "Move from Err to r", "to Err",
            "If the closure runs, e is dropped before the closure returns"],
        ..E
    },
    // ─── Chapter 10: generics, traits, lifetimes ──────────────────────
    Snippet {
        id: "c10_01_largest_generic",
        must_contain: &[
            "L8 The caller gets back an immutable reference into list, so list stays borrowed while the result is used.",
            // (bkfix2 5: one lead-in for the mark; no path inside the if body)
            "L6 If item &gt; largest is false:",
            "L6 A reference here is no longer used, but the borrow goes on through another reference.",
            "L5 Copy from item to largest; largest refers to the same data as item. The reference itself is transferred; the data it points to is not copied.",
            // (bkfix 6, 4, 11)
            "L2 An element of *list is immutably borrowed by largest; the borrowed place is read-only while the borrow is live",
            "L8 A copy of largest is returned to the caller; it refers to the same data as largest; the data it points to is not copied",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R2/LEND.R3/REF.R1): "L3 item is bound to an immutable reference; it can read the borrowed value"
            "list is an immutable borrow from the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/HOLD.R1/HOLD.R2/LEND.R1/LEND.R2/LEND.R3): "Immutable reborrow from list to largest"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.TRANSFER): "a reference from largest is returned to the caller; the data it points to is not copied"
            "number_list is passed to largest by shared reference. largest may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1): "item's reference is copied (not the resource it points to)"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/REASSIGN.C1/REASSIGN.R1): "L5 largest is assigned a copy of item's reference"
            "L13 result holds an immutable reference",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/LEND.R1/LEND.R2/LEND.R3): "L13 Immutable borrow from number_list to result: largest's signature gives the reference it returns the same lifetime as its argument"
            // lfG1 (K10): migrated from the hedge "If result holds …": result's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "L14 result's shared borrow of number_list ends. This borrow no longer restricts access to number_list",
            // was "L14 If result holds a shared borrow affecting number_list, that borrow ends here. It no longer restricts access to number_list"
            "number_list goes out of scope. Its resource is dropped.",
            // #754: list's borrow goes on in the caller, through result.
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "the resource list points to is immutably borrowed by largest"
        ],
        must_not_contain: &[
            "The value largest points to is immutably borrowed by the caller.",
            // (bkfix2 5)
            "L6 If item &gt; largest is false: A reference here",
            "L6 If item &gt; largest is false: item was last used",
            "L5 On the If path: Copy from item to largest",
            // (bkfix 6, 4, 11)
            "A projected place of list",
            "The value previously taken from list",
            "A reference to *largest, reborrowed through largest",
            "A shared reference to *largest is returned",
            "L3 item is bound to an immutable reference; it can read the borrowed resource",
            "result is the owner of the resource",
            "item's resource is copied",
            "list's immutable borrow ends",
            "Immutable borrow from list to largest",
            "result's shared borrow of *result ends",
            "L5 largest is initialized with a copy of item",
            "Copy from largest to result",
            "L13 number_list's resource is no longer immutably borrowed",
        ],
        ..E
    },
    Snippet {
        id: "c10_02_generic_struct_method",
        must_contain: &["self is an immutable borrow from the caller", "p is passed to x by shared reference (as self, implicitly borrowed). x may read it"],
        must_not_contain: &[
            "self is the owner of the resource",
            // (bkfix 1)
            "p is passed to println! by shared reference",
        ],
        ..E
    },
    Snippet {
        id: "c10_03_trait_impl",
        must_contain: &[
            "self is an immutable borrow from the caller",
            "t is passed to summarize by shared reference (as self, implicitly borrowed). summarize may read it",
            "t.username goes out of scope. Its resource is dropped as part of t.",
        ],
        ..E
    },
    Snippet {
        id: "c10_04_trait_default",
        must_contain: &[
            "a is passed to summarize by shared reference (as self, implicitly borrowed). summarize may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "Move from summarize to s"
            "a.title goes out of scope. Its resource is dropped as part of a.",
        ],
        ..E
    },
    Snippet {
        id: "c10_05_impl_trait_param",
        must_contain: &["item is an immutable borrow from the caller", "s is passed to notify by shared reference. notify may read it"],
        ..E
    },
    Snippet {
        id: "c10_06_longest",
        must_contain: &[
            // bb2[3] borrows *string2 for longest. L9 uses result.
            "L8 This is the last use of this reference in string2 on this path.",
            // (bkfix 2)
            "L9 result's shared borrow of string1 ends",
            "x holds an immutable reference; it can read the borrowed value",
            "y holds an immutable reference; it can read the borrowed value",
            "x is an immutable borrow from the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R3/REF.R1/REF.R2): "string2 is bound to an immutable reference"
            "string1 is passed to as_str by shared reference (as self, implicitly borrowed). as_str may read it",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.H2): "L8 string2's borrow of the string literal ends (string literals live for the whole program)"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L8 Immutable borrow from string1 to result: longest's signature gives the reference it returns the same lifetime as both arguments (the other is a value with no column here), so string1 stays borrowed while result is in use"
            // (bkfix 2: was "L9 If result holds a shared borrow affecting string1, that borrow ends here. It no longer
            // restricts access to string1"; result certainly holds that loan at L9, the only one it can hold:
            // "xyz" is static data, so the release is definite, as the lend arrow from string1 already says.)
            // Each branch of the tail `if` returns its reference (#674).
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "a reference from x is returned to the caller; the data it points to is not copied"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "a reference from y is returned to the caller; the data it points to is not copied"
        ],
        must_not_contain: &[
            // (bkfix 2)
            "If result holds a shared borrow affecting string1",
            "This is the last use of this reference in string2.",
            "string2 is the owner of the resource",
            "string2 acquires ownership of a resource",
            "string2's shared borrow of *string2 ends",
            "result's shared borrow of *result ends",
            "L8 string1's resource is no longer immutably borrowed",
            "string2's immutable borrow ends (what it borrows from isn't shown)",
        ],
        ..E
    },
    Snippet {
        id: "c10_07_longest_inner_scope",
        must_contain: &[
            "x holds an immutable reference; it can read the borrowed value",
            "y holds an immutable reference; it can read the borrowed value",
            "string1 is passed to longest by shared reference. longest may read it",
            "string2 is passed to longest by shared reference. longest may read it",
            "result holds an immutable reference",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L9 Immutable borrow from string1 to result: longest's signature gives the reference it returns the same lifetime as both arguments. The code in longest has return paths from both tied inputs. At the caller, both stay borrowed while result is in use"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L9 Immutable borrow from string2 to result: longest's signature gives the reference it returns the same lifetime as both arguments. The code in longest has return paths from both tied inputs. At the caller, both stay borrowed while result is in use"
            // (bkfix2 2, D78: result's region holds both loans until L10, so each end is definite.)
            "L10 The shared borrow of string1 ends. The borrow checker kept string1 borrowed because result could refer to it. This borrow no longer restricts access to string1",
            "L10 The shared borrow of string2 ends. The borrow checker kept string2 borrowed because result could refer to it. This borrow no longer restricts access to string2",
            "L11 string2 goes out of scope. Its resource is dropped.",
            // (nrfix5 2)
            // (txfix18 C077: longest returns a `&str` into the strings' data.)
            "L10 result can refer to data within string1 or data within string2; neither stays borrowed through result after this",
            // Each branch of the tail `if` returns its reference (#674).
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "a reference from x is returned to the caller; the data it points to is not copied"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "a reference from y is returned to the caller; the data it points to is not copied"
        ],
        must_not_contain: &[
            // (bkfix2 2, D78: was the hedged release)
            "If result holds a shared borrow affecting string1",
            "If result holds a shared borrow affecting string2",
            "result is the owner of the resource",
            "result's shared borrow of *result ends",
            "the resource result points to",
            "L9 string1's resource is no longer immutably borrowed",
            "L9 string2's resource is no longer immutably borrowed",
            // (nrfix5 2: two possible lenders are "neither".)
            "none of them stays borrowed through result",
        ],
        ..E
    },
    Snippet {
        id: "c10_08_generic_by_value",
        must_contain: &[
            "Move from s to show",
            "Copy from n to show",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.DROP/DROP.R1/DROP.R2): "t goes out of scope. Its resource is dropped."
            "s goes out of scope. No resource is dropped.",
        ],
        must_not_contain: &[
            // (bkfix2 10: the call as its arrow names it)
            "moved to show()",
        ],
        ..E
    },
    // ─── Chapter 13: closures and iterators ───────────────────────────
    Snippet {
        id: "c13_01_closure_param",
        must_contain: &[
            "Closure add_one is bound",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.R1): "L3 Calling add_one borrows add_one by shared reference as the receiver. The call may read through it. When the call returns, its receiver borrow ends"
            // D39/D57: migrated (template D17-returns+D17-init-receives); was "L3 y is initialized with the value add_one() returns"
            "L3 y receives the value returned by add_one",
            // D39/D57: migrated (template D17-returns); was "y receives the value add_one() returns"
            "y receives the value returned by add_one",
        ],
        must_not_contain: &["add_one's resource is copied", "Copy of the value add_one() returns to y", "add_one is passed to add_one by shared reference"],
        ..E
    },
    Snippet {
        id: "c13_02_fnonce_move_return",
        must_contain: &[
            // (vfix14c: f is FnOnce; a second call is E0382, "closure cannot
            // be invoked more than once".)
            "Body of f: this code runs when f is called, not when f is defined. f can be called at most once: calling it consumes f.",
            "Closure capture (move) from s to f",
            "s goes out of scope. No resource is dropped.",
            "t goes out of scope. Its resource is dropped.",
            // f() consumes f (FnOnce) and moves s out to t (#271).
            "f goes out of scope. No resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "t acquires ownership of the resource f() returns"
        ],
        must_not_contain: &[
            "f goes out of scope. Its 1 captured resource is dropped.",
            "t receives the value f() returns",
            "Move from f to t",
            // (vfix14c: f is FnOnce, its body runs at most once.)
            "this code runs each time f is called",
        ],
        ..E
    },
    Snippet {
        id: "c13_03_fnmut_counter",
        must_contain: &[
            "Closure capture (mutable borrow) from count to inc",
            // D39/D57: retired (Book pass list); covered by the contract census (OWN.C4/OWN.C5/OWN.R1): "L4 inc's value is mutably borrowed for the call inc(). inc can't be used while the borrow is live"
            // D39/D57: retired (Book pass list); covered by the contract census (OWN.C4/OWN.C5/OWN.R1): "L5 inc's value is mutably borrowed for the call inc(). inc can't be used while the borrow is live"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/HOLD.R1/HOLD.R2/LEND.R1/LEND.R3/OWN.C5): "inc is passed to the call inc() by mutable reference. The call may read or write it"
            "inc's mutable borrow of count ends. This borrow no longer restricts access to count. Ending the borrow doesn't move the value",
        ],
        must_not_contain: &["Return mutably borrowed resource from inc to count", "inc is passed to inc by mutable reference"],
        ..E
    },
    Snippet {
        id: "c13_04_thread_spawn_move",
        must_contain: &[
            "list acquires ownership of a resource",
            "Move from list into the closure passed to thread::spawn",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R1/DROP.R2/MOVE.R3): "list's resource is moved into a closure passed to thread::spawn; it's dropped when that closure is dropped"
            "list goes out of scope. No resource is dropped.",
            // (bkfix3: every drop is stated: list's is the spawned thread's)
            "list's resource is moved into the closure passed to thread::spawn. The closure owns it now: thread::spawn runs the closure on a new thread, where list's resource is dropped when the closure finishes",
        ],
        must_not_contain: &["list goes out of scope. Its resource is dropped.", "Move from list to thread::spawn"],
        ..E
    },
    Snippet {
        id: "c13_05_closure_to_fn",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "The closure passed to apply captures k by reference",
            // (txfix16 C037: `F` is generic, here a closure capturing `&k`:
            // a `Copy` value that needs no drop, so f doesn't "acquire
            // ownership" of a resource.)
            "f is bound to a value from the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.R1): "L2 Calling f borrows f by shared reference as the receiver. The call may read through it. When the call returns, its receiver borrow ends"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.DROP/DROP.R1/DROP.R2): "f goes out of scope. Rust drops the callable value if its concrete type needs drop."
            // D39/D57: migrated (template D17-returns); was "r receives the value apply() returns"
            "r receives the value returned by apply",
        ],
        must_not_contain: &["f is initialized with a copy of Anonymous resource", "f is the owner of the resource", "f goes out of scope. Its resource is dropped.", "f is passed to f by shared reference", "f acquires ownership from the caller"],
        ..E
    },
    Snippet {
        id: "c13_06_iter_map_collect",
        must_contain: &[
            // (bkfix 16)
            "L4 On this path, the temporary created by vec![2, 3, 4] is dropped here",
            "iter takes a shared reference (as self, implicitly borrowed). It may read through that reference",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "Move from collect to v2"
            "v1 goes out of scope. Its resource is dropped.",
        ],
        // (bkfix 16)
        must_not_contain: &[
            "At L4: on this path, the temporary created by vec![2, 3, 4] is dropped here",
        ],
        ..E
    },
    Snippet {
        id: "c13_07_into_iter_filter",
        must_contain: &[
            "Move from shoes to shoes_in_size",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/MOVE.R1/MOVE.R3): "Move from shoes to into_iter"
            "L7 shoes goes out of scope. No resource is dropped.",
            "Move from shoes_in_size to mine",
            "shoes goes out of scope. No resource is dropped.",
        ],
        must_not_contain: &["L7 shoes goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "c13_08_iter_mut",
        status: Correct,
        note: "Each x stops holding its reference at its last use. The iterator keeps v borrowed through exhaustion (#171, #789, #868).",
        must_contain: &[
            // (bkfix2 7)
            "L4 An element of v is modified through x (at *x).",
            "iter_mut takes a mutable reference (as self, implicitly borrowed). It may read or write through that reference",
            // D39/D57: retired (Book pass list); covered by the contract census (WRITE.R1): "the value x points to is modified through *x"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.R1/REL.R2): "When the iterator runs out of items, the `for` loop's borrow of v ends. This borrow no longer restricts access to v"
            // x's borrow of v, on the `for` line (#1347).
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/INIT.R1/REF.R1/REF.R2): "Mutable borrow from v to x"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.C2/REL.C3): "x has no further use of this reference on this path. The iterator still keeps the collection borrowed. x holds a mutable reference, which allows reading and writing its referent while in use."
            "L5 v's resource is no longer mutably borrowed",
            "v goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            // (bkfix2 7)
            "The value at *x is modified through x",
            "=!L4 x is a mutable reference to an element of v.",
            // (bkfix 3)
            "=!L4 v stays borrowed while the `for` loop's iterator is in use.",
            "*x acquires ownership of a resource",
            "x's mutable borrow of iter_mut ends",
            "L3 v's resource is no longer mutably borrowed",
        ],
        ..E
    },
    Snippet {
        id: "c13_09_iter_sum",
        must_contain: &[
            "iter takes a shared reference (as self, implicitly borrowed). It may read through that reference",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "total receives the value sum() returns"
        ],
        ..E
    },
    Snippet {
        id: "c13_10_iter_next",
        must_contain: &[
            // (bkfix 2, 9)
            "L5 v1_iter's shared borrow of v1 ends",
            "iter takes a shared reference (as self, implicitly borrowed). It may read through that reference",
            "v1_iter is passed to next by mutable reference (as self, implicitly borrowed). next may read or write it",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3): "L3 Immutable borrow from v1 to v1_iter: iter's signature gives the value it returns the same lifetime as the reference passed as its receiver; v1_iter isn't a reference, but its value holds one"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.H1/REL.R1): "L5 If v1_iter holds a shared borrow affecting v1, that borrow ends here. It no longer restricts access to v1"
        ],
        must_not_contain: &[
            "L3 v1's resource is no longer immutably borrowed",
            // (bkfix 2, 9)
            "If v1_iter holds a shared borrow affecting v1",
            "this does not establish which references it contains",
        ],
        ..E
    },
    Snippet {
        id: "c13_11_sort_by_key_fnmut",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "The closure passed to sort_by_key captures num_sort_operations by mutable reference",
            // (intR10: lfS's D72.4 wording on bkfix 15's one ƒ: the autoref
            // `&mut list` is made where the receiver is evaluated, L4, and
            // passed when the call runs, on the row MIR files its
            // terminator on, L7.)
            "L4 A mutable reference to list is made here for sort_by_key's argument (as self, implicitly borrowed). sort_by_key is called at L7 and may read or write through it",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/INIT.R1): "list is bound to a copyable value"
            "list goes out of scope",
        ],
        must_not_contain: &[
            "list goes out of scope. No resource is dropped.",
            // (bkfix 15)
            "L7 sort_by_key takes a mutable reference",
            // (intR10, D72.4: not passed on the receiver's row, before the
            // call runs.)
            "L4 sort_by_key takes a mutable reference",
        ],
        ..E
    },
    Snippet {
        id: "c13_12_closure_borrow_then_use",
        must_contain: &[
            "Closure capture (immutable borrow) from list to only_borrows",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.H1/REL.R1): "L5 Calling only_borrows borrows only_borrows by shared reference as the receiver. The call may read through it. list's resource is being shared by one or more variables. only_borrows holds a shared borrow. When the call returns, its receiver borrow ends"
            "only_borrows's shared borrow of list ends. This borrow no longer restricts access to list. Ending the borrow doesn't move the resource",
            "list goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["only_borrows is passed to only_borrows by shared reference"],
        ..E
    },
    // ─── Chapter 15: smart pointers ───────────────────────────────────
    Snippet {
        id: "c15_01_box_deref",
        must_contain: &["Copy from x to Box::new", "Move from Box::new to y", "y goes out of scope. Its resource is dropped."],
        // (bkfix 5)
        must_not_contain: &[
            "any Box allocation still owned by y",
        ],
        ..E
    },
    Snippet {
        id: "c15_02_cons_list",
        note: "was a crash at c2037dd (nested Cons constructor)",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1): "Move from Box::new to list"
            "Move from list to _l",
            "_l goes out of scope. Its resource is dropped (including the Box&lt;List&gt; it holds, if any).",
            "list goes out of scope. No resource is dropped.",
        ],
        // #768: `Cons` is a constructor, never an actor.
        must_not_contain: &["Move from Cons to list", "to Cons"],
        ..E
    },
    Snippet {
        id: "c15_03_ref_deref",
        must_contain: &[
            "Immutable borrow from x to y",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/REL.C3/REL.H1): "y's shared borrow of x ends. This borrow no longer restricts access to x. Ending the borrow doesn't move the value"
        ],
        must_not_contain: &["y is the owner of the resource", "Return immutably borrowed resource from y to x"],
        ..E
    },
    Snippet {
        id: "c15_04_mybox_deref_coercion",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "A shared reference to self.0 is returned to the caller",
            "self is an immutable borrow from the caller",
            "name is an immutable borrow from the caller",
            "m is passed to hello by shared reference. hello may read it",
            "m.0 goes out of scope. Its resource is dropped as part of m.",
        ],
        ..E
    },
    Snippet {
        id: "c15_05_rc_strong_count",
        must_contain: &[
            "a is passed to Rc::clone by shared reference. Rc::clone may read it",
            "Move from Rc::new to a",
            "a goes out of scope. Its resource is dropped (for an Rc, that lowers the reference count; the shared value is dropped only if that was its last Rc).",
            "b goes out of scope. Its resource is dropped (for an Rc, that lowers the reference count; the shared value is dropped only if that was its last Rc).",
            "Rc::clone makes another Rc to the same value (nothing is copied), now owned by b",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "b is another Rc to the same value (Rc::clone increases the reference count; nothing is copied)"
        ],
        must_not_contain: &["b goes out of scope. Its resource is dropped.", "Move from Rc::clone to b"],
        ..E
    },
    Snippet {
        id: "c15_06_rc_method_clone",
        must_contain: &[
            "a is passed to clone by shared reference (as self, implicitly borrowed). clone may read it",
            "Move from Rc::new to a",
            "b goes out of scope. Its resource is dropped (for an Rc, that lowers the reference count; the shared value is dropped only if that was its last Rc).",
            "clone makes another Rc to the same value (nothing is copied), now owned by b",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "b is another Rc to the same value (Rc::clone increases the reference count; nothing is copied)"
        ],
        must_not_contain: &["b goes out of scope. Its resource is dropped.", "Move from clone to b"],
        ..E
    },
    Snippet {
        id: "c15_07_refcell_borrow_mut",
        // txp1: every tooltip reviewed, none false; `.push(2)` through the guard isn't narrated (calls don't narrate effects, 12-10) and run-time borrows are out of scope, as the figure says.
        must_contain: &[
            "borrow_mut borrows c immutably (a shared borrow); exclusive access to its contents is checked at runtime (a second borrow_mut while this one is live would panic)",
            // (bkfix3: `borrow` returns a read-only Ref; it can't change c's contents)
            "borrow borrows c immutably (a shared borrow) and returns a Ref that can only read its contents; a borrow_mut of c while that Ref is live would panic (checked at runtime)",
            "borrow_mut borrows c immutably (a shared borrow); exclusive access to its contents is checked at runtime (a second borrow_mut while this one is live would panic)",
            "c goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            // D39/D57: narrowed (Book pass list); "c is passed to borrow_mut by shared reference" is true: RefCell::borrow_mut and RefCell::borrow take &self (witness: probes/fh/sigs.rs); the read-only "may read it" stays forbidden
            "borrow_mut may read it",
            // D39/D57: narrowed (Book pass list); "c is passed to borrow by shared reference" is true: RefCell::borrow_mut and RefCell::borrow take &self (witness: probes/fh/sigs.rs); the read-only "may read it" stays forbidden
            "borrow may read it",
            // (bkfix3: false for `borrow`, whose Ref only reads)
            "borrow borrows c immutably (a shared borrow); c has interior mutability, so its contents can change even through a shared borrow",
        ],
        ..E
    },
    Snippet {
        id: "c15_08_rc_refcell",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "This assignment changes the value reached through value using the RefMut guard's mutable reference; value itself is not reassigned",
            "Move from Rc::new to value",
            // (bkfix3: Rc::clone only reads value; it never touches the RefCell's contents)
            "value is passed to Rc::clone by shared reference. Rc::clone may read it",
            "borrow_mut borrows value immutably (a shared borrow); exclusive access to its contents is checked at runtime (a second borrow_mut while this one is live would panic)",
            "Rc::clone makes another Rc to the same value (nothing is copied), now owned by a",
            "println! borrows a for formatting through an implicit shared reference, so a isn't moved",
            "a goes out of scope. Its resource is dropped (for an Rc, that lowers the reference count; the shared value is dropped only if that was its last Rc).",
            "value goes out of scope. Its resource is dropped (for an Rc, that lowers the reference count; the shared value is dropped only if that was its last Rc).",
        ],
        must_not_contain: &[
            // (bkfix3: misleading; Rc::clone doesn't change the RefCell's contents)
            "Rc::clone borrows value immutably (a shared borrow); value has interior mutability",
            // D39/D57: narrowed (Book pass list); "value is passed to borrow_mut by shared reference" is true: RefCell::borrow_mut takes &self (witness: probes/fh/sigs.rs)
            "borrow_mut may read it",
            // (bkfix3: narrowed; "value is passed to Rc::clone by shared reference" is true, `Rc::clone(&value)`:
            // the forbidden claim was the one about value's contents, above)
            "Move from Rc::clone to a",
            "a goes out of scope. Its resource is dropped.",
            "value goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "c15_09_drop_early",
        must_contain: &[
            "self is a mutable borrow from the caller",
            "self holds a mutable reference; it can read and write the borrowed resource",
            "Move from c to drop",
            "c goes out of scope. No resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (MOVE.R3): "c.data goes out of scope. No resource is dropped."
        ],
        must_not_contain: &["c.data goes out of scope. Its resource is dropped.", "self is the owner of the resource"],
        ..E
    },
    Snippet {
        id: "c15_10_box_string_move",
        must_contain: &[
            "Move from b to c",
            "b goes out of scope. No resource is dropped.",
            "c goes out of scope. Its resource is dropped (including the String it holds).",
        ],
        // (bkfix 5)
        must_not_contain: &[
            "any Box allocation still owned by c",
        ],
        ..E
    },
    // ─── Misc: shadowing, loops, patterns, items ──────────────────────
    Snippet {
        id: "m_01_shadow_type_change",
        note: "the second `spaces` is its own column, `spaces₂` (#173)",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/INIT.R1/LEND.R1/LEND.R3/REF.R1/REF.R2): "spaces is bound to an immutable reference"
            "A shared reference through spaces is passed to len (as self). len may read through it",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER): "L3 spaces's borrow of the string literal ends (string literals live for the whole program)"
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "L3 spaces₂ is initialized with the value len() returns"
            "L5 spaces₂ goes out of scope",
            // (bkfix3: the literal's three spaces, as `&nbsp;` so the page keeps them)
            "spaces is a shared reference to &quot;   &quot;",
        ],
        must_not_contain: &[
            // (bkfix3: FALSE; the page collapsed the three spaces to one)
            "a shared reference to &quot; &quot;",
            "spaces is the owner of the resource",
            "spaces acquires ownership of a resource",
            "spaces's shared borrow of *spaces ends",
            "L4 spaces's borrow of the string literal ends (string literals live for the whole program)",
            "L4 spaces's immutable borrow ends",
            "L3 spaces is assigned the result of len",
        ],
        ..E
    },
    Snippet {
        id: "m_02_shadow_inner_block",
        note: "the inner x is its own column, `x₂`, dropped at L6 (#173)",
        must_contain: &[
            "L2 Move from String::from to x",
            "L4 Move from String::from to x₂",
            "L6 x₂ goes out of scope. Its resource is dropped.",
            "L8 x goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["=L4 Move from String::from to x"],
        ..E
    },
    Snippet {
        id: "m_03_nested_block_borrow",
        must_contain: &[
            "Immutable borrow from a to r",
            "r's shared borrow of a ends. This borrow no longer restricts access to a. Ending the borrow doesn't move the resource",
            "L7 b goes out of scope. Its resource is dropped.",
            "L9 a goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "m_04_loop_break_string",
        must_contain: &[
            "counter is bound to a copyable value",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "s acquires ownership of a resource"
            "s goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &[
            // (bkfix2 8: no arm assigns these columns)
            "A branch exits without reaching this join; it contributes no value here",
            "=s goes out of scope. No resource is dropped."],
        ..E
    },
    Snippet {
        id: "m_05_while_let_pop",
        must_contain: &[
            "stack is passed to pop by mutable reference (as self, implicitly borrowed). pop may read or write it",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.TRANSFER): "Copy of the value inside the Option pop() returns to top"
            "stack goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "m_06_tuple_index",
        must_contain: &[
            // (bkfix 17)
            "L2 Copy from 6.4 to field 1 of tup",
            "Copy from tup.0 to x",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2): "z is initialized with a copy of tup.2"
            "Copy from tup.0 to five_hundred",
            "println! borrows five_hundred for formatting through an implicit shared reference",
        ],
        ..E
    },
    Snippet {
        id: "m_07_tuple_var_destructure_move",
        must_contain: &[
            "Move from pair.0 to a",
            "Move from pair.1 to b",
            "pair goes out of scope. pair.0 and pair.1 were moved out earlier, so no resource is dropped.",
            "a goes out of scope. Its resource is dropped.",
        ],
        ..E
    },
    Snippet {
        id: "m_08_early_return_string",
        must_contain: &[
            // (bkfix 16)
            "L5 String::from: The value returned by String::from is returned to the caller",
            "L3 s's resource is moved to the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.DROP/DROP.R2/INIT.R1): "L4 s still owns its resource here: the branch that moved s returned before reaching this point"
            "L6 s goes out of scope. Its resource is dropped.",
            "Move from s to pick",
            "Move from pick to r",
            "s goes out of scope. No resource is dropped.",
        ],
        must_not_contain: &[
            // (bkfix2 8: no arm assigns these columns)
            "A branch exits without reaching this join; it contributes no value here",
            "L3 s goes out of scope. Its resource is dropped.",
            // (bkfix 16)
            "At L5: the value returned by String::from is returned to the caller",
        ],
        ..E
    },
    Snippet {
        id: "m_09_struct_destructure",
        must_contain: &["Copy from p.x to x", "Copy from p.y to y"],
        // Destructuring copies each i32 field out of p; it isn't a copy of p as a whole (#326).
        must_not_contain: &["Copy from p to x", "Copy from p to y"],
        ..E
    },
    Snippet {
        id: "m_10_for_range_break",
        must_contain: &["L9 s goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "m_11_unreachable_arm",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "L4 Move from String::from to s"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "L5 Move from String::from to s"
            "s goes out of scope. Its resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2/JOIN.R1): "L7 s acquired ownership of a resource in every branch that reaches this point (the _ arm panicked)"
        ],
        must_not_contain: &[
            // (bkfix2 8: no arm assigns these columns)
            // (n: no arm assigns it; s keeps the clause, every arm that reaches the join assigns it.)
            "n holds a copyable value. A branch exits without reaching this join",
            "L6 s acquires ownership of a resource"],
        ..E
    },
    Snippet {
        id: "m_12_method_chain_trim_len",
        must_contain: &[
            "trim takes a shared reference (as self, implicitly borrowed). It may read through that reference",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.RESULT/CENSUS.STORE/INIT.R1/INIT.R2): "n receives the value len() returns"
        ],
        ..E
    },
    Snippet {
        id: "m_13_return_ref_from_vec",
        must_contain: &[
            // (bkfix 7)
            "L2 A reference into *v (from the indexing v[0]), reborrowed through v, is returned to the caller; the data it points to is not copied",
            "v is an immutable borrow from the caller",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.TRANSFER): "a reference to v[0], reborrowed through v, is returned to the caller; the data it points to is not copied"
            "v is passed to first by shared reference. first may read it",
            "L7 f holds an immutable reference",
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.STORE/CENSUS.TRANSFER/INIT.R1/INIT.R2/LEND.R1/LEND.R2/LEND.R3/REF.R1/REF.R2): "L7 Immutable borrow from v to f: first's signature gives the reference it returns the same lifetime as its argument"
            // lfG1 (K10): migrated from the hedge "If f holds …": f's value can carry no loan but this
            // one (the facts' holders), so the end is stated (Book change, listed for the Book pass)
            "L8 f's shared borrow of v ends. This borrow no longer restricts access to v",
            // was "L8 If f holds a shared borrow affecting v, that borrow ends here. It no longer restricts access to v"
            "v goes out of scope. Its resource is dropped (including every String it holds).",
        ],
        must_not_contain: &[
            // (bkfix 7)
            "(from [])",
            "v's resource is moved to the caller",
            "f is the owner of the resource",
            "f's shared borrow of *f ends",
            "L7 v's resource is no longer immutably borrowed",
            // `&v[0]` is a reference to one element, reborrowed through
            // v, not v's reference (#1071).
            "a reference from v is returned to the caller",
            "v's immutable borrow ends",
        ],
        ..E
    },
    Snippet {
        id: "m_14_while_counter",
        must_contain: &["number is bound to a copyable value"],
        ..E
    },
    Snippet {
        id: "m_15_struct_vec_field_method",
        must_contain: &[
            "self is a mutable borrow from the caller",
            "self holds a mutable reference; it can read and write the borrowed resource",
            "s is passed to push by mutable reference (as self, implicitly borrowed). push may read or write it",
            "s.items is passed to len by shared reference (as self, implicitly borrowed). len may read it",
            // (bkfix3: one drop, s's, not a second one)
            "s.items goes out of scope. Its resource is dropped as part of s.",
        ],
        must_not_contain: &["self is the owner of the resource", "s.items goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "m_16_match_range",
        must_contain: &["n is bound to a copyable value"],
        ..E
    },
    Snippet {
        id: "m_17_borrow_mut_then_read",
        must_contain: &[
            "Mutable borrow from x to r",
            "r holds a mutable reference; it can read and write the borrowed value",
            // D39/D57: retired (Book pass list); covered by the contract census (WRITE.R1/WRITE.R2): "the value r points to is modified through *r"
            "r's mutable borrow of x ends. This borrow no longer restricts access to x. Ending the borrow doesn't move the value",
            "Copy from x to y",
        ],
        must_not_contain: &[
            // (bkfix2 7: the write note says what r refers to)
            "=!L4 r is a mutable reference to x.",
            "r is the owner of the resource", "*r acquires ownership of a resource", "Return mutably borrowed resource from r to x"],
        ..E
    },
    Snippet {
        id: "m_18_const",
        note: "renders since #155 (was a crash in the probe); the copy names the constant since #690",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1): "x is initialized with a copy of the constant MAX_POINTS"
        ],
        must_not_contain: &["MAX_POINTS goes out of scope", "=MAX_POINTS, immutable"],
        ..E
    },
    // ─── Extras: crash minimizations and controls ─────────────────────
    Snippet {
        id: "x01_field_compound_assign_main",
        must_contain: &[
            "L6 c.n is bound to a copyable value",
            "L7 c.n is assigned a new value",
            "c goes out of scope",
        ],
        must_not_contain: &[
            "c goes out of scope. Its resource is dropped.",
            "c.n acquires ownership of a resource",
        ],
        ..E
    },
    Snippet {
        id: "x02_mut_self_field_assign_plain",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "self.n is assigned a new value through self in the caller's value",
            "self is a mutable borrow from the caller",
            "L13 c.n is mutably borrowed along with c by reset, which may change c.n; the borrow ends here",
            "c is passed to reset by mutable reference (as self, implicitly borrowed). reset may read or write it",
            "println! borrows c.n for formatting through an implicit shared reference",
        ],
        ..E
    },
    Snippet {
        id: "x03_free_fn_mut_ref_field_compound",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "c.n is modified through c (at c.n) in the caller's value",
            "c is a mutable borrow from the caller",
            "L11 c.n is mutably borrowed along with c by inc, which may change c.n; the borrow ends here",
            "c is passed to inc by mutable reference. inc may read or write it",
            "c goes out of scope",
        ],
        must_not_contain: &["c goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "x04_tuple_field_simple",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "Copy from t.0 to a","println! borrows a for formatting through an implicit shared reference"],
        ..E
    },
    Snippet {
        id: "x05_refcell_deref_assign",
        // txp1: every tooltip reviewed against the source (base output), none false; the missing event is drawn.
        must_contain: &[
            "This assignment changes the value reached through c using the RefMut guard's mutable reference; c itself is not reassigned",
            "borrow_mut borrows c immutably (a shared borrow); exclusive access to its contents is checked at runtime (a second borrow_mut while this one is live would panic)",
            "Move from RefCell::new to c",
            "println! borrows c for formatting through an implicit shared reference, so c isn't moved",
            "c goes out of scope",
        ],
        must_not_contain: &[
            "c goes out of scope. Its resource is dropped.",
            // D39/D57: narrowed (Book pass list); "c is passed to borrow_mut by shared reference" is true: RefCell::borrow_mut takes &self (witness: probes/fh/sigs.rs)
            "borrow_mut may read it",
        ],
        ..E
    },
    Snippet {
        id: "x06_const_in_expr",
        note: "renders since #155 (was a crash in the probe)",
        must_contain: &["x is bound to a copyable value"],
        ..E
    },
    Snippet {
        id: "x07_cons_qualified",
        note: "single (non-nested) constructor",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1): "Move from Box::new to list"
            "Move from list to _l",
            "_l goes out of scope. Its resource is dropped (including the Box&lt;List&gt; it holds, if any).",
        ],
        must_not_contain: &["Move from List::Cons to list", "to List::Cons"],
        ..E
    },
    Snippet {
        id: "x08_mut_ref_deref_compound_main",
        must_contain: &[
            "Mutable borrow from n to r",
            "r holds a mutable reference; it can read and write the borrowed value",
            // D39/D57: retired (Book pass list); covered by the contract census (WRITE.R1/WRITE.R2): "the value r points to is modified through *r"
            "r's mutable borrow of n ends. This borrow no longer restricts access to n. Ending the borrow doesn't move the value",
        ],
        must_not_contain: &["*r acquires ownership of a resource", "r is the owner of the resource", "Return mutably borrowed resource from r to n"],
        ..E
    },
    Snippet {
        id: "x09_static_item",
        note: "was a crash at c2037dd. The static has a column since #690",
        must_contain: &[
            // D39/D57: migrated (statics have no column (D40.3): the sentence is on the header); was "L3 GREETING is a static: it lives for the whole program and is never dropped"
            "GREETING is a static: it lives for the whole program and is never dropped",
            "L4 Copy from GREETING to g",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.STORE/CENSUS.TRANSFER/INIT.R1): "L4 g is initialized with a copy of GREETING"
            // D39/D57: retired (Book pass list); the same sentence as L3 above, which has no column row of its own (D40.3): "L6 GREETING is a static: it lives for the whole program and is never dropped"
            // (clfix1: g is a `&str`, Copy: "so g isn't moved" said nothing true
            // a shared reference could do otherwise. Book wording change.)
            "println! borrows g for formatting through an implicit shared reference",
            // D39/D57: retired (Book pass list); covered by the contract census (CENSUS.TRANSFER/REL.C3/REL.R1/REL.R2): "L5 g's borrow of what the static GREETING points to ends (it lives for the whole program)"
        ],
        must_not_contain: &[
            "g's shared borrow of *g ends",
            "g's immutable borrow ends (what it borrows from isn't shown)",
            "GREETING goes out of scope",
        ],
        ..E
    },
    Snippet {
        id: "x10_existing_question_mark",
        note: "copy of tests/question_mark.rs; renders since #155. The tail `Ok(n)` copies n to the caller (#768: no arrow into `Ok`)",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3): "Copy of the value inside the Ok that parse() returns to n"
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER): "n's value is copied to the caller"
        ],
        must_not_contain: &[
            "Copy from n to Ok",
            // (bkfix 4, 14)
            "L2:C18",
            "The value previously taken from n",
        ],
        ..E
    },
    Snippet {
        id: "x11_existing_shadowing_basic",
        note: "copy of tests/shadowing_basic.rs: the second `s` is its own column, `s₂`, and both drop at L9 (#173)",
        must_contain: &[
            "L6 Move from String::from to s",
            "L7 Move from String::from to s₂",
            "L9 s goes out of scope. Its resource is dropped.",
            "L9 s₂ goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["=L7 Move from String::from to s"],
        ..E
    },
    Snippet {
        id: "x12_cons_qualified_nested",
        note: "was a crash at c2037dd (nested List::Cons)",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.RESULT/CENSUS.STORE/INIT.R1): "Move from Box::new to list"
            "Move from list to _l",
            "_l goes out of scope. Its resource is dropped (including the Box&lt;List&gt; it holds, if any).",
            "list goes out of scope. No resource is dropped.",
        ],
        must_not_contain: &["Move from List::Cons to list", "to List::Cons"],
        ..E
    },
    Snippet {
        id: "x13_nested_same_fn_call",
        must_contain: &[
            // D39/D57: migrated (template D17-returns); was "x receives the value add() returns"
            "x receives the value returned by add",
        ],
        ..E
    },
    Snippet {
        id: "x14_nested_string_fn",
        must_contain: &[
            "s acquires ownership from the caller",
            "Move from s to +",
            // The result goes to the caller (#1351).
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R2/ARROW.R3): "Move from + to the caller"
            "L3 s goes out of scope. No resource is dropped.",
            "Move from shout to s",
            "L8 s goes out of scope. Its resource is dropped.",
        ],
        must_not_contain: &["L3 s goes out of scope. Its resource is dropped."],
        ..E
    },
    Snippet {
        id: "x15_question_in_main_style",
        // txp1: the tail's value is now stated as returned to the caller (MIR: `_0 = Result::Ok(move _k)`, `_k` the checked operator's result); every tooltip reviewed.
        must_contain: &[
            "The value computed from x + y is returned to the Ok payload of the return value for the caller",
            // (bkfix2 3)
            "L4 On the early-return `?` at L4 path: b stops using its reference derived from the caller's borrow: it doesn't use this borrow again on this path; the caller's borrow continues at least until the call returns",
            "a is an immutable borrow from the caller", "A shared reference through a is passed to parse (as self). parse may read through it", "A shared reference through b is passed to parse (as self). parse may read through it"],
        // (bkfix 14)
        must_not_contain: &[
            // (bkfix2 3, 4)
            "=!L4 On the early-return `?` at L4 path: b stops using its reference derived from the caller's borrow; the caller's borrow continues at least until the call returns.",
            "early-return path through the `?` expression",
            "L4:C18",
            "L5:C18",
        ],
        ..E
    },
    Snippet {
        id: "x16_match_arm_block_body",
        note: "control for c6_04: a block-bodied arm draws s's drop on canvas",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/PART.R1/PART.R2/PART.R3): "Partial move from opt to s"
            "L6 s goes out of scope. Its resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R2/INIT.R1/JOIN.R1/JOIN.R2): "opt may be partially moved above, so it can't be used as a whole after the branches. If execution reaches the end of opt's scope while it still holds its resource (including the String it holds, if any), it is dropped there."
            // intR5 D39: migrated; lfE's tooltip_merge (intR4) drops a sentence the drop note already states (the payload-moved and nothing-dropped sentences cover it); every remaining sentence is the old judged text
            "opt goes out of scope. No resource is dropped. None carries no payload. For Some, the String payload was moved out.",
        ],
        must_not_contain: &["payload was moved out. Rust tracks the move with a runtime drop flag.", JOIN_OPT, "opt was moved in at least one branch above,"],
        ..E
    },
    Snippet {
        id: "x17_match_arm_fn_call_body",
        note: "control: fn-call arm body",
        must_contain: &[
            // D39/D57: retired (Book pass list); covered by the contract census (ARROW.R1/ARROW.R2/ARROW.R3/CENSUS.TRANSFER/MOVE.R1/MOVE.R3/PART.R1/PART.R2/PART.R3): "Partial move from opt to s"
            "Move from s to show",
            "s goes out of scope. No resource is dropped.",
            // D39/D57: retired (Book pass list); covered by the contract census (DROP.R2/INIT.R1/JOIN.R1/JOIN.R2): "opt may be partially moved above, so it can't be used as a whole after the branches. If execution reaches the end of opt's scope while it still holds its resource (including the String it holds, if any), it is dropped there."
            // intR5 D39: migrated; lfE's tooltip_merge (intR4) drops a sentence the drop note already states (the payload-moved and nothing-dropped sentences cover it); every remaining sentence is the old judged text
            "opt goes out of scope. No resource is dropped. None carries no payload. For Some, the String payload was moved out.",
        ],
        must_not_contain: &[
            // (bkfix2 10: the call as its arrow names it)
            "moved to show()",
            "payload was moved out. Rust tracks the move with a runtime drop flag.", JOIN_OPT, "opt was moved in at least one branch above,"],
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
    /// The plugin panicked; the `panicked at ...` line.
    Crashed(String),
    /// Anything else (compile error, bad output): always a failure.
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
        Err(e) => {
            let msg = e.to_string();
            match msg.lines().find(|l| l.contains("panicked at")) {
                Some(line) => Outcome::Crashed(line.trim().to_string()),
                None => Outcome::Error(msg.chars().take(600).collect()),
            }
        }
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

fn clean_tooltip(raw: &str) -> String {
    let unescaped = raw
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let mut text = String::with_capacity(unescaped.len());
    let mut in_tag = false;
    for ch in unescaped.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(ch),
            _ => {}
        }
    }
    // (As the browser shows it: runs of whitespace collapse, but a
    // `&nbsp;`, which the plugin writes for a string literal's spaces,
    // doesn't; bkfix3.)
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ").replace("&nbsp;", " ")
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
            let text = clean_tooltip(part);
            let text = text.strip_prefix("• ").map(str::to_owned).unwrap_or(text);
            out.push((line.clone(), text));
        }
    }
    out
}

/// Does a table string match a rendered tooltip? `"L13 text"` must match
/// on line 13; plain text matches on any line.
/// Like `present`, but `want` need only occur inside a tooltip (used for
/// `must_not_contain`, so a forbidden fragment can't hide in a longer one; #511).
fn present_substr(want: &str, actual: &[(String, String)]) -> bool {
    // A leading `=!` means the whole tooltip line and nothing more: `present`
    // (and so `=`) also matches a sentence that starts a longer D20 note,
    // so `=` can't forbid a bare sentence that a true note begins with.
    if let Some(whole) = want.strip_prefix("=!") {
        return present_exact(whole, actual);
    }
    // A leading `=` means whole-tooltip equality (as `present`), for text that
    // is also a prefix/suffix of a correct tooltip.
    if let Some(whole) = want.strip_prefix('=') {
        return present(whole, actual);
    }
    let mut label = None;
    let mut text = want;
    if let Some(rest) = want.strip_prefix('L') {
        let n = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        if n > 0 {
            let (digits, tail) = rest.split_at(n);
            if let Some(t) = tail.strip_prefix("+ ") {
                label = Some(format!("{}+", digits));
                text = t;
            } else if let Some(t) = tail.strip_prefix(' ') {
                label = Some(digits.to_string());
                text = t;
            }
        }
    }
    actual
        .iter()
        .any(|(l, t)| label.as_ref().map_or(true, |x| x == l) && t.contains(text))
}

fn present(want: &str, actual: &[(String, String)]) -> bool {
    present_exact(want, actual) || present_exact(want, &d20_notes(actual))
}

/// D39/D57 (D20): each note of a tooltip line is a sentence, so a wanted
/// note matches a line's whole sentence (first letter's case and the final
/// period aside), optionally followed by what only specifies it further
/// (": " and a reason, " to "/" into " a destination, " (including …)"), as
/// `note_in_line` does for corpus.rs's table. Returns the lines' notes, each
/// with its line label; a note keeps its specifier only as the line has it.
fn d20_notes(actual: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (label, line) in actual {
        let line = line.trim_end_matches('.');
        let mut starts = vec![0];
        starts.extend(line.match_indices(". ").map(|(i, _)| i + 2));
        for &s in &starts {
            let seg = &line[s..];
            let mut c = seg.chars();
            let lower = c.next().map(|f| f.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default();
            let mut c = seg.chars();
            let upper = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            for form in [lower, upper] {
                // the whole rest of the line, and each prefix that ends a sentence or a specifier
                let mut cuts = vec![form.len()];
                cuts.extend(form.match_indices(". ").map(|(i, _)| i));
                for sep in [": ", " to ", " into ", " (including"] {
                    cuts.extend(form.match_indices(sep).map(|(i, _)| i));
                }
                for cut in cuts {
                    out.push((label.clone(), form[..cut].to_string()));
                    out.push((label.clone(), format!("{}.", &form[..cut])));
                }
            }
        }
    }
    out
}

fn present_exact(want: &str, actual: &[(String, String)]) -> bool {
    if let Some(rest) = want.strip_prefix('L') {
        let label_len = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
        if label_len > 0 {
            let (digits, tail) = rest.split_at(label_len);
            let (label, text) = match tail.strip_prefix("+ ") {
                Some(text) => (format!("{}+", digits), text),
                None => match tail.strip_prefix(' ') {
                    Some(text) => (digits.to_string(), text),
                    None => return actual.iter().any(|(_, t)| t == want),
                },
            };
            return actual.iter().any(|(l, t)| *l == label && t == text);
        }
    }
    actual.iter().any(|(_, t)| t == want)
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
        Outcome::Crashed(p) => text.push_str(&format!("CRASH {}\n", p)),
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

    // (A dot whose lines share one path is grouped under it, "If the
    // function returns through the `return` at L3:"; read each line with
    // that prefix, as the corpus harness does, `expand_lead_in`.)
    let tooltip = |n: roxmltree::Node| clean_tooltip(&common::contract::expand_lead_in(n.attribute("data-tooltip-text").unwrap_or_default()));
    match id {
        "c6_08_let_else" => {
            // The None edge returns without moving a payload. On the
            // continuing edge, the pattern move precedes the partial state.
            let doc = roxmltree::Document::parse(timeline).unwrap();
            let geo = parse(&doc);
            let (moved, _) = timeline_dot(&doc, "s", "4", "move");
            let partial = "Part of s was moved out, so s can't be used as a whole";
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
            assert!(tooltip(give_back_dot).contains("The Write payload of *self is immutably borrowed by s"), "{id}");
            assert!(!tooltip(give_back_dot).contains("A projected place"), "{id}");
            let (payload_borrow, _) = timeline_dot(&doc, "s", "10", "static_borrow");
            let (payload_end, _) = timeline_dot(&doc, "s", "10", "static_die");
            assert!(near(payload_borrow, payload_end) && payload_borrow.0 != write_lend.0, "{id}: s's borrow and its end are one dot beside self's");
            let lane = |to: (f64, f64)| geo.main_segments("self", "partial_privilege").any(|(_, end)| near(end, to));
            assert!(lane(quit_end) && lane(write_lend), "{id}: one self lane reaches Quit's end and Write's lend");
            assert!(geo.arrow_connects("self", "s", "10", (write_lend, payload_borrow), |tip| {
                clean_tooltip(tip) == "Immutable borrow from the Write payload of *self to s"
            }), "{id}: the borrow arrow connects self's dot to the s borrow dot");
            assert!(geo.arrow_connects("s", "self", "10", (payload_end, give_back), |tip| {
                clean_tooltip(tip).contains("s's shared borrow of the data behind self ends")
            }), "{id}: the payload borrow returns from s to self");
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
                returned.contains("If the function returns through the `return` at L3, s's resource is moved to the caller")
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
            assert!(doc.descendants().any(|n| common::svg::matches_id(n, "s@L4-6:line:full_privilege")
                && n.attribute("data-tooltip-text").is_some_and(|t| t.contains("returned before this join"))),
                "{id}: after the if, s is still owned: the branch that moved it returned");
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

/// Checks one snippet's outcome against its table entry, pushing to
/// `failures` (a regression, or a stale table entry: chk1).
fn check(s: &Snippet, outcome: &Outcome, failures: &mut Vec<String>) {
    let (code, timeline) = match (outcome, s.status) {
        (Outcome::Error(e), _) => {
            failures.push(format!("{}: did not compile or run: {}", s.id, e));
            return;
        }
        (Outcome::Crashed(_), Crash) => return,
        (Outcome::Crashed(p), _) => {
            failures.push(format!("{}: newly crashes: {}", s.id, p));
            return;
        }
        (Outcome::Rendered { .. }, Crash) => {
            failures.push(format!(
                "{}: known crash now renders. Promote it: set its status (Correct / Wrong / Missing) \
                 after reviewing the tooltips (RV_BOOK_DUMP), and add must_contain / known_wrong.",
                s.id
            ));
            return;
        }
        (Outcome::Rendered { code, timeline }, _) => (code, timeline),
    };

    if !code.trim_start().starts_with("<svg") || !timeline.trim_start().starts_with("<svg") {
        failures.push(format!("{}: a panel is not SVG", s.id));
        return;
    }
    for (panel, svg) in [("code", code), ("timeline", timeline)] {
        if let Some(e) = common::svg::xml_error(svg) {
            failures.push(format!("{}: {} panel is not well-formed XML (#1049): {}", s.id, panel, e));
            return;
        }
    }
    // Every hover target has a unique, structured `data-rv-id`
    // (docs/element-ids.md in rustviz-plugin).
    for (panel, svg) in [("code", code), ("timeline", timeline)] {
        let problems = common::svg::rv_problems(svg);
        if !problems.is_empty() {
            failures.push(format!("{}: {} panel's data-rv-* attributes: {:?}", s.id, panel, problems));
            return;
        }
    }
    if !timeline.contains("tooltip-trigger") {
        failures.push(format!("{}: timeline has no tooltip-trigger elements", s.id));
        return;
    }
    // Every tooltip says something (#919: a join dot's was empty).
    let empty = timeline.split("data-tooltip-text=\"").skip(1)
        .filter(|c| c.split('"').next().is_some_and(|t| t.trim().is_empty()))
        .count();
    if empty > 0 {
        failures.push(format!("{}: {} empty tooltip(s) in the timeline", s.id, empty));
    }

    let mut off = off_canvas_ys(code);
    off.extend(off_canvas_ys(timeline));
    match (off.is_empty(), s.off_canvas) {
        (false, false) => failures.push(format!(
            "{}: {} element(s) drawn outside the SVG: {:?}",
            s.id,
            off.len(),
            &off[..off.len().min(5)]
        )),
        (true, true) => failures.push(format!(
            "{}: every element is on canvas now (stale `off_canvas`). Clear it in tests/book.rs.",
            s.id
        )),
        _ => {}
    }

    let actual = tooltips(code, timeline);
    if matches!(s.id, "c10_06_longest" | "c10_07_longest_inner_scope") {
        let doc = roxmltree::Document::parse(timeline).expect("validated SVG");
        for name in ["x", "y"] {
            let readable = format!("{name} holds an immutable reference; it can read the borrowed value");
            let initialized_lines: Vec<_> = doc.descendants().filter(|node|
                node.attribute("data-rv-kind") == Some("line")
                    && node.attribute("data-rv-label").or_else(|| node.attribute("data-rv-var")) == Some(name)
                    && node.attribute("data-rv-line") == Some("1")).collect();
            if initialized_lines.is_empty() || initialized_lines.iter().any(|node|
                // (D39: single goes on with the lender after the clause, D20 notes.)
                node.attribute("data-tooltip-text").is_none_or(|tip| !clean_tooltip(tip).starts_with(&readable))) {
                failures.push(format!("{}: the first {name} segment is missing its read-access clause", s.id));
            }
        }
    }
    let missing: Vec<_> = s.must_contain.iter().filter(|w| !present(w, &actual)).collect();
    if !missing.is_empty() {
        failures.push(format!("{}: missing correct tooltip(s) {:?}", s.id, missing));
    }
    let back: Vec<_> = s.must_not_contain.iter().filter(|w| present_substr(w, &actual)).collect();
    if !back.is_empty() {
        failures.push(format!("{}: false tooltip(s) are back {:?}", s.id, back));
    }
    let gone: Vec<_> = s.known_wrong.iter().filter(|w| !present(w, &actual)).collect();
    if !gone.is_empty() {
        failures.push(format!(
            "{}: known-wrong tooltip(s) no longer shown {:?}. If a fix removed them, move them to \
             must_not_contain and add the corrected text to must_contain.",
            s.id, gone
        ));
    }
    check_book_paths(s.id, timeline);
    failures.extend(owner_style_after_payload_moved(s.id, timeline));
}

/// bkcrop1: a stroke that says an enum's payload was moved out ("Part of x
/// was moved out, so x can't be used as a whole", `state_unnamed_part`),
/// on a column whose scope end then drops nothing (nothing with a
/// destructor is left in it), is drawn as a value that holds no resource:
/// not in the owner's style (`full_privilege` / `partial_privilege`), which
/// says it still holds its resource. Base drew c6_04, c6_07, c6_08, c9_01,
/// x16 and x17's arms and lines that way.
fn owner_style_after_payload_moved(id: &str, timeline: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(timeline).expect("validated SVG");
    let attr = |n: roxmltree::Node, a: &str| n.attribute(a).unwrap_or_default().to_owned();
    let line_of = |n: roxmltree::Node| attr(n, "data-rv-line").parse::<u32>().unwrap_or(0);
    let mut out = Vec::new();
    for n in doc.descendants().filter(|n| matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
        && matches!(n.attribute("data-rv-state"), Some("full_privilege" | "partial_privilege"))) {
        let var = attr(n, "data-rv-var");
        let tip = clean_tooltip(n.attribute("data-tooltip-text").unwrap_or_default());
        if !tip.contains(&format!("Part of {var} was moved out, so {var} can't be used as a whole")) { continue; }
        let id_root = attr(n, "data-rv-id").split("@L").next().unwrap_or_default().to_owned();
        let empty_end = doc.descendants().filter(|d| d.attribute("data-rv-kind") == Some("dot")
            && attr(*d, "data-rv-id").split("@L").next() == Some(id_root.as_str()) && line_of(*d) > line_of(n)
            && attr(*d, "data-rv-event").split_whitespace().any(|e| e == "owner_go_out_of_scope"))
            .max_by_key(|d| line_of(*d))
            .is_some_and(|d| clean_tooltip(d.attribute("data-tooltip-text").unwrap_or_default()).contains("No resource is dropped"));
        if empty_end {
            out.push(format!("{id}: {} is drawn in the owner's style, but its payload was moved out and nothing is left to drop: {tip}",
                attr(n, "data-rv-id")));
        }
    }
    out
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
        if !seen.insert(s.id) {
            problems.push(format!("{}: listed twice", s.id));
        }
        if !on_disk.contains(s.id) {
            problems.push(format!("{}: no file tests/book/{}.rs", s.id, s.id));
        }
        match s.status {
            Correct if !s.known_wrong.is_empty() || s.off_canvas => {
                problems.push(format!("{}: Correct but has known_wrong / off_canvas", s.id))
            }
            Crash if !(s.must_contain.is_empty() && s.known_wrong.is_empty()) => {
                problems.push(format!("{}: Crash entries carry no tooltip lists", s.id))
            }
            Wrong | Missing if s.note.is_empty() => {
                problems.push(format!("{}: say what's wrong or missing in `note`", s.id))
            }
            _ => {}
        }
    }
    for stem in on_disk.difference(&seen.iter().map(|s| s.to_string()).collect()) {
        problems.push(format!("tests/book/{}.rs has no entry in BOOK", stem));
    }
    problems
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
    let jobs: usize = env::var("RV_BOOK_JOBS").ok().and_then(|j| j.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get())).max(1);
    let dump_dir = env::var("RV_BOOK_DUMP").ok();

    let next = AtomicUsize::new(0);
    let outcomes: Mutex<Vec<Option<Outcome>>> = Mutex::new((0..selected.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..jobs.min(selected.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(s) = selected.get(i) else { break };
                let outcome = run(s.id);
                if let Some(dir) = &dump_dir {
                    dump(dir, s.id, &outcome);
                }
                outcomes.lock().unwrap()[i] = Some(outcome);
            });
        }
    });
    let outcomes = outcomes.into_inner().unwrap();

    let mut failures = Vec::new();
    let (mut correct, mut wrong, mut missing, mut crashes, mut promoted) = (0, 0, 0, 0, 0);
    for (s, outcome) in selected.iter().zip(&outcomes) {
        let outcome = outcome.as_ref().expect("every snippet ran");
        check(s, outcome, &mut failures);
        match s.status {
            Correct => correct += 1,
            Wrong => wrong += 1,
            Missing => missing += 1,
            Crash => {
                crashes += 1;
                if matches!(outcome, Outcome::Rendered { .. }) {
                    promoted += 1;
                }
            }
        }
    }

    // Written straight to stderr so it shows without `--nocapture`.
    let mut report = format!(
        "book corpus: {} render ({} correct, {} known-wrong, {} missing), {} known crashes",
        correct + wrong + missing,
        correct,
        wrong,
        missing,
        crashes
    );
    if promoted > 0 {
        report.push_str(&format!(" ({} now render)", promoted));
    }
    report.push_str(&format!("; {} failure(s)\n", failures.len()));
    let _ = std::io::stderr().write_all(report.as_bytes());

    assert!(
        failures.is_empty(),
        "{} book-corpus regression(s):\n  {}\n(dump tooltips with RV_BOOK_DUMP=<dir> to see what the plugin printed)",
        failures.len(),
        failures.join("\n  ")
    );
}
