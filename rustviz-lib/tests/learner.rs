//! Learner corpus: `rustviz-plugin/tests/learner/*.rs`.
//!
//! Short programs of the kind a Rust course hands out, written to try the
//! plugin on code nobody had tuned it for. Each entry of [`LEARNER`] states
//! a few facts about its program that rustc confirms (a use that compiles or
//! is rejected at that place), and what the figure says about them:
//!
//!   * `must_contain`: a mark whose tooltip must say this;
//!   * `lines`: what a column's line must show ([`Line`]);
//!   * `known_wrong`, `known_wrong_lines`: what the figure gets wrong today.
//!     The test fails once it is right, and asks for the entry to be moved;
//!   * `must_not_contain`: a false text a fix removed;
//!   * `crashes`: the plugin's error, for a program it can't draw today.
//!
//! The table states what is true, not what the plugin prints. How to add a
//! program and to move a `known_wrong`: `rustviz-plugin/tests/learner/README.md`.
//!
//! A mark is named as in `common::marks::legacy`: `x@L4:dot`, `x@L4-6:line`,
//! `f>x@L4:arrow`. Its Explain and its Brief text both count.
//!
//! The plugin runs with incremental compilation on, as `cargo` does for a
//! user: some crashes need it (a type with a lifetime in a query key).
//!
//! Environment:
//!   * `RV_LEARNER_ONLY=maps_,rc_get_mut` runs the programs whose id starts
//!     with one of the prefixes.
//!   * `RV_LEARNER_DUMP=<dir>` writes `<dir>/<id>.txt` with every mark, its
//!     state and its texts, and the panel as `<id>.svg`.
//!
//! Like `corpus.rs`, this runs the *installed* plugin (`cargo rv-plugin`).

mod common;

use common::geometry;
use common::marks::{self, Mark};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::{env, fs};

use rustviz_lib::Rustviz;

/// What a column's line shows. `a, b` are the rows between two source lines.
#[derive(Clone, Copy, Debug)]
enum Line {
    /// Drawn as readable on every row from `a` to `b`: rustc accepts a read.
    /// (A reference's line ends at its last use.)
    Usable(&'static str, usize, usize),
    /// Not drawn as readable on any of them: rustc rejects a read.
    Unusable(&'static str, usize, usize),
    /// Only the named bypass from the branch to its join is readable.
    ReadableOnlyOnBypass(&'static str, usize, usize, usize),
    /// Both assignments skip the returning else, on different routes.
    SkipsReturningElse(&'static str, usize),
    /// Drawn dashed on every one: the value was moved out, or isn't there yet.
    /// (After a move on every path, the line just ends: `Unusable`.)
    Dashed(&'static str, usize, usize),
    /// Drawn as a filled bar on every one: the value can be changed there.
    Solid(&'static str, usize, usize),
    /// A dot with a drop notch on this line: a resource is dropped there.
    Notch(&'static str, usize),
    /// No notch on this line: nothing is dropped, on any path.
    NoNotch(&'static str, usize),
    /// The line runs on from the dot on `a` to the dot on `b`, without a gap.
    Leads(&'static str, usize, usize),
    /// A line runs from the lane beside `a` into another lane beside `b`: a
    /// guard, or one test of an `&&`, fails on `a`, and the path goes on
    /// there. Neither line needs a dot of the column.
    Forks(&'static str, usize, usize),
    /// No stop bar on this line: the value is still used later.
    NoStop(&'static str, usize),
    /// The column's dots on this line lie on no other column's line.
    Clear(&'static str, usize),
    /// The column's name isn't printed over another column's line.
    HeaderClear(&'static str),
    /// The dot on `b` stands in the same lane as the one on `a`.
    SameLane(&'static str, usize, usize),
    /// No dot of the column on this line stands off the column's own line.
    NoLooseDot(&'static str, usize),
    /// An arrow from the first column to the second on this line.
    Arrow(&'static str, &'static str, usize),
    /// The dot on `b` stands in another lane than the one on `a`.
    OtherLane(&'static str, usize, usize),
    /// A dot on this line has a text.
    Told(&'static str, usize),
}
use Line::*;

/// A mark, and a text.
type Text = (&'static str, &'static str);

struct Program {
    id: &'static str,
    note: &'static str,
    must_contain: &'static [Text],
    must_not_contain: &'static [Text],
    /// The lead-in is true only together with the stated restriction.
    must_qualify: &'static [(&'static str, &'static str, &'static str)],
    absent_marks: &'static [&'static str],
    known_wrong: &'static [Text],
    lines: &'static [Line],
    known_wrong_lines: &'static [Line],
    /// A `data-rv-*` attribute that breaks rustviz-plugin/docs/element-ids.md today.
    known_wrong_attributes: &'static [&'static str],
    /// The start of a `data-rv-id`: a mark that should not be there at all.
    known_wrong_marks: &'static [&'static str],
    crashes: Option<&'static str>,
}

const PROGRAM: Program = Program {
    id: "",
    note: "",
    must_contain: &[],
    must_not_contain: &[],
    must_qualify: &[],
    absent_marks: &[],
    known_wrong: &[],
    lines: &[],
    known_wrong_lines: &[],
    known_wrong_attributes: &[],
    known_wrong_marks: &[],
    crashes: None,
};

const LEARNER: &[Program] = &[
    // y01–y60 also run through v2_oracle. Check the first owner in
    // main at its closing brace (nums in y19). In y30, drop(names)
    // has already taken the vector on the previous row.
    Program { id: "y01", lines: &[Notch("m", 14)], ..PROGRAM },
    Program { id: "y02", lines: &[Notch("m", 11)], ..PROGRAM },
    Program { id: "y03", lines: &[Notch("m", 8)], ..PROGRAM },
    Program { id: "y04", lines: &[Notch("m", 11)], ..PROGRAM },
    Program { id: "y05", lines: &[Notch("m", 14)], ..PROGRAM },
    Program { id: "y06", lines: &[Notch("v", 13)], ..PROGRAM },
    Program { id: "y07", lines: &[Notch("v", 8)], ..PROGRAM },
    Program { id: "y08", lines: &[Notch("v", 13)], ..PROGRAM },
    Program { id: "y09", lines: &[Notch("name", 10)], ..PROGRAM },
    Program { id: "y10", lines: &[Notch("name", 13)], ..PROGRAM },
    Program { id: "y11", lines: &[Notch("v", 11)], ..PROGRAM },
    Program { id: "y12", lines: &[Notch("v", 14)], ..PROGRAM },
    Program { id: "y13", lines: &[Notch("v", 14)], ..PROGRAM },
    Program { id: "y14", lines: &[Notch("s", 13)], ..PROGRAM },
    Program { id: "y15", lines: &[Notch("v", 16)], ..PROGRAM },
    Program { id: "y16", lines: &[Notch("v", 15)], ..PROGRAM },
    Program { id: "y17", lines: &[NoNotch("a", 16)], ..PROGRAM },
    Program { id: "y18", lines: &[Notch("s", 11)], ..PROGRAM },
    Program { id: "y19", lines: &[Notch("nums", 13)], ..PROGRAM },
    Program { id: "y20", lines: &[Notch("o", 9)], ..PROGRAM },
    Program { id: "y21", lines: &[Notch("o", 10)], ..PROGRAM },
    Program { id: "y22", lines: &[NoNotch("o", 6)], ..PROGRAM },
    Program { id: "y23", lines: &[Notch("p", 21)], ..PROGRAM },
    Program { id: "y24", lines: &[Notch("a", 13)], ..PROGRAM },
    Program { id: "y25", lines: &[Notch("v", 14)], ..PROGRAM },
    Program { id: "y26", lines: &[Notch("x", 14)], ..PROGRAM },
    Program { id: "y27", lines: &[Notch("words", 11)], ..PROGRAM },
    Program { id: "y28", lines: &[Notch("v", 13)], ..PROGRAM },
    Program { id: "y29", lines: &[Notch("v", 18)], ..PROGRAM },
    Program { id: "y30", lines: &[NoNotch("names", 12)], ..PROGRAM },
    Program { id: "y31", lines: &[Notch("s", 14)], ..PROGRAM },
    Program { id: "y32", lines: &[Notch("s", 18)], ..PROGRAM },
    Program { id: "y33", lines: &[NoNotch("c", 14)], ..PROGRAM },
    Program { id: "y34", lines: &[Notch("b", 17)], ..PROGRAM },
    Program { id: "y35", lines: &[Notch("b", 20)], ..PROGRAM },
    Program { id: "y36", lines: &[NoNotch("g", 22)], ..PROGRAM },
    Program { id: "y37", lines: &[Notch("s", 17)], ..PROGRAM },
    Program { id: "y38", lines: &[NoNotch("c", 18)], ..PROGRAM },
    Program { id: "y39", lines: &[Notch("b", 18)], ..PROGRAM },
    Program { id: "y40", lines: &[Notch("t", 14)], ..PROGRAM },
    Program { id: "y41", lines: &[Notch("v", 12)], ..PROGRAM },
    Program { id: "y42", lines: &[Notch("v", 10)], ..PROGRAM },
    Program { id: "y43", lines: &[Notch("v", 10)], ..PROGRAM },
    Program { id: "y44", lines: &[Notch("m", 12)], ..PROGRAM },
    Program { id: "y45", lines: &[Notch("v", 11)], ..PROGRAM },
    Program { id: "y46", lines: &[Notch("list", 13)], ..PROGRAM },
    Program { id: "y47", lines: &[Notch("v", 8)], ..PROGRAM },
    Program { id: "y48", lines: &[Notch("a", 9)], ..PROGRAM },
    Program { id: "y49", lines: &[Notch("s", 8)], ..PROGRAM },
    Program { id: "y50", lines: &[Notch("a", 12)], ..PROGRAM },
    Program { id: "y51", lines: &[Notch("v", 13)], ..PROGRAM },
    Program { id: "y52", lines: &[Notch("v", 16)], ..PROGRAM },
    Program { id: "y53", lines: &[Notch("m", 10)], ..PROGRAM },
    Program { id: "y54", lines: &[Notch("v", 8)], ..PROGRAM },
    Program { id: "y55", lines: &[NoNotch("total", 7)], ..PROGRAM },
    Program { id: "y56", lines: &[Notch("v", 11)], ..PROGRAM },
    Program { id: "y57", lines: &[Notch("m", 11)], ..PROGRAM },
    Program { id: "y58", lines: &[Notch("u", 14)], ..PROGRAM },
    Program { id: "y59", lines: &[Notch("u", 16)], ..PROGRAM },
    Program { id: "y60", lines: &[Notch("v", 14)], ..PROGRAM },
    Program {
        id: "arrays_copy_each_round",
        must_contain: &[
            ("cells@L4:dot", "copy from cells to old"),
            ("cells@L8:dot", "the mutable borrow of cells ends here"),
        ],
        lines: &[Unusable("cells", 5, 8), Usable("old", 4, 11)],
        ..PROGRAM
    },
    Program {
        id: "arrays_count_cells_then_write",
        must_contain: &[
            ("grid@L10:dot", "After the loop, the immutable borrow of grid ends here"),
            ("grid@L12-14:line", "you can't use grid as a whole"),
        ],
        lines: &[Unusable("grid", 12, 14), Usable("grid", 4, 12)],
        ..PROGRAM
    },
    Program {
        id: "arrays_place_mark",
        note: "`cell` holds a part of `*board` to L6: rustc rejects a read of `board` (E0502)",
        must_contain: &[
            ("cell@L6:dot", "this assignment writes a new value to *cell"),
            ("board@L13:dot", "The mutable borrow of board ends when place returns"),
        ],
        // Right: "While the mutable reborrow from L2 lasts, you can't use …", and a line that says so.
        lines: &[Usable("board", 11, 20)],
        known_wrong_lines: &[Unusable("board", 2, 3), Unusable("board", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "arrays_transpose_copy_before",
        must_contain: &[
            ("m@L13:dot", "Copy from m to before"),
            ("m@L15:dot", "Copy from m to the for loop"),
        ],
        lines: &[Usable("m", 12, 19), Usable("before", 13, 19)],
        ..PROGRAM
    },
    Program {
        id: "async_borrow_across_await",
        note: "outer function only: async bodies are not drawn from CP89 on",
        must_contain: &[
            ("future@L20:dot", "You can't use future"),
        ],
        lines: &[Unusable("names", 19, 22), Unusable("future", 20, 22), NoNotch("names", 22)],
        ..PROGRAM
    },
    Program {
        id: "async_move_block_and_borrow",
        must_contain: &[
            ("backup@L14-17:line", "backup is borrowed immutably. You can read backup, but you can't move it, assign to it or borrow it mutably"),
            ("job@L19:dot", "You can't use job"),
        ],
        lines: &[Unusable("path", 13, 20), Unusable("check", 17, 20)],
        ..PROGRAM
    },
    Program {
        id: "async_question_never_run",
        must_contain: &[
            ("sum@L17:dot", "The immutable borrow of sum ends when size_of_val returns"),
            ("sum@L16:dot", "sum now holds a future."),
        ],
        lines: &[Unusable("left", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "blocks_borrow_ends_at_last_use",
        must_contain: &[
            ("playlist@L8:dot", "the mutable borrow of playlist created for editor ends when remove returns"),
            ("playlist@L9:dot", "the mutable borrow of playlist created for editor ends here"),
        ],
        lines: &[Unusable("playlist", 5, 8), Unusable("playlist", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "blocks_if_gives_shifted_letter",
        must_contain: &[
            ("new@L8:dot", "new holds a copy of letter once the let ends on L9"),
            ("message@L17:dot", "The immutable borrow of message ends when shift returns"),
        ],
        lines: &[Dashed("new", 4, 9), Usable("message", 16, 20)],
        ..PROGRAM
    },
    Program {
        id: "blocks_if_returns_or_gives",
        must_contain: &[
            ("price@L4:dot", "execution leaves this scope without initializing price"),
            ("price@L8:dot", "price holds a u32 once the let ends on L9"),
        ],
        lines: &[Dashed("price", 5, 9), Usable("price", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "blocks_reader_ends_with_block",
        must_contain: &[
            ("text@L22:dot", "the immutable borrow of text ends here"),
            ("count@L22:dot", "count holds a copy of reader.line once the let ends on L23"),
        ],
        lines: &[Usable("text", 16, 24), Unusable("text", 24, 26)],
        ..PROGRAM
    },
    Program {
        id: "box_cursor_append",
        note: "the loop ends only when `*cursor` holds None",
        must_contain: &[
            ("list@L17-18:line", "list is borrowed immutably. This borrow allows reads and calls through &list. You can't move list, assign to it or borrow it mutably"),
            ("head@L6:dot", "You can't use head"),
            ("cursor@L10:dot", "After the loop ends on None, *cursor gets a new value. It held None, so there is nothing to drop."),
        ],
        lines: &[Usable("list", 14, 18)],
        must_not_contain: &[
            ("cursor@L10:dot", "Rust drops the old value in *cursor before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_field_assigned",
        note: "nothing leaves on L6: the old String is dropped and the next statement runs",
        lines: &[Usable("node", 6, 8), Notch("node", 8)],
        absent_marks: &["node@L6:dot:exit_path_drop"],
        must_contain: &[
            ("node@L8:dot", "node goes out of scope. Its resource is dropped."),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_list_push",
        note: "the move out of head runs on every pass of the while let",
        must_contain: &[
            ("node@L10:dot", "You can't use node"),
            ("head@L13-15:line", "was moved out, so you can't use head as a whole"),
            ("node@L13:dot", "On each pass where Rust matches Some, node now holds a value moved from the Some part of head"),
        ],
        must_not_contain: &[("node@L13:dot", "When iteration ends")],
        ..PROGRAM
    },
    Program {
        id: "box_list_push_back",
        must_contain: &[
            ("chain@L18-19:line", "Using tail keeps chain's mutable borrow active. You can't use chain directly here"),
            ("self@L11:dot", "At the join, self may have been moved out"),
        ],
        lines: &[Unusable("link", 19, 20), Usable("chain", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "box_list_push_front",
        must_contain: &[
            ("list@L21:dot", "You can't use list until this assignment gives it a new value"),
        ],
        lines: &[Unusable("self", 8, 9), Usable("list", 21, 23), Notch("list", 24)],
        ..PROGRAM
    },
    Program {
        id: "box_list_sum",
        must_contain: &[
            ("tail@L16:dot", "You can't use tail"),
        ],
        lines: &[Unusable("tail", 16, 21), Usable("list", 17, 18), Notch("rest", 20)],
        ..PROGRAM
    },
    Program {
        id: "box_list_take",
        must_contain: &[
            ("old@L13:dot", "You can't use old"),
            ("plate@L18-19:line", "plate.below was moved out, so you can't use plate as a whole"),
        ],
        lines: &[Notch("stack", 29)],
        ..PROGRAM
    },
    Program {
        id: "box_list_walk",
        must_contain: &[
            ("list@L17:dot", "list's resource has moved into drop"),
            ("list@L9-11:line", "list is borrowed immutably. This borrow allows reads and calls through &list. You can't move list, assign to it or borrow it mutably"),
        ],
        lines: &[Unusable("list", 17, 18), Unusable("current", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "box_own_deref",
        must_contain: &[
            ("gift@L22:dot", "You can't use gift"),
        ],
        lines: &[Usable("gift", 20, 22), Unusable("gift", 22, 24), Usable("number", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "box_question_config",
        must_contain: &[
            ("host@L7:dot", "host's resource is dropped when the function returns"),
            ("config@L14:dot", "config goes out of scope. Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_queue_take_head",
        must_contain: &[
            ("node@L11-14:line", "node.job and node.next were moved out. You can't use node as a whole"),
            ("last@L18:dot", "You can't use last"),
        ],
        lines: &[Dashed("node", 11, 14), Unusable("next", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "box_refill_contents",
        must_contain: &[
            ("slot@L3-5:line", "The contents of slot were moved out. You can't read slot"),
            ("slot@L11:dot", "slot goes out of scope. Its resource is dropped"),
        ],
        lines: &[Usable("slot", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "box_remove_second_node",
        must_contain: &[
            ("second@L9-11:line", "second.next was moved out, so you can't use second as a whole. You can still read second.value"),
            ("middle@L19:dot", "middle's resource has moved"),
        ],
        lines: &[Unusable("tail", 18, 23), Usable("second.value", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "box_reverse_list",
        note: "nothing leaves the loop on L9: the old `next` is dropped and the next statement runs",
        must_contain: &[
            ("list@L7-8:branch_line", "The Some part of list was moved out, so you can't use list as a whole"),
            ("flipped@L18-19:branch_line", "While the immutable borrow of flipped from L18 lasts, you can't move flipped, assign to it or borrow it mutably"),
            ("node@L10:dot", "node's resource has moved."),
        ],
        lines: &[Unusable("node", 10, 11)],
        absent_marks: &["node@L9:dot:exit_path_drop"],
        ..PROGRAM
    },
    Program {
        id: "box_stack_push_pop",
        must_contain: &[
            ("node@L17-19:line", "node.next was moved out, so you can't use node as a whole. You can still read node.value"),
            ("old@L11:dot", "You can't use old"),
        ],
        lines: &[Unusable("old", 11, 12), Usable("stack", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_contains",
        must_contain: &[
            ("next@L16:dot", "next holds an immutable reference"),
        ],
        lines: &[Usable("node", 11, 13), Usable("root", 29, 31), Notch("root", 31)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_flip",
        must_contain: &[
            ("flipped@L25-26:line", "The first field of Fork(…) in flipped may have been moved out. You can't use flipped as a whole"),
            ("leaf@L15:dot", "You can't use leaf"),
        ],
        lines: &[Unusable("small", 22, 26), Usable("small", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_insert",
        note: "the `None` arm runs only when `root` holds None",
        must_contain: &[
            ("self.root@L13:dot", "the mutable borrow of self.root ends here"),
            ("self.root@L15:dot", "In the None arm, Rust drops the old resource in self.root, if any"),
        ],
        lines: &[Unusable("node", 15, 17), Usable("tree", 26, 29)],
        must_not_contain: &[
            ("self.root@L15:dot", "Rust drops the old value in self.root before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_tree_walk",
        must_contain: &[
            ("folder@L11-13:line", "folder.children was moved out, so you can't use folder as a whole. You can still read folder.name"),
            ("child@L12:dot", "You can't use child"),
        ],
        lines: &[Unusable("docs", 7, 16), Unusable("root", 8, 16)],
        ..PROGRAM
    },
    Program {
        id: "box_unbox_in_branch",
        must_contain: &[
            ("first@L10-12:line", "may have been moved out. You can't read first"),
            ("second@L10-12:line", "may have been moved out. You can't read second"),
        ],
        lines: &[Notch("fruit", 12)],
        ..PROGRAM
    },
    Program {
        id: "box_walk_to_the_end",
        note: "rustc accepts `&mut stop.next` there",
        must_contain: &[
            ("stop.next@L10:dot", "The immutable borrow of stop.next ends when is_some returns"),
            ("line@L20:dot", "The mutable borrow of line ends when extend returns"),
        ],
        // Right: a filled line.
        lines: &[Unusable("first", 9, 16), Usable("line", 19, 26)],
        known_wrong_lines: &[Solid("stop.next", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "cell_counter",
        must_contain: &[
            ("door@L17-18:line", "You can't move door, assign to it or borrow it mutably"),
            ("door.label@L17-18:line", "you can't move door.label, change it or borrow it mutably"),
        ],
        ..PROGRAM
    },
    Program {
        id: "cell_score_on_board",
        must_contain: &[
            ("score@L14:dot", "the immutable borrow of score created for board ends here"),
            ("board@L13:dot", "the immutable reborrow through board ends when get returns"),
        ],
        lines: &[Usable("score", 5, 16)],
        ..PROGRAM
    },
    Program {
        id: "cell_swap_and_take",
        lines: &[Notch("name", 14), Notch("taken", 14), Usable("left", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "closures_borrow_one_field",
        must_contain: &[
            ("player@L8-10:line", "player.score is mutably borrowed. You can't use player as a whole here"),
            ("player.score@L11:dot", "The mutable borrow of player.score ends when hit returns"),
        ],
        lines: &[Usable("player.name", 7, 16), Unusable("player.score", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_borrow_tuple_part",
        must_contain: &[
            ("basket.0@L5-7:line", "While the immutable borrow of basket.0 in owner from L5 lasts, you can't move basket.0"),
            ("basket.0@L8:dot", "Rust drops the old value in basket.0 before replacing it"),
        ],
        lines: &[Unusable("basket.1", 3, 6), Usable("basket.0", 3, 9)],
        ..PROGRAM
    },
    Program {
        id: "closures_boxed_by_branch",
        must_contain: &[
            ("percent@L3:dot", "copy from percent to the closure passed to Box::new"),
        ],
        lines: &[Usable("percent", 10, 15), Notch("member_price", 15), Notch("guest_price", 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_boxed_operation",
        must_contain: &[
            ("op@L16:dot", "the immutable borrow of op ends when op returns"),
        ],
        lines: &[Notch("op", 17), Usable("symbols", 10, 19)],
        ..PROGRAM
    },
    Program {
        id: "closures_boxed_steps",
        note: "steps is used after the loop; one Brief sentence starts in lowercase",
        must_contain: &[
            ("steps@L7-8:line", "You can't move steps, assign to it or borrow it mutably"),
            ("steps@L12:dot", "the immutable borrow of steps ends here"),
            ("value@L8:dot", "This provides a copy of value for argument 1 of this invocation."),
        ],
        lines: &[NoStop("steps", 10)],
        must_not_contain: &[("value@L8:dot", ". a copy of value supplies")],
        ..PROGRAM
    },
    Program {
        id: "closures_button_callback",
        must_contain: &[
            ("button@L18-20:line", "button.label was moved out, so you can't use button as a whole. You can still read button.on_click"),
            ("button@L20:dot", "button goes out of scope. button.label was moved out, so only button.on_click is dropped"),
        ],
        lines: &[Unusable("prefix", 16, 20), Usable("button", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "closures_cacher_struct",
        must_contain: &[
            ("offset@L22:dot", "The immutable borrow of offset ends when value returns"),
        ],
        lines: &[Usable("self.value", 11, 12), Usable("offset", 20, 24)],
        ..PROGRAM
    },
    Program {
        id: "closures_called_in_while",
        note: "true, but no path is named: this is the end of the loop",
        must_contain: &[
            ("burn@L11:dot", "The mutable borrow of burn ends when burn returns"),
            ("burn@L13-15:line", "You can't use burn after println! on L14"),
        ],
        // Right: "When burn(2) returns false, the mutable borrow of fuel ends here."
        known_wrong: &[("fuel@L13:dot", "On this path, the mutable borrow of fuel ends here")],
        lines: &[Unusable("fuel", 9, 13), Usable("fuel", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_capture_late_init",
        must_contain: &[
            ("part@L11:dot", "When hour > 18, the immutable borrow of part ends here"),
            ("part@L14:dot", "the immutable borrow of part ends when greet returns"),
        ],
        lines: &[Notch("part", 12), Notch("part", 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_capture_vec_of_refs",
        must_contain: &[
            ("words@L3:dot", "Inside the closure, move from the captured words to drop."),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_cleanup_taken_once",
        must_contain: &[
            ("path@L3:dot", "path's resource has moved"),
            ("clean@L13:dot", "clean's resource has moved"),
        ],
        lines: &[Unusable("path", 13, 17), Usable("cleanup", 14, 17)],
        ..PROGRAM
    },
    Program {
        id: "closures_compose",
        note: "the closure returns the value; `compose` returns the closure",
        must_contain: &[
            ("suffix@L11-13:line", "suffix is borrowed immutably through add_suffix. You can read suffix, but can't move it, assign to it or borrow it mutably"),
            ("suffix@L13-15:line", "suffix is borrowed immutably through loud. You can read suffix, but can't move it, assign to it or borrow it mutably"),
            ("second@L6:dot", "the call to the captured second supplies the closure's return value."),
        ],
        lines: &[Usable("add_suffix", 13, 16)],
        must_not_contain: &[
            ("second@L6:dot", "supplies this function's return value"),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_consumed_in_match",
        note: "the \"rain\" test on L11 reads `weather` again",
        must_contain: &[
            ("letter@L3:dot", "letter's resource has moved"),
            ("send@L15:dot", "drops send only if it still holds a value"),
        ],
        // Right: the line runs on from the first test to the second.
        lines: &[Dashed("send", 13, 15), Unusable("letter", 7, 15)],
        known_wrong_lines: &[Leads("weather", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_counter",
        note: "n belongs to the closure; nothing is shadowed",
        must_contain: &[
            ("add@L10-14:line", "You can't use add after println! on L11"),
            ("add@L3-9:line", "add isn't in scope until its let ends."),
            ("n@L8:dot", "Parameter n goes out of scope when the closure returns."),
        ],
        lines: &[Usable("count", 12, 13)],
        must_not_contain: &[
            ("add@L3-9:line", "The new add isn't in scope"),
            ("n@L8:dot", "when the function returns"),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_counter_returned_twice",
        must_contain: &[
            ("tick@L11:dot", "The mutable borrow of tick ends when tick returns"),
            ("other@L15:dot", "The mutable borrow of other ends when other returns"),
        ],
        lines: &[Usable("tick", 11, 19), Usable("other", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_dropped_to_end_borrow",
        must_contain: &[
            ("cart@L6:dot", "The mutable borrow of cart ends when drop returns"),
            ("add@L6:dot", "add's value has moved into drop"),
        ],
        lines: &[Unusable("cart", 3, 6), Usable("cart", 6, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_dyn_visitor",
        must_contain: &[
            ("visit@L6:dot", "the mutable borrow of *visit ends when *visit returns"),
            ("joined@L18:dot", "The mutable borrow of joined ends when each_line returns"),
        ],
        lines: &[Usable("count", 14, 20)],
        ..PROGRAM
    },
    Program {
        id: "closures_end_inside_if",
        note: "the closure's end is marked in the middle column, though `notes` runs in the branch's lane",
        must_contain: &[
            ("notes@L3:dot", "notes's resource has moved"),
            ("job@L8:dot", "job's resource has moved"),
        ],
        // Right: in the lane of L3 and L4.
        lines: &[Notch("notes", 12), SameLane("notes", 3, 4)],
        known_wrong_lines: &[SameLane("notes", 3, 7)],
        ..PROGRAM
    },
    Program {
        id: "closures_fallback_moves_name",
        must_contain: &[
            ("full_name@L5:dot", "full_name's resource has moved"),
            ("used_fallback@L8:dot", "The mutable borrow of used_fallback ends when unwrap_or_else returns"),
        ],
        lines: &[Unusable("full_name", 8, 13), Usable("used_fallback", 8, 13)],
        ..PROGRAM
    },
    Program {
        id: "closures_field_behind_mut_ref",
        note: "rustc accepts a push to `user.name` before the `break`; `set_name` is still held there; `user` has no \"target\" a reader knows about",
        must_contain: &[
            ("user.name@L9:dot", "borrow of user.name ends here"),
            ("user.changes@L13:dot", "this assignment writes a new value to user.changes"),
        ],
        // Right: "… or borrow user as a whole", a filled line, and no bar.
        known_wrong: &[("user@L7-8:line", "or borrow the whole target")],
        lines: &[Usable("user.changes", 7, 15), Unusable("user.name", 7, 9)],
        known_wrong_lines: &[Solid("user.name", 10, 11), Solid("user", 9, 10), NoStop("set_name", 10)],
        ..PROGRAM
    },
    Program {
        id: "closures_field_behind_mut_ref_break",
        note: "rustc accepts a push to `user.name` before the `break`; `set_name` is still held there",
        must_contain: &[
            ("user.name@L12:dot", "borrow of user.name ends here"),
        ],
        // Right: a filled line, and no bar.
        lines: &[Unusable("user.name", 6, 8), Usable("user.name", 12, 14)],
        known_wrong_lines: &[Solid("user.name", 9, 10), Solid("user", 8, 9), NoStop("set_name", 9)],
        ..PROGRAM
    },
    Program {
        id: "closures_fnmut_parameter",
        note: "this i belongs to the closure",
        must_contain: &[
            ("action@L3:dot", "the mutable borrow of action ends when action returns"),
            ("squares@L14:dot", "The mutable borrow of squares ends when repeat returns"),
            ("i@L14:dot", "Parameter i goes out of scope when the closure returns."),
        ],
        lines: &[Usable("squares", 15, 16)],
        must_not_contain: &[("i@L14:dot", "when the function returns")],
        ..PROGRAM
    },
    Program {
        id: "closures_fnonce_called_or_not",
        must_contain: &[
            ("task@L7:dot", "drops task only if it still holds a value"),
            ("status@L17:dot", "Its resource is dropped"),
        ],
        lines: &[Unusable("message", 11, 17), Unusable("task", 12, 17)],
        ..PROGRAM
    },
    Program {
        id: "closures_fnonce_in_branch",
        note: "nothing is shadowed",
        must_contain: &[
            ("names@L4:dot", "You can't use names"),
            ("finish@L10:dot", "You can't use finish"),
            ("finish@L4-9:line", "finish isn't in scope until its let ends."),
        ],
        lines: &[NoNotch("finish", 15)],
        must_not_contain: &[("finish@L4-9:line", "The new finish isn't in scope")],
        ..PROGRAM
    },
    Program {
        id: "closures_handlers_made_in_loop",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass",
        must_contain: &[
            ("name₂@L6:dot", "name₂'s resource has moved"),
            ("names@L7:dot", "After the loop, the immutable borrow of names ends here"),
        ],
        // Right: "On each pass, handler now holds …" and "After the loop, …"
        known_wrong: &[
            ("handler@L8:dot", "When this iterator yields an item after another ends"),
            ("handlers@L10:dot", "After both iterators run out"),
        ],
        lines: &[Usable("names", 7, 12), Notch("handlers", 12)],
        ..PROGRAM
    },
    Program {
        id: "closures_inner_in_scope",
        note: "the inner closure's column lies on the line of `prices`, as if `prices` moved into `join`",
        must_contain: &[
            ("prices@L11:dot", "The immutable borrow of prices ends when scope returns"),
        ],
        // Right: the inner closure has a column of its own.
        lines: &[Usable("prices", 4, 13), Clear("part", 8), HeaderClear("part")],
        known_wrong_lines: &[Clear("worker", 10), HeaderClear("worker")],
        ..PROGRAM
    },
    Program {
        id: "closures_made_in_one_branch",
        must_contain: &[
            ("ticket@L5:dot", "ticket's resource has moved"),
            ("ticket@L12:dot", "drops ticket only if it still holds a value"),
        ],
        lines: &[Notch("stamp", 8), Dashed("ticket", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "closures_make_closures",
        note: "the inner closure's parameter `amount` is printed over the line of `currency`",
        must_contain: &[
            ("currency@L10:dot", "The immutable borrow of currency ends when bakery returns"),
            ("price_tag@L9:dot", "The immutable borrow of price_tag ends when price_tag returns"),
        ],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("currency", 3, 12), Usable("bakery", 7, 12)],
        known_wrong_lines: &[HeaderClear("amount")],
        ..PROGRAM
    },
    Program {
        id: "closures_move_copies_number",
        must_contain: &[
            ("visits@L3:dot", "Copy from visits to the closure in count_visit"),
            ("visits@L4:dot", "this assignment writes a new value to the captured visits"),
        ],
        lines: &[Usable("visits", 2, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_move_one_field",
        must_contain: &[
            ("book@L13-15:line", "book.title was moved out, so you can't use book as a whole. You can still read book.author and book.pages"),
            ("announce@L17:dot", "The immutable borrow of announce ends when announce returns"),
        ],
        lines: &[Usable("book.author", 13, 16), Unusable("book.title", 13, 19)],
        ..PROGRAM
    },
    Program {
        id: "closures_move_takes_reference",
        must_contain: &[
            ("poem@L7-8:line", "While the immutable borrow of poem in text from L3 lasts, you can't move poem"),
            ("poem@L10:dot", "poem's value moves to archive"),
        ],
        lines: &[Usable("text", 3, 6), Unusable("poem", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "closures_move_vec",
        note: "the closure returns eq's result, not main",
        must_contain: &[
            ("banned@L4:dot", "You can't use banned"),
            ("eq>caller@L4:arrow", "The call to eq supplies the closure's return value."),
        ],
        lines: &[Notch("label", 11), Notch("allowed", 11)],
        must_not_contain: &[("eq>caller@L4:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "closures_mut_ref_parameter",
        must_contain: &[
            ("ending@L10:dot", "The immutable borrow of ending ends when shout returns"),
            ("ending@L11:dot", "ending's resource has moved into drop"),
        ],
        lines: &[Usable("first", 9, 13), Unusable("shout", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "closures_nested_note",
        note: "the inner closure's parameter `text` is printed over the line of `notes`",
        must_contain: &[
            ("notes@L12:dot", "The mutable borrow of notes ends when lesson returns"),
            ("note@L9:dot", "The mutable borrow of note ends when note returns"),
        ],
        // Right: the inner closure's header has a column of its own.
        lines: &[Unusable("notes", 10, 12), Usable("notes", 12, 14)],
        known_wrong_lines: &[HeaderClear("text")],
        ..PROGRAM
    },
    Program {
        id: "closures_optional_check",
        must_contain: &[
            ("self@L12-13:line", "self.value was moved out, so you can't use self as a whole. You can still read self.check"),
            ("self.check@L9:dot", "the value in self.check is dropped here"),
        ],
        lines: &[Notch("self.check", 13), Unusable("long_enough", 19, 23)],
        ..PROGRAM
    },
    Program {
        id: "closures_passed_by_reference",
        must_contain: &[
            ("add_step@L9:dot", "The immutable borrow of add_step ends when twice returns"),
            ("step@L14:dot", "The immutable borrow of step ends when add_step returns"),
        ],
        lines: &[Usable("step", 7, 15), Usable("add_step", 8, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_position_and_max",
        note: "`main` returns nothing; the value is what the closure returns",
        must_contain: &[
            ("position>place@L3:arrow", "place receives the value returned by position"),
            ("len>caller@L4:arrow", "The call to len supplies the closure's return value."),
        ],
        lines: &[Notch("names", 6)],
        must_not_contain: &[("len>caller@L4:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "closures_push_in_loop",
        must_contain: &[
            ("log@L3-5:line", "You can't use log directly here"),
            ("log@L7-8:line", "You can't use log directly here"),
            ("note@L10-14:line", "You can't use note after last on L11"),
            ("last@L12-14:line", "You can't use last after clear on L13"),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_question_leaves_closure",
        note: "`ok` gets the Result that `parse` returned; there is no result \"for **text\"",
        must_contain: &[
            ("menu@L4:dot", "when ? takes the early exit, the immutable borrow of the captured menu ends here"),
            ("price_of@L8:dot", "the immutable borrow of price_of ends when price_of returns"),
        ],
        // Right: "ok takes ownership of parse's result." The inner closure's header needs a column of its own.
        known_wrong: &[("text@L5:call", "ok takes ownership of parse's result for **text")],
        lines: &[Usable("menu", 2, 14)],
        known_wrong_lines: &[HeaderClear("name")],
        // The fn mark of the ? has no data-rv-to.
        known_wrong_attributes: &["has no data-rv-to"],
        ..PROGRAM
    },
    Program {
        id: "closures_retain_reads_own_limit",
        note: "while `retain` runs, rustc rejects a read of `self` (E0501) and of `self.items` (E0502)",
        must_contain: &[
            ("self.limit@L14:dot", "The immutable borrow of self.limit ends when retain returns"),
            ("self.items@L14:dot", "The mutable borrow of self.items ends when retain returns"),
        ],
        // Right: "While retain runs, you can't use self …", and a line that says so.
        known_wrong: &[("self@L8-14:line", "self holds a mutable reference here.")],
        lines: &[Usable("self.items", 14, 15), Usable("self.removed", 14, 15)],
        known_wrong_lines: &[Unusable("self", 8, 14), Unusable("self.items", 8, 14)],
        ..PROGRAM
    },
    Program {
        id: "closures_retry_until_ok",
        must_contain: &[
            ("errors@L18:dot", "The mutable borrow of errors ends when retry returns"),
            ("result@L22-23:line", "The Ok part of result or the Err part of result may have been moved out"),
        ],
        lines: &[Notch("attempt", 4), Notch("attempt", 8)],
        ..PROGRAM
    },
    Program {
        id: "closures_return_a_counter",
        must_contain: &[
            ("next@L6:dot", "this assignment writes a new value to the captured next"),
            ("step@L17:dot", "the mutable borrow of step ends when step returns"),
        ],
        lines: &[Usable("step", 12, 20)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_counter",
        must_contain: &[
            ("total@L4:dot", "this assignment writes a new value to the captured total"),
        ],
        lines: &[Usable("next", 10, 11), Usable("next", 13, 14), NoNotch("next", 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_fnonce",
        must_contain: &[
            ("name@L2:dot", "name's resource has moved"),
            ("finish@L14:dot", "finish's resource has moved"),
        ],
        lines: &[Usable("place", 14, 16), Unusable("finish", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_format",
        note: "`make_greeter` returns the closure; the closure returns the String",
        must_contain: &[
            ("greet@L8:dot", "greet goes out of scope. Its resource is dropped"),
            ("return>caller@L2:arrow", "The closure returns the String that format! builds."),
        ],
        lines: &[Notch("greet", 8)],
        must_not_contain: &[
            ("return>caller@L2:arrow", "This function returns the String"),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_greeter",
        note: "make_greeter returns the closure; one Brief sentence starts in lowercase",
        must_contain: &[
            ("greeting@L2:dot", "You can't use greeting"),
            ("word@L7:dot", "You can't use word"),
            ("return>caller@L2:arrow", "The closure returns the String that format! builds."),
            ("name@L10:dot", "This provides an immutable reference to *name for argument 1"),
        ],
        must_not_contain: &[
            ("return>caller@L2:arrow", "This function returns the String"),
            ("name@L10:dot", ". an immutable reference to *name supplies"),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_with_borrow",
        must_contain: &[
            ("limit@L8:dot", "Rust borrows limit immutably"),
            ("ages@L14:dot", "the immutable borrow of ages ends here"),
        ],
        lines: &[Usable("limit", 8, 16), Notch("ages", 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_shadowed_names",
        must_contain: &[
            ("unit@L6:dot", "The immutable borrow of unit ends when label returns"),
            ("label₂@L6:dot", "The hidden label still holds a value"),
        ],
        lines: &[Usable("unit", 6, 10), Notch("unit", 10)],
        ..PROGRAM
    },
    Program {
        id: "closures_shared_borrow_ends",
        note: "the closure returns any's result, not main",
        must_contain: &[
            ("names@L3-5:line", "can't move it, assign to it or borrow it mutably"),
            ("has@L6-8:line", "You can't use has after push on L7"),
            ("show@L11-13:line", "You can't use show after clear on L12"),
            ("any>caller@L3:arrow", "The call to any supplies the closure's return value."),
        ],
        must_not_contain: &[("any>caller@L3:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "closures_skipped_when_empty",
        must_contain: &[
            ("extra@L11:dot", "The immutable borrow of extra ends when unless_empty returns"),
            ("extra@L12:dot", "extra's resource has moved"),
        ],
        lines: &[Notch("then", 3), Unusable("extra", 15, 17)],
        ..PROGRAM
    },
    Program {
        id: "closures_struct_with_fnmut",
        must_contain: &[
            ("seen@L16-18:line", "seen is mutably borrowed"),
            ("timer@L18-20:line", "You can't use timer after println! on L19"),
        ],
        lines: &[Unusable("seen", 16, 18), Usable("seen", 18, 20)],
        ..PROGRAM
    },
    Program {
        id: "closures_take_log_as_argument",
        note: "IntoIter is the iterator's type, not something it owns",
        must_contain: &[
            ("log@L4:dot", "push borrows *log mutably until the call returns"),
            ("info@L10:dot", "the immutable borrow of info ends when info returns"),
        ],
        // Right: "The loop holds this iterator."
        known_wrong: &[("(temporary)@L7-9:line", "This iterator owns its IntoIter")],
        lines: &[Usable("log", 3, 14), Usable("warn", 5, 14)],
        ..PROGRAM
    },
    Program {
        id: "closures_tally_in_loop",
        must_contain: &[
            ("total@L11-13:line", "total is mutably borrowed"),
            ("record@L13-15:line", "You can't use record after println! on L14"),
        ],
        lines: &[Unusable("largest", 10, 13), Usable("largest", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_unwrap_or_else_pushes",
        must_contain: &[
            ("saved@L4:dot", "You can't use saved"),
            ("warnings@L7:dot", "The mutable borrow of warnings ends when unwrap_or_else returns"),
        ],
        lines: &[Unusable("saved", 7, 10), Unusable("reason", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "closures_vec_of_fnmut",
        must_contain: &[
            ("total@L5-7:line", "total is mutably borrowed. You can't use it directly here"),
            ("names@L6-7:line", "names is borrowed immutably. You can read names, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Unusable("total", 5, 10), Unusable("steps", 10, 13)],
        ..PROGRAM
    },
    Program {
        id: "consts_and_statics",
        must_contain: &[
            ("out@L12:dot", "You can't use out until you assign it a new value"),
        ],
        lines: &[NoStop("out", 8), Usable("out", 5, 7), Notch("text", 20)],
        ..PROGRAM
    },
    Program {
        id: "consts_array_of_structs",
        must_contain: &[
            ("(temporary)@L16:dot", "Rust drops this iterator here"),
        ],
        lines: &[Usable("best", 11, 12), Usable("points", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "cow_into_owned_or_return",
        must_contain: &[
            ("raw@L12-13:line", "You can read raw, but can't move, reassign or mutably borrow it"),
            ("raw@L13:dot", "The immutable borrow of raw ends when into_owned returns"),
        ],
        lines: &[Unusable("clean", 13, 16), Unusable("raw", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "cow_match_in_loop",
        note: "after s takes the String, text can't be used in that arm",
        must_contain: &[
            ("words@L5-7:line", "you can't move it, assign to it or borrow it mutably"),
            ("text@L13-14:line", "may have been moved out"),
            ("text@L11-12:line", "In the Cow::Owned(s) arm, text holds a value of type Cow"),
            ("text@L12-13:line", "The Owned part of text was moved out, so you can't use text as a whole."),
        ],
        must_not_contain: &[
            ("text@L12-13:line", "In the Cow::Owned(s) arm, text holds a value of type Cow"),
        ],
        ..PROGRAM
    },
    Program {
        id: "cow_match_same_name",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("lines", 13, 22)],
        known_wrong_lines: &[Told("lines", 13), Told("clean", 15)],
        ..PROGRAM
    },
    Program {
        id: "cow_replace_spaces",
        must_contain: &[
            ("title@L14-15:line", "can't move, reassign or mutably borrow it"),
            ("title@L17:dot", "You can't use title"),
            ("safe@L16:dot", "You can't use safe"),
        ],
        ..PROGRAM
    },
    Program {
        id: "cow_to_mut_in_loop",
        must_contain: &[
            ("shown@L6:dot", "The Borrowed payload of shown receives an immutable reference to **name"),
        ],
        lines: &[Usable("shown", 6, 10), Usable("names", 11, 12), Notch("names", 13)],
        ..PROGRAM
    },
    Program {
        id: "drops_early_return",
        must_contain: &[
            ("lock@L15:dot", "When code != 42, lock goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("lock", 20), Notch("inner", 20)],
        ..PROGRAM
    },
    Program {
        id: "drops_guard_with_break",
        note: "active is used after the loop",
        must_contain: &[
            ("active@L17-18:line", "You can't move active, assign to it or borrow it mutably"),
            ("counter@L19:dot", "counter goes out of scope. Its resource is dropped"),
            ("counter@L22:dot", "counter goes out of scope. Its resource is dropped"),
        ],
        lines: &[Leads("active", 19, 23)],
        ..PROGRAM
    },
    Program {
        id: "drops_partly_moved_pair",
        must_contain: &[
            ("pair@L20-22:line", "pair.left was moved out, so you can't use pair as a whole"),
        ],
        lines: &[Notch("left", 22), Notch("first", 22)],
        ..PROGRAM
    },
    Program {
        id: "drops_shadow_and_reassign",
        must_contain: &[
            ("token@L12:dot", "Rust drops the old value in token before replacing it"),
        ],
        lines: &[Notch("token", 17), Notch("_kept", 17)],
        ..PROGRAM
    },
    Program {
        id: "drops_struct_fields",
        must_contain: &[
            ("shed@L18:dot", "You can't use shed"),
            ("house.front@L17:dot", "Rust drops the old value in house.front before replacing it. house.front now holds the new Door"),
        ],
        lines: &[Unusable("shed", 18, 20), Notch("back", 16)],
        ..PROGRAM
    },
    Program {
        id: "drops_tickets_in_vec",
        must_contain: &[
            ("ticket@L18:dot", "You can't use ticket"),
            ("desk.pinned@L18:dot", "Rust drops the old value in desk.pinned before replacing it"),
        ],
        lines: &[Unusable("ticket", 18, 19), Unusable("ticket", 20, 21)],
        ..PROGRAM
    },
    Program {
        id: "drops_timer_early_return",
        must_contain: &[
            ("inner@L16:dot", "You can't use inner"),
            ("inner@L16:dot", "inner's resource has moved into drop"),
        ],
        lines: &[Notch("timer", 12), Unusable("inner", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "drops_unless_sold",
        must_contain: &[
            ("ticket@L19:dot", "You can't use ticket"),
            ("ticket@L23:dot", "On each pass where (seat == 2) is false, ticket goes out of scope. Its resource is dropped"),
        ],
        lines: &[NoNotch("ticket", 19)],
        ..PROGRAM
    },
    Program {
        id: "dyn_biggest_in_guard",
        note: "a match guard calls a method on a dyn variable from outside its arm",
        must_contain: &[
            ("shape@L21:call", "where matching Some, area borrows **shape immutably."),
        ],
        ..PROGRAM
    },
    Program {
        id: "dyn_boxed_list_break",
        note: "`tasks` is used on L22, after the loop, so its line must not end at the `break`",
        must_contain: &[
            ("tasks@L16-17:line", "You can't move tasks, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("tasks", 16, 17), Notch("tasks", 22), NoStop("tasks", 18)],
        ..PROGRAM
    },
    Program {
        id: "dyn_boxed_list_consumed",
        must_contain: &[
            ("zoo@L18:dot", "zoo's resource has moved"),
        ],
        lines: &[Usable("zoo", 14, 17), Unusable("zoo", 18, 19), Notch("animal", 21)],
        ..PROGRAM
    },
    Program {
        id: "dyn_boxed_result",
        must_contain: &[
            ("name@L21:dot", "Any String it held was moved out, so nothing is dropped"),
            ("pet@L26:dot", "You can't use pet"),
        ],
        lines: &[NoNotch("name", 21)],
        ..PROGRAM
    },
    Program {
        id: "dyn_choose_logger",
        must_contain: &[
            ("memory@L20-22:line", "you can't use memory as a whole"),
            ("screen@L20-22:line", "you can't use screen as a whole"),
        ],
        lines: &[Usable("memory", 22, 23)],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_in_loop",
        must_contain: &[("c@L9:call", "On each pass, area borrows **c immutably.")],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_on_box",
        must_contain: &[("c@L8:call", "area borrows *c immutably.")],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_on_parameter",
        must_contain: &[("c@L6:call", "When 1 matches, area borrows **c immutably.")],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_on_ref",
        must_contain: &[("c@L9:call", "area reborrows *c immutably.")],
        ..PROGRAM
    },
    Program {
        id: "dyn_ref_chosen_in_branch",
        must_contain: &[
            ("cat@L23-24:line", "you can't move cat, change it or borrow it mutably"),
            ("cow>speaker@L23:arrow", "the immutable borrow of cow starts here"),
        ],
        lines: &[Usable("speaker", 23, 24), Usable("cow", 23, 24)],
        ..PROGRAM
    },
    Program {
        id: "dyn_ref_parameter_loop",
        must_contain: &[
            ("pens@L23-25:line", "You can't move pens, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("item", 17, 18), Usable("pens", 23, 24)],
        ..PROGRAM
    },
    Program {
        id: "enums_assign_star_self",
        must_contain: &[
            ("self@L11:dot", "In the New arm, Rust drops the old resource in *self, if any, before replacing the value."),
        ],
        lines: &[Unusable("self", 8, 10), Unusable("text", 11, 12), Usable("ticket", 17, 18)],
        must_not_contain: &[
            ("self@L11:dot", "Rust drops the old value in *self before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_consume_and_return_state",
        must_contain: &[
            ("items@L8:dot", "You can't use items"),
        ],
        lines: &[Usable("order", 19, 21), Notch("items", 13), Notch("order", 22)],
        ..PROGRAM
    },
    Program {
        id: "enums_door_mem_replace_guard",
        note: "`other` is bound on L15, only when its arm is taken; no line for the failed guard",
        must_contain: &[
            ("self.door@L13:dot", "The mutable borrow of self.door ends when replace returns"),
            ("other@L15:dot", "other's resource has moved"),
        ],
        // Right: told on L15.
        known_wrong: &[("other@L13:dot", "This provides the result of replace for other")],
        lines: &[Notch("house", 24)],
        known_wrong_lines: &[Forks("self.door", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "enums_match_ref_self_field",
        note: "`path` is bound by an arm: naming it on the row of the `match` is E0425",
        must_contain: &[
            ("token@L27:dot", "You can't use token"),
        ],
        lines: &[Usable("token", 26, 27), Unusable("token", 27, 29)],
        known_wrong_marks: &["path@L10:dot:static_lend+static_borrow"],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_before_move",
        must_contain: &[
            ("order>item@L11:arrow", "move from the Pending part of order to item"),
            ("order@L11:dot", "you can't use order as a whole"),
        ],
        lines: &[Usable("order", 7, 8), Dashed("order", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_filter",
        must_contain: &[
            ("shape@L13-15:branch_line", "The Named part of shape was moved out, so you can't use shape as a whole"),
            ("name@L14:dot", "You can't use name"),
        ],
        lines: &[Usable("shape", 9, 10), Unusable("shapes", 8, 18)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_in_condition",
        must_contain: &[
            ("shape@L10:dot", "r receives an immutable reference to the Circle part of *shape"),
        ],
        lines: &[Usable("shapes", 9, 10), Notch("shapes", 16)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_macro",
        must_contain: &[
            ("pet@L11-13:line", "was moved out, so you can't use pet as a whole"),
            ("name@L12:dot", "You can't use name"),
            ("rex@L16:dot", "You can't use rex"),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_mem_replace",
        must_contain: &[
            ("door@L9:dot", "The mutable borrow of door ends when replace returns"),
            ("before@L10-12:line", "was moved out, so you can't use before as a whole"),
            ("before@L12-14:line", "may have been moved out"),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_message_into_text",
        must_contain: &[
            ("msgs@L21:dot", "You can't use msgs"),
            ("m@L22:dot", "You can't use m"),
            ("text@L10:dot", "text's resource has moved"),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_nested_patterns",
        must_contain: &[
            ("s@L15-17:branch_line", "name in the Circle variant of s was moved out, so you can't use s as a whole"),
            ("shape@L13:dot", "You can't use shape"),
        ],
        lines: &[Unusable("shape", 13, 23), Unusable("other", 13, 23)],
        ..PROGRAM
    },
    Program {
        id: "enums_order_states",
        must_contain: &[
            ("self@L10:dot", "you can't use self as a whole"),
            ("self@L12:dot", "You can't use self"),
            ("order@L18:dot", "You can't use order"),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_replace_through_self",
        note: "Red and Green own nothing, so there is no old value to drop",
        must_contain: &[
            ("self@L12:dot", "mutable borrow of the Broken part of *self created for why ends when push returns"),
            ("self@L10:dot", "In the Red arm, *self gets a new value. It held Red, so there is nothing to drop."),
            ("self@L11:dot", "In the Green arm, *self gets a new value. It held Green, so there is nothing to drop."),
            ("light@L20:dot", "Rust drops the old resource in light, if any, before replacing the value."),
        ],
        must_not_contain: &[
            ("self@L10:dot", "Rust drops the old value in *self"),
            ("self@L11:dot", "Rust drops the old value in *self"),
            ("light@L20:dot", "Rust drops the old value in light before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_shape_area",
        note: "the article should be \"an\"",
        must_contain: &[
            ("s@L21:dot", "The immutable borrow of s ends when area returns"),
            ("t@L21:dot", "The immutable borrow of t ends when area returns"),
            ("total@L21:dot", "total now holds an f64."),
        ],
        lines: &[Notch("t", 23)],
        must_not_contain: &[("total@L21:dot", "holds a f64")],
        ..PROGRAM
    },
    Program {
        id: "enums_state_in_field",
        must_contain: &[
            ("main_street.seen@L27:dot", "The mutable borrow of main_street ends when tick returns"),
        ],
        lines: &[Usable("self.seen", 14, 15), Unusable("self.light", 20, 21), NoNotch("main_street", 31)],
        ..PROGRAM
    },
    Program {
        id: "generics_add_copy_points",
        must_contain: &[
            ("step@L21-22:line", "step owns its Point here. This value's type implements Copy"),
        ],
        lines: &[Usable("start", 20, 27), Usable("step", 21, 27), NoNotch("pos", 27)],
        ..PROGRAM
    },
    Program {
        id: "generics_associated_const",
        must_contain: &[
            ("tea@L27:dot", "You can't use tea"),
        ],
        lines: &[Unusable("tea", 27, 30), Notch("text", 30)],
        ..PROGRAM
    },
    Program {
        id: "generics_associated_type",
        must_contain: &[
            ("title@L24:dot", "You can't use title"),
            ("shelf@L24:dot", "The mutable borrow of shelf ends when fill returns"),
        ],
        lines: &[Unusable("title", 24, 26), Usable("shelf", 24, 26)],
        ..PROGRAM
    },
    Program {
        id: "generics_best_by_reference",
        note: "true of one outcome of the test only; the text does not say which",
        must_contain: &[
            ("words@L17-18:branch_line", "While the immutable borrow of words from L17 lasts, you can't move words, assign to it or borrow it mutably"),
            ("best@L8:dot", "When item > best, this value of best isn't used directly again."),
        ],
        lines: &[Usable("words", 18, 23), Usable("best", 6, 7)],
        must_not_contain: &[
            ("best@L8:dot", "On this path, there are no more direct uses of the current reference in best"),
        ],
        ..PROGRAM
    },
    Program {
        id: "generics_cage_release",
        note: "the path that binds `cat` and the one that returns are named alike (\"On this path\"); no path does both",
        must_contain: &[
            ("cage@L28:dot", "You can't use cage until you assign it a new value"),
            ("cat@L28:dot", "When cage.visits > 0, cat now owns a Cat."),
            ("cat@L28:dot", "When (cage.visits > 0) is false, execution leaves this scope without initializing cat"),
        ],
        lines: &[Unusable("cage", 28, 30), Usable("cage", 27, 28)],
        must_not_contain: &[
            ("cat@L28:dot", "On this path, execution leaves this scope without initializing cat"),
            ("cat@L28:dot", "On this path, cat now owns a Cat"),
        ],
        ..PROGRAM
    },
    Program {
        id: "generics_display_question",
        note: "the arrays are built there from constants; nothing is copied",
        must_contain: &[
            ("m@L16-18:line", "While the mutable borrow of the indexed element of m.rows in row from L16 lasts, you can't use m as a whole"),
            ("m.rows@L15:dot", "m.rows[1][1] receives a constant."),
        ],
        lines: &[Unusable("m", 16, 18), Unusable("row", 19, 21)],
        must_not_contain: &[("m.rows@L15:dot", "m.rows now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "generics_from_chain",
        must_contain: &[
            ("today@L19:dot", "You can't use today"),
            ("report@L20:dot", "Moving report.city out means you can't use report as a whole"),
        ],
        lines: &[Unusable("today", 19, 22), Unusable("report", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "generics_impl_iterator_borrows",
        must_contain: &[
            ("words@L8-9:line", "You can read words, but you can't move it, assign to it or borrow it mutably"),
            ("words@L14:dot", "words's resource has moved into drop"),
        ],
        lines: &[Usable("words", 8, 9), Unusable("words", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "generics_impl_trait_consumes",
        must_contain: &[
            ("guest@L18:dot", "You can't use guest"),
            ("line@L13:dot", "You can't use line"),
            ("line@L20:dot", "drops line only if it still holds a value"),
        ],
        ..PROGRAM
    },
    Program {
        id: "generics_impl_trait_counter",
        must_contain: &[
            ("text@L9:dot", "You can't use text"),
        ],
        lines: &[Notch("word", 21), Notch("line", 21)],
        ..PROGRAM
    },
    Program {
        id: "generics_keep_or",
        must_contain: &[
            ("fallback@L6:dot", "drops fallback only if it still holds a value"),
            ("name@L15:dot", "You can't use name"),
        ],
        lines: &[NoNotch("fallback", 6)],
        ..PROGRAM
    },
    Program {
        id: "generics_largest_copy",
        lines: &[Notch("ages", 18), Usable("ages", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "generics_negate_copy",
        must_contain: &[
            ("paid@L25:dot", "The immutable borrow of paid ends when sub returns"),
        ],
        lines: &[Usable("price", 23, 28), Usable("change", 26, 28), NoNotch("change", 28)],
        ..PROGRAM
    },
    Program {
        id: "generics_pair_into_larger",
        must_contain: &[
            ("names@L21:dot", "You can't use names until you assign it a new value"),
            ("numbers@L23:dot", "You can't use numbers"),
        ],
        lines: &[Usable("names", 19, 21), Unusable("names", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "generics_sorted_pair",
        must_contain: &[
            ("pair@L17:dot", "You can't use pair"),
        ],
        lines: &[Notch("a", 20), Notch("b", 20)],
        ..PROGRAM
    },
    Program {
        id: "generics_stack_limit",
        must_contain: &[
            ("stack@L17-18:branch_line", "While the mutable borrow of stack from L17 lasts, you can't use stack directly"),
            ("item@L10:dot", "You can't use item"),
        ],
        lines: &[Unusable("item", 10, 13), Usable("stack", 19, 20)],
        ..PROGRAM
    },
    Program {
        id: "iter_all_or_give_back",
        must_contain: &[
            ("crates@L7:dot", "The immutable borrow of crates ends when all returns"),
            ("crates@L8:dot", "crates's resource has moved"),
        ],
        lines: &[Notch("crates", 11), Notch("crates₂", 20)],
        ..PROGRAM
    },
    Program {
        id: "iter_any_early_return",
        must_contain: &[
            ("scores@L2:dot", "The immutable borrow of scores ends when any returns"),
            ("scores>caller@L5:arrow", "move from scores to the return value"),
        ],
        lines: &[Usable("scores", 2, 3), Notch("scores", 3)],
        ..PROGRAM
    },
    Program {
        id: "iter_any_in_loop",
        must_contain: &[
            ("guest@L4:dot", "the closure borrows guest immutably"),
            ("banned@L4:dot", "The immutable borrow of banned ends when any returns"),
        ],
        lines: &[Usable("banned", 4, 5), NoStop("banned", 6)],
        ..PROGRAM
    },
    Program {
        id: "iter_boxed_by_direction",
        note: "one end of the borrow, told twice, as the checker's work and not as Rust's rule",
        must_contain: &[
            ("walk@L9:dot", "walk's resource has moved into enumerate"),
            ("steps@L7-8:line", "you can't move steps, change it or borrow it mutably"),
        ],
        // Right: "After the loop, the immutable borrow of steps ends here."
        known_wrong: &[("steps@L11:dot", "the checker stops tracking a possible immutable borrow of steps here. The checker stops tracking")],
        lines: &[Usable("steps", 11, 14), Unusable("walk", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "iter_by_ref_header",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass",
        must_contain: &[
            ("lines@L5-7:line", "lines is mutably borrowed"),
            ("lines@L8:dot", "lines moves into the for loop"),
        ],
        // Right: "On each pass, line now holds …" and "After the loop, …"
        known_wrong: &[
            ("line@L8:dot", "When this iterator yields an item after another ends"),
            ("headers@L11:dot", "After both iterators run out"),
        ],
        lines: &[Unusable("lines", 5, 7), Usable("letter", 3, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_collect_result",
        note: "the closure returns parse's result, not parse_all",
        must_contain: &[
            ("numbers@L3:dot", "You can't use numbers"),
            ("result@L12-13:line", "was moved out, so you can't use result as a whole"),
            ("result@L14-15:line", "may have been moved out"),
            ("parse>caller@L2:arrow", "The call to parse supplies the closure's return value."),
        ],
        must_not_contain: &[
            ("parse>caller@L2:arrow", "this function's return value"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_countdown_consumed",
        must_contain: &[
            ("launch@L18:dot", "You can't use launch until reassigned"),
            ("launch.left@L16:dot", "The mutable borrow of launch ends when next returns"),
        ],
        lines: &[Usable("self.left", 9, 12), Unusable("launch", 18, 26)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_first_two",
        must_contain: &[
            ("deck@L6-8:line", "You can't use it directly here"),
            ("deck@L8:dot", "the mutable borrow of deck ends here"),
        ],
        lines: &[Unusable("deck", 6, 7), Usable("deck", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_held",
        must_contain: &[
            ("letters@L3-5:line", "You can't use letters directly here"),
            ("taken@L5:dot", "You can't use taken"),
            ("kept@L9-11:line", "may have been moved out"),
        ],
        lines: &[NoNotch("kept", 11)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_loop_moves",
        must_contain: &[
            ("inbox@L4-5:line", "You can't use it directly here"),
            ("mail@L8:dot", "mail's resource has moved into push"),
        ],
        lines: &[Unusable("inbox", 4, 6), Unusable("mail", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_with_break",
        must_contain: &[
            ("line@L6-7:line", "You can't use it directly here"),
            ("line@L8-9:line", "You can't use it directly here"),
            ("line@L11:dot", "The mutable borrow of line ends here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_enumerate_find_index",
        must_contain: &[
            ("item@L3:dot", "The immutable borrow of item ends when the comparison item == wanted finishes"),
        ],
        lines: &[Usable("items", 12, 18), Notch("cup", 16), Notch("items", 18)],
        ..PROGRAM
    },
    Program {
        id: "iter_fibonacci_break",
        note: "the tuple is built there from constants; nothing is copied",
        must_contain: &[
            ("fib@L14:dot", "You can't use fib"),
            ("fib.pair@L13:dot", "fib.pair now holds a tuple."),
        ],
        lines: &[Unusable("fib", 14, 24), NoStop("evens", 20)],
        must_not_contain: &[("fib.pair@L13:dot", "fib.pair now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "iter_filter_map_keeps_bad",
        must_contain: &[
            ("bad@L14-16:line", "You can't use bad after the move on L15"),
            ("bad@L13:dot", "The mutable borrow of bad ends when collect returns"),
        ],
        lines: &[Usable("input", 3, 15), Unusable("input", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "iter_filter_with_capture",
        must_contain: &[
            ("mine@L16-17:line", "mine is borrowed immutably through styles. This borrow allows reads and calls through &mine. You can't move mine, assign to it or borrow it mutably"),
            ("styles@L18-20:line", "styles owns its Vec. You can't use styles after the move on L18. That would keep mine immutably borrowed across the move"),
        ],
        lines: &[Unusable("shoes", 15, 21), Unusable("mine", 18, 21)],
        ..PROGRAM
    },
    Program {
        id: "iter_find_mut_or_push",
        note: "the closure returns and finishes here, not add",
        must_contain: &[
            ("items@L8-9:line", "you can't use *items through items"),
            ("found@L11-12:line", "may have been moved out"),
            ("eq>caller@L7:arrow", "The call to eq supplies the closure's return value."),
            ("item@L7:dot", "the closure has finished using parameter item directly."),
        ],
        must_not_contain: &[
            ("eq>caller@L7:arrow", "this function's return value"),
            ("item@L7:dot", "the function has finished using parameter item"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_first_error_wins",
        note: "`map_err` gets the Result that `parse` returned; there is no result \"for **entry\"",
        must_contain: &[
            ("hours@L2:dot", "When ? succeeds, the value extracted by ? moves to hours"),
            ("entries@L12:dot", "The immutable borrow of entries ends when total_minutes returns"),
        ],
        // Right: "map_err takes ownership of parse's result."
        known_wrong: &[("entry@L4:call", "map_err takes ownership of parse's result for **entry")],
        lines: &[Notch("hours", 8), Usable("entries", 11, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_flat_map_teams",
        note: "the inner closure's parameter `name` is printed over the line of `teams`",
        must_contain: &[
            ("teams@L4-7:line", "While the immutable borrow of teams from L4 lasts, you can't move teams"),
            ("teams@L7:dot", "The immutable borrow of teams ends when collect returns"),
        ],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("teams", 7, 13), Notch("players", 13)],
        known_wrong_lines: &[HeaderClear("name")],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_longest_word",
        note: "`best` is the closure's parameter; `longest` goes on",
        must_contain: &[
            ("text@L9-11:line", "text is borrowed immutably through words. You can read text, but can't move it, assign to it or borrow it mutably"),
            ("text@L11-12:line", "text is borrowed immutably through top. You can read text, but can't move it, assign to it or borrow it mutably"),
            ("best@L4:dot", "Parameter best goes out of scope when the closure returns."),
        ],
        lines: &[Unusable("words", 11, 18)],
        must_not_contain: &[
            ("best@L4:dot", "goes out of scope when the function returns"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_page_owned",
        must_contain: &[
            ("header@L5:dot", "header's resource has moved into fold"),
            ("lines@L12:dot", "The immutable borrow of lines ends when fold returns"),
        ],
        lines: &[Unusable("header", 5, 15), Usable("lines", 5, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_string_in_loop",
        must_contain: &[
            ("text>caller@L6:arrow", "Move from text to the return value"),
            ("lines@L3-9:line", "You can read lines, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Notch("joined", 9), Usable("lines", 3, 4)],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_then_branch",
        must_contain: &[
            ("prices@L3:dot", "The immutable borrow of prices ends when fold returns"),
            ("price@L3:dot", "price receives an immutable reference"),
        ],
        lines: &[Usable("prices", 3, 5), Notch("prices", 6)],
        ..PROGRAM
    },
    Program {
        id: "iter_for_each_builds_line",
        must_contain: &[
            ("line@L8:dot", "The mutable borrow of line ends when for_each returns"),
            ("guests@L8:dot", "The immutable borrow of guests ends when for_each returns"),
        ],
        lines: &[Usable("line", 8, 12), Usable("min", 3, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_held_while_pushing",
        note: "`done` holds references into `queue`: after the move on L14 a read of `done` is E0505",
        must_contain: &[
            ("queue@L4-5:line", "queue is borrowed immutably through tasks. You can read queue, but can't move it, assign to it or borrow it mutably"),
            ("tasks@L10:dot", "You can't use tasks until reassigned"),
        ],
        lines: &[Unusable("queue", 14, 16)],
        known_wrong_lines: &[Unusable("done", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "iter_into_iter_break",
        note: "found is used after the loop",
        must_contain: &[
            ("files@L4:dot", "You can't use files"),
            ("file@L6:dot", "You can't use file"),
            ("file@L10:dot", "file goes out of scope. Its resource is dropped"),
        ],
        lines: &[NoStop("found", 7)],
        ..PROGRAM
    },
    Program {
        id: "iter_into_iter_for_struct",
        must_contain: &[
            ("mix@L20-22:line", "mix is borrowed immutably. This borrow allows reads and calls through &mix. You can't move mix, assign to it or borrow it mutably"),
            ("mix@L24:dot", "You can't use mix"),
        ],
        lines: &[Unusable("mix", 24, 30), Unusable("song", 26, 27)],
        ..PROGRAM
    },
    Program {
        id: "iter_lazy_map_with_break",
        must_contain: &[
            ("calls@L9:dot", "When value > 4, the mutable borrow of calls ends here"),
            ("doubled@L8:dot", "doubled's value has moved"),
        ],
        lines: &[Unusable("calls", 7, 9), Usable("calls", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_list_by_reference",
        note: "the field is built from a fresh reference; nothing is copied",
        must_contain: &[
            ("train@L19-20:line", "train is borrowed immutably through cars. This borrow allows reads and calls through &train. You can't move train, assign to it or borrow it mutably"),
            ("cars@L20:dot", "You can't use cars"),
            ("cars.at@L19:dot", "The Some payload of cars.at receives an immutable reference to train."),
        ],
        lines: &[Unusable("tail", 18, 24)],
        must_not_contain: &[("cars.at@L19:dot", "cars.at now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "iter_loop_over_borrow",
        must_contain: &[("playlist@L11:dot", "After the loop, the immutable borrow of playlist ends here")],
        lines: &[Usable("playlist", 3, 13), Notch("playlist", 13)],
        ..PROGRAM
    },
    Program {
        id: "iter_map_filter_held",
        note: "the closure returns the product, not main",
        must_contain: &[
            ("warm@L4:dot", "You can't use warm"),
            ("temps@L5-7:line", "can't move it, assign to it or borrow it mutably"),
            ("doubled@L7-10:line", "You can't use doubled after push on L8"),
            ("*>caller@L5:arrow", "The call to mul supplies the closure's return value."),
        ],
        must_not_contain: &[("*>caller@L5:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "iter_max_by_key_let_else",
        must_contain: &[
            ("people@L16:dot", "the immutable borrow of people ends when the call in println! returns"),
            ("people@L12:dot", "When Rust matches None, the immutable borrow of people ends here"),
        ],
        lines: &[Notch("people", 14), Notch("people", 19)],
        ..PROGRAM
    },
    Program {
        id: "iter_max_min_fold",
        note: "the closure returns len's result, not main",
        must_contain: &[
            ("words@L4-5:line", "can't move, reassign or mutably borrow it"),
            ("longest@L8-12:line", "You can't use longest after the move on L10"),
            ("words@L10:dot", "You can't use words after this"),
            ("len>caller@L3:arrow", "The call to len supplies the closure's return value."),
        ],
        must_not_contain: &[("len>caller@L3:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "iter_mut_first_then_rest",
        must_contain: &[
            ("lamps@L4-6:line", "lamps is mutably borrowed through each"),
            ("each@L7:dot", "each moves into the for loop"),
        ],
        lines: &[Unusable("lamps", 3, 9), Usable("lamps", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_mut_names_in_pattern",
        must_contain: &[
            ("name@L7:dot", "to_uppercase borrows name immutably"),
            ("name@L10:dot", "The immutable borrow of name ends when the call in format! returns"),
        ],
        lines: &[Notch("name", 7), Notch("name", 11)],
        ..PROGRAM
    },
    Program {
        id: "iter_next_if_digits",
        must_contain: &[
            ("letters@L8:dot", "letters's value has moved into collect"),
            ("text@L8:dot", "the immutable borrow of text ends when collect returns"),
        ],
        lines: &[Usable("text", 3, 10), Unusable("text", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_next_then_into_iter",
        must_contain: &[
            ("names@L3-5:line", "can't move it, assign to it or borrow it mutably"),
            ("names@L5-7:line", "can't move, reassign or mutably borrow it"),
            ("names@L9:dot", "names's resource has moved into into_iter"),
            ("first@L9-12:line", "You can't use first after the move on L9"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_own_next_method",
        must_contain: &[
            ("labels@L18-21:line", "labels is borrowed immutably. You can read labels, but you can't move it, assign to it or borrow it mutably"),
            ("countdown@L21:dot", "You can't use countdown until reassigned"),
        ],
        lines: &[Usable("self.left", 9, 12), Unusable("countdown", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "iter_own_pairs",
        must_contain: &[
            ("words@L16-17:line", "words is borrowed immutably. You can read words, but you can't move it, assign to it or borrow it mutably"),
            ("pairs@L21-24:line", "pairs owns its Pairs. You can't use pairs after push on L22. That would keep words immutably borrowed across the call"),
        ],
        lines: &[Unusable("joined", 22, 24), Unusable("pairs", 22, 24)],
        ..PROGRAM
    },
    Program {
        id: "iter_pairs_by_reference",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `name` is still used below",
        must_contain: &[
            ("best@L11:dot", "best now holds an immutable reference"),
            ("players@L13:dot", "the immutable borrow of players ends when the call in println! returns"),
        ],
        // Right: which pass's `name` is meant.
        known_wrong: &[("name@L9:dot", "where present, the immutable borrow of *name ends here")],
        lines: &[Usable("players", 3, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_partition_early_return",
        must_contain: &[
            ("people@L3:dot", "You can't use people"),
            ("adults@L7:dot", "When kids.is_empty() is true, adults goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("adults", 7), Notch("adults", 10)],
        ..PROGRAM
    },
    Program {
        id: "iter_paused_then_counted",
        must_contain: &[
            ("reading@L10:dot", "reading's value has moved into count"),
            ("chapters@L10:dot", "The immutable borrow of chapters ends when count returns"),
        ],
        lines: &[Usable("reading", 7, 10), Usable("chapters", 10, 13)],
        ..PROGRAM
    },
    Program {
        id: "iter_peek_break",
        note: "peek() hands out a reference into `chars`; the borrow ends when `next` was last read",
        must_contain: &[
            ("chars@L4-5:branch_line", "you can't use chars directly"),
        ],
        lines: &[Usable("chars", 2, 4), Usable("chars", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "iter_peek_for_comma",
        note: "true, but it names no test: `iter.next()` gives None or Some",
        must_contain: &[
            ("iter@L10-14:line", "You can't use iter after truncate on L12"),
            ("fruit@L6:dot", "this is the last direct use of the reference in fruit"),
        ],
        // Right: "When iter.next() returns None, the immutable borrow of fruits ends here."
        known_wrong: &[("fruits@L10:dot", "The immutable borrow of fruits ends for None and continues for Some")],
        lines: &[Usable("fruits", 10, 14), Unusable("iter", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "iter_peekable_digits",
        note: "`next` is read again on L12 when the test is false; the text doesn't say which outcome it means",
        must_contain: &[
            ("input@L3-5:line", "input is borrowed immutably through chars. You can read input, but can't move it, assign to it or borrow it mutably"),
            ("chars@L8-9:branch_line", "While the mutable borrow of chars from L8 lasts, you can't use chars directly"),
            ("next@L9:dot", "When next.is_ascii_digit() is false, this value of next isn't used directly again."),
        ],
        lines: &[Unusable("number", 15, 16)],
        must_not_contain: &[
            ("next@L9:dot", "On this path, there are no more direct uses of the current reference in next"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_peekable_runs",
        must_contain: &[
            ("digits@L5-7:line", "can't move it, assign to it or borrow it mutably"),
            ("digits@L14:dot", "You can't use digits"),
            ("runs@L13-15:line", "You can't use runs after the move on L14"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_return_into_iter",
        must_contain: &[
            ("squares@L9:dot", "squares's resource has moved into into_iter"),
            ("square@L16:dot", "the immutable borrow of square ends when the call in println! returns"),
        ],
        lines: &[Unusable("squares", 9, 10), Usable("sum", 13, 22)],
        ..PROGRAM
    },
    Program {
        id: "iter_returned_filter",
        note: "`filter` gets the iterator that `iter` returned; there is no result \"for *names\"",
        must_contain: &[
            ("names@L12:dot", "The immutable borrow of names ends when drop returns"),
            ("first@L11-15:line", "You can't use first after clear on L13"),
        ],
        // Right: "filter takes ownership of the iterator."
        known_wrong: &[("names@L2:call", "filter takes ownership of iter's result for *names")],
        lines: &[Usable("names", 12, 15), Unusable("found", 12, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_rev_take_collect",
        must_contain: &[
            ("log@L3-4:line", "can't move it, assign to it or borrow it mutably"),
            ("newest@L8:dot", "You can't use newest"),
            ("recent@L7-11:line", "You can't use recent after push on L8"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_shortest_from_first",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `word` is still used below",
        must_contain: &[
            ("words@L12:dot", "After the loop, the immutable borrow of words ends here"),
            ("word@L10:dot", "The immutable borrow of **word ends when add_assign returns"),
        ],
        // Right: which pass's `word` is meant.
        known_wrong: &[("word@L7:dot", "the immutable borrow of **word ends here if present")],
        lines: &[Usable("words", 3, 14)],
        ..PROGRAM
    },
    Program {
        id: "iter_take_while_captures",
        note: "`cost` is the closure's parameter; `main` goes on",
        must_contain: &[
            ("budget@L10:dot", "The mutable borrow of budget ends when collect returns"),
            ("cost@L9:dot", "Parameter cost goes out of scope when the closure returns."),
        ],
        lines: &[Usable("budget", 11, 12), Usable("costs", 2, 16)],
        must_not_contain: &[
            ("cost@L9:dot", "goes out of scope when the function returns"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_zip_by_hand",
        note: "`last` keeps a reference into `names`, so a read after the move on L13 is E0505; `count` gets the iterator, not a result \"for names\"",
        must_contain: &[
            ("seats@L4:dot", "seats's resource has moved into zip"),
            ("pairs@L12-15:line", "You can't use pairs after the move on L13"),
        ],
        // Right: "You can't use last after the move on L13", and "count takes ownership of the iterator."
        known_wrong: &[
            ("last@L12-15:line", "last still holds a value."),
            ("names@L13:dot", "count takes ownership of into_iter's result for names"),
        ],
        lines: &[Unusable("seats", 4, 15), Unusable("names", 13, 15)],
        known_wrong_lines: &[Unusable("last", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_zip_mut_with_continue",
        must_contain: &[
            ("totals@L4-5:line", "You can't use it directly here"),
            ("bonus@L4-5:line", "you can't move it, assign to it or borrow it mutably"),
            ("totals@L6-7:line", "You can't use it directly here"),
            ("totals@L9:dot", "After the loop, the mutable borrow of totals ends here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_zip_scores_best",
        must_contain: &[
            ("names@L5-7:line", "While the immutable borrow of names from L5 lasts, you can't move names, change it or borrow it mutably"),
            ("scores@L5-7:line", "scores is mutably borrowed. You can't use it directly here"),
        ],
        lines: &[Usable("scores", 11, 12), Usable("names", 11, 16)],
        ..PROGRAM
    },
    Program {
        id: "jumps_break_block_value",
        must_contain: &[
            ("nick@L6:dot", "You can't use nick"),
            ("name@L12-14:line", "may have been moved out on an earlier path"),
            ("nick@L12-14:line", "may have been moved out on an earlier path"),
        ],
        lines: &[NoNotch("name", 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_break_outer",
        note: "grid is an array that is still held after the loop",
        must_contain: &[
            ("grid@L6:dot", "the immutable borrow of grid ends here"),
            ("grid@L12:dot", "the immutable borrow of grid ends here"),
        ],
        known_wrong_lines: &[NoStop("grid", 8)],
        ..PROGRAM
    },
    Program {
        id: "jumps_break_with_value",
        must_contain: &[
            ("w@L10:dot", "You can't use w"),
            ("long@L7:dot", "long owns a String once the let ends on L13"),
            ("long@L10:dot", "long holds a String moved from w once the let ends on L13"),
        ],
        lines: &[Usable("words", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_continue_outer",
        must_contain: &[
            ("row@L5-6:line", "you can't move it, assign to it or borrow it mutably"),
            ("row@L9-10:line", "you can't move row, change it or borrow it mutably"),
            ("row@L11:dot", "You can't use row"),
        ],
        ..PROGRAM
    },
    Program {
        id: "jumps_drain_with_limit",
        must_contain: &[
            ("mail@L12:dot", "mail's resource has moved into push"),
            ("inbox@L14:dot", "The immutable borrow of inbox ends when len returns"),
        ],
        lines: &[Notch("mail", 6), Notch("mail", 10)],
        ..PROGRAM
    },
    Program {
        id: "jumps_inner_loop_gives_value",
        must_contain: &[
            ("word@L10:dot", "Rust drops the old value in word before replacing it"),
            ("word@L8:dot", "word's resource has moved to grown"),
        ],
        lines: &[Notch("word", 10), NoNotch("word", 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_block_moves",
        must_contain: &[
            ("fallback@L12-14:line", "fallback may have been moved out on an earlier path, so you can't read it here"),
            ("config@L8-9:branch_line", "While the immutable borrow of config from L8 lasts, you can't move config, change it or borrow it mutably"),
        ],
        lines: &[Usable("config", 12, 14), Usable("color", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_block_moves_in_loop",
        note: "on the Ok path `input` is held at `break 'check`, and dropped on L14",
        must_contain: &[
            ("input@L10:dot", "input's resource has moved into push"),
            ("input@L13-14:line", "input may have been moved out on an earlier path"),
        ],
        lines: &[Dashed("input", 13, 14)],
        known_wrong_lines: &[Leads("input", 7, 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_continue_owned",
        must_contain: &[
            ("mails@L5:dot", "You can't use mails"),
            ("mail@L12:dot", "You can't use mail"),
        ],
        lines: &[Usable("mail", 5, 6), Unusable("mail", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_find",
        must_contain: &[
            ("shelves@L5-6:line", "shelves is borrowed immutably. You can read shelves, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("place", 8, 9), NoStop("place", 9), Usable("shelves", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_leaves_game",
        must_contain: &[
            ("log@L7:dot", "push_str borrows log mutably (requires mut on log) until the call returns"),
        ],
        lines: &[NoStop("log", 9), NoStop("lives", 9), Notch("rolls", 16)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_loop_gives_owned",
        note: "L11 is reached only when the test is false; the pass that breaks leaves `tree`'s scope on L9",
        must_contain: &[
            ("rows@L9:dot", "the immutable borrow of rows ends when to_string returns"),
            ("found@L13:dot", "found owns a String once the let ends on L14"),
        ],
        // Right: that sentence at the `break` on L9.
        known_wrong: &[("tree@L11:dot", "In the if tree.starts_with('o') branch, tree goes out of scope")],
        lines: &[Usable("rows", 14, 17), Dashed("found", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_value_in_if_let",
        lines: &[Usable("config", 8, 10), Notch("config", 10), Notch("color", 10), NoStop("config", 5)],
        ..PROGRAM
    },
    Program {
        id: "jumps_labeled_block_literal",
        note: "`found` has its value from L9 on, but its line starts later",
        lines: &[Usable("found", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "jumps_labeled_block_value",
        note: "`count` has its value from L12 on, but its line starts at L13",
        must_contain: &[
            ("stock@L5-6:line", "stock is borrowed immutably. You can read stock, but you can't move it, assign to it or borrow it mutably"),
            ("stock@L8-9:line", "While the immutable borrow of stock from L5 lasts, you can't move stock, change it or borrow it mutably"),
        ],
        lines: &[Usable("stock", 5, 6), Usable("count", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_as_argument",
        must_contain: &[
            ("name@L9:dot", "name receives the String in the result of pop"),
            ("winner@L3:dot", "Its resource is dropped"),
        ],
        lines: &[Notch("other", 10), Usable("queue", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_gives_option",
        must_contain: &[
            ("ticket@L8:dot", "ticket's resource has moved"),
            ("vip@L13:dot", "moving the String in vip out means you can't use vip as a whole"),
        ],
        lines: &[Notch("ticket", 11), Usable("tickets", 11, 17)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_gives_reference",
        must_contain: &[
            ("names@L13-14:line", "you can't move names, change it or borrow it mutably"),
            ("first_long@L15-18:line", "You can't use first_long after push on L16"),
        ],
        lines: &[Usable("names", 15, 18), Unusable("first_long", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_gives_tuple",
        note: "`text` and `count` are the first variables of these names, so nothing is shadowed",
        must_contain: &[
            ("line@L8:dot", "You can't use line until you assign it a new value"),
            ("line@L12:dot", "This write runs no destructor for line"),
        ],
        // Right: "text has no value yet", as for a plain `let`.
        known_wrong: &[
            ("text@L8-10:line", "The new text isn't in scope until its let ends"),
            ("count@L8-10:line", "The new count isn't in scope until its let ends"),
        ],
        lines: &[Unusable("line", 10, 12), NoNotch("line", 12)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_match_state",
        note: "`mode` is written where the arms join, and the `Done` arm never writes it",
        must_contain: &[
            ("mode@L16-17:line", "The Done part of mode was moved out, so you can't use mode as a whole"),
            ("mode@L9:dot", "When Rust matches Work, this test copies left in the Work variant of mode."),
        ],
        lines: &[Usable("mode", 7, 8), Usable("mode", 14, 15)],
        must_not_contain: &[("mode@L9:dot", "mode now holds a Mode")],
        ..PROGRAM
    },
    Program {
        id: "jumps_match_guard_break",
        must_contain: &[
            ("bids@L6-8:line", "You can read bids, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("chosen", 5, 7), Usable("chosen", 11, 12), NoStop("chosen", 8)],
        ..PROGRAM
    },
    Program {
        id: "jumps_retry_loop",
        must_contain: &[
            ("text@L9:dot", "You can't use text"),
            ("log@L11:dot", "the mutable borrow of log ends when push_str returns"),
        ],
        lines: &[Usable("log", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_retry_message",
        must_contain: &[
            ("returned@L12:dot", "You can't use returned"),
        ],
        lines: &[Usable("message", 12, 13), Usable("attempt", 15, 17), Unusable("returned", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_return_from_nested_loops",
        must_contain: &[
            ("group@L3:dot", "You can't use group"),
            ("word@L5:dot", "You can't use word"),
        ],
        lines: &[Usable("word", 3, 5), Unusable("groups", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_return_owned_from_nested_loop",
        note: "`enumerate` gets the iterator that `into_iter` returned; there is no result \"for names\"",
        must_contain: &[
            ("name@L9:dot", "name's resource has moved"),
            ("name@L7:dot", "When the loop on L3 runs out of items, the immutable borrow of name ends here"),
        ],
        // Right: "enumerate takes ownership of the iterator."
        known_wrong: &[("names@L2:dot", "enumerate takes ownership of into_iter's result for names")],
        lines: &[Notch("name", 5), Unusable("names", 2, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_assign_before_break",
        note: "each `break` takes `verdict` to the end of the loop, but no line leads there",
        must_contain: &[
            ("verdict@L9:dot", "verdict receives the result of String::from"),
            ("verdict@L14:dot", "verdict receives the result of format!"),
        ],
        lines: &[Unusable("verdict", 7, 9), Usable("verdict", 17, 19)],
        known_wrong_lines: &[Leads("verdict", 9, 17), Leads("verdict", 14, 17)],
        ..PROGRAM
    },
    Program {
        id: "lets_assign_in_every_arm",
        must_contain: &[
            ("grade@L9:dot", "On this path, grade now owns a String"),
            ("grade@L14:dot", "grade's resource has moved"),
        ],
        lines: &[Usable("grade", 12, 14), Unusable("grade", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "lets_assign_or_leave",
        note: "`map_err` gets the Result that `parse` returned; there is no result \"for *digits\"",
        must_contain: &[
            ("number@L5:dot", "number receives the success value from ?"),
            ("row@L7:dot", "The immutable borrow of row ends when the call in format! returns"),
        ],
        // Right: "map_err takes ownership of parse's result."
        known_wrong: &[("digits@L5:call", "map_err takes ownership of parse's result for *digits")],
        lines: &[Usable("number", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_block_value_borrow",
        note: "the borrow is from L4, the variable from L2; two \"from\" in a row name neither",
        must_contain: &[
            ("words@L14:dot", "You can't use words"),
            ("first@L6:dot", "The immutable reborrow through first ends when len returns"),
            ("words@L6-12:line", "While L4's immutable borrow of words from L2 lasts"),
        ],
        lines: &[Unusable("longest", 14, 19)],
        must_not_contain: &[("words@L6-12:line", "words from L2 from L4")],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_borrow_and_copy",
        note: "the payload of form.age is a constant; nothing is copied",
        must_contain: &[
            ("form.name@L10-11:line", "you can't move form.name, change it or borrow it mutably"),
            ("form@L15-17:line", "form.name was moved out, so you can't use form as a whole"),
            ("form.age@L6:dot", "form.age now holds a value of type Option. Its Some payload is the constant written here."),
        ],
        must_not_contain: &[("form.age@L6:dot", "form.age now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_borrow_ends_by_test",
        note: "when the second test fails the borrow ends on L4, not L3: a push between L3 and L4 is E0502",
        must_contain: &[
            ("lines@L3:dot", "When Rust matches None, the immutable borrow of lines ends here"),
        ],
        // Right: told on L4, and on L5 for the third test.
        known_wrong: &[("lines@L3:dot", "When matching Some then None, the immutable borrow of lines ends here")],
        lines: &[Usable("lines", 7, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_borrow_then_push",
        note: "when the second test fails the borrow ends on L4, not L3: a push between L3 and L4 is E0502. No line \
            leaves the chain at L4 or L5",
        must_contain: &[
            ("lines@L7:dot", "the immutable borrow of lines ends when to_uppercase returns"),
            ("lines@L4-6:line", "While the immutable borrow of lines from L3 lasts, you can't move lines, change it or borrow it mutably"),
        ],
        // Right: told on L4, and on L5 for the third test.
        known_wrong: &[("lines@L3:dot", "When matching Some then None, the immutable borrow of lines ends here")],
        lines: &[Usable("lines", 7, 12)],
        known_wrong_lines: &[Forks("lines", 4, 7), Forks("lines", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_drops_payload",
        note: "after drop(w) nothing is left to drop at the brace, so the notch is not for every arrival",
        must_contain: &[
            ("w@L6:dot", "w's resource has moved into drop"),
            ("w@L7:dot", "(w.len() > 1) is false, w goes out of scope. Its resource is dropped"),
        ],
        lines: &[NoNotch("word", 8)],
        known_wrong_lines: &[NoNotch("w", 7)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_in_else_if",
        note: "on the lane that skips the else-if branch, L6-7 is reached only when `answer` is Ok: nothing was moved; no line leaves the chain where a later test fails",
        must_contain: &[
            ("problem@L9:dot", "problem's resource has moved"),
            ("answer@L12-13:line", "The Err part of answer may have been moved out"),
        ],
        // Right: "answer owns its Result." until the failed test joins on L7.
        known_wrong: &[("answer@L6-8:line", "The Err part of answer may have been moved out")],
        lines: &[Dashed("answer", 12, 13)],
        known_wrong_lines: &[Forks("answer", 3, 6)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_moves_before_test",
        note: "on the lane that skips the branch, L4-5 is reached only when `coupon` is None: nothing was moved",
        must_contain: &[
            ("coupon@L10-13:line", "The String in coupon may have been moved out"),
            ("code@L8:dot", "When matching Some and (total > 50) is false, code goes out of scope. Its resource is dropped"),
        ],
        // Right: "coupon owns its Option.", with a solid line, until the failed test joins on L5.
        known_wrong: &[("coupon@L4-5:line", "The String in coupon may have been moved out")],
        lines: &[Dashed("coupon", 10, 13), NoNotch("coupon", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_moves_payload",
        note: "after push(task) nothing is left to drop on L13",
        must_contain: &[
            ("task@L12:dot", "task's resource has moved into push"),
            ("task@L9:dot", "the immutable borrow of task ends when ne returns"),
        ],
        known_wrong_lines: &[NoNotch("task", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_none_moves_nothing",
        note: "on the lane that skips the branch, L4-5 is reached only when `coupon` is None: nothing was moved",
        must_contain: &[
            ("coupon@L4:dot", "When Rust matches Some, moving the String in coupon out means you can't use coupon as a whole"),
        ],
        // Right: "coupon owns its Option.", with a solid line, until the failed test joins on L5.
        known_wrong: &[("coupon@L4-5:line", "The String in coupon may have been moved out")],
        lines: &[Notch("code", 8), NoNotch("coupon", 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_on_ref_vec",
        must_contain: &[
            ("view@L5:call", "When Rust matches Some, len reborrows *view immutably."),
        ],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_payload_dropped_by_test",
        note: "the second sentence belongs to the two failed tests, and doesn't say so",
        must_contain: &[
            ("input@L8-9:line", "The String in input may have been moved out"),
        ],
        // Right: "When a later test fails, text goes out of scope …".
        known_wrong: &[("text@L8:dot", "Its resource is dropped. text goes out of scope. Its resource is dropped.")],
        lines: &[Notch("text", 8), NoNotch("input", 9)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_remove_and_parse",
        note: "three paths end `text`'s scope; the second sentence belongs to the two failed tests, and doesn't say so; no line leaves the chain where a later test fails",
        must_contain: &[
            ("text@L6:dot", "text now holds the value moved from the Some payload of remove's result"),
            ("size@L11:dot", "size receives a copy of number"),
        ],
        // Right: "When a later test fails, text goes out of scope …".
        known_wrong: &[("text@L12:dot", "Its resource is dropped. text goes out of scope. Its resource is dropped.")],
        lines: &[Notch("text", 12), Usable("settings", 6, 14)],
        known_wrong_lines: &[Forks("size", 7, 10), Forks("size", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_take_and_put_back",
        must_contain: &[
            ("mail@L9:dot", "mail's resource has moved"),
            ("mail@L11:dot", "drops mail only if it still holds a value"),
        ],
        lines: &[Dashed("mail", 10, 11), Usable("pending", 9, 16)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_two_parameters",
        note: "when the second test fails, `last` is whole and goes on to L7",
        must_contain: &[
            ("first₂@L6:dot", "When matching Some then None, first₂ goes out of scope. Its resource is dropped"),
            ("first@L6-8:line", "The String in first may have been moved out"),
        ],
        lines: &[Usable("last", 6, 8), Notch("last₂", 5)],
        known_wrong_lines: &[Leads("last", 3, 8)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_break_in_loop",
        must_contain: &[
            ("pop>top@L6:arrow", "top receives ownership of the payload from pop's result"),
        ],
        lines: &[Usable("stack", 6, 7), Notch("top", 8), NoStop("stack", 5)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_break_queue",
        must_contain: &[
            ("job@L10:dot", "You can't use job"),
            ("job@L10:dot", "job's resource has moved into push"),
        ],
        lines: &[Unusable("job", 10, 11), Usable("queue", 5, 9)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue",
        note: "names is used after the loop",
        must_contain: &[
            ("lines@L4:dot", "You can't use lines"),
            ("name@L11:dot", "You can't use name"),
        ],
        lines: &[Notch("names", 17), NoStop("names", 12)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue_get_or_insert",
        note: "`continue` on L6 goes back to the `for`: no line of this pass goes on from there",
        must_contain: &[
            ("title@L8-10:line", "Using kept keeps title's mutable borrow active"),
            ("title@L10:dot", "the mutable borrow of title ends when push returns"),
        ],
        // Right: the lane ends at the `continue`; it must not come back at L7.
        known_wrong: &[("title@L6-7:line", "This line tracks title in the else branch")],
        lines: &[Unusable("title", 8, 10), Usable("title", 10, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue_owned",
        must_contain: &[
            ("row>name@L8:arrow", "move from the String in row to name"),
            ("name@L9:dot", "name's resource has moved into push"),
        ],
        lines: &[Unusable("rows", 4, 5), Unusable("name", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue_then_borrow",
        note: "`continue` on L5 goes back to the `for`: no line of this pass goes on from there",
        must_contain: &[
            ("title@L7-8:line", "You can read title, but can't move it, assign to it or borrow it mutably"),
        ],
        // Right: the lane ends at the `continue`; it must not come back at L6.
        known_wrong: &[("title@L5-6:line", "This line tracks title in the else branch")],
        lines: &[Usable("title", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_borrows",
        must_contain: &[
            ("short@L11-12:line", "While the immutable borrow of short lasts, you can't move short, change it or borrow it mutably"),
            ("long@L13:dot", "You can't use long"),
        ],
        lines: &[Unusable("long", 13, 15), Unusable("greeting", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_literals",
        note: "every arm gives `chosen` its value, but the lines of the later arms stop short of the join",
        must_contain: &[
            ("chosen@L9-10:line", "chosen owns its String"),
        ],
        lines: &[Notch("chosen", 11), Leads("chosen", 6, 9), Leads("chosen", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_moves_first",
        note: "every arm gives `chosen` its value, but the lines of the later arms stop short of the join",
        must_contain: &[
            ("name@L5:dot", "name's resource has moved to chosen"),
        ],
        lines: &[Dashed("name", 10, 12), Leads("chosen", 7, 10), Leads("chosen", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_moves_second",
        must_contain: &[
            ("name@L10-12:line", "name may have been moved out on an earlier path, so you can't read it here"),
            ("name@L12:dot", "Rust checks a drop flag and drops name only if it still holds a value. name goes out of scope"),
        ],
        lines: &[Dashed("name", 10, 12), Usable("label", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_two_moves",
        note: "the last arm gives `chosen` its value too, but its line stops short of the join",
        must_contain: &[
            ("x@L6:dot", "x's resource has moved to chosen"),
            ("y@L8:dot", "y's resource has moved to chosen"),
        ],
        lines: &[Dashed("x", 11, 13), Leads("chosen", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_two_parameters",
        must_contain: &[
            ("first@L9:dot", "Rust checks a drop flag and drops first only if it still holds a value"),
            ("first@L3:dot", "You can't use first"),
        ],
        lines: &[Unusable("first", 3, 4), Unusable("second", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_mut_row",
        note: "true of one outcome of the test only; the text does not say which",
        must_contain: &[
            ("board@L20-22:line", "board is mutably borrowed. You can't use it directly here"),
            ("board@L24-25:line", "While board.cells is borrowed immutably, you can't move board as a whole, assign to board.cells or borrow board.cells mutably"),
            ("cell@L25:dot", "When cell.alive is false, this value of cell isn't used directly again."),
        ],
        lines: &[Unusable("board", 20, 22)],
        must_not_contain: &[
            ("cell@L25:dot", "On this path, there are no more direct uses of the current reference in cell"),
        ],
        ..PROGRAM
    },
    Program {
        id: "lets_else_owned_field",
        must_contain: &[
            ("parcel@L8-9:line", "was moved out, so you can't use parcel as a whole"),
            ("label@L12:dot", "label's resource has moved"),
            ("p@L16:dot", "You can't use p"),
        ],
        ..PROGRAM
    },
    Program {
        id: "lets_else_parse",
        must_contain: &[
            ("text@L2:dot", "The immutable reborrow through text ends when parse returns"),
        ],
        ..PROGRAM
    },
    Program {
        id: "lets_else_parse_ok",
        must_contain: &[
            ("fields@L4-5:line", "fields is borrowed immutably. You can read fields, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("largest", 7, 8), Usable("value", 7, 10), Notch("fields", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_return_error",
        must_contain: &[
            ("item@L10:dot", "The immutable borrow of item ends when the call in format! returns"),
        ],
        lines: &[Unusable("order", 14, 18), Usable("item", 8, 10), Notch("item", 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_take_field_logout",
        must_contain: &[
            ("session.user@L7:dot", "take borrows session.user mutably until the call returns"),
            ("user@L11:dot", "user's resource has moved into push"),
        ],
        lines: &[Unusable("user", 7, 10), NoNotch("user", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_tuple_moves_in_loop",
        note: "a pass that matches None leaves on L11; on the other path `pair` is held from L12 to L18",
        must_contain: &[
            ("pair@L12-13:line", "The String in pair.0 was moved out, so you can't use pair as a whole. You can still read pair.1"),
            ("word@L17:dot", "word's resource has moved into push"),
        ],
        // Right: told at the `continue` on L11.
        known_wrong: &[("pair@L18:dot", "On each pass where matching None, pair goes out of scope")],
        lines: &[Notch("word", 15), Usable("kept", 18, 20)],
        known_wrong_lines: &[Leads("pair", 12, 18)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_two_in_loop",
        must_contain: &[
            ("row@L7-8:line", "The Ok part of row was moved out, so you can't use row as a whole"),
            ("line@L11-12:line", "line is borrowed immutably. You can read line, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("line", 7, 8), Usable("count", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "lets_if_as_argument",
        must_contain: &[
            ("winner@L11-13:line", "winner may have been moved out on an earlier path, so you can't read it here"),
            ("winner@L13:dot", "Rust checks a drop flag and drops winner only if it still holds a value. winner goes out of scope"),
        ],
        lines: &[Dashed("winner", 11, 13), Notch("message", 3)],
        ..PROGRAM
    },
    Program {
        id: "lets_if_value_literals",
        note: "nothing is shadowed, so there is no \"new\" grade",
        must_contain: &[
            ("grade@L3-4:line", "grade has no value yet"),
            ("grade@L6-7:line", "grade isn't in scope until its let ends."),
        ],
        must_not_contain: &[("grade@L6-7:line", "The new grade")],
        ..PROGRAM
    },
    Program {
        id: "lets_late_init_else_returns",
        lines: &[
            Unusable("engine", 3, 5), SkipsReturningElse("engine", 8),
            Usable("engine", 11, 12), Notch("engine", 13),
        ],
        ..PROGRAM
    },
    Program {
        id: "lets_late_owner_for_format",
        note: "a String has no parts, so \"as a whole\" says nothing",
        must_contain: &[
            ("exact@L15:dot", "drops exact only if it still holds a value"),
            ("exact@L9:dot", "as_str borrows exact immutably"),
        ],
        // Right: "…, so you can't read it."
        known_wrong: &[("exact@L10:dot", "only some incoming paths leave exact fully initialized, so you can't use it as a whole")],
        lines: &[Dashed("exact", 10, 15)],
        ..PROGRAM
    },
    Program {
        id: "lets_owner_outside_the_if",
        note: "a String has no parts, so \"as a whole\" says nothing; a borrow's end told as the checker's work, not as Rust's rule",
        must_contain: &[
            ("typed@L14:dot", "drops typed only if it still holds a value"),
            ("typed@L9-10:line", "While the immutable borrow of typed from L9 lasts, you can't move typed"),
        ],
        // Right: "…, so you can't read it", and "… the immutable borrow of typed ends when the call in println! returns."
        known_wrong: &[
            ("typed@L11:dot", "only some incoming paths leave typed fully initialized, so you can't use it as a whole"),
            ("typed@L12:dot", "The checker stops tracking a possible immutable borrow of typed here"),
        ],
        lines: &[Dashed("typed", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "lets_skip_with_continue",
        note: "`task` has no value in the `else` (E0381)",
        must_contain: &[
            ("task@L15:dot", "task's resource has moved"),
            ("plan@L15:dot", "push borrows plan mutably"),
        ],
        // Right: no solid line in the lane that ends at the `continue`.
        lines: &[Usable("task", 14, 15)],
        known_wrong_lines: &[Unusable("task", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_while_let_chain",
        must_contain: &[
            ("top@L5:dot", "the immutable borrow of top ends when ne returns"),
            ("top@L7:dot", "the immutable borrow of top ends when push_str returns"),
        ],
        lines: &[Notch("stack", 10), Usable("stack", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_caller_owns_buffer",
        must_contain: &[
            ("buffer@L16-17:line", "The immutable reference text keeps the mutable borrow of buffer active"),
            ("buffer@L19:dot", "push borrows buffer mutably"),
        ],
        lines: &[Unusable("buffer", 16, 17), Usable("buffer", 17, 21)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_copy_field_last",
        note: "`editor` holds a `&mut` to `text`; after text.push('.') a read of `editor.edits` is E0499",
        must_contain: &[
            ("editor@L10-13:line", "You can't use editor after push on L11"),
            ("text@L8-10:line", "You can't use text directly here"),
        ],
        lines: &[Unusable("text", 8, 10), Unusable("editor.edits", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_editor_holds_mut",
        note: "a read of editor.edits after L19 keeps text mutably borrowed",
        must_contain: &[
            ("text@L15-18:line", "You can't use it directly here"),
            ("editor@L18-21:line", "You can't use editor after push on L19"),
            ("editor.edits@L18-21:line", "You can't use editor.edits after push on L19. That would keep text mutably borrowed"),
        ],
        lines: &[Unusable("editor.edits", 19, 21)],
        must_not_contain: &[
            ("editor.edits@L18-21:line", "editor.edits holds a usize here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_excerpt",
        must_contain: &[
            ("novel@L19-21:line", "can't move it, assign to it or borrow it mutably"),
            ("novel@L21-23:line", "you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Notch("novel", 24)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_field_write_after_view",
        note: "after job.left = 5 a read of `view.name` is E0506",
        must_contain: &[
            ("job@L8-9:line", "You can't use job directly here"),
            ("job@L10:dot", "the mutable borrow of job created for view ends"),
        ],
        lines: &[Unusable("job", 8, 10)],
        known_wrong_lines: &[Unusable("view.name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_find_mut",
        note: "the reference returned on L9 may still borrow *items on L10",
        must_contain: &[
            ("items@L7-8:line", "you can't use *items through items"),
            ("items@L20-21:line", "you can't use items directly"),
            ("items@L10-11:line", "While *items is borrowed mutably, you can't use items as a whole."),
        ],
        lines: &[Unusable("items", 10, 11)],
        must_qualify: &[
            ("items@L10-11:line", "items holds a mutable reference here", "While *items is borrowed mutably, you can't use items as a whole."),
        ],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_longer_of_two",
        must_contain: &[
            ("first@L14-17:line", "first is borrowed immutably. You can read first, but you can't move it, assign to it or borrow it mutably"),
            ("first@L18:dot", "You can't use first"),
        ],
        lines: &[Unusable("first", 18, 19), Unusable("winner", 18, 19)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_longest",
        must_contain: &[
            ("first@L10-11:line", "can't move, reassign or mutably borrow it"),
            ("second@L10-11:line", "can't move, reassign or mutably borrow it"),
            ("first@L16:dot", "You can't use first"),
        ],
        lines: &[Notch("second", 12)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_nearest_or_error",
        note: "the closure returns the String, not the function",
        must_contain: &[
            ("name@L7:dot", "the immutable reborrow through name ends when starts_with returns"),
            ("format!@L11:fn", "The call to format! supplies the closure's return value."),
        ],
        lines: &[Usable("nearest", 8, 9), Usable("names", 14, 15)],
        must_not_contain: &[("format!@L11:fn", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_parser",
        must_contain: &[
            ("line@L15-17:line", "you can't move it, assign to it or borrow it mutably"),
            ("line@L17-19:line", "you can't move line, change it or borrow it mutably"),
        ],
        lines: &[Notch("line", 21)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_reborrow_two_calls",
        must_contain: &[
            ("numbers@L17-18:line", "numbers is borrowed immutably through last. You can read numbers, but can't move it, assign to it or borrow it mutably"),
            ("numbers@L16:dot", "The mutable borrow of numbers ends when add_twice returns"),
        ],
        lines: &[Usable("list", 1, 3), Unusable("last", 19, 20)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_ref_moved_in_loop",
        must_contain: &[
            ("words@L6-7:line", "you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Unusable("found", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_return_first_mut",
        note: "`values` is reborrowed until the return, but its line is missing for one row",
        must_contain: &[
            ("values@L2-3:line", "you can't access the borrowed value through values"),
            ("first@L4-5:line", "you can't access *first through first"),
        ],
        lines: &[Unusable("values", 2, 4), Leads("values", 2, 5)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_return_item",
        note: "while the loop's borrow lasts, `&items` is E0502; `item.name` can still be changed after the `if`",
        must_contain: &[
            ("items@L6-7:line", "you can't use *items through items"),
            ("items@L9-10:line", "While *items is borrowed mutably, you can't use items as a whole."),
        ],
        lines: &[Unusable("items", 6, 10), Solid("item.name", 8, 10)],
        must_qualify: &[
            ("items@L9-10:line", "items holds a mutable reference here", "While *items is borrowed mutably, you can't use items as a whole."),
        ],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_return_reborrow",
        note: "`text` is reborrowed until the return, but its line is missing for one row",
        must_contain: &[
            ("text@L2-4:line", "you can't access the borrowed value through text"),
            ("view@L5-6:line", "you can't access *view through view"),
        ],
        lines: &[Unusable("text", 2, 4), Leads("text", 2, 6)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_tuple_of_slices",
        must_contain: &[
            ("family@L12:dot", "The immutable reborrow through family ends when is_empty returns"),
        ],
        lines: &[Usable("full", 10, 19), Unusable("given", 17, 19), Unusable("family", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_two_parameters",
        must_contain: &[
            ("main_name@L16-18:line", "you can't move it, assign to it or borrow it mutably"),
            ("backup@L16:dot", "immutable borrow of backup ends when pick returns"),
        ],
        lines: &[Notch("backup", 17)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_value_outlives_key",
        must_contain: &[
            ("key@L20:dot", "The immutable borrow of key ends when value returns"),
            ("text@L9:dot", "this is the last direct use of the reference in text"),
        ],
        lines: &[Notch("key", 21), Usable("host", 21, 23)],
        ..PROGRAM
    },
    Program {
        id: "loops_copy_str_out",
        note: "`name` went out of scope at the end of the loop body",
        lines: &[Usable("chosen", 6, 7), Usable("bids", 6, 8), Notch("bids", 8)],
        absent_marks: &["name@L7:dot"],
        must_contain: &[
            ("chosen@L5:dot", "chosen receives an immutable reference to **name"),
        ],
        ..PROGRAM
    },
    Program {
        id: "loops_if_field_of_item",
        note: "true of one outcome of the test only; the text does not say which",
        lines: &[Usable("cells", 11, 12), Usable("cells", 7, 8)],
        must_contain: &[
            ("cell@L8:dot", "When cell.alive is false, this value of cell isn't used directly again."),
        ],
        must_not_contain: &[
            ("cell@L8:dot", "On this path, there are no more direct uses of the current reference in cell"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_and_modify",
        must_contain: &[
            ("item@L7:dot", "item's resource has moved into entry"),
            ("stock@L7-9:line", "You can't use stock directly here"),
            ("left@L10:dot", "left now holds a copy"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_borrowed_words_by_letter",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass; `continue` on L8 goes back to the `for`, so no line of this pass goes on from there; `or_default` gets the entry",
        must_contain: &[
            ("words@L11:dot", "After the loop, the immutable borrow of words ends here"),
            ("groups@L17:dot", "the mutable borrow of groups ends when clear returns"),
        ],
        // Right: "On each pass, …" and "After the loop, …", "or_default takes ownership of the entry", and the lane ends at the `continue`.
        known_wrong: &[
            ("group@L12:dot", "When this iterator yields an item after another ends"),
            ("words@L15:dot", "After both iterators run out"),
            ("groups@L10:call", "or_default takes ownership of entry's result for groups"),
            ("word@L8-9:line", "This line tracks word in the else branch"),
        ],
        lines: &[Unusable("words", 15, 20), Unusable("groups", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "maps_cache_early_return",
        must_contain: &[
            ("self.known@L10:dot", "In the Some arm, the immutable borrow of self.known ends here"),
            ("self.known@L15:dot", "insert borrows self.known mutably"),
        ],
        lines: &[Usable("self.misses", 9, 17), Usable("squares", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "maps_contains_key_else_move",
        must_contain: &[
            ("name@L9:dot", "name's resource has moved into insert"),
            ("name@L10:dot", "you can't read it"),
        ],
        lines: &[Usable("name", 7, 8), Dashed("name", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "maps_contains_key_skip",
        must_contain: &[
            ("word>insert@L10:arrow", "copy from the immutable reference in word to the key in insert"),
            ("lengths@L10:dot", "insert borrows lengths mutably"),
        ],
        lines: &[Usable("lengths", 9, 10), Usable("word", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "maps_contains_then_insert",
        must_contain: &[
            ("page@L6:dot", "page's resource has moved into insert"),
            ("cache@L13-14:line", "You can't use cache directly here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_count_then_winner",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass; `or_insert` gets the entry",
        must_contain: &[
            ("votes@L15:dot", "the immutable borrow of votes ends when the call in println! returns"),
            ("votes@L18:dot", "clear borrows votes mutably"),
        ],
        // Right: "On each pass, …", and "or_insert takes ownership of the entry."
        known_wrong: &[
            ("name@L9:dot", "When this iterator yields an item after another ends"),
            ("votes@L6:call", "or_insert takes ownership of entry's result for votes"),
        ],
        lines: &[Usable("votes", 4, 19)],
        ..PROGRAM
    },
    Program {
        id: "maps_entry_counts",
        note: "a variable called `the` is printed with a capital",
        must_contain: &[
            ("counts@L7-8:line", "You can't use counts directly here"),
            ("counts@L11-12:line", "you can't move counts, assign to it or borrow it mutably"),
            ("the@L10-11:line", "the still holds a value."),
        ],
        must_not_contain: &[("the@L10-11:line", "The still holds a value")],
        ..PROGRAM
    },
    Program {
        id: "maps_entry_match",
        must_contain: &[
            ("name@L5:dot", "name's resource has moved into entry"),
            ("users@L6-7:line", "you can't use *users through users"),
            ("slot@L7:dot", "insert borrows slot mutably until the call returns"),
            ("slot@L11:dot", "slot's resource has moved into insert"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_entry_with_coach",
        note: "`or_insert_with` gets the entry; there is no result \"for teams\"",
        must_contain: &[
            ("player@L8:dot", "player's resource has moved into push"),
            ("teams@L7-9:line", "teams is mutably borrowed through members"),
        ],
        // Right: "or_insert_with takes ownership of the entry."
        known_wrong: &[("teams@L7:call", "or_insert_with takes ownership of entry's result for teams")],
        lines: &[Unusable("teams", 7, 9), Usable("teams", 9, 17)],
        // The fn mark of a returned value has no data-rv-to.
        known_wrong_attributes: &["↩@L7:fn:output"],
        ..PROGRAM
    },
    Program {
        id: "maps_get_mut_else_insert",
        note: "the loop holds an iterator over the array; IntoIter is its type, not something it owns",
        must_contain: &[
            ("totals@L7-8:line", "While the mutable borrow of totals from L7 lasts, you can't use totals directly"),
            ("totals@L9:dot", "matching None, the mutable borrow of totals ends here"),
        ],
        // Right: "The loop holds this iterator."
        known_wrong: &[("(temporary)@L6-7:line", "This iterator owns its IntoIter")],
        lines: &[Unusable("totals", 7, 8), Usable("totals", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "maps_get_mut_let_else_withdraw",
        must_contain: &[
            ("accounts@L7-8:line", "While the mutable reborrow from L4 lasts, you can't use *accounts through accounts"),
            ("accounts@L4:dot", "When Rust matches None, the mutable borrow of *accounts ends here"),
        ],
        lines: &[Unusable("accounts", 10, 12), Notch("accounts", 21)],
        ..PROGRAM
    },
    Program {
        id: "maps_get_mut_question",
        must_contain: &[
            ("bank@L4-5:line", "you can't use *bank through bank"),
            ("bank@L6:dot", "the mutable borrow of *bank ends"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_get_or_default_ref",
        must_contain: &[
            ("scores@L10:dot", "In the None arm, the immutable borrow of scores ends here"),
            ("scores@L11-12:line", "you can't move scores, assign to it or borrow it mutably"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_group_by_letter",
        must_contain: &[
            ("names@L6:dot", "You can't use names"),
            ("groups@L8-9:line", "You can't use groups directly here"),
            ("groups@L11-13:line", "You can't move groups, assign to it or borrow it mutably"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_index_of_names",
        must_contain: &[
            ("names@L9:dot", "the immutable borrow of names ends when copied returns"),
            ("names@L11:dot", "the mutable borrow of names ends when push_str returns"),
        ],
        lines: &[Usable("names", 4, 16), Usable("found", 9, 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_insert_keeps_order",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass",
        must_contain: &[
            ("key@L11:dot", "key's resource has moved into insert"),
            ("key@L9:dot", "the immutable borrow of key ends when clone returns"),
        ],
        // Right: "On each pass, …" and "After the loop, …"
        known_wrong: &[
            ("name@L13:dot", "When this iterator yields an item after another ends"),
            ("order@L15:dot", "After both iterators run out"),
        ],
        lines: &[Usable("ages", 4, 16), Notch("ages", 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_insert_previous_in_loop",
        must_contain: &[
            ("guest@L8:dot", "guest's resource has moved into insert"),
            ("previous@L10:dot", "previous's resource has moved into push"),
        ],
        lines: &[Unusable("guest", 8, 12), NoNotch("previous", 11)],
        ..PROGRAM
    },
    Program {
        id: "maps_insert_returns_old",
        must_contain: &[
            ("new@L7:dot", "You can't use new"),
            ("old@L8-10:line", "was moved out, so you can't use old as a whole"),
            ("old@L12-14:line", "may have been moved out"),
        ],
        lines: &[NoNotch("old", 14)],
        ..PROGRAM
    },
    Program {
        id: "maps_nested_entry",
        note: "both calls get an entry; there is no result \"for house\"",
        must_contain: &[
            ("things@L7-8:line", "While the mutable reborrow from L7 lasts, you can't use *things through things"),
            ("house@L14:dot", "retain borrows house mutably"),
        ],
        // Right: "or_default takes ownership of the entry."
        known_wrong: &[
            ("house@L6:call", "or_default takes ownership of entry's result for house"),
            ("things@L7:call", "or_insert takes ownership of entry's result for *things"),
        ],
        lines: &[Unusable("house", 6, 8), Usable("house", 8, 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_occupied_entry_removed",
        must_contain: &[
            ("slot@L11:dot", "slot's value has moved into remove_entry"),
            ("title@L7:dot", "title's resource has moved into entry"),
        ],
        lines: &[Unusable("loans", 7, 11), Notch("book", 13)],
        ..PROGRAM
    },
    Program {
        id: "maps_or_default_held",
        must_contain: &[
            ("hits@L6-7:line", "hits is mutably borrowed through count"),
            ("hits@L10:dot", "The mutable borrow of hits ends here"),
        ],
        lines: &[Unusable("hits", 6, 10), Unusable("count", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "maps_or_default_push",
        must_contain: &[
            ("teams@L9:dot", "the call needs a mutable reference to teams"),
            ("letter>entry@L9:arrow", "copy from letter to entry"),
        ],
        lines: &[Usable("teams", 9, 11), Usable("letter", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "maps_pop_first_put_back",
        must_contain: &[
            ("task@L11:dot", "task's resource has moved into insert"),
            ("task@L14:dot", "task's resource has moved into push"),
        ],
        lines: &[Usable("tasks", 4, 17), Usable("done", 8, 17)],
        ..PROGRAM
    },
    Program {
        id: "maps_range_mut_split_off",
        must_contain: &[
            ("events@L11:dot", "After the loop, the mutable borrow of events ends here"),
            ("events@L14:dot", "the immutable borrow of events ends when the call in println! returns"),
        ],
        lines: &[Unusable("events", 8, 11), Notch("evening", 15)],
        ..PROGRAM
    },
    Program {
        id: "maps_remove_change_reinsert",
        must_contain: &[
            ("note@L8:dot", "note holds a String moved from old once the let ends on L10"),
            ("notes@L14-15:line", "While the immutable borrow of notes from L14 lasts, you can't move notes"),
        ],
        lines: &[Unusable("note", 12, 14), Usable("notes", 7, 17)],
        ..PROGRAM
    },
    Program {
        id: "maps_restock_low",
        must_contain: &[
            ("stock@L6-7:line", "stock is mutably borrowed"),
            ("name@L11:dot", "this is the last direct use of the reference in name"),
        ],
        lines: &[Unusable("stock", 6, 12), Usable("stock", 12, 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_take_or_remove",
        must_contain: &[
            ("shelf@L7:dot", "the mutable borrow of *shelf ends here"),
            ("shelf@L8:dot", "remove borrows *shelf mutably until the call returns"),
        ],
        lines: &[Unusable("shelf", 4, 6), Notch("shelf", 22)],
        ..PROGRAM
    },
    Program {
        id: "maps_values_mut",
        must_contain: &[
            ("prices@L5-6:line", "You can't use it directly here"),
            ("prices@L8-9:line", "You can't use it directly here"),
            ("prices@L11:dot", "After the loop, the mutable borrow of prices ends here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_values_mut_in_branch",
        must_contain: &[
            ("stock@L7:dot", "values_mut borrows stock mutably"),
            ("stock@L7-8:branch_line", "You can't use it directly here"),
        ],
        lines: &[Unusable("stock", 7, 8), Usable("stock", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "maps_values_mut_until_break",
        note: "`debts` is used after the loop, so its line must not end at the `break`",
        must_contain: &[
            ("debts@L6-7:line", "You can't use it directly here"),
            ("debts@L7:dot", "When *debt > cash, the mutable borrow of debts ends here"),
        ],
        lines: &[Unusable("debts", 6, 7), NoStop("debts", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_assigns_itself_enum",
        note: "a read of `hand` after L9 or L10 is E0382: the new value arrives where the arms join",
        lines: &[Usable("hand", 13, 14), Notch("old", 12)],
        must_contain: &[("hand@L13:dot", "hand now holds a Hand")],
        must_not_contain: &[("hand@L7:dot", "hand now holds a Hand")],
        ..PROGRAM
    },
    Program {
        id: "match_assigns_itself_option",
        note: "`slot` is written where the arms join, after L6, not on the row of the `match`",
        must_contain: &[("slot@L6:dot", "slot now holds an Option")],
        lines: &[Usable("slot", 7, 8), Notch("slot", 8)],
        must_not_contain: &[("slot@L3:dot", "slot now holds an Option")],
        ..PROGRAM
    },
    Program {
        id: "match_assigns_keep_arm",
        note: "`best` is written where the arms join, after L8",
        lines: &[Usable("best", 9, 11), Notch("best", 11)],
        must_contain: &[
            ("best@L8:dot", "where matching None, the String in best receives the value moved from name"),
        ],
        must_not_contain: &[
            ("best@L5:dot", "best receives the value moved from name"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_at_ranges",
        note: "nothing is shadowed",
        must_contain: &[
            ("age@L4:dot", "doesn't move age"),
            ("label@L8-:line", "label isn't in scope until its let ends."),
        ],
        lines: &[Notch("label", 14)],
        must_not_contain: &[("label@L8-:line", "The new label isn't in scope")],
        ..PROGRAM
    },
    Program {
        id: "match_at_struct_variant",
        must_contain: &[
            ("job@L8:dot", "job's resource has moved to slow"),
            ("job@L12:dot", "you can't use job as a whole"),
        ],
        lines: &[Notch("slow", 11)],
        ..PROGRAM
    },
    Program {
        id: "match_best_so_far",
        note: "`best` is written where the arms join, not on the row of the `match`",
        must_contain: &[
            ("best@L13-14:line", "You can't use best as a whole"),
            ("name@L10:dot", "drops name only if it still holds a value"),
            ("best@L9:dot", "where matching None, the first field of the Some payload of best receives the value moved from name"),
        ],
        lines: &[Unusable("players", 4, 14)],
        must_not_contain: &[
            ("best@L5:dot", "the first field of the Some payload of best receives the value moved from name"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_block_arms_give_values",
        must_contain: &[
            ("order@L14-16:line", "The String in order may have been moved out"),
            ("note@L12:dot", "note's resource has moved to served"),
        ],
        lines: &[NoNotch("order", 16), Notch("served", 16)],
        ..PROGRAM
    },
    Program {
        id: "match_boxed_expression",
        must_contain: &[
            ("two@L18:dot", "You can't use two"),
            ("e@L11:dot", "the immutable borrow of the first field of Add(…) in *e created for a ends when eval returns"),
            ("e@L12:dot", "the immutable borrow of the second field of Add(…) in *e created for b ends when eval returns"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_chars_break_at_comma",
        note: "a borrow's end told as the checker's work, not as Rust's rule; a dot of `c` stands between the lanes on L8",
        must_contain: &[
            ("sentence@L15:dot", "sentence moves into +"),
            ("sentence@L9:dot", "In the ',' arm, the immutable borrow of sentence ends here"),
        ],
        // Right: "… the immutable borrow of digits ends when the call in println! returns."
        known_wrong: &[("digits@L14:dot", "The checker stops tracking a possible immutable borrow of digits here")],
        lines: &[Usable("digits", 4, 16)],
        known_wrong_lines: &[NoLooseDot("c", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_continue_value",
        must_contain: &[
            ("input@L8-12:branch_line", "The String in input was moved out, so you can't use input as a whole"),
            ("input@L12:dot", "Any String it held was moved out, so nothing is dropped"),
        ],
        lines: &[Dashed("input", 8, 12), Usable("text", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "match_err_catch_all",
        note: "only `Missing` reaches L15, and it owns nothing",
        must_contain: &[("text@L14:dot", "text now owns a String")],
        // Right: "error goes out of scope."
        known_wrong: &[("error@L15:dot", "Its resource is dropped")],
        lines: &[Notch("text", 14)],
        known_wrong_lines: &[NoNotch("error", 15)],
        ..PROGRAM
    },
    Program {
        id: "match_error_variants",
        must_contain: &[
            ("result@L24-27:line", "The Closed part of the Err part of result may have been moved out. You can't use result as a whole"),
            ("result@L23:dot", "moving the Closed part of the Err part of result out means you can't use result as a whole"),
        ],
        lines: &[Usable("balance", 19, 27)],
        ..PROGRAM
    },
    Program {
        id: "match_field_ref_returns_early",
        note: "on L7-8 `card` borrows wallet.card, so a mutable borrow of `wallet` is E0502 there",
        must_contain: &[
            ("wallet.card@L8:dot", "the immutable borrow of wallet.card ends when the call in println! returns"),
            ("wallet.card@L10:dot", "When Rust matches None, the immutable borrow of wallet.card ends here"),
        ],
        // Right: the restriction stands on every piece of the line, as on L7.
        known_wrong: &[("wallet@L7-8:line", "wallet holds a mutable reference here.")],
        lines: &[Notch("wallet.card", 21), Usable("wallet", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_fails_next_arm_moves",
        must_contain: &[
            ("parcel@L6:dot", "the guard's immutable borrow of the String in parcel for name prevents reassignment"),
            ("parcel@L9-11:line", "The String in parcel may have been moved out"),
        ],
        lines: &[Dashed("parcel", 9, 11), NoNotch("parcel", 11)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_moves_string",
        note: "not checked: when the guard fails, only a grey line leads from L5 to L6; no line for the failed guard; nothing is shadowed",
        must_contain: &[
            ("input@L6-9:line", "was moved out, so you can't use input as a whole"),
            ("input@L11-13:line", "may have been moved out"),
            ("command@L8-:line", "command isn't in scope until its let ends."),
        ],
        lines: &[NoNotch("input", 13)],
        must_not_contain: &[("command@L8-:line", "The new command isn't in scope")],
        ..PROGRAM
    },
    Program {
        id: "match_guard_on_number",
        note: "no line for the failed guard",
        must_contain: &[
            ("scores@L15:dot", "You can't use scores"),
            ("score@L3:dot", "When matching Some and (n >= 90) is false, the immutable borrow of the Some part of score ends here"),
        ],
        lines: &[Leads("score", 3, 4)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_on_ref_vec",
        must_contain: &[("view@L6:call", "len reborrows *view immutably.")],
        ..PROGRAM
    },
    Program {
        id: "match_guard_struct_partly_moved",
        note: "a failed guard goes on to the third arm, which moves `note` and leaves `item`",
        must_contain: &[
            ("order@L15-17:line", "order.item or order.note may have been moved out"),
            ("order.item@L17:dot", "drops order.item only if it still holds a value"),
        ],
        lines: &[Dashed("order.item", 15, 17), Dashed("order.note", 15, 17)],
        known_wrong_lines: &[Leads("order", 9, 11), Leads("order", 11, 15)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_then_break_moves",
        note: "a failed guard goes on to the second arm with `password` held; after the loop (L15-16) it may be moved",
        must_contain: &[
            ("password@L7:dot", "password's resource has moved to opened"),
            ("password@L17:dot", "drops password only if it still holds a value"),
        ],
        lines: &[Usable("password", 10, 13), Dashed("password", 16, 17)],
        known_wrong_lines: &[Leads("password", 7, 10), Dashed("password", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "match_guards_then_move",
        must_contain: &[
            ("password@L12-14:line", "The String in password may have been moved out. You can't use password as a whole"),
            ("password@L7-10:branch_line", "The String in password was moved out, so you can't use password as a whole"),
        ],
        lines: &[Unusable("word", 8, 9), Dashed("password", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_if_let_guard_fails",
        note: "a failed `if let` guard goes on to L8, but no line leads there",
        must_contain: &[
            ("name@L7:dot", "You can't use name"),
        ],
        lines: &[Usable("request", 10, 12), Notch("reply", 12)],
        ..PROGRAM
    },
    Program {
        id: "match_if_let_guard_owned",
        lines: &[Usable("request", 5, 6), Usable("reply", 10, 11), Notch("reply", 12)],
        ..PROGRAM
    },
    Program {
        id: "match_if_let_guard_parse",
        must_contain: &[
            ("command@L9:dot", "the immutable borrow of command ends here"),
        ],
        lines: &[Usable("command", 10, 12), Usable("volume", 10, 11), Notch("command", 12)],
        ..PROGRAM
    },
    Program {
        id: "match_loop_last_arm_moves",
        note: "after `s` took the String, `&text` is E0382 at the end of that arm",
        must_contain: &[
            ("text@L6:dot", "moving the String in text out means you can't use text as a whole"),
            ("text@L8:dot", "nothing is dropped"),
            ("text@L5-6:line", "In the Some(s) arm, text owns its Option"),
            ("text@L6-7:line", "The String in text was moved out, so you can't use text as a whole."),
        ],
        lines: &[Notch("s", 6)],
        must_not_contain: &[
            ("text@L6-7:line", "In the Some(s) arm, text owns its Option"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_loop_message_moves",
        must_contain: &[
            ("message@L10:dot", "you can't use message as a whole"),
            ("text@L11:dot", "text moves into +. You can't use text"),
        ],
        lines: &[Dashed("message", 10, 13), Unusable("text", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "match_loop_result_moves",
        must_contain: &[
            ("parsed>message@L8:arrow", "move from the Err part of parsed to message"),
            ("message@L8:dot", "message's resource has moved into push"),
        ],
        lines: &[Usable("parsed", 4, 5), Dashed("parsed", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_field_refill",
        note: "the `None` arm runs only when the field holds None: there is no old String to drop",
        lines: &[Unusable("self.weapon", 7, 8)],
        must_contain: &[
            ("self.weapon@L10:dot", "self.weapon gets a new value. It held None, so there is nothing to drop."),
        ],
        must_not_contain: &[
            ("self.weapon@L10:dot", "Rust drops the old value in self.weapon before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_enum",
        must_contain: &[
            ("self.light@L14-16:branch_line", "self.light is mutably borrowed. You can't use it directly here."),
            ("level>self.light@L16:arrow", "the mutable borrow of self.light ends here"),
        ],
        lines: &[Unusable("self.light", 14, 16), Usable("lamp", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_guard_refill",
        note: "the borrow is over in the None arm: rustc accepts `self.water = Some(9)` there. On L8-9 it lives in \
            `level`, so a read of `self` is E0502. A failed guard goes on to the Some(_) arm",
        must_contain: &[
            ("self.water@L8-9:line", "self.water is mutably borrowed"),
            ("self.water@L13:dot", "this assignment writes a new value to self.water"),
        ],
        // Right: "self holds a mutable reference here.", and a solid line.
        known_wrong: &[("self@L15-16:line", "While the mutable reborrow from L7 lasts, you can't use self.water through self")],
        lines: &[Unusable("self.water", 8, 9), Usable("self.water", 17, 18)],
        known_wrong_lines: &[
            Solid("self", 15, 16),
            Unusable("self", 8, 9),
            Leads("self", 8, 13),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_none_arm",
        note: "rustc accepts `self.water = Some(9)` and `&mut *self` in the None arm: the borrow is over there",
        must_contain: &[
            ("self@L8-9:line", "While self.water is mutably borrowed, you can't use self.water through self"),
        ],
        // Right: "self holds a mutable reference here.", and a solid line.
        known_wrong: &[("self@L11-12:line", "While the mutable reborrow from L7 lasts, you can't use self.water through self")],
        lines: &[Unusable("self", 8, 9)],
        known_wrong_lines: &[Solid("self", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_option",
        must_contain: &[
            ("self.coupon@L7-8:branch_line", "self.coupon is mutably borrowed. You can't use it directly here."),
            ("code@L9:dot", "push borrows *code mutably until the call returns"),
        ],
        lines: &[Unusable("self.coupon", 8, 10), Usable("self.coupon", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_push_or_fill",
        note: "once the borrow in `list` is over the field can be changed (L15-16); in the None arm the match has \
            shown that the old value holds nothing to drop",
        must_contain: &[
            ("item@L9:dot", "item's resource has moved into push"),
            ("item@L13:dot", "item's resource has moved"),
        ],
        lines: &[Unusable("self.items", 8, 10), NoNotch("item", 17)],
        known_wrong_lines: &[Solid("self.items", 15, 16), NoNotch("self.items", 13)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_option",
        must_contain: &[
            ("text@L12:dot", "text now holds a String moved from the String in line"),
        ],
        lines: &[Usable("lines", 9, 10), Usable("lines", 16, 18), Notch("lines", 18)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_owner_choice",
        must_contain: &[
            ("nickname@L11-13:line", "The String in nickname may have been moved out. You can't use nickname as a whole"),
            ("name@L11-13:line", "The String in name may have been moved out. You can't use name as a whole"),
        ],
        lines: &[Dashed("nickname", 11, 13), Usable("shown", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_tuple_parameter",
        note: "the value is built from constants; nothing is copied",
        must_contain: &[
            ("window@L11:dot", "You can't use window"),
            ("window.1@L9:dot", "window.1 now holds a tuple."),
        ],
        lines: &[Unusable("window", 11, 15), Notch("title", 15)],
        must_not_contain: &[("window.1@L9:dot", "window.1 now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "match_nested_value",
        must_contain: &[
            ("nick@L5:dot", "nick"),
            ("name@L10-12:line", "The String in name may have been moved out"),
        ],
        lines: &[Notch("shown", 12), Usable("shown", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "match_none_arm_fills_in_loop",
        must_contain: &[
            ("old@L6:dot", "old now holds a copy of the Some part of best"),
        ],
        lines: &[Usable("best", 3, 4), Usable("best", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_none_arm_fills_then_returns",
        must_contain: &[
            ("title>text@L4:arrow", "text receives an immutable reference to the String in title"),
            ("title@L5:dot", "In the None arm, title gets a new value. It held None, so there is nothing to drop."),
        ],
        lines: &[Usable("title", 6, 7), Usable("title", 9, 10)],
        must_not_contain: &[
            ("title@L5:dot", "Rust drops the old value in title before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_none_assigns_shortest",
        note: "the `None` arm runs only when `shortest` holds None: there is no old value to drop",
        must_contain: &[
            ("shortest@L7:dot", "Rust drops the old value in shortest before replacing it"),
            ("shortest@L8:dot", "shortest gets a new value. It held None, so there is nothing to drop."),
        ],
        lines: &[Usable("shortest", 4, 5), Usable("shortest", 9, 11)],
        must_not_contain: &[
            ("shortest@L8:dot", "Rust drops the old value in shortest before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_none_with_two_guards",
        note: "no line for the failed guard on L10; a dot of the second guard stands in the lane of the first arm, where no line is",
        must_contain: &[
            ("command@L24:dot", "moving the Add part of command out means you can't use command as a whole"),
            ("line@L9:dot", "the immutable reborrow through line ends when to_string returns"),
        ],
        lines: &[Usable("notes", 22, 30), Notch("notes", 30)],
        known_wrong_lines: &[Leads("line", 10, 11), NoLooseDot("line", 11)],
        ..PROGRAM
    },
    Program {
        id: "match_on_field_reference",
        note: "a capital letter in the middle of a sentence",
        must_contain: &[
            ("pet@L14:dot", "the immutable borrow of pet.nickname ends when the call in println! returns"),
            ("pets@L12:dot", "pets's resource has moved"),
        ],
        // Right: "…, both borrows end when println! returns."
        known_wrong: &[("short@L14:dot", "matching Some, Both borrows end when println! returns")],
        lines: &[Usable("pet", 12, 19), Notch("pet", 19)],
        ..PROGRAM
    },
    Program {
        id: "match_pair_after_loop",
        note: "the match tests two values, `left` for None and `right` for Some; no value matches both",
        must_contain: &[
            ("right@L7:dot", "right's resource has moved"),
        ],
        // Right: "When left is None and right matches Some, …", or both patterns with their places.
        known_wrong: &[("item@L9:dot", "matching None and matching Some, item now owns a String")],
        lines: &[Notch("item", 8), Unusable("left", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_pair_of_options",
        must_contain: &[
            ("left@L4:dot", "You can't use left"),
            ("right@L4:dot", "You can't use right"),
        ],
        lines: &[Unusable("left", 8, 10), Unusable("right", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_payload_then_break",
        must_contain: &[
            ("item@L6-8:branch_line", "The String in item was moved out, so you can't use item as a whole"),
            ("prize@L7:dot", "You can't use prize"),
        ],
        lines: &[Unusable("prize", 7, 8), NoStop("found", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_ref_binding",
        note: "no line for the failed guard",
        must_contain: &[
            ("user@L10-11:line", "you can't move user as a whole"),
            ("user@L12-13:line", "you can't move user as a whole"),
            ("user@L14-16:line", "user.nick was moved out, so you can't use user as a whole"),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_ref_field_binding",
        note: "`item` is bound by the `Some` arm: naming it on L5 is E0425",
        lines: &[Usable("slot", 4, 5)],
        known_wrong_marks: &["item@L5:dot:static_borrow"],
        ..PROGRAM
    },
    Program {
        id: "match_ref_in_pattern",
        note: "no line for the failed guard",
        must_contain: &[
            ("shape@L12:dot", "created for text ends when len returns"),
            ("shapes@L22:dot", "After the loop, the immutable borrow of shapes ends here"),
        ],
        lines: &[Usable("shapes", 18, 24)],
        known_wrong_lines: &[Forks("shape", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_ref_mut_guard",
        note: "slot is None in this arm, so nothing is dropped; no line for the failed guard",
        must_contain: &[
            ("slot@L5-7:line", "you can't use slot as a whole"),
            ("slot@L10:dot", "slot gets a new value. It held None, so there is nothing to drop."),
        ],
        known_wrong_lines: &[NoNotch("slot", 10)],
        must_not_contain: &[("slot@L10:dot", "Rust drops the old value in slot")],
        ..PROGRAM
    },
    Program {
        id: "match_refill_cup",
        must_contain: &[
            ("cup@L5-7:branch_line", "The String in cup was moved out, so you can't use cup as a whole"),
            ("cup@L5:dot", "moving the String in cup out means you can't use cup as a whole"),
        ],
        lines: &[Dashed("cup", 6, 7), Usable("cup", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "match_refill_when_none",
        note: "in the None arm there is no old String to drop",
        must_contain: &[
            ("slot@L8:dot", "slot goes out of scope. Its resource is dropped"),
            ("slot@L5:dot", "slot gets a new value. It held None, so there is nothing to drop."),
        ],
        lines: &[NoNotch("slot", 5), Notch("slot", 8)],
        must_not_contain: &[("slot@L5:dot", "Rust drops the old value in slot")],
        ..PROGRAM
    },
    Program {
        id: "match_result_replaces_parameter",
        note: "`text` is written after both arms, on L10; \"On this path\" stands for two opposite arms",
        must_contain: &[
            ("text@L8:dot", "the immutable borrow of text ends when to_string returns"),
            ("text@L10:dot", "Rust drops the old value in text before replacing it"),
        ],
        // Right: "In the Some((start, _)) arm, …" and "In the None arm, …", on L10.
        known_wrong: &[
            ("text@L8:dot", "The String from to_string goes into text"),
            ("text@L10:dot", "On this path, text receives the result of to_string. On this path, text receives the result of String::from"),
        ],
        lines: &[Notch("text", 10), Unusable("title", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "match_return_in_loop",
        note: "the loop ends on L14 when the list runs out; `distance` can be read there, but its line starts a row later",
        must_contain: &[
            ("step@L11:dot", "moving the Say part of step out means you can't use step as a whole"),
        ],
        lines: &[Unusable("steps", 8, 17), Unusable("steps", 20, 21), Usable("distance", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "match_same_name_on_field",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("desk", 11, 16)],
        known_wrong_lines: &[Told("desk", 11), Told("n", 13)],
        ..PROGRAM
    },
    Program {
        id: "match_same_name_one_prints",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("size", 7, 12)],
        known_wrong_lines: &[Told("size", 7), Told("n", 9)],
        ..PROGRAM
    },
    Program {
        id: "match_same_name_two_arms",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("size", 7, 12)],
        known_wrong_lines: &[Told("size", 7), Told("n", 9)],
        ..PROGRAM
    },
    Program {
        id: "match_state_in_variable",
        note: "`hand` is written where the arms join: a read after L10 is E0382",
        must_contain: &[
            ("hand@L18-19:line", "The Holding part of hand may have been moved out. You can't use hand as a whole"),
            ("hand@L16-18:branch_line", "The Holding part of hand was moved out, so you can't use hand as a whole"),
            ("hand@L14:dot", "hand now holds a Hand"),
        ],
        lines: &[Usable("hand", 14, 15)],
        must_not_contain: &[("hand@L8:dot", "hand now holds a Hand")],
        ..PROGRAM
    },
    Program {
        id: "match_step_writes_one_field",
        must_contain: &[
            ("self.health@L9:dot", "this assignment writes a new value to self.health"),
            ("game@L26-28:line", "game.log was moved out, so you can't use game as a whole. You can still read game.health"),
        ],
        lines: &[Notch("log", 28), NoNotch("game", 28)],
        ..PROGRAM
    },
    Program {
        id: "match_tuple_field_partly_moved",
        note: "the caption's second sentence starts in lowercase; no line for the failed guard",
        must_contain: &[
            ("entry@L7-8:line", "You can still read entry.0 and entry.2"),
            ("name@L8:dot", "name now holds a String moved from entry.0"),
        ],
        // Right: "entry.0 was moved out, and the String in entry.1 may have been."
        known_wrong: &[("entry@L8-9:line", "entry.0 was moved out. the String in entry.1 may have been moved out")],
        lines: &[Dashed("entry.1", 7, 10), Usable("entry.2", 7, 10)],
        known_wrong_lines: &[Forks("entry.1", 4, 5)],
        ..PROGRAM
    },
    Program {
        id: "match_two_guards_after_none",
        lines: &[Usable("key", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "match_words_first_continues",
        note: "`command` is read again by the \"send\" test on L9",
        must_contain: &[
            ("command@L9:dot", "this is the last direct use of the reference in command"),
        ],
        lines: &[Usable("command", 3, 5), Usable("commands", 2, 14)],
        known_wrong_lines: &[Leads("command", 5, 9)],
        ..PROGRAM
    },
    Program {
        id: "match_words_middle_arm_moves",
        note: "the \"rain\" test on L6 reads `weather` again",
        must_contain: &[
            ("note@L6:dot", "note's resource has moved into drop"),
            ("note@L8-9:line", "note may have been moved out on an earlier path"),
        ],
        // Right: the line runs on from the first test to the second.
        lines: &[Dashed("note", 8, 9)],
        known_wrong_lines: &[Leads("weather", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "match_words_move_then_reset",
        note: "`command` is read again by the \"send\" test on L11. On L15 the second sentence belongs to the passes \
            that don't `continue`, and doesn't say so",
        must_contain: &[
            ("draft@L11:dot", "draft's resource has moved into push"),
            ("draft@L14:dot", "This write runs no destructor for draft"),
        ],
        // Right: the first sentence on L9, at the `continue`.
        known_wrong: &[("command@L15:dot", "On each pass where the comparison is true, command goes out of scope. command goes out of scope")],
        lines: &[Usable("draft", 14, 17)],
        known_wrong_lines: &[Leads("command", 7, 11)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_champion",
        must_contain: &[
            ("champion@L14:dot", "The mutable borrow of champion ends when replace returns"),
            ("former@L14:dot", "push borrows former mutably"),
        ],
        lines: &[Usable("champion", 5, 11), Usable("champion", 12, 17)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_enum_in_loop",
        must_contain: &[
            ("file@L12:dot", "You can't use file"),
            ("phase@L10:dot", "The mutable borrow of phase ends when replace returns"),
        ],
        lines: &[Usable("phase", 8, 10), Usable("phase", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_field",
        must_contain: &[
            ("new_weapon@L7:dot", "You can't use new_weapon"),
            ("old@L9:dot", "You can't use old"),
        ],
        lines: &[Notch("hero", 16), Notch("stick", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_keeps_old_name",
        must_contain: &[
            ("old@L16:dot", "old goes out of scope. Its resource is dropped"),
            ("self.name@L12:dot", "The mutable borrow of self.name ends when replace returns"),
        ],
        lines: &[Usable("self.name", 8, 16), Notch("old", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_self_field",
        must_contain: &[
            ("color@L11:dot", "You can't use color"),
            ("self.light@L10:dot", "The mutable borrow of self.light ends when replace returns"),
        ],
        lines: &[Usable("self.light", 13, 14), Usable("lamp", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_state",
        note: "read after the Draft sentence, but the move runs in the other arm",
        must_contain: &[
            ("old@L14-15:line", "may have been moved out on an earlier path"),
            ("post@L20-21:line", "you can't move post, assign to it or borrow it mutably"),
            ("state@L14:dot", "In the other arm, *state receives the value moved from other."),
        ],
        lines: &[NoNotch("old", 15)],
        must_not_contain: &[
            ("state@L11:dot", "On this path, *state receives the value moved from other"),
        ],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_buffers",
        must_contain: &[
            ("current@L9:dot", "the mutable borrow of current ends when swap returns"),
        ],
        lines: &[Notch("current", 16), Notch("next", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_in_branch",
        must_contain: &[
            ("a@L9-10:line", "can't move it, assign to it or borrow it mutably"),
            ("b@L7:dot", "mutable borrow of b ends when swap returns"),
        ],
        lines: &[Notch("a", 13), Notch("b", 13)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_rows_each_pass",
        must_contain: &[
            ("current@L10:dot", "The mutable borrow of current ends when swap returns"),
            ("current@L8:dot", "the immutable borrow of current ends here"),
        ],
        lines: &[Usable("current", 8, 15), Usable("next", 8, 15)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_then_move_and_refill",
        must_contain: &[
            ("long@L8:dot", "You can't use long until you assign it a new value"),
            ("long@L10:dot", "This write runs no destructor for long"),
        ],
        lines: &[Unusable("long", 8, 10), Unusable("short", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_batch",
        must_contain: &[
            ("full@L10:dot", "the immutable borrow of full ends when len returns"),
        ],
        lines: &[Usable("batch", 9, 12), Notch("full", 12)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_batches",
        must_contain: &[
            ("full@L10:dot", "You can't use full"),
            ("batch@L15-17:line", "may have been moved out on an earlier path"),
        ],
        lines: &[NoNotch("batch", 17)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_items_put_back",
        must_contain: &[
            ("self.items@L18:dot", "Rust drops the old value in self.items before replacing it"),
            ("self.items@L16:dot", "the mutable borrow of *self ends when add returns"),
        ],
        lines: &[Usable("items", 14, 18), Notch("self.items", 18)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_paragraphs",
        must_contain: &[
            ("group@L13:dot", "group's resource has moved into push"),
            ("group@L16:dot", "drops group only if it still holds a value"),
        ],
        lines: &[Usable("group", 7, 12), Dashed("group", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_queue_and_print",
        must_contain: &[
            ("self.queue@L10:dot", "The mutable borrow of self.queue ends when take returns"),
            ("page@L12:dot", "page goes out of scope. Its resource is dropped"),
        ],
        lines: &[Usable("self.queue", 9, 18), Notch("page", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_through_parameter",
        must_contain: &[
            ("done@L6:dot", "done's resource has moved into push"),
            ("word@L15:dot", "The mutable borrow of word ends when finish_word returns"),
        ],
        lines: &[Usable("word", 15, 22), NoNotch("done", 8)],
        ..PROGRAM
    },
    Program {
        id: "methods_account",
        must_contain: &[
            ("acct@L16:dot", "The immutable borrow of acct ends when summary returns"),
            ("self.owner@L10:dot", "The immutable borrow of self.owner ends"),
        ],
        lines: &[Usable("acct", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "methods_borrow_through_self_held",
        note: "while `cell` is used, a read of `self` is E0502",
        must_contain: &[
            ("self.cells@L8-9:line", "self.cells is mutably borrowed. You can't use it directly here."),
            ("self@L11-12:line", "While self.cells is mutably borrowed, you can't use self.cells through self"),
        ],
        lines: &[Unusable("self.cells", 8, 9), Unusable("self", 11, 12)],
        must_qualify: &[
            ("self@L11-12:line", "self holds a mutable reference here", "While self.cells is mutably borrowed, you can't use self.cells through self"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_borrow_through_self_loop",
        must_contain: &[
            ("self.beds@L8-9:line", "self.beds is immutably borrowed. You can't change it or borrow it mutably here."),
            ("self.beds>beds@L8:arrow", "beds receives an immutable reference to self.beds"),
        ],
        lines: &[Usable("self.beds", 8, 9), Usable("self.watered", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_by_mut",
        must_contain: &[
            ("self@L8-9:line", "you can't access the borrowed value through self"),
            ("page.lines@L14:dot", "The mutable borrow of page ends when line returns"),
        ],
        lines: &[Usable("page", 14, 16), Usable("text", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_by_value",
        must_contain: &[
            ("query@L19:dot", "query's resource has moved into limit"),
            ("self>caller@L12:arrow", "Move from self to the return value"),
        ],
        lines: &[NoNotch("self", 13), Notch("query₂", 21)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_in_branch",
        must_contain: &[
            ("text@L20-22:line", "may have been moved out on an earlier path"),
            ("req@L19:dot", "You can't use req until this assignment gives it a new value"),
        ],
        lines: &[Usable("req", 20, 21)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_kept_step",
        must_contain: &[
            ("builder@L24-25:line", "Using step keeps builder's mutable borrow active. You can't use builder directly here"),
        ],
        lines: &[Unusable("builder", 24, 25), Unusable("step", 26, 28), Unusable("builder", 26, 28)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_moved_in_branch",
        must_contain: &[
            ("base@L23:dot", "You can't use base"),
            ("url@L9:dot", "The immutable reborrow through url ends when to_string returns"),
        ],
        lines: &[Unusable("base", 26, 28), Notch("req", 28)],
        ..PROGRAM
    },
    Program {
        id: "methods_child_or_insert",
        must_contain: &[
            ("root@L19-20:line", "root is mutably borrowed. You can't use it directly here"),
        ],
        lines: &[Unusable("root", 19, 23), Usable("root", 23, 25), Notch("root", 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_consume_ticket",
        must_contain: &[
            ("ticket@L17:dot", "You can't use ticket"),
            ("self@L11:dot", "you can't use self as a whole"),
            ("ticket@L21-22:line", "may have been moved out on an earlier path"),
        ],
        lines: &[NoNotch("ticket", 22)],
        ..PROGRAM
    },
    Program {
        id: "methods_deref_to_vec",
        must_contain: &[
            ("names@L22-23:branch_line", "While the mutable borrow of names from L22 lasts, you can't use names directly"),
            ("names@L24:dot", "the mutable borrow of names ends here"),
        ],
        lines: &[Usable("names", 20, 22), Usable("count", 21, 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_editor_undo",
        must_contain: &[
            ("old@L13:dot", "You can't use old"),
        ],
        lines: &[Unusable("old", 13, 14), Usable("editor", 22, 23), NoStop("editor", 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_find_slot_then_log",
        must_contain: &[
            ("items@L11-13:line", "While the mutable reborrow from L8 lasts, you can't use *items through items"),
            ("self.log@L13:dot", "the mutable borrow of self.log ends when push returns"),
        ],
        lines: &[Unusable("self.items", 11, 12), Usable("slot", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "methods_finish_takes_self",
        note: "one scope end, told twice",
        must_contain: &[
            ("self.title@L12:dot", "Move from self.title to text"),
            ("self@L13:dot", "All fields moved"),
        ],
        // Right: told once.
        known_wrong: &[("self@L18:dot", "self goes out of scope when the function returns. self goes out of scope")],
        lines: &[Usable("text", 12, 17), NoNotch("self", 18)],
        ..PROGRAM
    },
    Program {
        id: "methods_get_mut_or_add",
        must_contain: &[
            ("counter@L24-25:line", "Using be keeps counter's mutable borrow active. You can't use counter directly here"),
        ],
        lines: &[Usable("self.words", 6, 8), Unusable("counter", 24, 25), Usable("counter", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "methods_get_mut_question",
        must_contain: &[
            ("ana@L22:dot", "You can't use ana"),
            ("self.accounts@L11:dot", "the mutable borrow of self.accounts ends here"),
        ],
        lines: &[Unusable("self.accounts", 11, 12), Unusable("ana", 22, 28)],
        ..PROGRAM
    },
    Program {
        id: "methods_heading_or_title",
        note: "true of one outcome of the test only; the text does not say which",
        must_contain: &[
            ("doc@L20-21:line", "Using title keeps doc's mutable borrow active. You can't use doc directly here"),
            ("doc@L22-23:line", "doc is borrowed immutably through heading. This borrow allows reads and calls through &doc. You can't move doc, assign to it or borrow it mutably"),
            ("line@L8:dot", "When line.starts_with('#') returns false, this value of line isn't used directly again."),
        ],
        lines: &[Unusable("title", 22, 24)],
        must_not_contain: &[
            ("line@L8:dot", "On this path, there are no more direct uses of the current reference in line"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_hit_current_player",
        note: "the field is built there from a constant; nothing is copied",
        must_contain: &[
            ("game@L25-26:branch_line", "While the mutable borrow of game from L25 lasts, you can't use game directly"),
            ("ana@L24:dot", "You can't use ana"),
            ("ana.best@L23:dot", "ana.best now holds a value of type Option. Its Some payload is the constant written here."),
        ],
        lines: &[Unusable("ana", 24, 29)],
        must_not_contain: &[("ana.best@L23:dot", "ana.best now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "methods_if_let_field_copy",
        must_contain: &[
            ("self.limit>limit@L9:arrow", "copy from the Some part of self.limit to limit"),
        ],
        lines: &[Usable("self.ticks", 8, 9), Usable("timer", 17, 18), NoNotch("timer", 20)],
        ..PROGRAM
    },
    Program {
        id: "methods_if_let_field_ref",
        must_contain: &[
            ("self.album@L9:dot", "the immutable borrow of self.album ends when the call in format! returns"),
            ("self.album@L10:dot", "ends for None and continues for Some"),
        ],
        lines: &[Usable("self", 8, 9), Unusable("album", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "methods_index_by_name",
        note: "the array is built there from constants; nothing is copied",
        must_contain: &[
            ("board@L20-21:line", "board is borrowed immutably through before"),
            ("names@L19:dot", "You can't use names"),
            ("board.points@L19:dot", "board.points[2] receives a constant."),
        ],
        lines: &[Unusable("names", 19, 25)],
        must_not_contain: &[
            ("board.points@L19:dot", "board.points now holds a copy"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_index_grid",
        must_contain: &[
            ("grid@L21-22:line", "grid is mutably borrowed through corner. You can't use grid directly here"),
        ],
        lines: &[Unusable("corner", 23, 25), Usable("grid", 22, 25), Notch("grid", 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_linked_stack",
        must_contain: &[
            ("old@L11:dot", "You can't use old"),
            ("node@L15-17:line", "node.next was moved out, so you can't use node as a whole"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_match_mut_option_field",
        note: "the `None` arm runs only when the field holds None: there is no old String to drop",
        must_contain: &[
            ("self.weapon@L9:dot", "the mutable borrow of self.weapon ends here"),
            ("self.weapon@L9:dot", "self.weapon gets a new value. It held None, so there is nothing to drop."),
        ],
        lines: &[Usable("self.weapon", 10, 12), Usable("self.name", 10, 12)],
        must_not_contain: &[
            ("self.weapon@L9:dot", "Rust drops the old value in self.weapon before replacing it"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_move_task_to_done",
        must_contain: &[
            ("task@L11:dot", "task's resource has moved into push"),
            ("self.open@L8:dot", "The immutable borrow of self.open ends when position returns"),
        ],
        lines: &[Usable("self.done", 7, 15), Usable("index", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "methods_mut_call_before_condition",
        note: "no path does both, and the text does not say which path is meant",
        lines: &[Usable("cat", 11, 12), Notch("cat", 13), Usable("cage", 10, 11)],
        must_contain: &[
            ("cat@L11:dot", "When cage.visits > 0, cat now holds a String moved from cage.pet. When (cage.visits > 0) is false, execution leaves this scope without initializing cat."),
        ],
        must_not_contain: &[
            ("cat@L11:dot", "On this path, cat now holds a String moved from cage.pet. On this path, execution leaves this scope without initializing cat"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_replace_field",
        must_contain: &[
            ("title@L10:dot", "You can't use title"),
            ("self.title@L10:dot", "Rust drops the old value in self.title before replacing it"),
            ("song@L20:dot", "can't use song as a whole"),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_sell_from_shop",
        note: "the closure returns the comparison, not sell",
        must_contain: &[
            ("self.items@L9:dot", "the mutable borrow of self.items ends when remove returns"),
            ("shop@L18-19:line", "you can't move shop, assign to it or borrow it mutably"),
            ("shop.items@L18-19:line", "you can't move shop.items, change it or borrow it mutably"),
            ("eq>caller@L7:arrow", "The call to eq supplies the closure's return value."),
        ],
        must_not_contain: &[("eq>caller@L7:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "methods_sell_one_item",
        note: "the next pass still holds `self.items`: rustc rejects a read of `self` on L16 (E0502)",
        must_contain: &[
            ("shop@L25:dot", "sell borrows shop mutably"),
            ("self.items@L14:dot", "the mutable borrow of self.items ends here"),
        ],
        // Right: drawn and told as on L12.
        lines: &[Unusable("self.items", 12, 14)],
        known_wrong_lines: &[Unusable("self", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "methods_skip_returns_reference",
        must_contain: &[
            ("player@L20-21:line", "While the mutable borrow of player from L20 lasts, you can't use player directly"),
            ("songs@L19:dot", "songs moves to player.songs"),
        ],
        lines: &[Unusable("songs", 19, 26), Usable("player.songs", 23, 26)],
        ..PROGRAM
    },
    Program {
        id: "methods_slice_pattern_param",
        note: "`first` still borrows through `values`: a read of `values` after L3 is E0502",
        lines: &[Usable("nums", 9, 12), NoNotch("nums", 12), Unusable("values", 3, 4)],
        ..PROGRAM
    },
    Program {
        id: "methods_slot_position_first",
        note: "rustc accepts a push to `self.words` on L10",
        must_contain: &[
            ("self.words@L8:dot", "The immutable borrow of self.words ends when position returns"),
            ("counter@L20:dot", "at the slot call, the mutable borrow of counter blocks direct access"),
        ],
        // Right: a filled line.
        lines: &[Unusable("self.words", 13, 14), Usable("counter", 18, 23)],
        known_wrong_lines: &[Solid("self.words", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "methods_take_field_in_loop",
        must_contain: &[
            ("self.page@L8:dot", "take borrows self.page mutably until the call returns"),
            ("take>page@L8:arrow", "page receives ownership of the payload from take's result"),
        ],
        lines: &[Usable("self.page", 8, 9), Usable("printer", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "methods_take_field_or_return",
        must_contain: &[
            ("self.guest@L10:dot", "take borrows self.guest mutably until the call returns"),
            ("guest@L12:dot", "guest's resource has moved into unwrap"),
        ],
        lines: &[Usable("guest", 10, 11), Unusable("guest", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "methods_transfer_two_accounts",
        must_contain: &[
            ("ann@L27:dot", "ann's resource has moved"),
            ("self.accounts@L17:dot", "the mutable borrow of self.accounts ends here"),
        ],
        lines: &[Unusable("self.accounts", 12, 14), Unusable("ann", 27, 30)],
        ..PROGRAM
    },
    Program {
        id: "moves_add_owned_text",
        must_contain: &[
            ("hello@L19:dot", "You can't use hello"),
            ("greeting@L20:dot", "You can't use greeting"),
        ],
        lines: &[Unusable("hello", 19, 22), Unusable("world", 19, 22)],
        ..PROGRAM
    },
    Program {
        id: "moves_add_with_reference",
        must_contain: &[
            ("sum@L22:dot", "You can't use sum"),
        ],
        lines: &[Usable("a", 21, 24), Usable("b", 21, 24), Unusable("sum", 22, 24)],
        ..PROGRAM
    },
    Program {
        id: "moves_array_of_structs",
        must_contain: &[
            ("reds@L17-19:line", "reds may have been moved out on an earlier path, so you can't read it here"),
            ("blues@L17-19:line", "blues may have been moved out on an earlier path, so you can't read it here"),
        ],
        lines: &[Dashed("teams", 16, 19), Usable("teams", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "moves_body_in_else_clone_in_if",
        must_contain: &[
            ("letter@L13-15:line", "letter.body may have been moved out. You can't use letter as a whole. You can still read letter.to"),
            ("letter.body@L16:dot", "drops letter.body only if it still holds a value"),
        ],
        lines: &[Usable("letter.to", 13, 16), Dashed("letter.body", 13, 16)],
        ..PROGRAM
    },
    Program {
        id: "moves_clone_for_each_call",
        must_contain: &[
            ("settings@L20:dot", "the immutable borrow of settings ends when clone returns"),
            ("settings@L10:dot", "settings goes out of scope. Its resource is dropped"),
        ],
        lines: &[Usable("settings", 17, 23), Notch("settings", 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_copy_old_level",
        must_contain: &[("level@L4:dot", "Copy from level to before")],
        lines: &[Usable("level", 3, 15), Usable("before", 4, 15), Forks("level", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "moves_destructure_config",
        must_contain: &[
            ("config@L12-13:line", "config.host and config.tags were moved out. You can't use config as a whole"),
            ("host@L16:dot", "You can't use host"),
        ],
        lines: &[Notch("tags", 18)],
        ..PROGRAM
    },
    Program {
        id: "moves_every_else_if_arm",
        must_contain: &[
            ("x@L7:dot", "x's resource has moved to chosen"),
            ("y@L9:dot", "y's resource has moved to chosen"),
        ],
        lines: &[Leads("x", 6, 12), Leads("chosen", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "moves_field_and_restore",
        must_contain: &[
            ("player@L10-11:line", "player.weapon was moved out, so you can't use player as a whole"),
            ("player@L14-16:line", "player.name was moved out, so you can't use player as a whole"),
        ],
        must_not_contain: &[
            ("player@L13-14:line", "moved out"),
        ],
        lines: &[Usable("player", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_field_in_branch",
        must_contain: &[
            ("person@L16-17:line", "person.email was moved out, so you can't use person as a whole"),
            ("person@L19-20:line", "person.email may have been moved out"),
            ("person.email@L19-21:line", "may have been moved out on an earlier path"),
        ],
        ..PROGRAM
    },
    Program {
        id: "moves_field_on_early_return",
        must_contain: &[
            ("reply@L8-9:line", "The String in reply.error was moved out, so you can't use reply as a whole"),
            ("reply.body@L9:dot", "the value in reply.body is dropped here"),
        ],
        lines: &[Usable("reply.error", 10, 11), Dashed("reply.body", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "moves_field_refilled_each_pass",
        must_contain: &[
            ("tray@L10-11:line", "tray.cup was moved out, so you can't use tray as a whole. You can still read tray.spoons"),
            ("tray.cup@L11:dot", "This write runs no destructor for tray.cup"),
        ],
        lines: &[Unusable("tray.cup", 10, 11), Usable("tray.cup", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_flush_buffer",
        must_contain: &[
            ("buffer@L15-17:line", "buffer may have been moved out on an earlier path, so you can't read it here"),
            ("buffer@L17:dot", "Rust checks a drop flag and drops buffer only if it still holds a value. buffer goes out of scope"),
        ],
        lines: &[Unusable("buffer", 7, 8), Unusable("buffer", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_from_and_back",
        must_contain: &[
            ("leader@L11:dot", "You can't use leader"),
            ("leader@L8:dot", "leader holds a String moved from name once the let ends on L10"),
        ],
        lines: &[Unusable("names", 23, 27), Unusable("group", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "moves_give_and_take_back",
        must_contain: &[
            ("greeting@L13:dot", "You can't use greeting"),
            ("greeting₂@L14:dot", "You can't use greeting₂"),
        ],
        lines: &[NoNotch("text", 4), Usable("len", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_give_guests_back",
        must_contain: &[
            ("guests₂@L13:dot", "guests₂'s resource has moved into add_guest"),
            ("guests@L4:dot", "guests's resource has moved"),
        ],
        lines: &[Unusable("guests", 12, 16), Notch("guests₃", 16)],
        // The fn mark of a returned value has no data-rv-to.
        known_wrong_attributes: &["has no data-rv-to"],
        ..PROGRAM
    },
    Program {
        id: "moves_keep_longest_line",
        must_contain: &[
            ("line@L10:dot", "line's resource has moved"),
            ("longest@L10:dot", "Rust drops the old value in longest before replacing it"),
        ],
        lines: &[Notch("line", 8), Notch("longest", 10)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init",
        note: "on the else path title never had a value",
        must_contain: &[
            ("title@L6-7:line", "title owns its String here, until it moves into + on L7"),
            ("title@L10-12:line", "title was either moved out or never given a value. You can't use it here."),
        ],
        lines: &[Dashed("title", 10, 12), Notch("greeting", 12)],
        must_not_contain: &[
            ("title@L10-12:line", "title was moved out, so you can't read it here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_by_match",
        must_contain: &[
            ("title@L7:dot", "title receives the result of String::from"),
        ],
        lines: &[Unusable("title", 3, 5), Usable("title", 7, 9), Usable("title", 18, 19)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_holder",
        must_contain: &[
            ("cleaned@L10-11:line", "cleaned may have no value here. You can't read it until it has a value"),
            ("cleaned@L12:dot", "Rust checks a drop flag and drops cleaned only if it still holds a value"),
        ],
        lines: &[Unusable("cleaned", 3, 4), Usable("cleaned", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_in_branch",
        note: "when level is 2 or less, `title` never had a value",
        must_contain: &[
            ("title@L6:dot", "title's resource has moved into drop"),
            ("title@L7-9:line", "title was either moved out or never given a value. You can't use it here."),
        ],
        lines: &[Unusable("title", 7, 9)],
        must_not_contain: &[("title@L7-9:line", "title was moved out")],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_in_loop",
        note: "the String goes to `guess`; `next` only borrows `rest`",
        must_contain: &[
            ("guesses@L5:dot", "You can't use guesses"),
            ("guess@L10:dot", "You can't use guess"),
            ("rest@L8:call", "unwrap takes ownership of the value next returned."),
        ],
        lines: &[Usable("winner", 14, 15)],
        must_not_contain: &[
            ("rest@L8:call", "unwrap takes ownership of next's result for rest"),
        ],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_or_return",
        must_contain: &[
            ("kind@L3:dot", "The immutable borrow of kind ends when eq returns"),
        ],
        lines: &[
            Usable("engine", 4, 5), SkipsReturningElse("engine", 8), Usable("engine", 10, 11),
        ],
        ..PROGRAM
    },
    Program {
        id: "moves_nested_struct_field",
        must_contain: &[
            ("p@L10-12:line", "While p.home is mutably borrowed, you can't use p.home through p"),
            ("kim@L18-19:line", "kim.home.city was moved out, so you can't use kim as a whole. You can still read kim.name and kim.home.street"),
        ],
        lines: &[Unusable("home", 16, 20), Notch("old", 20)],
        ..PROGRAM
    },
    Program {
        id: "moves_parameter_returned_early",
        must_contain: &[
            ("full@L10:dot", "You can't use full until you assign it a new value"),
        ],
        lines: &[Notch("name", 3), Notch("name", 11), Unusable("name", 15, 17)],
        ..PROGRAM
    },
    Program {
        id: "moves_previous_word",
        must_contain: &[
            ("previous@L9-10:line", "The String in previous may have been moved out. You can't use previous as a whole"),
            ("word@L10:dot", "You can't use word"),
        ],
        lines: &[Dashed("previous", 6, 8), Unusable("word", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "moves_print_before_send",
        must_contain: &[
            ("message@L12:dot", "message's resource has moved into send"),
            ("unsent@L14:dot", "unsent now holds the value moved from the Err payload"),
        ],
        lines: &[Unusable("message", 12, 16), Notch("unsent", 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_reassign_on_one_path",
        must_contain: &[
            ("draft@L8:dot", "draft's resource has moved into store"),
        ],
        lines: &[Unusable("draft", 8, 9), Usable("draft", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "moves_refill_in_loop",
        note: "not checked: no line of its own leads from the loop's end to what follows",
        must_contain: &[
            ("buffer@L6:dot", "You can't use buffer until you assign it a new value"),
        ],
        lines: &[Unusable("buffer", 6, 7), Notch("buffer", 13)],
        ..PROGRAM
    },
    Program {
        id: "moves_shelf_or_receipt",
        must_contain: &[
            ("book@L3:dot", "book's resource has moved into push"),
            ("book@L4:dot", "This write runs no destructor for book"),
        ],
        lines: &[Notch("book", 6), Unusable("book", 3, 4)],
        ..PROGRAM
    },
    Program {
        id: "moves_sold_and_refilled_in_loop",
        must_contain: &[
            ("basket@L6:dot", "You can't use basket until you assign it a new value"),
            ("basket@L7:dot", "basket owns a String from format! again after the move"),
        ],
        lines: &[Unusable("basket", 6, 7), NoNotch("basket", 7)],
        ..PROGRAM
    },
    Program {
        id: "moves_struct_update_default",
        must_contain: &[
            ("base@L15-16:line", "base.tags was moved out, so you can't use base as a whole. You can still read base.host and base.port"),
            ("base@L18:dot", "base goes out of scope. base.tags was moved out, so only base.host is dropped"),
        ],
        lines: &[Usable("base", 13, 15)],
        known_wrong_attributes: &["↩@L9:fn:output"],
        ..PROGRAM
    },
    Program {
        id: "moves_struct_update_part",
        must_contain: &[
            ("ana@L13-14:line", "ana.email was moved out, so you can't use ana as a whole. You can still read ana.name and ana.age"),
            ("ana@L22:dot", "ana goes out of scope. ana.email was moved out, so only ana.name is dropped"),
        ],
        lines: &[Usable("ana.name", 13, 22), Notch("email", 22)],
        ..PROGRAM
    },
    Program {
        id: "moves_swap_in_loop",
        note: "not checked: no line of its own leads from the loop's end to what follows",
        must_contain: &[
            ("current@L5:dot", "You can't use current until you assign it a new value"),
        ],
        lines: &[Unusable("current", 5, 6), Notch("current", 12)],
        ..PROGRAM
    },
    Program {
        id: "moves_tuple_fields",
        must_contain: &[
            ("pair@L3-5:line", "pair.0 was moved out, so you can't use pair as a whole"),
            ("point@L7-8:line", "you can't move point as a whole"),
            ("point@L9-11:line", "point.1 was moved out, so you can't use point as a whole"),
            ("pair@L11:dot", "Rust drops pair.1. pair.0 was moved out"),
        ],
        ..PROGRAM
    },
    Program {
        id: "moves_tuple_fields_exchanged",
        must_contain: &[
            ("pair.0@L6:dot", "This write runs no destructor for pair.0"),
            ("pair@L10-12:line", "pair.0 was moved out, so you can't use pair as a whole. You can still read pair.1"),
        ],
        lines: &[Unusable("pair.0", 5, 6), Usable("pair.1", 8, 12)],
        ..PROGRAM
    },
    Program {
        id: "moves_tuple_struct_flip",
        must_contain: &[
            ("flipped@L16-17:line", "flipped.0 was moved out, so you can't use flipped as a whole. You can still read flipped.1"),
            ("flipped@L21:dot", "flipped goes out of scope. flipped.0 was moved out, so only flipped.1 is dropped"),
        ],
        lines: &[Unusable("first", 15, 21), Unusable("words", 15, 21)],
        ..PROGRAM
    },
    Program {
        id: "mutex_guard_in_block",
        must_contain: &[
            ("total@L6-8:line", "You can't move total, assign to it or borrow it mutably"),
            ("guard@L8:dot", "guard goes out of scope. Its resource is dropped"),
            ("guard@L13:dot", "You can't use guard"),
            ("total@L14:dot", "You can't use total"),
        ],
        ..PROGRAM
    },
    Program {
        id: "mutex_guard_in_condition_continue",
        must_contain: &[
            ("tickets@L6-7:branch_line", "You can't move tickets, assign to it or borrow it mutably"),
            ("(temporary)@L8:dot", "Rust drops this temporary here"),
        ],
        lines: &[Usable("tickets", 6, 7), Leads("tickets", 6, 8)],
        ..PROGRAM
    },
    Program {
        id: "mutex_statement_temporary",
        must_contain: &[
            ("next@L10-13:line", "may have been moved out"),
        ],
        lines: &[NoNotch("next", 13), Usable("jobs", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "mutex_try_lock",
        must_contain: &[
            ("store@L15-17:line", "You can't move store, assign to it or borrow it mutably"),
            ("list@L10:dot", "list goes out of scope. Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "mutex_while_let_temporary",
        must_contain: &[
            ("queue@L6-7:line", "You can't move queue, assign to it or borrow it mutably"),
            ("queue@L8:dot", "On each pass where job == 2, the immutable borrow of queue ends here"),
        ],
        lines: &[Leads("queue", 6, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_chain",
        must_contain: &[
            ("answer@L6:dot", "You can't use answer"),
            ("text@L2:dot", "The immutable borrow of text ends when parse returns"),
        ],
        lines: &[Unusable("answer", 6, 11), Usable("next", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_filter",
        must_contain: &[
            ("raw@L6:dot", "You can't use raw"),
            ("result@L16-17:line", "may have been moved out"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_in_loop",
        must_contain: &[
            ("inputs@L7-9:line", "You can read inputs, but you can't move it, assign to it or borrow it mutably"),
            ("input>and_then@L8:arrow", "copy from *input to and_then"),
        ],
        lines: &[Usable("input", 8, 10), Usable("inputs", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_moves_string",
        must_contain: &[
            ("typed@L10:dot", "typed's resource has moved into and_then"),
            ("checked>name@L12:arrow", "move from the String in checked to name"),
        ],
        lines: &[Unusable("name", 5, 6), Unusable("typed", 10, 15)],
        ..PROGRAM
    },
    Program {
        id: "option_as_mut_field",
        note: "name keeps part of *self mutably borrowed on L7",
        must_contain: &[
            ("self.captain@L10:dot", "the mutable borrow of self.captain ends here"),
            ("self@L7-8:line", "While self.captain is mutably borrowed, you can't use self.captain through self"),
        ],
        lines: &[Unusable("self", 7, 8)],
        must_qualify: &[
            ("self@L7-8:line", "self holds a mutable reference here", "While self.captain is mutably borrowed, you can't use self.captain through self"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_as_mut_kept",
        note: "a read of `self` is E0502 here, and the text names no limit",
        must_contain: &[
            ("note@L8-10:branch_line", "The Some part of note was moved out, so you can't use note as a whole"),
            ("self.note@L11:dot", "the mutable borrow of self.note ends here"),
            ("self@L7-8:line", "While self.note is mutably borrowed, you can't use self.note through self"),
        ],
        lines: &[Usable("note", 7, 8)],
        must_qualify: &[
            ("self@L7-8:line", "self holds a mutable reference here", "While self.note is mutably borrowed, you can't use self.note through self"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_as_mut_rename",
        note: "while `name` is used, a read of `*self` is E0502",
        must_contain: &[
            ("self.captain@L6-7:line", "self.captain is mutably borrowed. You can't use it directly here."),
        ],
        lines: &[Unusable("self.captain", 6, 7), Unusable("self", 6, 7), Notch("s", 14)],
        ..PROGRAM
    },
    Program {
        id: "option_as_ref_map",
        note: "the closure returns len's result, not main",
        must_contain: &[
            ("profile@L8-9:line", "you can't move profile as a whole"),
            ("profile.bio@L8-9:line", "you can't move profile.bio, change it or borrow it mutably"),
            ("len>caller@L6:arrow", "The call to len supplies the closure's return value."),
        ],
        must_not_contain: &[("len>caller@L6:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "option_as_ref_or_title",
        must_contain: &[
            ("task@L19:dot", "the immutable borrow of task ends when the call in println! returns"),
            ("label@L17:dot", "label now holds an immutable reference"),
        ],
        lines: &[Usable("task", 14, 21), Notch("task.note", 16)],
        ..PROGRAM
    },
    Program {
        id: "option_cheapest_guard_keeps",
        note: "no line for the failed guard",
        must_contain: &[
            ("best@L10:dot", "ends when (b.price <= offer.price) is false"),
            ("offers@L23:dot", "the immutable borrow of offers ends when the call in println! returns"),
        ],
        lines: &[Usable("offers", 23, 26), Notch("offers", 21)],
        known_wrong_lines: &[Forks("best", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "option_default_settings",
        must_contain: &[
            ("settings@L13-14:line", "Using theme keeps settings.theme's mutable borrow active. You can't use settings as a whole here"),
            ("settings@L15:dot", "You can't use settings until you assign it a new value"),
        ],
        lines: &[Unusable("saved", 20, 22), Notch("guest", 22)],
        ..PROGRAM
    },
    Program {
        id: "option_else_if_let",
        note: "the later arms are not joined to the line after the let; nothing is shadowed",
        must_contain: &[
            ("first@L11-13:line", "may have been moved out"),
            ("chosen@L8-:line", "chosen isn't in scope until its let ends."),
        ],
        known_wrong_lines: &[Leads("chosen", 8, 12), Leads("chosen", 10, 12)],
        must_not_contain: &[("chosen@L8-:line", "The new chosen isn't in scope")],
        ..PROGRAM
    },
    Program {
        id: "option_field_grown_by_take",
        note: "`self.text` gets its value on L14, after the arms, not where the match starts",
        must_contain: &[
            ("old@L11:dot", "old's resource has moved"),
            ("self.text@L14:dot", "This assignment writes a new value to self.text"),
        ],
        // Right: both sentences in their arm (L11, L13), and about the value being built.
        known_wrong: &[
            ("self.text@L7:dot", "In the Some arm, the String in self.text receives the value moved from old"),
            ("self.text@L7:dot", "In the None arm, the String in self.text receives the result of to_string"),
        ],
        lines: &[NoNotch("old", 12)],
        ..PROGRAM
    },
    Program {
        id: "option_field_toggled_by_take",
        must_contain: &[
            ("self.song@L7:dot", "take borrows self.song mutably until the call returns"),
            ("self.song@L13:dot", "This assignment writes a new value to self.song"),
        ],
        lines: &[Notch("title", 11), Notch("player", 22)],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_returned",
        note: "the closure returns the String, not the function; while the borrow in `html` is used, a read of `self` is E0502",
        must_contain: &[
            ("self.cache@L6-7:line", "self.cache is mutably borrowed. You can't use it directly here."),
            ("format!@L6:fn", "The call to format! supplies the closure's return value."),
            ("self@L6-9:line", "While self.cache is mutably borrowed, you can't use self.cache through self"),
        ],
        must_not_contain: &[
            ("format!@L6:fn", "this function's return value"),
        ],
        lines: &[Unusable("self", 6, 8)],
        must_qualify: &[
            ("self@L6-9:line", "self holds a mutable reference here", "While self.cache is mutably borrowed, you can't use self.cache through self"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_with",
        note: "the returned reference keeps *self borrowed on L10; the closure returns the String, not get",
        must_contain: &[
            ("cache@L15-16:line", "You can't use cache directly here"),
            ("self@L10-11:line", "While self.value is mutably borrowed, you can't use self.value through self"),
            ("String::from>caller@L10:arrow", "The call to String::from supplies the closure's return value."),
        ],
        lines: &[Unusable("self", 10, 11)],
        must_not_contain: &[
            ("String::from>caller@L10:arrow", "this function's return value"),
        ],
        must_qualify: &[
            ("self@L10-11:line", "self holds a mutable reference here", "While self.value is mutably borrowed, you can't use self.value through self"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_with_branch",
        must_contain: &[
            ("nickname@L8-9:line", "you can't use it directly"),
            ("name@L8-9:line", "you can't move name, change it or borrow it mutably"),
        ],
        lines: &[Unusable("nickname", 8, 9), Usable("nickname", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_with_loop",
        must_contain: &[
            ("log@L7-8:line", "You can't use log directly here"),
            ("list>log@L8:arrow", "the mutable borrow of log ends when push returns"),
        ],
        lines: &[Unusable("log", 7, 8), Usable("log", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "option_if_let_else_if_let",
        must_contain: &[
            ("email@L12-14:line", "The String in email may have been moved out. You can't use email as a whole"),
            ("phone@L7-10:branch_line", "The String in phone was moved out, so you can't use phone as a whole"),
        ],
        lines: &[Unusable("address", 6, 7), Unusable("number", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "option_if_let_else_moves",
        note: "nothing is shadowed",
        must_contain: &[
            ("gift@L9-11:line", "may have been moved out"),
            ("backup@L9-11:line", "may have been moved out on an earlier path"),
            ("sent@L6-:line", "sent isn't in scope until its let ends."),
        ],
        lines: &[NoNotch("backup", 11)],
        must_not_contain: &[("sent@L6-:line", "The new sent isn't in scope")],
        ..PROGRAM
    },
    Program {
        id: "option_if_let_moves_then_refills",
        must_contain: &[
            ("parcel@L7-8:branch_line", "The String in parcel may have been moved out. You can't use parcel as a whole"),
            ("parcel@L5-7:branch_line", "The String in parcel was moved out, so you can't use parcel as a whole"),
        ],
        lines: &[Dashed("parcel", 6, 8), Usable("parcel", 8, 13)],
        ..PROGRAM
    },
    Program {
        id: "option_insert_borrow_in_branch",
        must_contain: &[
            ("cached@L5-7:line", "Using page keeps cached's mutable borrow active"),
            ("cached@L13-15:line", "The String in cached was moved out"),
        ],
        lines: &[Unusable("cached", 5, 7), Usable("cached", 7, 11)],
        ..PROGRAM
    },
    Program {
        id: "option_insert_then_replace",
        must_contain: &[
            ("previous@L10-12:line", "The String in previous may have been moved out. You can't use previous as a whole"),
            ("selected@L4-6:line", "Using current keeps selected's mutable borrow active. You can't use selected directly here"),
        ],
        lines: &[Unusable("choice", 4, 12), Unusable("current", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_lend_or_refuse",
        note: "`other` borrows `book.reader` to L11, so `book` can't be borrowed mutably; IntoIter is the iterator's type, not something it owns",
        must_contain: &[
            ("reader@L13:dot", "reader's resource has moved"),
            ("book.reader@L13:dot", "It held None, so there is nothing to drop"),
        ],
        // Right: "While the immutable reborrow from L10 lasts, you can't …", and "The loop holds this iterator."
        known_wrong: &[
            ("book@L10-11:line", "book holds a mutable reference here."),
            ("(temporary)@L19-20:line", "This iterator owns its IntoIter"),
        ],
        lines: &[Notch("reader", 8), Notch("reader", 11)],
        ..PROGRAM
    },
    Program {
        id: "option_literal_payload",
        note: "the payload is the constant 30; nothing is copied",
        lines: &[Usable("form.age", 5, 7)],
        must_contain: &[
            ("form.age@L5:dot", "form.age now holds a value of type Option. Its Some payload is the constant written here."),
        ],
        must_not_contain: &[("form.age@L5:dot", "form.age now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "option_map_function",
        note: "the closure returns the String, not main",
        must_contain: &[
            ("empty@L8:dot", "You can't use empty"),
            ("loud@L9-10:line", "you can't move, replace or mutably borrow loud"),
            ("String::from>caller@L8:arrow", "The call to String::from supplies the closure's return value."),
        ],
        must_not_contain: &[
            ("String::from>caller@L8:arrow", "this function's return value"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_min_max_refs",
        note: "`low` is read again after the loop on one outcome of the test; the text doesn't say which outcome it means",
        must_contain: &[
            ("temps@L18-19:branch_line", "While the immutable borrow of temps from L18 lasts, you can't move temps, change it or borrow it mutably"),
            ("low@L7:dot", "When value < low, this value of low isn't used directly again."),
        ],
        lines: &[Usable("low", 4, 7), Usable("temps", 17, 22)],
        must_not_contain: &[
            ("low@L7:dot", "On this path, there are no more direct uses of the current reference in low"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_nested_if_let_both_move",
        note: "the sentence means the String; `last` has no field 0 a reader knows about",
        must_contain: &[
            ("first₂@L8:dot", "first₂'s resource has moved to full"),
            ("last@L12-14:line", "The String in last may have been moved out"),
        ],
        // Right: "On the path where last wasn't moved, Rust drops the String it holds, if any."
        known_wrong: &[("last@L14:dot", "There's no Some field 0 left to drop in last")],
        lines: &[Dashed("first", 12, 14), Notch("last₂", 7)],
        ..PROGRAM
    },
    Program {
        id: "option_nested_if_let_no_else",
        note: "L8 is a closing brace: `first` was moved on L4. `last` has no field 0 a reader knows about",
        must_contain: &[
            ("first@L4:dot", "In the Some arm, moving the String in first out means you can't use first as a whole"),
            ("last@L7-8:line", "The String in last may have been moved out"),
        ],
        // Right: L8 says what the join means ("only some incoming paths …"), L9 "Rust drops the String in last, if any".
        known_wrong: &[
            ("first@L8:dot", "In the Some arm, moving the String in first out means you can't use first as a whole"),
            ("last@L9:dot", "There's no Some field 0 left to drop in last"),
        ],
        lines: &[Notch("last₂", 7), Dashed("first", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_or_else_with_default",
        must_contain: &[
            ("v@L7:dot", "The immutable reborrow through v ends when is_empty returns"),
        ],
        lines: &[Unusable("default", 7, 13), Usable("key", 7, 9), Usable("key", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "option_parameter_early_return",
        must_contain: &[
            ("greeting@L9:dot", "You can't use greeting"),
        ],
        lines: &[Notch("name₂", 5), Usable("greeting", 2, 5), NoNotch("greeting", 10)],
        ..PROGRAM
    },
    Program {
        id: "option_park_or_give_back",
        note: "the next pass still holds `self.slots`: rustc rejects a read of `self` on L11 (E0502)",
        must_contain: &[
            ("car@L9:dot", "car's resource has moved"),
            ("car@L13:dot", "car's resource has moved"),
        ],
        // Right: drawn and told as on L7.
        lines: &[Unusable("self.slots", 7, 9), NoNotch("car", 14)],
        known_wrong_lines: &[Unusable("self", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_assigned_later",
        must_contain: &[
            ("words@L7:dot", "You can't use words"),
        ],
        lines: &[Unusable("found", 7, 9), Usable("found", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_kept_from_loop",
        note: "`found` still borrows from `words`; after drop(words) a read of `found` is E0505",
        must_contain: &[
            ("words@L9-10:line", "you can't move it, assign to it or borrow it mutably"),
            ("words@L13:dot", "words's resource has moved into drop"),
        ],
        lines: &[Unusable("found", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_set_in_branch",
        note: "`found` may still borrow from `words`; after drop(words) a read of `found` is E0505",
        must_contain: &[
            ("words@L6-7:line", "you can't move words, change it or borrow it mutably"),
            ("words@L8:dot", "You can't use words"),
        ],
        lines: &[Unusable("found", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_to_either",
        must_contain: &[
            ("pick@L6-8:line", "You can't use pick after the move on L6"),
            ("a@L4-5:line", "you can't move a, change it or borrow it mutably"),
        ],
        lines: &[Unusable("pick", 6, 8), Notch("b", 8)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_and_as_ref",
        must_contain: &[
            ("guest@L4:dot", "You can't use guest"),
            ("seat@L9-10:line", "can't move, reassign or mutably borrow it"),
            ("now@L10-13:line", "You can't use now after the assignment on L11"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_replace_field",
        must_contain: &[
            ("previous@L9:dot", "previous goes out of scope. Its resource is dropped"),
            ("previous@L11:dot", "You can't use previous"),
            ("seat@L22-23:line", "you can't move seat as a whole"),
            ("seat.guest@L22-23:line", "you can't move seat.guest, change it or borrow it mutably"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_replace_field_old_shown",
        must_contain: &[
            ("book@L7:dot", "book's resource has moved into replace"),
            ("old@L7:dot", "In the Some arm, old now holds the value moved from the Some payload of replace's result"),
        ],
        lines: &[Unusable("book", 7, 12), Notch("old", 9)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_in_loop",
        must_contain: &[
            ("item@L4:dot", "item's resource has moved into replace"),
            ("old>name@L5:arrow", "move from the String in old to name"),
        ],
        lines: &[Unusable("item", 4, 8), Usable("shelf", 4, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_or_return",
        must_contain: &[
            ("holder@L3:dot", "replace borrows holder mutably"),
            ("second@L8:dot", "second now owns an Option"),
        ],
        lines: &[Usable("holder", 3, 9), Notch("second", 10)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_self_field",
        note: "`item` is bound by the `Some` arm: naming it on the row of the `match` is E0425",
        must_contain: &[
            ("slot@L24-25:line", "slot is borrowed immutably through shown. This borrow allows reads and calls through &slot. You can't move slot, assign to it or borrow it mutably"),
            ("old@L11:dot", "You can't use old"),
        ],
        lines: &[Unusable("new", 7, 12)],
        known_wrong_marks: &["item@L14:dot:static_borrow"],
        ..PROGRAM
    },
    Program {
        id: "option_spare_or_return",
        must_contain: &[
            ("spare₂@L9:dot", "You can't use spare₂"),
        ],
        lines: &[NoNotch("tank", 3), Usable("tank", 7, 9), Notch("tank", 10)],
        ..PROGRAM
    },
    Program {
        id: "option_take_field",
        must_contain: &[
            ("first@L13-15:line", "was moved out, so you can't use first as a whole"),
            ("first@L15-18:line", "may have been moved out"),
        ],
        lines: &[NoNotch("first", 18), Notch("second", 18)],
        ..PROGRAM
    },
    Program {
        id: "option_take_guest_in_loop",
        must_contain: &[
            ("seat.guest@L13:dot", "take borrows seat.guest mutably"),
            ("guest@L14:dot", "guest's resource has moved into push"),
        ],
        lines: &[Unusable("seats", 9, 16), Usable("seats", 24, 28)],
        ..PROGRAM
    },
    Program {
        id: "option_take_in_nested_if",
        must_contain: &[
            ("snack@L7:dot", "take borrows snack mutably"),
            ("food@L8:dot", "food's resource has moved into push"),
        ],
        lines: &[Usable("snack", 8, 16), Notch("snack", 16)],
        ..PROGRAM
    },
    Program {
        id: "option_take_matching_card",
        must_contain: &[
            ("hand.cards@L24:dot", "The mutable borrow of hand ends when take_match returns"),
        ],
        lines: &[Usable("hand", 26, 28), Usable("wanted", 23, 28), Notch("hand", 28)],
        ..PROGRAM
    },
    Program {
        id: "option_take_or_backup",
        must_contain: &[
            ("notes@L9-11:line", "The String in notes may have been moved out. You can't use notes as a whole"),
            ("text@L8:dot", "You can't use text"),
        ],
        lines: &[Unusable("main_copy", 4, 11), Dashed("notes", 6, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_take_or_new_label",
        must_contain: &[
            ("label@L7:dot", "the immutable borrow of label ends when clone returns"),
            ("saved@L15:dot", "The mutable borrow of saved ends when next_label returns"),
        ],
        lines: &[NoNotch("label", 10), Usable("saved", 14, 18)],
        ..PROGRAM
    },
    Program {
        id: "option_take_then_unwrap",
        note: "`take` only borrows `slot`; what `unwrap` takes ownership of goes to `pet`",
        lines: &[Usable("slot", 3, 5), Notch("pet", 5)],
        must_contain: &[
            ("slot@L3:call", "unwrap takes ownership of the value take returned."),
        ],
        must_not_contain: &[
            ("slot@L3:call", "unwrap takes ownership of take's result for slot"),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_take_until_empty",
        must_contain: &[
            ("bar@L8-9:line", "bar may have been moved out on an earlier path, so you can't read it here"),
            ("bar@L9:dot", "Rust checks a drop flag and drops bar only if it still holds a value. bar goes out of scope"),
        ],
        lines: &[Unusable("bar", 7, 8), Usable("current", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_take_voucher",
        must_contain: &[
            ("voucher@L18:dot", "take borrows voucher mutably"),
            ("code@L5:dot", "code receives the value moved from the String in voucher"),
        ],
        lines: &[Usable("voucher", 14, 22), Notch("code", 8)],
        ..PROGRAM
    },
    Program {
        id: "option_two_slots_swap_in_loop",
        note: "the match tests two values, `left` for None and `right` for Some; no value matches both",
        must_contain: &[
            ("right@L6:dot", "Rust drops the old resource in right, if any, before replacing the value"),
            ("left@L12:dot", "left's resource has moved"),
        ],
        // Right: "When left is None and right matches Some, …", or both patterns with their places.
        known_wrong: &[("item@L14:dot", "matching None and matching Some, item now owns a String")],
        lines: &[Unusable("right", 12, 17)],
        ..PROGRAM
    },
    Program {
        id: "option_widest_row",
        note: "L2 has no pattern",
        must_contain: &[
            ("widest@L5:dot", "widest now holds an immutable reborrow through row"),
            ("rows@L17:dot", "When Rust matches None, the immutable borrow of rows ends here"),
        ],
        // Right: "When ? takes the early exit, this function needs no more direct uses of rows."
        known_wrong: &[("rows@L2:dot", "past this pattern")],
        lines: &[Usable("rows", 12, 20)],
        ..PROGRAM
    },
    Program {
        id: "question_box_dyn_error",
        must_contain: &[
            ("numbers@L9:dot", "the immutable borrow of numbers ends when is_empty returns"),
        ],
        lines: &[Usable("numbers", 7, 9), Notch("numbers", 10), Notch("numbers", 14)],
        ..PROGRAM
    },
    Program {
        id: "question_collect_results",
        note: "the closure passed to map_err returns the String",
        must_contain: &[
            ("parsed@L17-19:line", "The Ok part of parsed was moved out, so you can't use parsed as a whole"),
            ("parsed@L13-15:branch_line", "The Err part of parsed was moved out, so you can't use parsed as a whole"),
        ],
        lines: &[Unusable("parsed", 12, 13), Notch("message", 15)],
        ..PROGRAM
    },
    Program {
        id: "question_copied_price",
        must_contain: &[
            ("prices@L5:dot", "The immutable borrow of *prices ends when copied returns"),
            ("large@L7:dot", "large's resource has moved into insert"),
        ],
        lines: &[Usable("price", 5, 9), Usable("prices", 12, 20)],
        ..PROGRAM
    },
    Program {
        id: "question_error_returns_input",
        must_contain: &[
            ("name₂@L19:dot", "You can't use name₂"),
        ],
        lines: &[Unusable("name", 11, 12), Unusable("name", 13, 14), Unusable("name", 19, 21)],
        ..PROGRAM
    },
    Program {
        id: "question_from_error",
        must_contain: &[
            ("text@L9:dot", "The immutable borrow of text ends when parse returns"),
            ("e@L5:dot", "The immutable borrow of e ends when to_string returns"),
        ],
        lines: &[Notch("text", 12)],
        ..PROGRAM
    },
    Program {
        id: "question_from_on_two_errors",
        must_contain: &[
            ("error>caller@L9:arrow", "Move from error to the Number payload of the return value"),
            ("n>caller@L18:arrow", "copy from n to the Ok payload of the return value"),
        ],
        lines: &[Usable("n", 14, 17), Unusable("error", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "question_from_owned_text",
        must_contain: &[
            ("name@L17:dot", "name's resource has moved into check"),
            ("greet>trouble@L23:arrow", "trouble receives ownership of the payload from greet's result"),
        ],
        lines: &[Unusable("reason", 8, 9), Notch("trouble", 25)],
        ..PROGRAM
    },
    Program {
        id: "question_from_str",
        must_contain: &[
            ("other@L24-26:line", "The Err part of other may have been moved out. You can't use other as a whole"),
            ("line@L19:dot", "You can't use line"),
        ],
        lines: &[Unusable("line", 19, 26), Usable("pair", 18, 25)],
        ..PROGRAM
    },
    Program {
        id: "question_in_loop",
        must_contain: &[
            ("words@L6:dot", "You can't use words"),
            ("w@L7:dot", "You can't use w"),
            ("good@L8:dot", "You can't use good"),
            ("kept@L10:dot", "You can't use kept"),
        ],
        ..PROGRAM
    },
    Program {
        id: "question_in_main",
        must_contain: &[
            ("line@L14:dot", "line's resource has moved"),
            ("words@L10:dot", "the immutable borrow of words from L8 ends when the call in println! returns"),
        ],
        lines: &[Notch("words", 8), Notch("line", 9)],
        ..PROGRAM
    },
    Program {
        id: "question_inside_argument",
        must_contain: &[
            ("title@L18:dot", "title's resource has moved into clean"),
            ("body₂@L18:dot", "body₂ goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("title", 17), Notch("body₂", 20)],
        ..PROGRAM
    },
    Program {
        id: "question_leaves_loop_keeps_log",
        note: "the success value is copied to `number`, not from or to `line`",
        must_contain: &[
            ("log@L10:dot", "push borrows *log mutably until the call returns"),
            ("log@L19:dot", "The mutable borrow of log ends when add_up returns"),
        ],
        // Right: told on `number`.
        known_wrong: &[("line@L2:dot", "this copies the success value from ?")],
        lines: &[Usable("log", 17, 22), Notch("bad", 22)],
        ..PROGRAM
    },
    Program {
        id: "question_lend_book",
        must_contain: &[
            ("ana@L23:dot", "You can't use ana"),
            ("dune@L21:dot", "You can't use dune"),
        ],
        lines: &[Unusable("dune", 21, 27), Unusable("ana", 23, 27)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err",
        must_contain: &[
            ("r@L15-16:line", "you can't move r, assign to it or borrow it mutably"),
            ("r@L17:dot", "When Rust matches Ok, the immutable borrow of r ends here"),
        ],
        lines: &[Notch("r", 19)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err_in_loop",
        must_contain: &[
            ("map_err>n@L4:arrow", "copy from the success value from ? to n"),
            ("n@L4:dot", "When ? fails, execution leaves this scope without initializing n"),
        ],
        lines: &[Usable("sum", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err_match",
        must_contain: &[
            ("port>n@L8:arrow", "n receives a copy of the payload from port's result"),
            ("port>message@L9:arrow", "message receives ownership of the payload from port's result"),
        ],
        lines: &[Usable("text", 10, 11), Notch("message", 11)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err_returns_input",
        note: "the closure returns the String, not the function",
        must_contain: &[
            ("text@L4:dot", "You can't use text"),
            ("format!@L2:fn", "The call to format! supplies the closure's return value."),
        ],
        lines: &[Usable("text", 2, 4), Notch("text", 8)],
        must_not_contain: &[("format!@L2:fn", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "question_match_return",
        must_contain: &[
            ("text@L4-6:line", "The Err part of text was moved out, so you can't use text as a whole"),
            ("text@L8-12:line", "The Ok part of text was moved out, so you can't use text as a whole"),
        ],
        lines: &[NoNotch("text", 12)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or",
        note: "the closure returns the comparison, not find",
        must_contain: &[
            ("names@L9:dot", "The immutable borrow of names ends when find returns"),
            ("eq>caller@L2:arrow", "The call to eq supplies the closure's return value."),
        ],
        lines: &[Notch("names", 13)],
        must_not_contain: &[("eq>caller@L2:arrow", "this function's return value")],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or_borrowed",
        must_contain: &[
            ("email@L5:dot", "this is the last direct use of the current reference in the success value from ?"),
        ],
        lines: &[Usable("user", 5, 8), Usable("user", 14, 15), Unusable("user", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or_field",
        must_contain: &[
            ("user.email>ok_or@L6:arrow", "Move from user.email to ok_or"),
            ("email>caller@L10:arrow", "move from email to the Ok payload of the return value"),
        ],
        lines: &[Unusable("user", 6, 7), Unusable("email", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or_in_loop",
        must_contain: &[
            ("letters>caller@L7:arrow", "move from letters to the Ok payload of the return value"),
            ("letter@L4:dot", "When ? fails, execution leaves this scope without initializing letter"),
        ],
        lines: &[Usable("letters", 5, 6), Unusable("letters", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "question_on_copy_option_in_loop",
        must_contain: &[
            ("top@L4:dot", "the ? operator receives a copy of top"),
            ("stack@L3:dot", "pop borrows *stack mutably until the call returns"),
        ],
        lines: &[Usable("stack", 15, 18), Notch("stack", 18)],
        ..PROGRAM
    },
    Program {
        id: "question_on_option_field",
        must_contain: &[
            ("root@L14:dot", "You can't use root"),
        ],
        lines: &[Notch("mid", 16)],
        ..PROGRAM
    },
    Program {
        id: "question_on_self_field_take",
        must_contain: &[
            ("self.paper@L8:dot", "take borrows self.paper mutably until the call returns"),
            ("page@L10:dot", "page's resource has moved into push"),
        ],
        lines: &[Notch("sheet", 12), Notch("printer.paper", 19)],
        ..PROGRAM
    },
    Program {
        id: "question_own_error",
        must_contain: &[
            ("value@L16:dot", "The immutable reborrow through value ends when parse returns"),
        ],
        lines: &[Unusable("err", 8, 9), Usable("value", 15, 16), NoNotch("err", 9)],
        ..PROGRAM
    },
    Program {
        id: "question_own_the_end",
        note: "L8 is not on the way out from L5",
        must_contain: &[
            ("ending@L7:dot", "ending's resource has moved"),
            ("path@L3:dot", "The immutable reborrow through path ends when to_lowercase returns"),
        ],
        // Right: that sentence on L5.
        known_wrong: &[("ending@L8:dot", "On return at L5, ending goes out of scope")],
        lines: &[Notch("ending", 5)],
        ..PROGRAM
    },
    Program {
        id: "question_owned_strings",
        must_contain: &[
            ("out@L11:dot", "You can't use out"),
            ("line@L5:dot", "immutable reborrow through line ends when to_string returns"),
        ],
        lines: &[Usable("out", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "question_parse_twice",
        must_contain: &[
            ("a@L3:dot", "The immutable reborrow through a ends when parse returns"),
            ("input@L10:dot", "The immutable borrow of input ends when total returns"),
        ],
        lines: &[Notch("input", 15)],
        ..PROGRAM
    },
    Program {
        id: "question_pop_and_parse",
        must_contain: &[
            ("part@L6:dot", "You can't use part"),
        ],
        lines: &[Usable("parts", 3, 4), Notch("parts", 10), Unusable("parts", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "question_steps_in_loop",
        must_contain: &[
            ("other@L10:dot", "the immutable reborrow through other ends when to_owned returns"),
        ],
        lines: &[Usable("route", 23, 29), Usable("position", 17, 19), Notch("route", 29)],
        ..PROGRAM
    },
    Program {
        id: "question_then_break_in_loop",
        note: "a pass that doesn't break goes on to L17, where `name` is used",
        must_contain: &[
            ("cart@L13:dot", "When ? fails, cart goes out of scope. Its resource is dropped"),
            ("cart@L22:dot", "cart's resource has moved"),
        ],
        // Right: the line runs on past the `if`.
        lines: &[Usable("cart", 10, 20), Notch("cart", 20)],
        known_wrong_lines: &[Usable("name", 14, 17), Leads("name", 13, 17)],
        // The fn mark of a returned value has no data-rv-to.
        known_wrong_attributes: &["has no data-rv-to"],
        ..PROGRAM
    },
    Program {
        id: "question_then_break_smallest",
        note: "after the `break`, L14 returns `seen`; a pass that doesn't break goes on to L12",
        must_contain: &[
            ("seen@L8:dot", "When ? fails, seen goes out of scope"),
            ("seen@L14:dot", "seen's resource has moved"),
        ],
        // Right: the line runs on past the `if`, and no bar at the `break`.
        lines: &[Notch("seen", 8)],
        known_wrong_lines: &[Usable("seen", 10, 14), NoStop("seen", 10)],
        ..PROGRAM
    },
    Program {
        id: "question_then_continue_in_loop",
        note: "a pass that doesn't `continue` goes on to L12, where `name` is used",
        must_contain: &[("cart@L8:dot", "When ? fails, cart goes out of scope")],
        // Right: the line runs on past the `if`.
        lines: &[Usable("cart", 6, 14)],
        known_wrong_lines: &[Usable("name", 9, 12), Leads("name", 8, 12)],
        ..PROGRAM
    },
    Program {
        id: "question_tries_backup",
        must_contain: &[
            ("text@L11:dot", "text(L10) holds a String moved from text(L11) once the let ends on L16"),
            ("reason@L14:dot", "reason goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("reason", 15), Notch("text", 18)],
        ..PROGRAM
    },
    Program {
        id: "question_twice_on_one_iterator",
        note: "the `?` that succeeded is the one on L14, and L15 has its own; `map_err` gets the Result; only `Missing` reaches L24, and it owns nothing",
        must_contain: &[
            ("parts@L14:dot", "next borrows parts mutably"),
            ("x@L16:dot", "copy from x to the first field of the Ok payload"),
        ],
        // Right: "When the ? on L14 succeeds, …", "map_err takes ownership of parse's result", and nothing is dropped on L24.
        known_wrong: &[
            ("parts@L15:dot", "When ? succeeds, the mutable borrow of parts ends when next returns"),
            ("text@L9:call", "map_err takes ownership of parse's result for *text"),
            ("error@L24:dot", "Its resource is dropped"),
        ],
        lines: &[Usable("parts", 13, 15), Notch("text", 23)],
        known_wrong_lines: &[NoNotch("error", 24)],
        ..PROGRAM
    },
    Program {
        id: "question_twice_smallest",
        note: "the `?` that succeeded is the one on L3; the borrow ends before the `?` of L4 is tested",
        must_contain: &[("parts@L3:dot", "next borrows parts mutably")],
        // Right: "When the ? on L3 succeeds, …"
        known_wrong: &[("parts@L4:dot", "When ? succeeds, the mutable borrow of parts ends when next returns")],
        lines: &[Usable("parts", 2, 4)],
        ..PROGRAM
    },
    Program {
        id: "question_two_parses",
        must_contain: &[
            ("width@L16:dot", "width now holds a copy from the success payload of ?"),
        ],
        lines: &[Usable("w", 15, 16), Unusable("e", 8, 9), Usable("width", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "question_wraps_parse_error",
        must_contain: &[
            ("age@L14:dot", "copy from age to the Ok payload"),
            ("text@L10:dot", "The immutable reborrow through text ends when parse returns"),
        ],
        lines: &[Usable("ages", 18, 27), Notch("ages", 27)],
        ..PROGRAM
    },
    Program {
        id: "queues_front_mut",
        note: "job is invalid after pop_front, so its fields are too",
        must_contain: &[
            ("jobs@L12-13:line", "You can't use it directly here"),
            ("jobs@L16:dot", "the mutable borrow of jobs ends here"),
        ],
        known_wrong_lines: &[Unusable("job.name", 15, 16)],
        lines: &[Unusable("job.left", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "queues_pop_front_or_return",
        must_contain: &[
            ("pop_front>name@L6:arrow", "name receives ownership of the payload from pop_front's result"),
            ("name>caller@L10:arrow", "Move from name to the return value"),
        ],
        lines: &[Usable("line", 14, 16), Notch("line", 17)],
        ..PROGRAM
    },
    Program {
        id: "queues_pop_front_retry",
        must_contain: &[
            ("pop_front>job@L6:arrow", "job receives ownership of the payload from pop_front's result"),
            ("job@L8:dot", "job's resource has moved into push"),
        ],
        lines: &[Unusable("job", 8, 9), Usable("jobs", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "queues_push_and_continue",
        must_contain: &[
            ("task@L10:dot", "task goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("task", 10), Notch("task", 13), Usable("queue", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "queues_rotate_until",
        must_contain: &[
            ("players@L16:dot", "The immutable borrow of players ends when len returns"),
        ],
        lines: &[Notch("players", 17), Usable("players", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "queues_serve_until_name",
        must_contain: &[
            ("name@L12:dot", "name's resource has moved into push"),
            ("self.waiting@L10:dot", "pop_front borrows self.waiting mutably until the call returns"),
        ],
        lines: &[Usable("stop", 11, 14), Unusable("name", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "rc_get_mut",
        must_contain: &[
            ("score@L5-6:line", "you can't use score directly"),
            ("score@L14:dot", "score goes out of scope. Its Rc is dropped"),
            ("copy@L14:dot", "copy goes out of scope. Its Rc is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "rc_get_mut_when_alone",
        must_contain: &[
            ("score@L7-8:branch_line", "you can't use score directly"),
            ("value>score@L8:arrow", "the mutable borrow of score ends here"),
        ],
        lines: &[Unusable("score", 7, 8), Usable("score", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "rc_list_shared_tail",
        note: "`tail` is an Rc; `shared` still owns the list",
        must_contain: &[
            ("left@L20-21:line", "The second field of Cons(…) in left may have been moved out. You can't use left as a whole"),
            ("tail@L19:dot", "the immutable borrow of tail ends when Rc::strong_count returns"),
            ("tail@L20:dot", "tail goes out of scope. Its Rc is dropped."),
        ],
        lines: &[Usable("shared", 10, 21)],
        must_not_contain: &[("tail@L20:dot", "Its resource is dropped")],
        ..PROGRAM
    },
    Program {
        id: "rc_make_mut",
        must_contain: &[
            ("mine@L6-8:line", "You can't use mine directly here"),
            ("mine@L10:dot", "mine goes out of scope. Its Rc is dropped"),
        ],
        lines: &[Usable("yours", 6, 9)],
        ..PROGRAM
    },
    Program {
        id: "rc_make_mut_in_branch",
        must_contain: &[
            ("list@L7-8:branch_line", "You can't use list directly here"),
            ("own>list@L8:arrow", "the mutable borrow of list ends when push returns"),
        ],
        lines: &[Unusable("list", 7, 8), Usable("list", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "rc_refcell_account",
        note: "partner is still held after the loop and dropped on L16",
        must_contain: &[
            ("partner@L8-9:line", "You can't move partner, assign to it or borrow it mutably"),
            ("money@L11:dot", "money goes out of scope. Its resource is dropped"),
            ("account@L16:dot", "account goes out of scope. Its Rc is dropped"),
        ],
        lines: &[Leads("partner", 11, 16)],
        ..PROGRAM
    },
    Program {
        id: "rc_shared_config",
        must_contain: &[
            ("config@L16:dot", "You can't use config"),
            ("web@L19:dot", "You can't use web"),
        ],
        lines: &[Notch("db", 21)],
        ..PROGRAM
    },
    Program {
        id: "rc_try_unwrap",
        note: "an Rc: \"Its Rc is dropped.\"",
        must_contain: &[
            ("other@L7:dot", "You can't use other"),
            ("shared@L8:dot", "You can't use shared"),
            ("still_shared@L10:dot", "still_shared goes out of scope. Its Rc is dropped."),
        ],
        must_not_contain: &[("still_shared@L10:dot", "Its resource is dropped")],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_parent",
        note: "parent still owns the String; only p's Rc is dropped",
        must_contain: &[
            ("found@L20-21:line", "may have been moved out"),
            ("parent@L21:dot", "parent goes out of scope. Its Rc is dropped"),
            ("p@L18:dot", "p goes out of scope. Its Rc is dropped."),
        ],
        must_not_contain: &[
            ("p@L18:dot", "p goes out of scope. Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_upgrade",
        note: "an Rc and a Weak: neither end is said to be one",
        must_contain: &[
            ("owner@L9:dot", "You can't use owner"),
            ("value@L8:dot", "value goes out of scope. Its Rc is dropped."),
            ("watcher@L15:dot", "watcher goes out of scope. Its Weak is dropped."),
        ],
        must_not_contain: &[
            ("value@L8:dot", "Its resource is dropped"),
            ("watcher@L15:dot", "Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_upgrade_after_drop",
        must_contain: &[
            ("owner@L9:dot", "owner's resource has moved into drop"),
            ("owner@L5:dot", "The immutable borrow of owner ends when Rc::downgrade returns"),
        ],
        lines: &[Unusable("owner", 9, 14), Usable("watcher", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_upgrade_loop",
        must_contain: &[
            ("upgrade>text@L10:arrow", "text receives ownership of the payload from upgrade's result"),
        ],
        lines: &[Usable("text", 10, 11), Notch("text", 12), Usable("first", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "refcell_drop_guard",
        must_contain: &[
            ("balance@L5-6:line", "You can't move balance, assign to it or borrow it mutably"),
            ("account@L10:dot", "You can't use account"),
        ],
        lines: &[Usable("balance", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "refcell_guard_continue",
        must_contain: &[
            ("queue@L5-6:line", "You can't move queue, assign to it or borrow it mutably"),
        ],
        lines: &[Notch("queue", 11), Leads("queue", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "refcell_guard_in_condition_nested",
        must_contain: &[
            ("words@L5-6:branch_line", "You can't move words, assign to it or borrow it mutably"),
            ("(temporary 2)@L14:dot", "Rust drops the temporary Ref guard here"),
        ],
        lines: &[Usable("words", 5, 6), Leads("words", 6, 8)],
        ..PROGRAM
    },
    Program {
        id: "refcell_guard_in_while_let",
        must_contain: &[
            ("queue@L5-6:line", "You can't move queue, assign to it or borrow it mutably"),
        ],
        lines: &[Notch("queue", 11)],
        ..PROGRAM
    },
    Program {
        id: "refcell_into_inner",
        must_contain: &[
            ("log@L6:dot", "When keep is false, log goes out of scope. Its resource is dropped"),
            ("log@L8:dot", "You can't use log"),
            ("log@L14:dot", "You can't use log"),
        ],
        ..PROGRAM
    },
    Program {
        id: "refcell_match_on_borrow",
        lines: &[Notch("queue", 14), Usable("queue", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "refcell_swap_through_guards",
        must_contain: &[
            ("left@L6-12:line", "You can't move left, assign to it or borrow it mutably"),
            ("right@L7-10:line", "You can't move right, assign to it or borrow it mutably"),
            ("b@L10:dot", "You can't use b"),
        ],
        ..PROGRAM
    },
    Program {
        id: "results_all_problems",
        must_contain: &[
            ("numbers@L14-15:line", "numbers may have been moved out on an earlier path"),
            ("problems@L15:dot", "drops problems only if it still holds a value"),
        ],
        lines: &[Dashed("numbers", 14, 15), Dashed("problems", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "results_match_two_errors",
        must_contain: &[
            ("step@L27:dot", "step's resource has moved"),
            ("first@L28:dot", "the immutable borrow of first ends when the call in println! returns"),
        ],
        lines: &[Notch("first", 29), Notch("second", 29)],
        ..PROGRAM
    },
    Program {
        id: "results_order_paid_or_short",
        must_contain: &[
            ("order.item@L16:dot", "move from order.item to the Ok payload"),
            ("order@L17:dot", "Nothing is left to drop"),
        ],
        lines: &[Notch("order", 13), Usable("wallet", 20, 30)],
        ..PROGRAM
    },
    Program {
        id: "results_send_until_ok",
        must_contain: &[
            ("message@L12:dot", "You can't use message until you assign it a new value"),
            ("message@L14:dot", "This write runs no destructor for message"),
        ],
        lines: &[NoNotch("message", 14), Unusable("message", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "results_store_or_return",
        must_contain: &[
            ("name@L5:dot", "name goes out of scope. Its resource is dropped"),
            ("names@L7:dot", "the immutable borrow of *names ends here"),
        ],
        lines: &[Notch("name", 5), Usable("names", 14, 22)],
        ..PROGRAM
    },
    Program {
        id: "results_window_or_reason",
        note: "no line for the failed guard",
        must_contain: &[
            ("title@L18:dot", "title's resource has moved"),
            ("bad@L27-28:line", "The Err part of bad may have been moved out"),
        ],
        lines: &[Notch("title", 17), Notch("reason", 27)],
        known_wrong_lines: &[Leads("text", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "rwlock_read_in_block",
        must_contain: &[
            ("now>speed@L8:arrow", "The immutable borrow of speed ends here"),
        ],
        lines: &[Usable("speed", 4, 13), Notch("change", 12), Notch("now", 8)],
        ..PROGRAM
    },
    Program {
        id: "rwlock_read_then_write",
        must_contain: &[
            ("settings@L6-8:line", "You can't move settings, assign to it or borrow it mutably"),
            ("theme@L8:dot", "theme goes out of scope. Its resource is dropped"),
            ("theme@L13:dot", "When is_dark is true, theme goes out of scope. Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "rwlock_write_in_loop",
        must_contain: &[
            ("list@L11:dot", "list's resource has moved into drop"),
            ("names@L11:dot", "the immutable borrow of names ends when drop returns"),
        ],
        lines: &[Unusable("name", 10, 12), Unusable("list", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "sets_first_repeat",
        note: "repeated may hold a reference into words, which L18 moves",
        must_contain: &[
            ("words@L14-15:line", "you can't move words"),
            ("words@L18:dot", "You can't use words"),
            ("repeated@L18-19:line", "You can't use this value of repeated after the move on L18. That would keep words immutably borrowed"),
        ],
        lines: &[Unusable("repeated", 18, 19)],
        must_not_contain: &[("repeated@L18-19:line", "repeated still holds a value")],
        ..PROGRAM
    },
    Program {
        id: "sets_insert_or_skip",
        must_contain: &[
            ("name@L7:dot", "the immutable borrow of name ends when clone returns"),
            ("name@L11:dot", "name's resource has moved into push"),
        ],
        lines: &[Usable("name", 7, 8), Unusable("name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "sets_intersection",
        must_contain: &[
            ("mine@L6-7:line", "You can't move mine, assign to it or borrow it mutably"),
            ("yours@L6-7:line", "You can't move yours, assign to it or borrow it mutably"),
            ("both@L7-11:line", "You can't use both after insert on L8"),
        ],
        ..PROGRAM
    },
    Program {
        id: "sets_remove_found",
        must_contain: &[
            ("open@L5:dot", "The immutable borrow of open ends when cloned returns"),
            ("first@L6:dot", "moving the String in first out means you can't use first as a whole"),
        ],
        lines: &[Usable("open", 5, 11), Dashed("first", 7, 9)],
        ..PROGRAM
    },
    Program {
        id: "sets_take",
        must_contain: &[
            ("tag@L7:dot", "You can't use tag"),
            ("copy@L12:dot", "You can't use copy"),
        ],
        lines: &[Notch("removed", 11)],
        ..PROGRAM
    },
    Program {
        id: "shadow_arm_payload_twice",
        must_contain: &[
            ("value₂@L4:dot", "value₂(L4) now holds a String moved from the String in value"),
            ("value@L12-14:line", "The String in value may have been moved out"),
        ],
        lines: &[Notch("value₂", 8), NoNotch("value", 14)],
        ..PROGRAM
    },
    Program {
        id: "shadow_in_branch_else_returns",
        must_contain: &[
            ("title@L8:dot", "title's resource has moved to title₂(L8)"),
            ("title@L5:dot", "The immutable borrow of title ends when to_uppercase returns"),
        ],
        lines: &[Usable("title", 11, 14), Notch("title", 14)],
        ..PROGRAM
    },
    Program {
        id: "shadow_in_loop_value",
        note: "`total` has its value from L14 on; the borrow is from L3, the variable from L2",
        must_contain: &[
            ("line₂@L10:dot", "the immutable reborrow through line₂ ends here"),
            ("line@L14-15:line", "While L3's immutable borrow of line from L2 lasts"),
        ],
        lines: &[Usable("part₂", 12, 13)],
        known_wrong_lines: &[Usable("total", 14, 15)],
        must_not_contain: &[("line@L14-15:line", "line from L2 from L3")],
        ..PROGRAM
    },
    Program {
        id: "shadow_inner_block",
        must_contain: &[
            ("name@L10:dot", "name's resource has moved to name₂"),
            ("name@L14-16:line", "may have been moved out on an earlier path"),
        ],
        lines: &[NoNotch("name", 16)],
        ..PROGRAM
    },
    Program {
        id: "shadow_moved_twice",
        must_contain: &[
            ("line@L6:dot", "You can't use line"),
            ("line₃@L8-9:line", "you can't move line₃ from L7, change it or borrow it mutably"),
            ("s@L2:dot", "You can't use s"),
        ],
        ..PROGRAM
    },
    Program {
        id: "shadow_parse_guess",
        note: "garbled name of the shadowed guess",
        must_contain: &[
            ("guess@L14:dot", "guess goes out of scope. Its resource is dropped"),
            ("guess@L3-5:line", "While L3's immutable borrow of guess from L2 lasts"),
        ],
        must_not_contain: &[("guess@L3-5:line", "from L2 from L3")],
        ..PROGRAM
    },
    Program {
        id: "shadow_scopes",
        must_contain: &[
            ("price@L4:dot", "The immutable borrow of price ends when len returns"),
        ],
        lines: &[Usable("price", 2, 3), Notch("price", 16)],
        ..PROGRAM
    },
    Program {
        id: "slices_array_of_strings",
        must_contain: &[
            ("pair@L12-14:line", "pair.0 was moved out, so you can't use pair as a whole. You can still read pair.1"),
            ("names@L7-14:line", "names[0] and names[2] were moved out. You can't use names as a whole"),
        ],
        lines: &[Unusable("first", 9, 14), Unusable("last", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_bubble_sort",
        must_contain: &[
            ("names@L7:dot", "swap borrows *names mutably until the call returns"),
            ("names@L20:dot", "The mutable borrow of names ends when sort returns"),
        ],
        lines: &[Usable("names", 19, 22), Notch("names", 22)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_best_week",
        note: "the borrow that ends on L11 is one an earlier pass left in `best`; `sum` gets the iterator; the dot on L14 has no line and no text",
        must_contain: &[
            ("week@L7:dot", "this is the last direct use of the reference in week"),
            ("steps@L16:dot", "the immutable borrow of steps ends when the call in println! returns"),
        ],
        // Right: "sum takes ownership of the iterator", and which pass's `week` is meant.
        known_wrong: &[
            ("week@L11:dot", "the immutable borrow of *week ends here if present"),
            ("week@L10:call", "sum takes ownership of iter's result for *week"),
        ],
        lines: &[Usable("steps", 2, 19)],
        known_wrong_lines: &[NoLooseDot("week", 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_keep_last",
        note: "`last` still borrows from `codes`; after drop(codes) a read of `last` is E0505",
        must_contain: &[
            ("codes@L4-5:line", "you can't move codes, change it or borrow it mutably"),
            ("last@L9-11:line", "You can't use this value of last after the move on L10. That would keep codes immutably borrowed"),
        ],
        lines: &[Unusable("codes", 10, 11), Unusable("last", 10, 11)],
        must_not_contain: &[
            ("last@L9-11:line", "last holds a value of type Option here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_mut_rows",
        must_contain: &[
            ("pixels@L11:dot", "After the loop, the mutable borrow of pixels ends here"),
            ("row@L6-7:line", "While (*row)[1] is borrowed mutably, you can't use row as a whole"),
        ],
        lines: &[Unusable("pixels", 4, 11), Usable("pixels", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_rows",
        note: "`rows` holds slices of `letters`: after drop(letters) a read of `rows` is E0505",
        must_contain: &[
            ("letters@L4-5:line", "letters is borrowed immutably. You can read letters, but you can't move it, assign to it or borrow it mutably"),
            ("letters@L13:dot", "You can't use letters"),
        ],
        lines: &[Unusable("letters", 13, 14), Unusable("rows", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_totals",
        must_contain: &[
            ("rain@L4-6:line", "You can read rain, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("rain", 4, 5), Usable("total", 8, 9), Notch("rain", 12)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_windows",
        note: "data is used after the loop",
        must_contain: &[
            ("data@L3-4:line", "You can't use it directly here"),
            ("data@L5:dot", "When chunk.len() < 2, the mutable borrow of data ends here"),
            ("data@L10-12:line", "you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[NoStop("data", 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_command_patterns",
        note: "`log` is used on L5 and L6 on another outcome; the text doesn't say which it means",
        must_contain: &[
            ("new@L6:dot", "The immutable reborrow through new ends when to_string returns"),
            ("log@L3:dot", "When the slice has two elements and doesn't start with \"add\", log isn't used again."),
            ("log@L3:dot", "When the slice has two elements and starts with \"add\", this is the last direct use of log."),
        ],
        lines: &[Usable("log", 14, 18), Notch("log", 18)],
        must_not_contain: &[
            ("log@L3:dot", "On this path, no further direct use of the reference parameter log is needed"),
            ("log@L3:dot", "On this path, this is the last direct use"),
        ],
        ..PROGRAM
    },
    Program {
        id: "slices_copy_row_up",
        note: "`last` borrows `*below` to L10, on every pass, so `below` can't be borrowed mutably",
        must_contain: &[
            ("rows@L11:dot", "After the loop, the mutable borrow of rows ends here"),
            ("last@L10:dot", "the immutable reborrow through last ends when copy_from_slice returns"),
        ],
        // Right: "While the immutable reborrow from L5 lasts, you can't change *below through below."
        known_wrong: &[("below@L5-6:line", "below holds a mutable reference here.")],
        lines: &[Unusable("rows", 4, 11), Usable("rows", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_double_ends",
        note: "while `first` and `last` are used, a read of `values` is E0502",
        must_contain: &[
            ("scores@L12:dot", "The mutable borrow of scores ends when double_ends returns"),
            ("values@L2-3:line", "While the last element of *values is borrowed mutably, you can't use values as a whole."),
        ],
        lines: &[Unusable("values", 2, 3), Unusable("values", 5, 6)],
        must_qualify: &[
            ("values@L2-3:line", "values holds a mutable reference here", "While the last element of *values is borrowed mutably, you can't use values as a whole."),
        ],
        ..PROGRAM
    },
    Program {
        id: "slices_get_disjoint_swap",
        must_contain: &[
            ("kept@L8:dot", "copy from kept to *right"),
            ("lamps@L14:dot", "The mutable borrow of lamps ends when swap_brightness returns"),
        ],
        lines: &[Unusable("lamps", 5, 8), Usable("lamps", 13, 17)],
        ..PROGRAM
    },
    Program {
        id: "slices_largest_ref",
        must_contain: &[
            ("numbers@L15:dot", "the immutable borrow of numbers ends here"),
            ("numbers@L17-18:line", "can't move, reassign or mutably borrow it"),
        ],
        lines: &[Usable("numbers", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "slices_pattern_ends_or_else",
        must_contain: &[("queue@L8:dot", "the mutable borrow of queue ends here")],
        lines: &[Unusable("queue", 4, 7), Usable("queue", 8, 13), Arrow("queue", "last", 4)],
        ..PROGRAM
    },
    Program {
        id: "slices_pattern_ends_smallest",
        note: "the pattern borrows both elements, but only `first` gets an arrow",
        must_contain: &[("names@L3-4:line", "names is mutably borrowed through first and last")],
        // Right: an arrow like that of `first`.
        lines: &[Unusable("names", 3, 4), Usable("names", 4, 6)],
        known_wrong_lines: &[Arrow("names", "last", 3)],
        ..PROGRAM
    },
    Program {
        id: "slices_pattern_swap_ends",
        note: "the pattern borrows both elements, but only `first` gets an arrow; learners don't know the \"temporary reference\"",
        must_contain: &[
            ("names@L11-14:line", "names[0], names[1], and names[2] were moved out"),
            ("c@L13:dot", "c's resource has moved into drop"),
        ],
        // Right: "last now holds a mutable reference", with an arrow like that of `first`.
        known_wrong: &[("last@L8:dot", "Rust stops tracking this reborrow through the temporary reference")],
        lines: &[Unusable("names", 8, 10), Unusable("names", 11, 14)],
        known_wrong_lines: &[Arrow("names", "last", 8)],
        ..PROGRAM
    },
    Program {
        id: "slices_patterns",
        must_contain: &[
            ("first@L5:dot", "first now holds an immutable reference"),
            ("words@L11:dot", "The immutable borrow of words ends when describe returns"),
        ],
        lines: &[Notch("words", 15)],
        ..PROGRAM
    },
    Program {
        id: "slices_return_mut_param",
        note: "rustc accepts a write to `values[0]` on L5",
        must_contain: &[("values@L3:dot", "the return value receives an immutable reference to *values")],
        // Right: a filled line.
        lines: &[Usable("kept", 5, 8)],
        known_wrong_lines: &[Solid("values", 4, 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_sort_rest_behind_first",
        must_contain: &[
            ("leader@L10:dot", "this is the last direct use of the reference in leader"),
            ("line@L11:dot", "the mutable borrow of *line ends here"),
        ],
        lines: &[Unusable("line", 6, 10), Usable("line", 15, 21)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_at_mut",
        must_contain: &[
            ("scores@L3-6:line", "mutably borrowed through left and right"),
            ("scores@L6-7:line", "mutably borrowed through right"),
            ("scores@L9:dot", "the mutable borrow of scores ends here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "slices_split_at_mut_swap_ends",
        must_contain: &[
            ("back@L7-8:line", "While the mutable reborrow from L7 lasts, you can't use *back through back"),
            ("names@L9:dot", "matching None, the mutable borrow of *names ends here"),
        ],
        lines: &[Unusable("names", 6, 8), Usable("names", 15, 17)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_at_mut_until_break",
        must_contain: &[
            ("totals@L4-5:line", "totals is mutably borrowed through first and second"),
            ("totals@L11:dot", "The mutable borrow of totals ends when the call in println! returns"),
        ],
        lines: &[Unusable("totals", 3, 11), Usable("totals", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_first_let_else",
        note: "a variable keeps its spelling: `argument` is not `Argument`",
        must_contain: &[
            ("words@L6-7:line", "You can read words, but you can't move it, assign to it or borrow it mutably"),
            ("words@L10:dot", "words's resource has moved into drop"),
            ("argument@L7-8:line", "argument holds an immutable reference here."),
        ],
        lines: &[Unusable("command", 10, 11)],
        must_not_contain: &[
            ("argument@L7-8:line", "Argument holds an immutable reference here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "slices_split_first_mut",
        must_contain: &[
            ("rest@L3:dot", "You can't use rest"),
            ("values@L2-3:line", "you can't use *values through values"),
            ("values@L6:dot", "the mutable borrow of *values ends here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "slices_split_first_recursion",
        must_contain: &[
            ("rest@L3:dot", "rest now holds an immutable reference"),
        ],
        lines: &[Usable("numbers", 9, 10), Notch("numbers", 11)],
        ..PROGRAM
    },
    Program {
        id: "slices_squeeze_repeats",
        note: "rustc accepts a write to `values[0]` on L5",
        must_contain: &[
            ("values@L17-18:line", "The immutable reference short keeps the mutable borrow of values active"),
            ("values@L18:dot", "The mutable borrow of values ends when the call in println! returns"),
        ],
        // Right: a filled line.
        lines: &[Unusable("values", 17, 18), Usable("values", 18, 21)],
        known_wrong_lines: &[Solid("values", 4, 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_sum_recursive",
        must_contain: &[
            ("boxed@L15:dot", "The immutable borrow of *boxed ends when len returns"),
        ],
        lines: &[Unusable("numbers", 14, 16), Usable("numbers", 11, 14), Notch("boxed", 16)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_count_rises",
        must_contain: &[
            ("steepest@L19-21:line", "steepest still holds a value. You can't use steepest after push on L20. That would keep depths immutably borrowed across the call"),
        ],
        lines: &[Usable("rises", 2, 3), Usable("depths", 13, 20), Unusable("steepest", 20, 21)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_deepest_fall",
        note: "`deepest` is written after both arms (L13), not on the `match` row; the borrow that ends is one an earlier pass left in `deepest`; no line for the failed guard",
        must_contain: &[
            ("prices@L16:dot", "the immutable borrow of prices ends when the call in println! returns"),
            ("old@L11:dot", "this is the last direct use of the reference in old"),
        ],
        // Right: that sentence on L13, and which pass's `pair` is meant.
        known_wrong: &[
            ("deepest@L10:dot", "deepest now holds an Option"),
            ("pair@L11:dot", "the immutable borrow of *pair ends here if present"),
        ],
        lines: &[Usable("falls", 3, 19)],
        known_wrong_lines: &[Forks("deepest", 11, 12), Forks("pair", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_first_drop",
        must_contain: &[
            ("temps@L15:dot", "When Rust matches None, the immutable borrow of temps ends here"),
            ("temps@L13-14:line", "While the immutable borrow of temps from L13 lasts, you can't move temps"),
        ],
        lines: &[Usable("temps", 15, 18), Notch("temps", 18)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_return",
        must_contain: &[
            ("numbers@L12:dot", "The immutable borrow of numbers ends when is_sorted returns"),
            ("numbers@L13:dot", "numbers's resource has moved into drop"),
        ],
        lines: &[Unusable("numbers", 13, 14), Usable("numbers", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_until_drop",
        note: "`heights` is used after the loop, so its line must not end at the `break`",
        must_contain: &[
            ("heights@L4-5:line", "You can read heights, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("heights", 4, 5), NoStop("climbs", 6), NoStop("heights", 6)],
        ..PROGRAM
    },
    Program {
        id: "strings_build_and_view",
        must_contain: &[
            ("words@L9:dot", "After the loop, the immutable borrow of words ends here"),
            ("line@L10-11:line", "can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("line", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "strings_build_beside_then_assign",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `word` is still used below",
        must_contain: &[
            ("line@L15:dot", "After the loop, the immutable borrow of line ends here"),
            ("short@L16:dot", "short's resource has moved"),
        ],
        // Right: which pass's `word` is meant.
        known_wrong: &[("word@L9:dot", "where present, the immutable borrow of *word ends here")],
        lines: &[Notch("line", 16), Usable("line", 3, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_capitalize",
        must_contain: &[
            ("words@L16-19:line", "words is borrowed immutably. You can read words, but you can't move it, assign to it or borrow it mutably"),
            ("out@L8:dot", "You can't use out until you assign it a new value"),
        ],
        lines: &[Usable("words", 16, 21), Notch("title", 21)],
        ..PROGRAM
    },
    Program {
        id: "strings_char_indices",
        must_contain: &[
            ("tail@L14:dot", "In the Some arm, tail holds an immutable reference"),
            ("word@L16-17:line", "you can't move word, change it or borrow it mutably"),
        ],
        ..PROGRAM
    },
    Program {
        id: "strings_char_indices_break",
        note: "`text` is used after the loop, so its line must not end at the `break`",
        must_contain: &[
            ("text@L4-5:line", "You can read text, but you can't move it, assign to it or borrow it mutably"),
            ("i>split@L6:arrow", "copy from i to split"),
        ],
        lines: &[NoStop("split", 7), NoStop("text", 7)],
        ..PROGRAM
    },
    Program {
        id: "strings_char_indices_return",
        must_contain: &[
            ("i>caller@L4:arrow", "copy from i to the Some payload of the return value"),
        ],
        lines: &[Usable("text", 2, 3), Usable("room", 12, 13), Notch("room", 14)],
        ..PROGRAM
    },
    Program {
        id: "strings_collect_words",
        note: "the closure returns and finishes here, not main",
        must_contain: &[
            ("text@L3-8:line", "can't move it, assign to it or borrow it mutably"),
            ("words@L8-11:line", "You can't use words after the move on L9"),
            ("to_string>caller@L8:arrow", "The call to to_string supplies the closure's return value."),
            ("w@L8:dot", "the closure has finished using parameter w directly."),
        ],
        must_not_contain: &[
            ("to_string>caller@L8:arrow", "this function's return value"),
            ("w@L8:dot", "the function has finished using parameter w"),
        ],
        ..PROGRAM
    },
    Program {
        id: "strings_concat_plus",
        note: "the closure returns next's result, not main; nothing is shadowed",
        must_contain: &[
            ("first@L4:dot", "You can't use first"),
            ("next>caller@L6:arrow", "The call to next supplies the closure's return value."),
            ("loud@L9-10:line", "loud isn't in scope until its let ends."),
        ],
        lines: &[Dashed("full", 12, 14)],
        must_not_contain: &[
            ("next>caller@L6:arrow", "this function's return value"),
            ("loud@L9-10:line", "The new loud isn't in scope"),
        ],
        ..PROGRAM
    },
    Program {
        id: "strings_count_runs",
        must_contain: &[
            ("letters@L8:dot", "letters's value has moved"),
            ("result@L5:dot", "When Rust matches None, result's resource has moved"),
        ],
        lines: &[Unusable("letters", 8, 19), Usable("last", 6, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_first_word",
        must_contain: &[
            ("sentence@L13-14:line", "sentence is borrowed immutably through word"),
        ],
        lines: &[Unusable("word", 15, 17), Usable("sentence", 13, 17), Notch("sentence", 17)],
        ..PROGRAM
    },
    Program {
        id: "strings_first_word_match",
        must_contain: &[
            ("line@L10-12:line", "can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("line", 13, 14), Notch("line", 16)],
        ..PROGRAM
    },
    Program {
        id: "strings_get_mut_range",
        must_contain: &[
            ("name@L2-3:line", "you can't use *name through name"),
            ("name@L3:dot", "the mutable borrow of *name ends"),
            ("names@L10-12:line", "You can't use it directly here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "strings_heading_then_insert",
        note: "one end of the borrow, told twice, as the checker's work and not as Rust's rule",
        must_contain: &[
            ("page@L3:dot", "The immutable borrow of page ends when find returns"),
            ("page@L13:dot", "insert_str borrows page mutably"),
        ],
        // Right: "… the immutable borrow of page ends when the call in println! returns."
        known_wrong: &[("page@L9:dot", "the checker stops tracking a possible immutable borrow of page here. The checker stops tracking")],
        lines: &[Notch("page", 10), Usable("page", 12, 15)],
        ..PROGRAM
    },
    Program {
        id: "strings_join_with_and",
        note: "`enumerate` gets the iterator that `iter` returned; there is no result \"for *names\"",
        must_contain: &[
            ("result@L11:dot", "result's resource has moved"),
            ("names@L17:dot", "push borrows names mutably"),
        ],
        // Right: "enumerate takes ownership of the iterator."
        known_wrong: &[("names@L3:call", "enumerate takes ownership of iter's result for *names")],
        lines: &[Usable("names", 15, 20), Notch("all", 20)],
        ..PROGRAM
    },
    Program {
        id: "strings_lines_then_move",
        must_contain: &[
            ("letter@L10:dot", "letter's value moves to posted"),
            ("lines@L6:dot", "lines's value has moved into last"),
        ],
        lines: &[Usable("letter", 3, 10), Unusable("letter", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "strings_longest_line",
        must_contain: &[
            ("text@L4-5:line", "you can't move text, change it or borrow it mutably"),
            ("text@L6-7:line", "you can't move text, change it or borrow it mutably"),
            ("text@L13:dot", "text's resource has moved into into_bytes"),
        ],
        ..PROGRAM
    },
    Program {
        id: "strings_longest_word",
        must_contain: &[
            ("word@L4:dot", "the immutable reborrow through word ends when len returns"),
        ],
        lines: &[Usable("best", 7, 9), Unusable("text", 17, 19), Unusable("best", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "strings_markdown_line",
        must_contain: &[
            ("html@L9:dot", "html moves into +"),
            ("page@L20:dot", "After the loop, the immutable borrow of page ends here"),
        ],
        lines: &[Usable("page", 16, 22), Unusable("html", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "strings_pig_latin",
        must_contain: &[
            ("phrase@L16-18:line", "phrase is borrowed immutably. You can read phrase, but you can't move it, assign to it or borrow it mutably"),
        ],
        lines: &[Usable("word", 4, 6), Usable("out", 15, 16), Notch("out", 20)],
        ..PROGRAM
    },
    Program {
        id: "strings_pop_while",
        lines: &[Notch("number", 12), Usable("number", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "strings_previous_word",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `word` is still used below",
        must_contain: &[
            ("line@L10:dot", "After the loop, the immutable borrow of line ends here"),
            ("previous@L9:dot", "previous now holds an immutable reborrow through word"),
        ],
        // Right: which pass's `word` is meant.
        known_wrong: &[("word@L7:dot", "where present, the immutable borrow of *word ends here")],
        lines: &[Usable("line", 2, 11)],
        ..PROGRAM
    },
    Program {
        id: "strings_replace_in_loop",
        must_contain: &[
            ("comment@L14:dot", "truncate(4) borrows comment mutably"),
            ("shown@L13:dot", "This is the last direct use of the reference in shown"),
        ],
        lines: &[Notch("comment", 8), Notch("stars", 10)],
        ..PROGRAM
    },
    Program {
        id: "strings_rest_after_comma",
        must_contain: &[
            ("fields@L11-13:line", "You can't use fields after the move on L12"),
            ("line@L11:dot", "the immutable borrow of line ends when the call in println! returns"),
        ],
        lines: &[Unusable("line", 12, 13), Usable("rest", 4, 10)],
        ..PROGRAM
    },
    Program {
        id: "strings_return_local_owned",
        must_contain: &[
            ("text@L10:dot", "text's resource has moved"),
            ("text@L8:dot", "text goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("text", 8), Usable("name", 14, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_reuse_line_buffer",
        must_contain: &[
            ("buffer@L8:dot", "In the if word.is_empty() branch, the immutable borrow of buffer ends here"),
            ("word@L13:dot", "this is the last direct use of the reference in word"),
        ],
        lines: &[Usable("buffer", 11, 17), Notch("buffer", 17)],
        ..PROGRAM
    },
    Program {
        id: "strings_split_once",
        must_contain: &[
            ("line@L10-11:line", "you can't move line, change it or borrow it mutably"),
            ("line@L14:dot", "You can't use line"),
            ("pair@L12-16:line", "You can't use pair after the move on L14"),
        ],
        ..PROGRAM
    },
    Program {
        id: "strings_split_unit",
        must_contain: &[
            ("size@L15:dot", "In the Err arm, the immutable borrow of size ends here"),
            ("size@L17:dot", "Rust drops the old value in size before replacing it"),
        ],
        lines: &[Notch("size", 17), Unusable("doubled", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "strings_trim_shadow",
        note: "garbled name of the shadowed input",
        must_contain: &[
            ("raw@L15:dot", "You can't use raw"),
            ("input@L4:dot", "input goes out of scope. Its resource is dropped"),
            ("input@L2-3:line", "While L2's immutable borrow of input from L1 lasts"),
        ],
        must_not_contain: &[("input@L2-3:line", "from L1 from L2")],
        ..PROGRAM
    },
    Program {
        id: "strings_trim_through_mut",
        must_contain: &[
            ("line@L11-13:line", "The immutable reference answer keeps the mutable borrow of line active. You can't use line directly here"),
            ("answer@L13:dot", "The immutable reborrow through answer ends when eq returns"),
        ],
        lines: &[Usable("input", 2, 5), Unusable("answer", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_wrap_lines",
        must_contain: &[
            ("line@L6:dot", "line's resource has moved into push. You can't use line until you assign it a new value"),
            ("line@L7:dot", "line owns a String from String::new again after the move"),
        ],
        lines: &[Usable("lines", 18, 23), NoNotch("line", 7)],
        ..PROGRAM
    },
    Program {
        id: "structs_clone_title_then_push",
        must_contain: &[
            ("title@L18-19:line", "title may have been moved out on an earlier path"),
            ("book@L14:dot", "book's resource has moved into push"),
        ],
        lines: &[Notch("thickest", 17), Unusable("book", 14, 19)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_array",
        note: "both fields are built there from constants; nothing is copied",
        lines: &[Usable("board", 6, 8), NoNotch("board", 8)],
        must_contain: &[
            ("board.points@L6:dot", "board.points[2] receives a constant."),
            ("board.pair@L6:dot", "board.pair.1 receives a constant."),
        ],
        must_not_contain: &[
            ("board.points@L6:dot", "board.points now holds a copy"),
            ("board.pair@L6:dot", "board.pair now holds a copy"),
        ],
        ..PROGRAM
    },
    Program {
        id: "structs_field_borrow_until_break",
        note: "the borrow of `hero.health` ends only on the way that leaves early, so that way needs a lane of its own",
        must_contain: &[("hero.health@L11:dot", "the mutable borrow of hero.health created for health ends here")],
        // Right: split at the `if`, as the line of `hero.health` does.
        lines: &[OtherLane("hero.health", 12, 15), Unusable("hero", 8, 11), Usable("hero.bag", 7, 17)],
        known_wrong_lines: &[OtherLane("hero", 12, 15)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_borrow_until_return",
        note: "the borrow of `hero.health` ends only on the way that leaves early, so that way needs a lane of its own",
        must_contain: &[("hero.health@L10:dot", "the mutable borrow of hero.health created for health ends here")],
        // Right: split at the `if`, as the line of `hero.health` does.
        lines: &[OtherLane("hero.health", 10, 14), Unusable("hero", 8, 10), Notch("hero", 12)],
        known_wrong_lines: &[OtherLane("hero", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_read_until_break",
        note: "the borrow of `hero.health` ends only on the way that leaves early, so that way needs a lane of its own; here the line of the field doesn't split either",
        must_contain: &[("hero.health@L11:dot", "The immutable borrow of hero.health ends when *health > 3 and continues when (*health > 3) is false")],
        // Right: both split at the `if`.
        lines: &[Usable("hero.bag", 7, 19)],
        known_wrong_lines: &[OtherLane("hero", 13, 16), OtherLane("hero.health", 13, 16)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_some_ref",
        note: "the field is built from a fresh reference; nothing is copied",
        lines: &[Usable("name", 6, 8), Notch("name", 8), NoNotch("cars", 8)],
        must_contain: &[
            ("cars.at@L6:dot", "The Some payload of cars.at receives an immutable reference to name."),
        ],
        must_not_contain: &[("cars.at@L6:dot", "cars.at now holds a copy")],
        ..PROGRAM
    },
    Program {
        id: "structs_parser_owns_text",
        note: "`word` borrows `self.text` to L10: rustc rejects `&mut *self` on L9 (E0502)",
        must_contain: &[
            ("text@L23:dot", "text moves to parser.text"),
            ("self.text@L10:dot", "the immutable borrow of self.text ends when parse returns"),
        ],
        // Right: "While the immutable reborrow from L9 lasts, you can't assign to self.text through self."
        known_wrong: &[("self@L9-10:line", "self holds a mutable reference here.")],
        lines: &[Unusable("text", 23, 27), Usable("self.errors", 8, 17)],
        ..PROGRAM
    },
    Program {
        id: "structs_read_entry_before_push",
        must_contain: &[
            ("diary.entries@L8:dot", "In the Some arm, the immutable borrow of diary.entries ends when the call in println! returns"),
            ("diary.entries@L11:dot", "push borrows diary.entries mutably"),
        ],
        lines: &[Usable("diary.entries", 6, 13), Usable("diary", 16, 20)],
        ..PROGRAM
    },
    Program {
        id: "structs_score_while_reading_questions",
        must_contain: &[
            ("quiz.score@L18:dot", "this assignment changes quiz.score"),
            ("quiz.questions@L16-17:line", "While the immutable borrow of quiz.questions from L16 lasts"),
        ],
        lines: &[Usable("quiz.score", 16, 25), Unusable("sum", 14, 25)],
        ..PROGRAM
    },
    Program {
        id: "structs_two_fields_loop_break",
        note: "\"it\" can mean `hero` or `hero.health`; the line of `hero` doesn't split at the `if` on L12 (stated in `structs_field_borrow_until_break`)",
        must_contain: &[
            ("hero.health@L13:dot", "the mutable borrow of hero.health created for health ends here"),
            ("hero.bag@L12:dot", "the mutable borrow of hero.bag created for bag ends here"),
        ],
        // Right: "…, you can't use hero as a whole."
        known_wrong: &[("hero@L15-17:line", "While L9's mutable borrow of hero.health lasts, you can't use it directly")],
        lines: &[Usable("hero", 17, 19), Unusable("hero.health", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "temps_bind_the_line",
        must_contain: &[
            ("lower@L12:dot", "The immutable borrow of lower ends when len returns"),
            ("colours@L11:dot", "When the loop runs out of items, the immutable borrow of colours ends here"),
        ],
        lines: &[Usable("lower", 4, 13), Usable("line", 3, 13)],
        ..PROGRAM
    },
    Program {
        id: "temps_bind_the_list",
        must_contain: &[
            ("rows@L14:dot", "the immutable borrow of rows ends when the call in println! returns"),
            ("rows@L10:dot", "rows goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("rows", 10), Usable("rows", 12, 17)],
        // The fn mark of a returned value has no data-rv-to.
        known_wrong_attributes: &["↩@L3:fn:output"],
        ..PROGRAM
    },
    Program {
        id: "temps_builder_in_two_steps",
        must_contain: &[
            ("query@L19:dot", "only borrows query mutably (requires mut on query) until the call returns"),
            ("query.parts@L22:dot", "the mutable borrow of query ends when only returns"),
        ],
        lines: &[Usable("query", 18, 25)],
        ..PROGRAM
    },
    Program {
        id: "temps_extended_by_let",
        note: "the id has a space in it",
        lines: &[Notch("lines", 16)],
        must_contain: &[
            ("lines@L15:dot", "The immutable borrow of lines ends when len returns."),
        ],
        ..PROGRAM
    },
    Program {
        id: "temps_in_statement",
        must_contain: &[
            ("name@L3-6:line", "can't move it, assign to it or borrow it mutably"),
            ("name@L6-7:line", "you can't move name, change it or borrow it mutably"),
            ("name@L9:dot", "You can't use name"),
        ],
        ..PROGRAM
    },
    Program {
        id: "threads_arc_clone_loop",
        must_contain: &[
            ("waiters@L9-11:line", "You can't move it, change it or borrow it mutably here"),
            ("menu@L8:dot", "the immutable borrow of menu ends when clone returns"),
        ],
        lines: &[Unusable("copy", 11, 12), Unusable("waiters", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_arc_mutex",
        note: "an Arc: \"Its Arc is dropped.\"",
        must_contain: &[
            ("handle@L13:dot", "You can't use handle"),
            ("handles@L15:dot", "You can't use handles"),
            ("counter@L19:dot", "counter goes out of scope. Its Arc is dropped."),
        ],
        must_not_contain: &[("counter@L19:dot", "Its resource is dropped")],
        ..PROGRAM
    },
    Program {
        id: "threads_arc_try_unwrap",
        must_contain: &[
            ("log@L14:dot", "log's resource has moved into Arc::try_unwrap. You can't use log."),
        ],
        ..PROGRAM
    },
    Program {
        id: "threads_channel",
        must_contain: &[
            ("owned@L9:dot", "You can't use owned"),
            ("word@L14:dot", "You can't use word"),
            ("handle@L16:dot", "You can't use handle"),
        ],
        ..PROGRAM
    },
    Program {
        id: "threads_channel_basic",
        must_contain: &[
            ("tx@L7:dot", "You can't use tx"),
            ("rx@L11:dot", "The immutable borrow of rx ends when recv returns"),
        ],
        lines: &[Unusable("tx", 10, 14), Unusable("greeting", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_channel_loop",
        must_contain: &[
            ("sender@L6:dot", "sender's resource has moved"),
            ("receiver@L11:dot", "receiver's resource has moved"),
        ],
        lines: &[Unusable("sender", 10, 11), Unusable("receiver", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "threads_channel_moves_text",
        must_contain: &[
            ("note@L6:dot", "note's resource has moved into send"),
            ("recv>text@L11:arrow", "text receives ownership of the payload from recv's result"),
        ],
        lines: &[Unusable("note", 9, 14), Unusable("sender", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_clone_before_move",
        must_contain: &[
            ("for_thread@L7:dot", "You can't use for_thread"),
            ("handle@L10-12:line", "may have been moved out on an earlier path"),
        ],
        lines: &[NoNotch("handle", 12), Usable("message", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "threads_clone_for_thread",
        must_contain: &[
            ("for_thread@L9:dot", "move from the captured for_thread"),
            ("worker@L12:dot", "worker's resource has moved into join"),
        ],
        lines: &[Usable("title", 5, 16), Unusable("for_thread", 10, 16)],
        ..PROGRAM
    },
    Program {
        id: "threads_give_data_back",
        note: "`unwrap` gets the Result that `join` returned; there is no result \"for handle\"",
        must_contain: &[
            ("scores@L6:dot", "scores's resource has moved"),
            ("scores₂@L12:dot", "scores₂ now holds a Vec"),
        ],
        // Right: "unwrap takes ownership of join's result."
        known_wrong: &[("handle@L12:dot", "unwrap takes ownership of join's result for handle")],
        lines: &[Unusable("scores", 10, 12), Notch("scores₂", 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_job_parameter",
        must_contain: &[
            ("job@L8:dot", "job's value has moved into spawn"),
            ("essay@L14:dot", "essay's resource has moved"),
        ],
        lines: &[Unusable("essay", 14, 19), Usable("title", 13, 19)],
        ..PROGRAM
    },
    Program {
        id: "threads_join_all",
        must_contain: &[
            ("names@L6:dot", "You can't use names"),
            ("name@L7:dot", "You can't use name"),
            ("handles@L14:dot", "You can't use handles"),
        ],
        ..PROGRAM
    },
    Program {
        id: "threads_join_results",
        must_contain: &[
            ("parts@L6:dot", "You can't use parts"),
            ("handles@L11:dot", "You can't use handles"),
        ],
        lines: &[Unusable("parts", 6, 18), Unusable("handle", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "threads_many_producers",
        must_contain: &[
            ("rx@L15:dot", "You can't use rx"),
            ("tx₂@L8:dot", "You can't use tx₂"),
        ],
        lines: &[Unusable("tx", 13, 20), Unusable("rx", 15, 20)],
        ..PROGRAM
    },
    Program {
        id: "threads_maybe_background",
        note: "the closure's end is marked in the middle column, though `notes` runs in the branch's lane; `unwrap` gets the Result that `join` returned",
        must_contain: &[
            ("notes@L6:dot", "notes's resource has moved"),
            ("notes@L16:dot", "When in_background is false, notes goes out of scope. Its resource is dropped"),
        ],
        // Right: in the lane of L6 and L7.
        known_wrong: &[("worker@L11:dot", "unwrap takes ownership of join's result for worker")],
        lines: &[Notch("notes", 16), Notch("note", 9)],
        known_wrong_lines: &[SameLane("notes", 6, 10)],
        ..PROGRAM
    },
    Program {
        id: "threads_move_in_branch",
        must_contain: &[
            ("letter@L7:dot", "letter's resource has moved"),
            ("courier@L8:dot", "courier's resource has moved into join"),
        ],
        lines: &[Unusable("letter", 7, 9), Usable("letter", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "threads_move_vec",
        must_contain: &[
            ("numbers@L6:dot", "You can't use numbers"),
            ("handle@L13:dot", "You can't use handle"),
        ],
        lines: &[Notch("label", 17)],
        ..PROGRAM
    },
    Program {
        id: "threads_return_from_closure",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass; `unwrap` gets the Result that `join` returned",
        must_contain: &[
            ("job@L8:dot", "job's resource has moved"),
            ("job@L14:dot", "when id == 2, Rust drops the captured job as part of the closure"),
        ],
        // Right: "On each pass, …", and "unwrap takes ownership of join's result."
        known_wrong: &[
            ("worker@L17:dot", "When this iterator yields an item after another ends"),
            ("letters@L20:dot", "After both iterators run out"),
            ("worker@L18:dot", "unwrap takes ownership of join's result for worker"),
        ],
        lines: &[Unusable("workers", 17, 21), Usable("letters", 16, 21)],
        ..PROGRAM
    },
    Program {
        id: "threads_rwlock_config",
        note: "`config` is an Arc; only the last owner drops the RwLock",
        must_contain: &[
            ("config@L12-14:line", "You can't move config, assign to it or borrow it mutably"),
            ("reader@L7:dot", "You can't use reader"),
            ("config@L18:dot", "config goes out of scope. Its Arc is dropped."),
        ],
        lines: &[Unusable("reader", 10, 18)],
        must_not_contain: &[
            ("config@L18:dot", "config goes out of scope. Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_finds_winner",
        note: "the inner closure's variables are printed over the lines of `tickets` and `winner`",
        must_contain: &[
            ("winner@L16:dot", "The mutable borrow of winner ends when scope returns"),
            ("tickets@L16:dot", "The immutable borrow of tickets ends when scope returns"),
        ],
        // Right: the inner closure's variables have columns of their own.
        lines: &[Usable("winner", 16, 21), Usable("tickets", 7, 16)],
        known_wrong_lines: &[HeaderClear("index"), HeaderClear("ticket")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_in_loop",
        must_contain: &[
            ("words@L9:dot", "the immutable borrow of words ends when scope returns"),
        ],
        lines: &[Usable("words", 9, 12), Usable("total", 9, 11), Notch("words", 13)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_loop_and_count",
        note: "the inner closure's variable `room` is printed over the line of `rooms`",
        must_contain: &[
            ("rooms@L14:dot", "The immutable borrow of rooms ends when scope returns"),
            ("rooms@L13:dot", "the closure borrows the captured rooms immutably and is passed to spawn"),
        ],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("rooms", 5, 17)],
        known_wrong_lines: &[HeaderClear("room")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_move_in_loop",
        must_contain: &[
            ("greeting@L12:dot", "The immutable borrow of greeting ends when scope returns"),
            ("greeting@L13:dot", "greeting's resource has moved into push"),
        ],
        lines: &[Usable("cities", 6, 15), Unusable("greeting", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_mutates",
        must_contain: &[
            ("numbers@L8:dot", "the mutable borrow of numbers ends when scope returns"),
            ("numbers@L6:dot", "the closure borrows numbers mutably"),
        ],
        lines: &[Usable("numbers", 8, 10), Usable("numbers", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_result",
        lines: &[Notch("text", 13), Usable("text", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_sum_chunks",
        note: "the inner closure's column lies on the line of `prices`, as if `prices` moved into `join`; `map` gets the iterator over `workers`",
        must_contain: &[
            ("prices@L12:dot", "The immutable borrow of prices ends when scope returns"),
            ("worker@L11:dot", "worker's resource has moved into join"),
        ],
        // Right: the inner closure has a column of its own.
        known_wrong: &[("workers@L11:dot", "map takes ownership of into_iter's result for workers")],
        lines: &[Usable("prices", 4, 14), Usable("discount", 5, 14)],
        known_wrong_lines: &[Clear("worker", 11), HeaderClear("worker")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_two_fields",
        must_contain: &[
            ("report.lines@L14:dot", "The mutable borrow of report.lines ends when scope returns"),
            ("report@L16-18:line", "report.title was moved out, so you can't use report as a whole. You can still read report.lines"),
        ],
        lines: &[Notch("report.lines", 18)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_two_halves",
        note: "true, but \"unique borrow\" is not a term learners know; `n` is printed over the line of `numbers`",
        must_contain: &[
            ("numbers@L14:dot", "The mutable borrow of numbers ends when scope returns"),
            ("left@L8:dot", "the closure borrows the captured *left mutably and is passed to spawn"),
        ],
        // Right: "The closure borrows *left mutably."
        known_wrong: &[("left@L7:dot", "The closure takes a unique borrow of *left")],
        lines: &[Unusable("numbers", 6, 14), Usable("numbers", 14, 17)],
        known_wrong_lines: &[HeaderClear("n")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_two_readers",
        lines: &[Notch("scores", 18), Usable("scores", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "threads_take_join_handle",
        must_contain: &[
            ("worker@L21:dot", "The mutable borrow of worker ends when finish returns"),
        ],
        lines: &[Unusable("handle", 19, 22), Usable("worker", 20, 21), Notch("worker", 22)],
        ..PROGRAM
    },
    Program {
        id: "threads_try_recv",
        must_contain: &[
            ("job@L6:dot", "job's resource has moved into send"),
            ("rx@L11:dot", "borrow of rx ends when try_recv returns"),
        ],
        lines: &[Unusable("job", 8, 9), Unusable("tx", 9, 18)],
        ..PROGRAM
    },
    Program {
        id: "vecs_append_extend",
        must_contain: &[
            ("extra@L7:dot", "You can't use extra"),
            ("more@L5:dot", "The mutable borrow of more ends when append returns"),
        ],
        lines: &[Usable("more", 5, 6), Notch("more", 11)],
        ..PROGRAM
    },
    Program {
        id: "vecs_choose_list_to_push",
        must_contain: &[
            ("done@L10-11:line", "While the mutable borrow of done lasts, you can't use done as a whole"),
            ("tasks@L5:dot", "You can't use tasks"),
        ],
        lines: &[Unusable("task", 11, 12), Notch("done", 14)],
        ..PROGRAM
    },
    Program {
        id: "vecs_clone_out_of_index",
        must_contain: &[
            ("names@L6:dot", "The immutable reborrow through names ends when clone returns"),
            ("name@L8:dot", "name's resource has moved"),
        ],
        lines: &[Usable("names", 12, 16), Notch("names", 16)],
        ..PROGRAM
    },
    Program {
        id: "vecs_collect_then_extend",
        must_contain: &[
            ("tasks@L9:dot", "After the loop, the immutable borrow of tasks ends here"),
            ("extra@L10:dot", "extra's resource has moved into extend"),
        ],
        lines: &[Usable("tasks", 3, 12), Unusable("extra", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_copy_last_then_push",
        must_contain: &[
            ("last@L5:dot", "last now holds a copy"),
            ("readings@L10:dot", "push borrows readings mutably"),
        ],
        lines: &[Usable("readings", 3, 14), Usable("last", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_dedup_each_row",
        must_contain: &[
            ("rows@L3-5:line", "You can't use it directly here"),
            ("row@L4:dot", "dedup borrows *row mutably until the call returns"),
        ],
        lines: &[Unusable("rows", 3, 6), Usable("rows", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "vecs_dedup_in_branch",
        must_contain: &[
            ("visits@L5:dot", "dedup borrows visits mutably"),
        ],
        lines: &[Usable("visits", 5, 8), Usable("before", 5, 6), Notch("visits", 9)],
        ..PROGRAM
    },
    Program {
        id: "vecs_finish_first_match",
        must_contain: &[
            ("t.title@L11:dot", "The immutable borrow of t.title ends when the comparison t.title == title finishes"),
        ],
        lines: &[Unusable("task", 25, 30), Usable("board", 26, 30), Notch("found", 30)],
        ..PROGRAM
    },
    Program {
        id: "vecs_first_mut_returned",
        note: "the line of values is missing on L6-7",
        must_contain: &[
            ("values@L12-14:line", "You can't use values directly here"),
        ],
        lines: &[Unusable("values", 5, 6), Unusable("values", 6, 7), Leads("values", 5, 8)],
        ..PROGRAM
    },
    Program {
        id: "vecs_grid_rows",
        must_contain: &[
            ("grid@L4-6:line", "You can't use grid directly here"),
            ("grid@L7-8:line", "you can't move it, assign to it or borrow it mutably"),
            ("grid@L12:dot", "After the loop, the immutable borrow of grid ends here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "vecs_insert_sorted",
        must_contain: &[
            ("scores@L4:dot", "The immutable borrow of scores ends when binary_search returns"),
            ("scores@L11:dot", "the mutable borrow of scores ends here"),
        ],
        lines: &[Unusable("scores", 9, 10), Usable("scores", 2, 9)],
        ..PROGRAM
    },
    Program {
        id: "vecs_last_then_pop",
        must_contain: &[
            ("stack@L4-5:branch_line", "While the immutable borrow of stack from L4 lasts, you can't move stack, change it or borrow it mutably"),
            ("top@L6:dot", "this is the last direct use of the reference in top"),
        ],
        lines: &[Unusable("top", 9, 10), NoStop("stack", 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_last_then_push",
        must_contain: &[
            ("stack@L7-8:line", "you can't use stack directly"),
            ("stack@L9:dot", "the mutable borrow of stack ends here"),
        ],
        lines: &[Usable("stack", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "vecs_newtype_route",
        must_contain: &[
            ("route@L21-22:line", "route is borrowed immutably. This borrow allows reads and calls through &route. You can't move route, assign to it or borrow it mutably"),
            ("route@L19:dot", "the immutable borrow of route ends here"),
        ],
        lines: &[Usable("route", 17, 20), Usable("route", 21, 22)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_and_push_back",
        must_contain: &[
            ("name@L6:dot", "name's resource has moved"),
        ],
        lines: &[Unusable("name", 6, 8), Notch("name", 10), NoNotch("name", 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_and_split",
        must_contain: &[
            ("text@L10-11:line", "text may have been moved out on an earlier path, so you can't read it here"),
            ("text@L11:dot", "Rust checks a drop flag and drops text only if it still holds a value. text goes out of scope"),
        ],
        lines: &[Usable("pending", 4, 5), Unusable("text", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_through_last_mut",
        note: "after jobs.pop() a read of `job.name` is E0499",
        must_contain: &[
            ("jobs@L10:dot", "the mutable borrow of jobs ends when the call in println! returns"),
            ("jobs@L11:dot", "pop borrows jobs mutably"),
        ],
        lines: &[Notch("jobs", 15)],
        known_wrong_lines: &[Unusable("job.name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_through_shared",
        note: "after jobs.pop() a read of `job.name` is E0502",
        must_contain: &[
            ("job@L10:dot", "the last direct use of the current reference in job"),
            ("jobs@L11:dot", "pop borrows jobs mutably"),
            ("job@L10:dot", "When job.left == 0"),
            ("job@L9:dot", "When (job.left == 0) is false"),
        ],
        lines: &[ReadableOnlyOnBypass("job", 9, 11, 12), Unusable("job.name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_two_and_merge",
        must_contain: &[
            ("first@L9:dot", "first's resource has moved into push"),
        ],
        lines: &[Notch("first", 6), NoNotch("first", 10), Notch("second", 10)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_while_top_smaller",
        must_contain: &[
            ("stack@L5-6:line", "While the immutable borrow of stack from L5 lasts, you can't move stack, change it or borrow it mutably"),
            ("stack@L6:dot", "the immutable borrow of stack ends here"),
        ],
        lines: &[Usable("stack", 6, 14)],
        ..PROGRAM
    },
    Program {
        id: "vecs_position_remove",
        note: "the closure returns eq's result, not main; nothing is shadowed",
        must_contain: &[
            ("names@L3:dot", "The immutable borrow of names ends when position returns"),
            ("gone@L9:dot", "You can't use gone"),
            ("eq>caller@L3:arrow", "The call to eq supplies the closure's return value."),
            ("gone@L6-7:line", "gone isn't in scope until its let ends."),
        ],
        must_not_contain: &[
            ("eq>caller@L3:arrow", "this function's return value"),
            ("gone@L6-7:line", "The new gone isn't in scope"),
        ],
        ..PROGRAM
    },
    Program {
        id: "vecs_remember_the_index",
        note: "`map` gets the iterator that `split` returned; there is no result \"for **row\"",
        must_contain: &[
            ("best@L11:dot", "the Some payload of best receives a copy of i"),
            ("numbers@L8:dot", "The immutable borrow of numbers ends when sum returns"),
        ],
        // Right: "map takes ownership of the iterator."
        known_wrong: &[("row@L7:call", "map takes ownership of split's result for **row")],
        lines: &[Usable("rows", 3, 18), Notch("numbers", 13)],
        ..PROGRAM
    },
    Program {
        id: "vecs_retain_closure_rows",
        note: "the closure runs while retain borrows prices mutably, so prices can't be read there either",
        must_contain: &[
            ("removed@L12:dot", "The mutable borrow of removed ends when retain returns"),
            ("prices@L5-12:line", "retain on L5 borrows prices mutably while the closure runs. You can't use prices inside the closure."),
            ("price@L12:dot", "Parameter price goes out of scope when the closure returns."),
        ],
        known_wrong_lines: &[Unusable("prices", 6, 7)],
        must_not_contain: &[
            ("prices@L5-12:line", "You can't move it, change it or borrow it mutably here"),
            ("price@L12:dot", "when the function returns"),
        ],
        ..PROGRAM
    },
    Program {
        id: "vecs_retain_first_seen",
        note: "the caption is right and the line is not: rustc rejects a read of `numbers` in the closure (E0502)",
        must_contain: &[
            ("numbers@L4-10:line", "You can't use numbers inside the closure"),
            ("seen@L10:dot", "The mutable borrow of seen ends when retain returns"),
        ],
        // Right: drawn as mutably borrowed.
        lines: &[Usable("numbers", 10, 14)],
        known_wrong_lines: &[Unusable("numbers", 4, 10)],
        ..PROGRAM
    },
    Program {
        id: "vecs_retain_small",
        note: "inside the closure even a read of `prices` is E0502",
        must_contain: &[
            ("limit@L6:dot", "The immutable borrow of limit ends when retain returns"),
            ("prices@L6:dot", "The mutable borrow of prices ends when retain returns"),
            ("prices@L4-6:line", "retain on L4 borrows prices mutably while the closure runs. You can't use prices inside the closure."),
        ],
        known_wrong_lines: &[Unusable("prices", 5, 6)],
        must_not_contain: &[
            ("prices@L4-6:line", "You can't move it, change it or borrow it mutably here"),
        ],
        ..PROGRAM
    },
    Program {
        id: "vecs_sort_by_wanted_order",
        note: "the inner closure's parameter `size` is printed over the line of `order`",
        must_contain: &[
            ("shirts@L7:dot", "The immutable borrow of shirts used for smallest ends"),
            ("order@L4:dot", "The immutable borrow of order ends when sort_by_key returns"),
        ],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("shirts", 6, 10), Notch("shirts", 10)],
        known_wrong_lines: &[HeaderClear("size")],
        ..PROGRAM
    },
    Program {
        id: "vecs_sort_counting_comparisons",
        must_contain: &[
            ("words@L4-7:line", "words is mutably borrowed"),
            ("comparisons@L7:dot", "The mutable borrow of comparisons ends when sort_by returns"),
        ],
        lines: &[Usable("comparisons", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_sort_then_let_else",
        must_contain: &[
            ("players@L12-13:line", "You can't move players, assign to it or borrow it mutably"),
            ("players@L15:dot", "When Rust matches None, players goes out of scope. Its resource is dropped"),
        ],
        lines: &[Notch("players", 15), Notch("players", 18)],
        ..PROGRAM
    },
    Program {
        id: "vecs_split_by_index",
        must_contain: &[
            ("planks@L10:dot", "indexing returns a mutable reference to planks[i]"),
            ("planks@L6:dot", "the immutable borrow of planks ends here"),
        ],
        lines: &[Usable("planks", 3, 15), Usable("half", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_stack_calculator",
        must_contain: &[
            ("stack@L5:dot", "? fails, stack goes out of scope. Its resource is dropped"),
            ("stack@L6:dot", "fails, stack goes out of scope. Its resource is dropped"),
        ],
        ..PROGRAM
    },
    Program {
        id: "vecs_swap_remove_loop",
        must_contain: &[
            ("numbers@L12:dot", "The mutable borrow of numbers ends when sort returns"),
        ],
        lines: &[Usable("numbers", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_swap_remove_or_return",
        must_contain: &[
            ("cards@L5:dot", "swap_remove borrows cards mutably"),
            ("cards@L12:dot", "cards's resource has moved into pick"),
        ],
        lines: &[Unusable("card", 7, 8), Unusable("cards", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "vecs_swap_remove_while",
        must_contain: &[
            ("teams@L6:dot", "swap_remove borrows teams mutably"),
            ("gone@L6:dot", "gone now owns a String"),
        ],
        lines: &[Usable("teams", 6, 8), Usable("teams", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_take_field",
        must_contain: &[
            ("self.messages@L8:dot", "The mutable borrow of self.messages ends when take returns"),
            ("messages@L10:dot", "You can't use messages"),
        ],
        ..PROGRAM
    },
    Program {
        id: "vecs_transfer_by_index",
        must_contain: &[
            ("accounts@L12:dot", "this assignment writes a new value to accounts[from].balance"),
            ("accounts@L22:dot", "The mutable borrow of accounts ends when transfer returns"),
        ],
        lines: &[Usable("accounts", 21, 24)],
        ..PROGRAM
    },
];

fn learner_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests/learner")
}

fn ensure_plugin_installed() {
    let ok = Command::new("cargo").args(["rv-plugin", "--help"])
        .stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    assert!(ok, "`cargo rv-plugin` not on PATH. Run `cargo install --path rustviz-plugin --locked` \
        (or `./setup.sh`) before `cargo test`.");
}

/// The panels, or the plugin's error.
fn run(id: &str) -> Result<(String, String), String> {
    let path = learner_dir().join(format!("{id}.rs"));
    let src = fs::read_to_string(&path).map_err(|e| format!("read {path:?}: {e}"))?;
    let rv = Rustviz::new(&src).map_err(|e| e.to_string())?;
    Ok((rv.code_panel_string(), rv.timeline_panel_string()))
}

/// Tooltips use ’; the table is written with '.
fn straight(s: &str) -> String {
    s.replace('’', "'")
}

fn says(m: &Mark, text: &str) -> bool {
    [&m.tip, &m.brief].into_iter().any(|t| straight(t).contains(text))
}

/// Whether the figure shows `line`.
fn shows(line: Line, marks: &[Mark], geo: &geometry::Geo) -> bool {
    // A column's strokes between a row and the next. A grey stroke only
    // passes the rows of an arm that isn't taken.
    let strokes = |var: &str, row: usize| -> Vec<&Mark> {
        marks.iter().filter(|m| matches!(m.kind.as_str(), "line" | "branch_line") && m.label == var
            && m.line <= row && row < m.line_end
            && m.state.as_deref().is_some_and(|s| !s.ends_with("_gray"))).collect()
    };
    let state = |m: &Mark, state: &str| m.state.as_deref() == Some(state);
    let readable = |m: &Mark, row: usize| {
        (state(m, "full_privilege") || state(m, "partial_privilege")) && !m.dashed_at(row)
    };
    let on = |kind: &str, var: &str, line: usize| -> Vec<&Mark> {
        marks.iter().filter(|m| m.kind == kind && m.label == var && m.line == line).collect()
    };
    match line {
        Usable(var, a, b) => (a..b).all(|row| {
            let s = strokes(var, row);
            !s.is_empty() && s.iter().all(|m| readable(m, row))
        }),
        Unusable(var, a, b) => !(a..b).any(|row| strokes(var, row).iter().any(|m| readable(m, row))),
        ReadableOnlyOnBypass(var, start, a, b) => start < a && a < b && (a..b).all(|row| {
            let s = strokes(var, row);
            !s.is_empty() && s.iter().all(|m| m.kind == "branch_line" && m.other_arm
                && m.line == start && m.line_end == b && readable(m, row))
        }),
        SkipsReturningElse(var, row) => {
            let outer = "This path skips the else if test and its branches.";
            let inner = "This path skips the else branch.";
            let s = marks.iter().filter(|m| matches!(m.kind.as_str(), "line" | "branch_line")
                && m.label == var && m.line <= row && row < m.line_end).collect::<Vec<_>>();
            s.iter().all(|m| m.kind == "branch_line" && state(m, "full_privilege_gray")
                && m.tip == m.brief && (m.tip == outer || m.tip == inner))
                && [outer, inner].iter().all(|&text| s.iter().any(|m| m.tip == text))
        }
        Dashed(var, a, b) => (a..b).all(|row| {
            let s = strokes(var, row);
            !s.is_empty() && s.iter().all(|m| state(m, "full_privilege_uninit"))
        }),
        Solid(var, a, b) => (a..b).all(|row| {
            let s = strokes(var, row);
            !s.is_empty() && !s.iter().any(|m| m.hollow)
        }),
        Notch(var, line) => on("dot", var, line).iter().any(|m| m.drop),
        NoNotch(var, line) => {
            let dots = on("dot", var, line);
            !dots.is_empty() && !dots.iter().any(|m| m.drop)
        }
        Leads(var, a, b) => geo.path_leads(var, &a.to_string(), &b.to_string()),
        Forks(var, a, b) => geo.path_changes_lane(var, &a.to_string(), &b.to_string()),
        NoStop(var, line) => on("stop_bar", var, line).is_empty(),
        Clear(var, line) => {
            let dots = on("dot", var, line);
            !dots.is_empty() && !dots.iter().any(|d| marks.iter().any(|s| matches!(s.kind.as_str(), "line" | "branch_line")
                && s.label != var && s.xs.1 - s.xs.0 < 5.0 && s.xs.0 - 1.0 <= d.xs.0 && d.xs.0 <= s.xs.1 + 1.0
                && s.ys.0 <= d.ys.0 && d.ys.0 <= s.ys.1))
        }
        HeaderClear(var) => {
            let mut headers = marks.iter().filter(|m| m.kind == "header" && m.label == var).filter_map(|m| m.header).peekable();
            // Half a letter is about 3.6 px wide, and a letter 9 px high.
            headers.peek().is_some() && !headers.any(|(x, y, letters)| marks.iter().any(|s| {
                let half = 3.6 * letters as f64;
                matches!(s.kind.as_str(), "line" | "branch_line") && s.label != var
                    && s.xs.0 < x + half && x - half < s.xs.1 && s.ys.0 < y - 1.0 && y - 9.0 < s.ys.1
            }))
        }
        SameLane(var, a, b) => {
            let (a, b) = (on("dot", var, a), on("dot", var, b));
            !b.is_empty() && b.iter().all(|b| a.iter().any(|a| (a.xs.0 - b.xs.0).abs() < 1.0))
        }
        NoLooseDot(var, line) => on("dot", var, line).iter().all(|d| {
            marks.iter().any(|s| matches!(s.kind.as_str(), "line" | "branch_line") && s.var == d.var
                && s.xs.0 - 1.0 <= d.xs.0 && d.xs.0 <= s.xs.1 + 1.0 && s.ys.0 - 1.0 <= d.ys.0 && d.ys.0 <= s.ys.1 + 1.0)
        }),
        Arrow(from, to, line) => on("arrow", from, line).iter().any(|m| m.to_label.as_deref() == Some(to)),
        OtherLane(var, a, b) => {
            let (a, b) = (on("dot", var, a), on("dot", var, b));
            !a.is_empty() && !b.is_empty() && !b.iter().any(|b| a.iter().any(|a| (a.xs.0 - b.xs.0).abs() < 1.0))
        }
        Told(var, line) => on("dot", var, line).iter().any(|m| !m.tip.is_empty()),
    }
}

fn dump(dir: &str, id: &str, outcome: &Result<(String, String), String>) {
    let mut out = String::new();
    match outcome {
        Err(e) => out.push_str(e),
        Ok((_, timeline)) => {
            for m in marks::marks(timeline) {
                let to = m.to_label.as_ref().map(|t| format!(">{t}")).unwrap_or_default();
                let end = if m.line_end != m.line { format!("-{}", m.line_end) } else { String::new() };
                let dashed: String = (m.line..m.line_end).filter(|&r| m.dashed_at(r)).map(|r| format!(" dashed-L{r}")).collect();
                let _ = writeln!(out, "{}{to}@L{}{end}:{} [{}{}{dashed}] {}\n    brief: {}", m.label, m.line, m.kind,
                    m.state.as_deref().unwrap_or(""), if m.drop { "notch" } else { "" }, m.tip, m.brief);
            }
            let _ = fs::write(Path::new(dir).join(format!("{id}.svg")), timeline);
        }
    }
    let _ = fs::create_dir_all(dir);
    fs::write(Path::new(dir).join(format!("{id}.txt")), out).expect("write dump");
}

fn check(p: &Program, outcome: &Result<(String, String), String>, failures: &mut Vec<String>) {
    let mut fail = |what: String| failures.push(format!("{}: {what}", p.id));
    let (code, timeline) = match (outcome, p.crashes) {
        (Err(e), Some(known)) if e.contains(known) => return,
        (Err(e), _) => return fail(format!("does not render: {}", e.chars().take(600).collect::<String>())),
        (Ok(_), Some(_)) => return fail("renders now. Drop `crashes`, and state what its figure must show.".into()),
        (Ok(panels), None) => panels,
    };
    for (panel, svg) in [("code", code), ("timeline", timeline)] {
        if let Some(e) = common::svg::xml_error(svg) {
            return fail(format!("the {panel} panel is not well-formed XML: {e}"));
        }
        let mut problems = common::svg::rv_problems(svg);
        if panel == "timeline" {
            for known in p.known_wrong_attributes {
                let before = problems.len();
                problems.retain(|p| !p.contains(known));
                if problems.len() == before {
                    fail(format!("{known:?} is no longer wrong. Drop it from known_wrong_attributes."));
                }
            }
        }
        if !problems.is_empty() {
            fail(format!("the {panel} panel's data-rv-* attributes: {problems:?}"));
        }
    }
    for known in p.known_wrong_marks.iter().filter(|m| !timeline.contains(&format!("data-rv-id=\"{m}"))) {
        fail(format!("{known:?} is no longer drawn. Drop it from known_wrong_marks."));
    }
    let marks = marks::marks(timeline);
    for prefix in p.absent_marks {
        if marks.iter().any(|m| m.id.starts_with(prefix)) || timeline.contains(&format!("data-rv-id=\"{prefix}")) {
            fail(format!("mark starting with {prefix:?} reappeared"));
        }
    }
    let geo = geometry::parse(&roxmltree::Document::parse(timeline).expect("checked above"));
    let at = |mark: &str| marks::legacy(timeline, mark).unwrap_or_default();
    let shown = |(mark, text): &Text| at(mark).iter().any(|m| says(m, text));

    for &(mark, lead, restriction) in p.must_qualify {
        let mut found = false;
        for m in at(mark) {
            for s in [straight(&m.tip), straight(&m.brief)] {
                if s.contains(lead) {
                    found = true;
                    if !s.contains(restriction) {
                        fail(format!("{mark} says {lead:?} without {restriction:?} in {s:?}"));
                    }
                }
            }
        }
        if !found {
            fail(format!("{mark} lost the qualified statement {lead:?}"));
        }
    }

    for t in p.must_contain.iter().filter(|t| !shown(t)) {
        let tips: Vec<_> = at(t.0).into_iter().map(|m| m.tip).collect();
        fail(format!("{} must say {:?}, it says {tips:?}", t.0, t.1));
    }
    for t in p.must_not_contain.iter().filter(|t| shown(t)) {
        fail(format!("{} says {:?} again, which is false", t.0, t.1));
    }
    for t in p.known_wrong.iter().filter(|t| !shown(t)) {
        let tips: Vec<_> = at(t.0).into_iter().map(|m| m.tip).collect();
        fail(format!("{} no longer says {:?}. If a fix removed it, move it to must_not_contain and put the \
            correct text in must_contain. Now: {tips:?}", t.0, t.1));
    }
    for &l in p.lines.iter().filter(|&&l| !shows(l, &marks, &geo)) {
        fail(format!("the figure must show {l:?}"));
    }
    for &l in p.known_wrong_lines.iter().filter(|&&l| shows(l, &marks, &geo)) {
        fail(format!("the figure shows {l:?} now. Move it from known_wrong_lines to lines."));
    }
}

/// The table and the folder name the same programs, and every entry checks
/// something.
#[test]
fn learner_table_matches_the_folder() {
    let mut problems = Vec::new();
    let mut ids = BTreeSet::new();
    for p in LEARNER {
        if !ids.insert(p.id.to_owned()) {
            problems.push(format!("{} is listed twice", p.id));
        }
        let texts = p.must_contain.len() + p.must_not_contain.len() + p.known_wrong.len();
        let checks = texts + p.lines.len() + p.known_wrong_lines.len() + p.known_wrong_marks.len()
            + p.must_qualify.len() + p.absent_marks.len();
        if (checks == 0) != p.crashes.is_some() {
            problems.push(format!("{}: state what the figure must show, or its crash, not both", p.id));
        }
        let named = p.must_contain.iter().chain(p.must_not_contain).chain(p.known_wrong).map(|t| t.0);
        for mark in named.chain(p.must_qualify.iter().map(|t| t.0)) {
            if marks::legacy("<svg/>", mark).is_none() {
                problems.push(format!("{}: `{mark}` is not a mark", p.id));
            }
        }
        if p.note.is_empty() && !(p.known_wrong.is_empty() && p.known_wrong_lines.is_empty() && p.known_wrong_marks.is_empty()) {
            problems.push(format!("{}: say in `note` why the known-wrong part is wrong", p.id));
        }
    }
    let files: BTreeSet<String> = fs::read_dir(learner_dir()).expect("tests/learner").map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "rs"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned()).collect();
    problems.extend(files.difference(&ids).map(|f| format!("{f}.rs has no entry")));
    problems.extend(ids.difference(&files).map(|f| format!("{f} has no file")));
    assert!(problems.is_empty(), "LEARNER table:\n  {}", problems.join("\n  "));
}

#[test]
fn learner_corpus() {
    ensure_plugin_installed();
    // Read, then unset: a variable called RV* is part of the render cache's key.
    let read = |k: &str| { let v = env::var(k).ok(); env::remove_var(k); v };
    let only = read("RV_LEARNER_ONLY").unwrap_or_default();
    let dump_dir = read("RV_LEARNER_DUMP");
    if let Some(dir) = &dump_dir {
        fs::create_dir_all(dir).expect("create the dump folder");
    }
    env::set_var("RV_RUNNER", "local");
    env::set_var("RV3_TOOLTIP_V2", "1");
    env::set_var("CARGO_INCREMENTAL", "1");
    common::use_render_cache();

    let prefixes: Vec<&str> = only.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    let selected: Vec<&Program> = LEARNER.iter()
        .filter(|p| prefixes.is_empty() || prefixes.iter().any(|x| p.id.starts_with(x))).collect();
    assert!(!selected.is_empty(), "RV_LEARNER_ONLY={only} selects no program");

    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    common::workers::run(selected.len(), || loop {
        let Some(p) = selected.get(next.fetch_add(1, Ordering::SeqCst)) else { break };
        let outcome = run(p.id);
        if let Some(dir) = &dump_dir {
            dump(dir, p.id, &outcome);
        }
        let mut found = Vec::new();
        check(p, &outcome, &mut found);
        failures.lock().unwrap().extend(found);
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(failures.is_empty(), "{} failure(s) in {} learner programs:\n  {}\n(RV_LEARNER_DUMP=<dir> writes what the \
        plugin drew)", failures.len(), selected.len(), failures.join("\n  "));
}
