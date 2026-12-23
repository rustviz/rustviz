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

use common::facts::{Fact::*, How::*};
use common::figures::{Corpus, Line::*, Program, PROGRAM};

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
    Program { id: "y07", says: &[("v:name", MoveType("v")), ("v:name", MustBeMut("v", 4)), ("i:name", CopyType("i")), ("i:name", NotMut("i"))], lines: &[Notch("v", 8)], ..PROGRAM },
    Program { id: "y08", lines: &[Notch("v", 13)], ..PROGRAM },
    Program { id: "y09", lines: &[Notch("name", 10)], ..PROGRAM },
    Program { id: "y10", lines: &[Notch("name", 13)], ..PROGRAM },
    Program { id: "y11", lines: &[Notch("v", 11)], ..PROGRAM },
    Program { id: "y12", lines: &[Notch("v", 14)], ..PROGRAM },
    Program { id: "y13", lines: &[Notch("v", 14)], ..PROGRAM },
    Program { id: "y14", says: &[("s:name", MoveType("s")), ("s:name", MustBeMut("s", 12)), ("k:name", CopyType("k")), ("k:name", NotMut("k")), ("r:name", MoveType("r")), ("r:name", HoldsMutRef("r"))], lines: &[Notch("s", 13)], ..PROGRAM },
    Program { id: "y15", lines: &[Notch("v", 16)], ..PROGRAM },
    Program { id: "y16", lines: &[Notch("v", 15)], ..PROGRAM },
    Program { id: "y17", lines: &[NoNotch("a", 16)], ..PROGRAM },
    Program { id: "y18", lines: &[Notch("s", 11)], ..PROGRAM },
    Program { id: "y19", lines: &[Notch("nums", 13)], ..PROGRAM },
    Program { id: "y20", says: &[("o:name", MoveType("o")), ("o:name", MustBeMut("o", 3)), ("r:name", NotMut("r")), ("s:name", MoveType("s")), ("s:name", HoldsMutRef("s"))], lines: &[Notch("o", 9)], ..PROGRAM },
    Program { id: "y21", lines: &[Notch("o", 10)], ..PROGRAM },
    Program { id: "y22", lines: &[NoNotch("o", 6)], ..PROGRAM },
    Program { id: "y23", says: &[("p:name", MoveType("p")), ("p:name", MustBeMut("p", 17)), ("p.l:name", CantMoveOut("p.l")), ("s:name", NotMut("s")), ("x:name", MoveType("x")), ("x:name", HoldsMutRef("x"))], lines: &[Notch("p", 21)], ..PROGRAM },
    Program { id: "y24", lines: &[Notch("a", 13)], ..PROGRAM },
    Program { id: "y25", lines: &[Notch("v", 14)], ..PROGRAM },
    Program { id: "y26", lines: &[Notch("x", 14)], ..PROGRAM },
    Program { id: "y27", lines: &[Notch("words", 11)], ..PROGRAM },
    Program { id: "y28", says: &[("v:name", MoveType("v")), ("v:name", MustBeMut("v", 6)), ("i:name", CopyType("i")), ("i:name", MustBeMut("i", 8)), ("r:name", MoveType("r")), ("r:name", HoldsMutRef("r"))], lines: &[Notch("v", 13)], ..PROGRAM },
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
    Program { id: "y42", says: &[("v:name", MoveType("v")), ("v:name", MustBeMut("v", 3)), ("it:name", MustBeMut("it", 4)), ("first:name", NotMut("first")), ("x:name", MoveType("x")), ("x:name", HoldsMutRef("x"))], lines: &[Notch("v", 10)], ..PROGRAM },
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
    Program { id: "y55", says: &[("total:name", CopyType("total")), ("total:name", MustBeMut("total", 3)), ("add:name", MoveType("add")), ("add:name", MustBeMut("add", 4)), ("n:name", NotMut("n"))], lines: &[NoNotch("total", 7)], ..PROGRAM },
    Program { id: "y56", lines: &[Notch("v", 11)], ..PROGRAM },
    Program { id: "y57", lines: &[Notch("m", 11)], ..PROGRAM },
    Program { id: "y58", lines: &[Notch("u", 14)], ..PROGRAM },
    Program { id: "y59", lines: &[Notch("u", 16)], ..PROGRAM },
    Program { id: "y60", lines: &[Notch("v", 14)], ..PROGRAM },
    Program {
        id: "arrays_copy_each_round",
        says: &[("cells:name", CopyType("cells")), ("cells:name", MustBeMut("cells", 5)), ("step:name", NotMut("step")), ("cell:name", MoveType("cell")), ("cell:name", HoldsMutRef("cell")), ("cells@L4:dot", Copies("cells", "")), ("cells@L8:dot", Ends("cells", Mutable))],
        lines: &[Unusable("cells", 5, 8), Usable("old", 4, 11)],
        ..PROGRAM
    },
    Program {
        id: "arrays_count_cells_then_write",
        says: &[("grid:name", CopyType("grid")), ("grid:name", MustBeMut("grid", 11)), ("alive:name", MustBeMut("alive", 7)), ("row:name", NotMut("row")), ("last:name", MoveType("last")), ("last:name", HoldsMutRef("last")), ("grid@L10:dot", Ends("grid", Shared)), ("grid@L12-14:line", NoUse("grid"))],
        lines: &[Unusable("grid", 12, 14), Usable("grid", 4, 12)],
        ..PROGRAM
    },
    Program {
        id: "arrays_place_mark",
        note: "`cell` holds a part of `*board` to L6: rustc rejects a read of `board` (E0502)",
        says: &[("board:name", MoveType("board")), ("board:name", MustBeMut("board", 13)), ("row:name", CopyType("row")), ("row:name", NotMut("row")), ("cell:name", HoldsMutRef("cell")), ("board@L13:dot", Ends("board", Mutable))],
        // Right: "While the mutable reborrow from L2 lasts, you can't use …", and a line that says so.
        lines: &[Usable("board", 11, 20), Unusable("board", 2, 3), Unusable("board", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "arrays_transpose_copy_before",
        says: &[("m@L13:dot", Copies("m", "")), ("m@L15:dot", Copies("m", ""))],
        lines: &[Usable("m", 12, 19), Usable("before", 13, 19)],
        ..PROGRAM
    },
    Program {
        id: "async_borrow_across_await",
        note: "outer function only: async bodies are not drawn from CP89 on",
        says: &[("names:name", MoveType("names")), ("names:name", NotMut("names")), ("future@L20:dot", NoUse("future"))],
        lines: &[Unusable("names", 19, 22), Unusable("future", 20, 22), NoNotch("names", 22)],
        ..PROGRAM
    },
    Program {
        id: "async_move_block_and_borrow",
        says: &[("backup@L14-17:line", Lent("backup", Shared)), ("job@L19:dot", NoUse("job"))],
        lines: &[Unusable("path", 13, 20), Unusable("check", 17, 20)],
        ..PROGRAM
    },
    Program {
        id: "async_question_never_run",
        says: &[("sum@L17:dot", Ends("sum", Shared)), ("sum@L16:dot", Gets("sum"))],
        lines: &[Unusable("left", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "blocks_borrow_ends_at_last_use",
        says: &[("playlist@L8:dot", Ends("playlist", Mutable))],
        lines: &[Unusable("playlist", 5, 8), Unusable("playlist", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "blocks_if_gives_shifted_letter",
        says: &[("new@L8:dot", Gets("new")), ("message@L17:dot", Ends("message", Shared))],
        lines: &[Unusable("new", 4, 9), Usable("message", 16, 20)],
        ..PROGRAM
    },
    Program {
        id: "blocks_if_returns_or_gives",
        says: &[("price@L8:dot", Gets("price"))],
        lines: &[Unusable("price", 5, 9), Usable("price", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "blocks_reader_ends_with_block",
        says: &[("text@L22:dot", Ends("text", Shared)), ("count@L22:dot", Gets("count"))],
        lines: &[Usable("text", 16, 24), Unusable("text", 24, 26)],
        ..PROGRAM
    },
    Program {
        id: "box_cursor_append",
        note: "the loop ends only when `*cursor` holds None",
        says: &[("head:name", MoveType("head")), ("head:name", HoldsMutRef("head")), ("value:name", CopyType("value")), ("value:name", NotMut("value")), ("cursor:name", MustBeMut("cursor", 8)), ("list:name", MoveType("list")), ("list:name", MustBeMut("list", 14)), ("list@L17-18:line", Lent("list", Shared)), ("head@L6:dot", NoUse("head")), ("cursor@L10:dot", Gets("cursor"))],
        denies: &[("cursor@L10:dot", Drops("*cursor")), ("cursor@L10:dot", Drops("cursor"))],
        lines: &[Usable("list", 14, 18)],
        ..PROGRAM
    },
    Program {
        id: "box_field_assigned",
        note: "nothing leaves on L6: the old String is dropped and the next statement runs",
        lines: &[Usable("node", 6, 8), Notch("node", 8)],
        absent_marks: &["node@L6:dot:exit_path_drop"],
        says: &[("node@L8:dot", Drops("node"))],
        ..PROGRAM
    },
    Program {
        id: "box_list_push",
        note: "the move out of head runs on every pass of the while let",
        says: &[("node@L10:dot", NoUse("node")), ("node@L13:dot", Gets("node"))],
        ..PROGRAM
    },
    Program {
        id: "box_list_push_back",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.next:name", CantMoveOut("self.next")), ("word:name", CopyType("word")), ("word:name", NotMut("word")), ("chain:name", MoveType("chain")), ("chain:name", MustBeMut("chain", 18)), ("chain@L18-19:line", NoUse("chain")), ("self@L11:dot", MayBeGone("self"))],
        lines: &[Unusable("link", 19, 20), Usable("chain", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "box_list_push_front",
        says: &[("list@L21:dot", NoUse("list"))],
        lines: &[Unusable("self", 8, 9), Usable("list", 21, 23), Notch("list", 24)],
        ..PROGRAM
    },
    Program {
        id: "box_list_sum",
        says: &[("tail@L16:dot", NoUse("tail"))],
        lines: &[Unusable("tail", 16, 21), Usable("list", 17, 18), Notch("rest", 20)],
        ..PROGRAM
    },
    Program {
        id: "box_list_take",
        says: &[("old@L13:dot", NoUse("old")), ("plate@L18-19:line", NoUse("plate")), ("plate@L18-19:line", Gone("plate.below"))],
        lines: &[Notch("stack", 29)],
        ..PROGRAM
    },
    Program {
        id: "box_list_walk",
        says: &[("list:name", MoveType("list")), ("list:name", NotMut("list")), ("current:name", CopyType("current")), ("current:name", MustBeMut("current", 14)), ("seen:name", MustBeMut("seen", 13)), ("list@L17:dot", Moves("list", "drop")), ("list@L9-11:line", Lent("list", Shared))],
        lines: &[Unusable("list", 17, 18), Unusable("current", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "box_own_deref",
        says: &[("gift@L22:dot", NoUse("gift"))],
        lines: &[Usable("gift", 20, 22), Unusable("gift", 22, 24), Usable("number", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "box_question_config",
        says: &[("host@L7:dot", Drops("host")), ("config@L14:dot", Drops("config"))],
        ..PROGRAM
    },
    Program {
        id: "box_queue_take_head",
        says: &[("last@L18:dot", NoUse("last"))],
        lines: &[Unusable("node", 11, 14), Unusable("next", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "box_refill_contents",
        says: &[("slot:name", MoveType("slot")), ("slot:name", MustBeMut("slot", 8)), ("contents:name", NotMut("contents")), ("slot@L11:dot", Drops("slot"))],
        lines: &[Usable("slot", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "box_remove_second_node",
        says: &[("second@L9-11:line", NoUse("second")), ("second@L9-11:line", Gone("second.next")), ("middle@L19:dot", Moves("middle", ""))],
        lines: &[Unusable("tail", 18, 23), Usable("second.value", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "box_reverse_list",
        note: "nothing leaves the loop on L9: the old `next` is dropped and the next statement runs",
        says: &[("flipped@L18-19:branch_line", Lent("flipped from L18", Shared))],
        lines: &[Unusable("node", 10, 11)],
        absent_marks: &["node@L9:dot:exit_path_drop"],
        ..PROGRAM
    },
    Program {
        id: "box_stack_push_pop",
        says: &[("node@L17-19:line", NoUse("node")), ("node@L17-19:line", Gone("node.next")), ("old@L11:dot", NoUse("old"))],
        lines: &[Unusable("old", 11, 12), Usable("stack", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_contains",
        says: &[("self:name", CopyType("self")), ("self:name", NotMut("self")), ("node:name", MustBeMut("node", 21)), ("node.left:name", CantMoveOut("node.left")), ("root:name", MoveType("root")), ("root:name", MustBeMut("root", 29)), ("next@L16:dot", Gets("next"))],
        lines: &[Usable("node", 11, 13), Usable("root", 29, 31), Notch("root", 31)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_flip",
        says: &[("flipped@L25-26:line", MayBeGone("flipped")), ("leaf@L15:dot", NoUse("leaf"))],
        lines: &[Unusable("small", 22, 26), Usable("small", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_insert",
        note: "the `None` arm runs only when `root` holds None",
        lines: &[Unusable("node", 15, 17), Usable("tree", 26, 29)],
        ..PROGRAM
    },
    Program {
        id: "box_tree_walk",
        says: &[
            ("folder@L11-13:line", NoUse("folder")),
            ("folder@L11-13:line", Gone("folder.children")),
            ("folder@L11-13:line", StillUsable("folder.name")),
            ("child@L12:dot", NoUse("child")),
        ],
        lines: &[Unusable("docs", 7, 16), Unusable("root", 8, 16)],
        ..PROGRAM
    },
    Program {
        id: "box_unbox_in_branch",
        says: &[("first@L10-12:line", MayBeGone("first")), ("second@L10-12:line", MayBeGone("second"))],
        lines: &[Notch("fruit", 12)],
        ..PROGRAM
    },
    Program {
        id: "box_walk_to_the_end",
        note: "rustc accepts `&mut stop.next` there",
        says: &[("first:name", MoveType("first")), ("first:name", HoldsMutRef("first")), ("name:name", CopyType("name")), ("name:name", NotMut("name")), ("stop:name", MustBeMut("stop", 11)), ("stop.next:name", CantMoveOut("stop.next")), ("line:name", MoveType("line")), ("line:name", MustBeMut("line", 20)), ("stop.next@L10:dot", Ends("stop.next", Shared)), ("line@L20:dot", Ends("line", Mutable))],
        // Right: a filled line.
        lines: &[Unusable("first", 9, 16), Usable("line", 19, 26)],
        known_wrong_lines: &[Solid("stop.next", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "cell_counter",
        says: &[("door@L17-18:line", NoChange("door")), ("door.label@L17-18:line", NoChange("door.label"))],
        ..PROGRAM
    },
    Program {
        id: "cell_score_on_board",
        says: &[("score@L14:dot", Ends("score", Shared)), ("board@L13:dot", Ends("*board", Shared))],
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
        says: &[("hit:name", MoveType("hit")), ("hit:name", MustBeMut("hit", 9)), ("points:name", CopyType("points")), ("points:name", NotMut("points")), ("player:name", MustBeMut("player", 8)), ("player@L8-10:line", Lent("player.score", Mutable)), ("player.score@L11:dot", Ends("player.score", Mutable))],
        lines: &[Usable("player.name", 7, 16), Unusable("player.score", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_borrow_tuple_part",
        says: &[("put:name", MoveType("put")), ("put:name", MustBeMut("put", 4)), ("owner:name", CopyType("owner")), ("owner:name", NotMut("owner")), ("basket:name", MustBeMut("basket", 3)), ("basket.0@L5-7:line", NoChange("basket.0")), ("basket.0@L8:dot", Drops("basket.0"))],
        lines: &[Unusable("basket.1", 3, 6), Usable("basket.0", 3, 9)],
        ..PROGRAM
    },
    Program {
        id: "closures_boxed_by_branch",
        says: &[("percent@L3:dot", Copies("percent", ""))],
        lines: &[Usable("percent", 10, 15), Notch("member_price", 15), Notch("guest_price", 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_boxed_operation",
        says: &[("op@L16:dot", Ends("op", Shared))],
        lines: &[Notch("op", 17), Usable("symbols", 10, 19)],
        ..PROGRAM
    },
    Program {
        id: "closures_boxed_steps",
        note: "steps is used after the loop; one Brief sentence starts in lowercase",
        says: &[("steps@L7-8:line", NoChange("steps")), ("steps@L12:dot", Ends("steps", Shared))],
        lines: &[NoStop("steps", 10)],
        ..PROGRAM
    },
    Program {
        id: "closures_button_callback",
        says: &[
            ("button@L18-20:line", NoUse("button")),
            ("button@L18-20:line", Gone("button.label")),
            ("button@L18-20:line", StillUsable("button.on_click")),
            ("button@L20:dot", Gone("button.label")),
            ("button@L20:dot", Drops("button.on_click")),
        ],
        lines: &[Unusable("prefix", 16, 20), Usable("button", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "closures_cacher_struct",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.calculation:name", CantMoveOut("self.calculation")), ("self.value:name", CopyType("self.value")), ("arg:name", NotMut("arg")), ("cache:name", MoveType("cache")), ("cache:name", MustBeMut("cache", 21)), ("offset@L22:dot", Ends("offset", Shared))],
        lines: &[Usable("self.value", 11, 12), Usable("offset", 20, 24)],
        ..PROGRAM
    },
    Program {
        id: "closures_called_in_while",
        note: "true, but no path is named: this is the end of the loop",
        says: &[("fuel:name", CopyType("fuel")), ("fuel:name", MustBeMut("fuel", 3)), ("burn:name", MoveType("burn")), ("burn:name", MustBeMut("burn", 11)), ("amount:name", NotMut("amount")), ("burn@L11:dot", Ends("burn", Mutable)), ("burn@L13-15:line", NoUse("burn"))],
        // Right: "When burn(2) returns false, the mutable borrow of fuel ends here."
        lines: &[Unusable("fuel", 9, 13), Usable("fuel", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_capture_late_init",
        says: &[("hour:name", CopyType("hour")), ("hour:name", NotMut("hour")), ("part:name", MoveType("part")), ("part@L11:dot", Sometimes(&Ends("part", Shared))), ("part@L14:dot", Ends("part", Shared))],
        lines: &[Notch("part", 12), Notch("part", 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_capture_vec_of_refs",
        says: &[("words:name", MoveType("words")), ("words:name", NotMut("words")), ("words@L3:dot", Moves("words", "show"))],
        ..PROGRAM
    },
    Program {
        id: "closures_cleanup_taken_once",
        says: &[("path@L3:dot", Moves("path", "")), ("clean@L13:dot", Moves("clean", ""))],
        lines: &[Unusable("path", 13, 17), Usable("cleanup", 14, 17)],
        ..PROGRAM
    },
    Program {
        id: "closures_compose",
        note: "the closure returns the value; `compose` returns the closure",
        says: &[("suffix@L11-13:line", Lent("suffix", Shared)), ("suffix@L13-15:line", Lent("suffix", Shared)), ("second@L6:dot", Anything)],
        lines: &[Usable("add_suffix", 13, 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_consumed_in_match",
        note: "the \"rain\" test on L11 reads `weather` again",
        says: &[("letter@L3:dot", Moves("letter", "")), ("send@L15:dot", MayDrop("send"))],
        // Right: the line runs on from the first test to the second.
        lines: &[Leads("weather", 10, 11), Unusable("send", 13, 15), Unusable("letter", 7, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_counter",
        note: "n belongs to the closure; nothing is shadowed",
        says: &[("count:name", CopyType("count")), ("count:name", MustBeMut("count", 3)), ("add:name", MoveType("add")), ("add:name", MustBeMut("add", 9)), ("n:name", NotMut("n")), ("add@L10-14:line", NoUse("add")), ("n@L8:dot", Scope("n"))],
        lines: &[Usable("count", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "closures_counter_returned_twice",
        says: &[("step:name", CopyType("step")), ("step:name", NotMut("step")), ("count:name", MustBeMut("count", 3)), ("tick:name", MoveType("tick")), ("tick:name", MustBeMut("tick", 11)), ("tick@L11:dot", Ends("tick", Mutable)), ("other@L15:dot", Ends("other", Mutable))],
        lines: &[Usable("tick", 11, 19), Usable("other", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_dropped_to_end_borrow",
        says: &[("cart:name", MoveType("cart")), ("cart:name", MustBeMut("cart", 3)), ("add:name", MustBeMut("add", 4)), ("cart@L6:dot", Ends("cart", Mutable)), ("add@L6:dot", Moves("add", "drop"))],
        lines: &[Unusable("cart", 3, 6), Usable("cart", 6, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_dyn_visitor",
        says: &[("visit:name", MoveType("visit")), ("visit:name", HoldsMutRef("visit")), ("count:name", CopyType("count")), ("count:name", MustBeMut("count", 14)), ("joined:name", MoveType("joined")), ("joined:name", MustBeMut("joined", 15)), ("visit@L6:dot", Ends("*visit", Mutable)), ("joined@L18:dot", Ends("joined", Mutable))],
        lines: &[Usable("count", 14, 20)],
        ..PROGRAM
    },
    Program {
        id: "closures_end_inside_if",
        note: "the closure's end is marked in the middle column, though `notes` runs in the branch's lane",
        says: &[("notes@L3:dot", Moves("notes", "")), ("job@L8:dot", Moves("job", ""))],
        // Right: in the lane of L3 and L4.
        lines: &[Notch("notes", 12)],
        known_wrong_lines: &[SameLane("notes", 3, 7)],
        ..PROGRAM
    },
    Program {
        id: "closures_fallback_moves_name",
        says: &[("nickname:name", MoveType("nickname")), ("nickname:name", NotMut("nickname")), ("used_fallback:name", CopyType("used_fallback")), ("used_fallback:name", MustBeMut("used_fallback", 5)), ("full_name@L5:dot", Moves("full_name", "")), ("used_fallback@L8:dot", Ends("used_fallback", Mutable))],
        lines: &[Unusable("full_name", 8, 13), Usable("used_fallback", 8, 13)],
        ..PROGRAM
    },
    Program {
        id: "closures_field_behind_mut_ref",
        note: "rustc accepts a push to `user.name` before the `break`; `set_name` is still held there; `user` has no \"target\" a reader knows about",
        says: &[("user:name", MoveType("user")), ("user:name", MustBeMut("user", 20)), ("user.name:name", CantMoveOut("user.name")), ("options:name", CopyType("options")), ("options:name", NotMut("options")), ("set_name:name", MustBeMut("set_name", 12)), ("user.name@L9:dot", Ends("user.name", Either)), ("user.changes@L13:dot", Gets("user.changes"))],
        // Right: "… or borrow user as a whole", a filled line, and no bar.
        lines: &[Usable("user.changes", 7, 15), Unusable("user.name", 7, 9), Solid("user.name", 10, 11), Solid("user", 9, 10), NoStop("set_name", 10)],
        ..PROGRAM
    },
    Program {
        id: "closures_field_behind_mut_ref_break",
        note: "rustc accepts a push to `user.name` before the `break`; `set_name` is still held there",
        says: &[("user:name", MoveType("user")), ("user:name", MustBeMut("user", 18)), ("user.name:name", CantMoveOut("user.name")), ("options:name", CopyType("options")), ("options:name", NotMut("options")), ("set_name:name", MustBeMut("set_name", 11)), ("user.name@L12:dot", Ends("user.name", Either))],
        // Right: a filled line, and no bar.
        lines: &[Unusable("user.name", 6, 8), Usable("user.name", 12, 14), Solid("user.name", 9, 10), Solid("user", 8, 9), NoStop("set_name", 9)],
        ..PROGRAM
    },
    Program {
        id: "closures_fnmut_parameter",
        note: "this i belongs to the closure",
        says: &[("times:name", CopyType("times")), ("times:name", NotMut("times")), ("action:name", MoveType("action")), ("action:name", MustBeMut("action", 3)), ("squares:name", MustBeMut("squares", 10)), ("action@L3:dot", Ends("action", Mutable)), ("squares@L14:dot", Ends("squares", Mutable)), ("i@L14:dot", Scope("i"))],
        lines: &[Usable("squares", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_fnonce_called_or_not",
        says: &[("task@L7:dot", MayDrop("task")), ("status@L17:dot", Drops("status"))],
        lines: &[Unusable("message", 11, 17), Unusable("task", 12, 17)],
        ..PROGRAM
    },
    Program {
        id: "closures_fnonce_in_branch",
        note: "nothing is shadowed",
        says: &[("names@L4:dot", NoUse("names")), ("finish@L10:dot", NoUse("finish"))],
        lines: &[NoNotch("finish", 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_handlers_made_in_loop",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass",
        says: &[("names@L7:dot", Ends("names", Shared))],
        // Right: "On each pass, handler now holds …" and "After the loop, …"
        lines: &[Usable("names", 7, 12), Notch("handlers", 12)],
        ..PROGRAM
    },
    Program {
        id: "closures_inner_in_scope",
        note: "the inner closure's column lies on the line of `prices`, as if `prices` moved into `join`",
        says: &[("prices@L11:dot", Ends("prices", Shared))],
        // Right: the inner closure has a column of its own.
        lines: &[Usable("prices", 4, 13), Clear("part", 8), HeaderClear("part"), Clear("worker", 10), HeaderClear("worker")],
        ..PROGRAM
    },
    Program {
        id: "closures_made_in_one_branch",
        says: &[("ticket@L5:dot", Moves("ticket", "")), ("ticket@L12:dot", MayDrop("ticket"))],
        lines: &[Notch("stamp", 8), Unusable("ticket", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "closures_make_closures",
        note: "the inner closure's parameter `amount` is printed over the line of `currency`",
        says: &[("currency@L10:dot", Ends("currency", Shared)), ("price_tag@L9:dot", Ends("price_tag", Shared))],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("currency", 3, 12), Usable("bakery", 7, 12), HeaderClear("amount")],
        ..PROGRAM
    },
    Program {
        id: "closures_move_copies_number",
        says: &[("visits:name", CopyType("visits")), ("visits:name", MustBeMut("visits", 3)), ("count_visit:name", MustBeMut("count_visit", 7)), ("inside:name", NotMut("inside")), ("visits@L3:dot", Copies("visits", ""))],
        lines: &[Usable("visits", 2, 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_move_one_field",
        says: &[
            ("book@L13-15:line", NoUse("book")),
            ("book@L13-15:line", Gone("book.title")),
            ("book@L13-15:line", StillUsable("book.author")),
            ("announce@L17:dot", Ends("announce", Shared)),
        ],
        lines: &[Usable("book.author", 13, 16), Unusable("book.title", 13, 19)],
        ..PROGRAM
    },
    Program {
        id: "closures_move_takes_reference",
        says: &[("poem@L7-8:line", NoChange("poem"))],
        lines: &[Usable("text", 3, 6), Unusable("poem", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "closures_move_vec",
        note: "the closure returns eq's result, not main",
        says: &[("banned@L4:dot", NoUse("banned")), ("eq>caller@L4:arrow", Anything)],
        lines: &[Notch("label", 11), Notch("allowed", 11)],
        ..PROGRAM
    },
    Program {
        id: "closures_mut_ref_parameter",
        says: &[("ending@L10:dot", Ends("ending", Shared)), ("ending@L11:dot", Moves("ending", "drop"))],
        lines: &[Usable("first", 9, 13), Unusable("shout", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "closures_nested_note",
        note: "the inner closure's parameter `text` is printed over the line of `notes`",
        says: &[("notes:name", MoveType("notes")), ("notes:name", MustBeMut("notes", 3)), ("lesson:name", MustBeMut("lesson", 11)), ("topic:name", CopyType("topic")), ("topic:name", NotMut("topic")), ("notes@L12:dot", Ends("notes", Mutable)), ("note@L9:dot", Ends("note", Mutable))],
        // Right: the inner closure's header has a column of its own.
        lines: &[Unusable("notes", 10, 12), Usable("notes", 12, 14), HeaderClear("text")],
        ..PROGRAM
    },
    Program {
        id: "closures_optional_check",
        says: &[
            ("self@L12-13:line", NoUse("self")),
            ("self@L12-13:line", Gone("self.value")),
            ("self@L12-13:line", StillUsable("self.check")),
            ("self.check@L9:dot", Drops("self.check")),
        ],
        lines: &[Notch("self.check", 13), Unusable("long_enough", 19, 23)],
        ..PROGRAM
    },
    Program {
        id: "closures_passed_by_reference",
        says: &[("add_step@L9:dot", Ends("add_step", Shared)), ("step@L14:dot", Ends("step", Shared))],
        lines: &[Usable("step", 7, 15), Usable("add_step", 8, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_position_and_max",
        note: "`main` returns nothing; the value is what the closure returns",
        says: &[("position>place@L3:arrow", Gets("place")), ("len>caller@L4:arrow", Anything)],
        lines: &[Notch("names", 6)],
        ..PROGRAM
    },
    Program {
        id: "closures_push_in_loop",
        says: &[
            ("log:name", MoveType("log")),
            ("log:name", MustBeMut("log", 3)),
            ("note:name", MustBeMut("note", 4)),
            ("i:name", CopyType("i")),
            ("i:name", NotMut("i")),
            ("log@L3-5:line", NoUse("log")),
            ("log@L7-8:line", NoUse("log")),
            ("note@L10-14:line", NoUse("note")),
            ("last@L12-14:line", NoUse("last")),
        ],
        ..PROGRAM
    },
    Program {
        id: "closures_question_leaves_closure",
        note: "`ok` gets the Result that `parse` returned; there is no result \"for **text\"",
        says: &[("price_of@L8:dot", Ends("price_of", Shared))],
        // Right: "ok takes ownership of parse's result." The inner closure's header needs a column of its own.
        lines: &[Usable("menu", 2, 14), HeaderClear("name")],
        // The fn mark of the ? has no data-rv-to.
        ..PROGRAM
    },
    Program {
        id: "closures_retain_reads_own_limit",
        note: "while `retain` runs, rustc rejects a read of `self` (E0501) and of `self.items` (E0502)",
        says: &[("self.limit@L14:dot", Ends("self.limit", Shared)), ("self.items@L14:dot", Ends("self.items", Mutable))],
        // Right: "While retain runs, you can't use self …", and a line that says so.
        lines: &[Usable("self.items", 14, 15), Usable("self.removed", 14, 15), Unusable("self", 8, 14), Unusable("self.items", 8, 14)],
        ..PROGRAM
    },
    Program {
        id: "closures_retry_until_ok",
        says: &[("attempt:name", MoveType("attempt")), ("attempt:name", MustBeMut("attempt", 3)), ("done:name", NotMut("done")), ("errors:name", MustBeMut("errors", 12)), ("errors@L18:dot", Ends("errors", Mutable))],
        lines: &[Notch("attempt", 4), Notch("attempt", 8)],
        ..PROGRAM
    },
    Program {
        id: "closures_return_a_counter",
        says: &[("prefix:name", MoveType("prefix")), ("prefix:name", NotMut("prefix")), ("start:name", CopyType("start")), ("next:name", MustBeMut("next", 4)), ("step:name", MustBeMut("step", 17)), ("step@L17:dot", Ends("step", Mutable))],
        lines: &[Usable("step", 12, 20)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_counter",
        says: &[("step:name", CopyType("step")), ("step:name", NotMut("step")), ("total:name", MustBeMut("total", 3)), ("next:name", MoveType("next")), ("next:name", MustBeMut("next", 11))],
        lines: &[Usable("next", 10, 11), Usable("next", 13, 14), NoNotch("next", 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_fnonce",
        says: &[("name:name", MoveType("name")), ("name:name", NotMut("name")), ("text:name", MustBeMut("text", 4)), ("name@L2:dot", Moves("name", "")), ("finish@L14:dot", Moves("finish", ""))],
        lines: &[Usable("place", 14, 16), Unusable("finish", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_format",
        note: "`make_greeter` returns the closure; the closure returns the String",
        lines: &[Notch("greet", 8)],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_greeter",
        note: "make_greeter returns the closure; one Brief sentence starts in lowercase",
        says: &[("greeting@L2:dot", NoUse("greeting")), ("word@L7:dot", NoUse("word"))],
        ..PROGRAM
    },
    Program {
        id: "closures_returned_with_borrow",
        says: &[("n:name", CopyType("n")), ("n:name", NotMut("n")), ("ages:name", MoveType("ages")), ("adults:name", MustBeMut("adults", 12)), ("limit@L8:dot", Borrows("limit", Shared)), ("ages@L14:dot", Ends("ages", Shared))],
        lines: &[Usable("limit", 8, 16), Notch("ages", 16)],
        ..PROGRAM
    },
    Program {
        id: "closures_shadowed_names",
        says: &[("unit@L6:dot", Ends("unit", Shared))],
        lines: &[Usable("unit", 6, 10), Notch("unit", 10)],
        ..PROGRAM
    },
    Program {
        id: "closures_shared_borrow_ends",
        note: "the closure returns any's result, not main",
        says: &[("names:name", MoveType("names")), ("names:name", MustBeMut("names", 7)), ("has:name", CopyType("has")), ("has:name", NotMut("has")), ("names@L3-5:line", NoChange("names")), ("show@L11-13:line", NoUse("show"))],
        ..PROGRAM
    },
    Program {
        id: "closures_skipped_when_empty",
        says: &[("extra@L12:dot", Moves("extra", ""))],
        lines: &[Notch("then", 3), Unusable("extra", 15, 17)],
        ..PROGRAM
    },
    Program {
        id: "closures_struct_with_fnmut",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.left:name", CopyType("self.left")), ("self.on_tick:name", CantMoveOut("self.on_tick")), ("seen:name", MoveType("seen")), ("seen:name", MustBeMut("seen", 16)), ("n:name", NotMut("n")), ("timer:name", MustBeMut("timer", 17)), ("seen@L16-18:line", Lent("seen", Mutable)), ("timer@L18-20:line", NoUse("timer"))],
        lines: &[Unusable("seen", 16, 18), Usable("seen", 18, 20)],
        ..PROGRAM
    },
    Program {
        id: "closures_take_log_as_argument",
        note: "IntoIter is the iterator's type, not something it owns",
        says: &[("log@L4:dot", Borrows("*log", Mutable)), ("info@L10:dot", Ends("info", Shared))],
        // Right: "The loop holds this iterator."
        lines: &[Usable("log", 3, 14), Usable("warn", 5, 14)],
        ..PROGRAM
    },
    Program {
        id: "closures_tally_in_loop",
        says: &[("orders:name", CopyType("orders")), ("orders:name", NotMut("orders")), ("total:name", MustBeMut("total", 5)), ("largest:name", MustBeMut("largest", 5)), ("record:name", MoveType("record")), ("total@L11-13:line", Lent("total", Mutable)), ("record@L13-15:line", NoUse("record"))],
        lines: &[Unusable("largest", 10, 13), Usable("largest", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "closures_unwrap_or_else_pushes",
        says: &[("saved:name", MoveType("saved")), ("saved:name", NotMut("saved")), ("warnings:name", MustBeMut("warnings", 4)), ("saved@L4:dot", NoUse("saved")), ("warnings@L7:dot", Ends("warnings", Mutable))],
        lines: &[Unusable("saved", 7, 10), Unusable("reason", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "closures_vec_of_fnmut",
        says: &[("total:name", CopyType("total")), ("total:name", MustBeMut("total", 5)), ("names:name", MoveType("names")), ("names:name", NotMut("names")), ("steps:name", MustBeMut("steps", 5)), ("step:name", MoveType("step")), ("step:name", HoldsMutRef("step")), ("total@L5-7:line", Lent("total", Mutable)), ("names@L6-7:line", Lent("names", Shared))],
        lines: &[Unusable("total", 5, 10), Unusable("steps", 10, 13)],
        ..PROGRAM
    },
    Program {
        id: "consts_and_statics",
        says: &[("out@L12:dot", NoUse("out"))],
        lines: &[NoStop("out", 8), Usable("out", 5, 7), Notch("text", 20)],
        ..PROGRAM
    },
    Program {
        id: "consts_array_of_structs",
        says: &[("points:name", CopyType("points")), ("points:name", NotMut("points")), ("best:name", MustBeMut("best", 14)), ("level:name", MoveType("level")), ("(temporary)@L16:dot", Drops("(temporary)"))],
        lines: &[Usable("best", 11, 12), Usable("points", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "cow_into_owned_or_return",
        says: &[("raw@L13:dot", Ends("raw", Shared))],
        lines: &[Unusable("clean", 13, 16), Unusable("raw", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "cow_match_in_loop",
        note: "after s takes the String, text can't be used in that arm",
        says: &[
            ("words@L5-7:line", NoChange("words")),
            ("text@L13-14:line", MayBeGone("text")),
            ("text@L11-12:line", Anything),
            ("text@L12-13:line", NoUse("text")),
            ("text@L12-13:line", Gone("text")),
        ],
        ..PROGRAM
    },
    Program {
        id: "cow_match_same_name",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("lines", 13, 22), Told("lines", 13), Told("clean", 15)],
        ..PROGRAM
    },
    Program {
        id: "cow_replace_spaces",
        says: &[("title@L14-15:line", NoChange("title")), ("title@L17:dot", NoUse("title")), ("safe@L16:dot", NoUse("safe"))],
        ..PROGRAM
    },
    Program {
        id: "cow_to_mut_in_loop",
        says: &[("shown@L6:dot", Gets("shown"))],
        lines: &[Usable("shown", 6, 10), Usable("names", 11, 12), Notch("names", 13)],
        ..PROGRAM
    },
    Program {
        id: "drops_early_return",
        says: &[("lock@L15:dot", Drops("lock"))],
        lines: &[Notch("lock", 20), Notch("inner", 20)],
        ..PROGRAM
    },
    Program {
        id: "drops_guard_with_break",
        note: "active is used after the loop",
        says: &[("active@L17-18:line", NoChange("active")), ("counter@L19:dot", Drops("counter")), ("counter@L22:dot", Drops("counter"))],
        ..PROGRAM
    },
    Program {
        id: "drops_partly_moved_pair",
        says: &[("pair@L20-22:line", NoUse("pair")), ("pair@L20-22:line", Gone("pair.left"))],
        lines: &[Notch("left", 22), Notch("first", 22)],
        ..PROGRAM
    },
    Program {
        id: "drops_shadow_and_reassign",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.0:name", CopyType("self.0")), ("_kept:name", MoveType("_kept")), ("_kept:name", NotMut("_kept")), ("token@L12:dot", Drops("token"))],
        lines: &[Notch("token", 17), Notch("_kept", 17)],
        ..PROGRAM
    },
    Program {
        id: "drops_struct_fields",
        says: &[("shed@L18:dot", NoUse("shed")), ("house.front@L17:dot", Drops("house.front")), ("house.front@L17:dot", Gets("house.front"))],
        lines: &[Unusable("shed", 18, 20), Notch("back", 16)],
        ..PROGRAM
    },
    Program {
        id: "drops_tickets_in_vec",
        says: &[("ticket@L18:dot", NoUse("ticket")), ("desk.pinned@L18:dot", Drops("desk.pinned"))],
        lines: &[Unusable("ticket", 18, 19), Unusable("ticket", 20, 21)],
        ..PROGRAM
    },
    Program {
        id: "drops_timer_early_return",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.label:name", CantMoveOut("self.label")), ("result:name", CopyType("result")), ("result:name", NotMut("result")), ("timer:name", MoveType("timer")), ("inner@L16:dot", NoUse("inner")), ("inner@L16:dot", Moves("inner", "drop"))],
        lines: &[Notch("timer", 12), Unusable("inner", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "drops_unless_sold",
        says: &[("ticket@L19:dot", NoUse("ticket")), ("ticket@L23:dot", Drops("ticket"))],
        lines: &[NoNotch("ticket", 19)],
        ..PROGRAM
    },
    Program {
        id: "dyn_biggest_in_guard",
        note: "a match guard calls a method on a dyn variable from outside its arm",
        says: &[("shape@L21:call", Borrows("**shape", Shared))],
        ..PROGRAM
    },
    Program {
        id: "dyn_boxed_list_break",
        note: "`tasks` is used on L22, after the loop, so its line must not end at the `break`",
        says: &[("tasks@L16-17:line", NoChange("tasks"))],
        lines: &[Usable("tasks", 16, 17), Notch("tasks", 22), NoStop("tasks", 18)],
        ..PROGRAM
    },
    Program {
        id: "dyn_boxed_list_consumed",
        says: &[("zoo@L18:dot", Moves("zoo", ""))],
        lines: &[Usable("zoo", 14, 17), Unusable("zoo", 18, 19), Notch("animal", 21)],
        ..PROGRAM
    },
    Program {
        id: "dyn_boxed_result",
        says: &[("name@L21:dot", NoDrop("name")), ("pet@L26:dot", NoUse("pet"))],
        lines: &[NoNotch("name", 21)],
        ..PROGRAM
    },
    Program {
        id: "dyn_choose_logger",
        says: &[("self.0:name", CantMoveOut("self.0")), ("quiet:name", CopyType("quiet")), ("quiet:name", NotMut("quiet")), ("logger:name", MoveType("logger")), ("logger:name", HoldsMutRef("logger")), ("memory:name", MoveType("memory")), ("memory:name", MustBeMut("memory", 20)), ("screen:name", MustBeMut("screen", 20)), ("memory@L20-22:line", NoUse("memory")), ("screen@L20-22:line", NoUse("screen"))],
        lines: &[Usable("memory", 22, 23)],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_in_loop",
        says: &[("c@L9:call", Borrows("**c", Shared))],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_on_box",
        says: &[("c@L8:call", Borrows("*c", Shared))],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_on_parameter",
        says: &[("c@L6:call", Sometimes(&Borrows("**c", Shared)))],
        ..PROGRAM
    },
    Program {
        id: "dyn_guard_on_ref",
        says: &[("s@L6:dot", Borrows("s", Shared)), ("n@L9:dot", On("c.area() > 2.0 is true", &Copies("n", "k")))],
        ..PROGRAM
    },
    Program {
        id: "dyn_ref_chosen_in_branch",
        says: &[("loud:name", CopyType("loud")), ("loud:name", NotMut("loud")), ("cat:name", MoveType("cat")), ("cat@L23-24:line", NoChange("cat")), ("cow>speaker@L23:arrow", Borrows("cow", Shared))],
        lines: &[Usable("speaker", 23, 24), Usable("cow", 23, 24)],
        ..PROGRAM
    },
    Program {
        id: "dyn_ref_parameter_loop",
        says: &[("pens@L23-25:line", NoChange("pens"))],
        lines: &[Usable("item", 17, 18), Usable("pens", 23, 24)],
        ..PROGRAM
    },
    Program {
        id: "enums_assign_star_self",
        denies: &[("self@L11:dot", Drops("*self"))],
        lines: &[Unusable("self", 8, 10), Unusable("text", 11, 12), Usable("ticket", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "enums_consume_and_return_state",
        says: &[("items@L8:dot", NoUse("items"))],
        lines: &[Usable("order", 19, 21), Notch("items", 13), Notch("order", 22)],
        ..PROGRAM
    },
    Program {
        id: "enums_door_mem_replace_guard",
        note: "`other` is bound on L15, only when its arm is taken; no line for the failed guard",
        says: &[("self.door@L13:dot", Ends("self.door", Mutable)), ("other@L15:dot", Moves("other", ""))],
        // Right: told on L15.
        lines: &[Notch("house", 24)],
        known_wrong_lines: &[Forks("self.door", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "enums_match_ref_self_field",
        note: "`path` is bound by an arm: naming it on the row of the `match` is E0425",
        says: &[("token@L27:dot", NoUse("token"))],
        lines: &[Usable("token", 26, 27), Unusable("token", 27, 29)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_before_move",
        says: &[("order>item@L11:arrow", Moves("order", "")), ("order@L11:dot", NoUse("order"))],
        lines: &[Usable("order", 7, 8), Unusable("order", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_filter",
        says: &[("shapes:name", MoveType("shapes")), ("shapes:name", NotMut("shapes")), ("names:name", MustBeMut("names", 14)), ("name@L14:dot", NoUse("name"))],
        lines: &[Usable("shape", 9, 10), Unusable("shapes", 8, 18)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_in_condition",
        says: &[("shape@L10:dot", Gets("r"))],
        lines: &[Usable("shapes", 9, 10), Notch("shapes", 16)],
        ..PROGRAM
    },
    Program {
        id: "enums_matches_macro",
        says: &[("name@L12:dot", NoUse("name")), ("rex@L16:dot", NoUse("rex"))],
        ..PROGRAM
    },
    Program {
        id: "enums_mem_replace",
        says: &[("door@L9:dot", Ends("door", Mutable)), ("before@L12-14:line", MayBeGone("before"))],
        ..PROGRAM
    },
    Program {
        id: "enums_message_into_text",
        says: &[("self:name", MoveType("self")), ("self:name", NotMut("self")), ("x:name", CopyType("x")), ("msgs@L21:dot", NoUse("msgs")), ("m@L22:dot", NoUse("m")), ("text@L10:dot", Moves("text", ""))],
        ..PROGRAM
    },
    Program {
        id: "enums_nested_patterns",
        says: &[("shape@L13:dot", NoUse("shape"))],
        lines: &[Unusable("shape", 13, 23), Unusable("other", 13, 23)],
        ..PROGRAM
    },
    Program {
        id: "enums_order_states",
        says: &[("self@L10:dot", NoUse("self")), ("self@L12:dot", NoUse("self")), ("order@L18:dot", NoUse("order"))],
        ..PROGRAM
    },
    Program {
        id: "enums_replace_through_self",
        note: "Red and Green own nothing, so there is no old value to drop",
        says: &[("self@L10:dot", Gets("self")), ("self@L11:dot", Gets("self"))],
        denies: &[
            ("self@L10:dot", Drops("*self")),
            ("self@L10:dot", Drops("self")),
            ("self@L11:dot", Drops("*self")),
            ("self@L11:dot", Drops("self")),
        ],
        ..PROGRAM
    },
    Program {
        id: "enums_shape_area",
        note: "the article should be \"an\"",
        says: &[("s@L21:dot", Ends("s", Shared)), ("t@L21:dot", Ends("t", Shared)), ("total@L21:dot", Gets("total"))],
        lines: &[Notch("t", 23)],
        ..PROGRAM
    },
    Program {
        id: "enums_state_in_field",
        says: &[("self.seen:name", CopyType("self.seen")), ("main_street:name", MoveType("main_street")), ("main_street:name", MustBeMut("main_street", 27)), ("main_street.seen@L27:dot", Ends("main_street", Mutable))],
        lines: &[Usable("self.seen", 14, 15), Unusable("self.light", 20, 21), NoNotch("main_street", 31)],
        ..PROGRAM
    },
    Program {
        id: "generics_add_copy_points",
        lines: &[Usable("start", 20, 27), Usable("step", 21, 27), NoNotch("pos", 27)],
        ..PROGRAM
    },
    Program {
        id: "generics_associated_const",
        says: &[("tea@L27:dot", NoUse("tea"))],
        lines: &[Unusable("tea", 27, 30), Notch("text", 30)],
        ..PROGRAM
    },
    Program {
        id: "generics_associated_type",
        says: &[("title@L24:dot", NoUse("title")), ("shelf@L24:dot", Ends("shelf", Mutable))],
        lines: &[Unusable("title", 24, 26), Usable("shelf", 24, 26)],
        ..PROGRAM
    },
    Program {
        id: "generics_best_by_reference",
        note: "true of one outcome of the test only; the text does not say which",
        says: &[("self:name", CopyType("self")), ("self:name", NotMut("self")), ("self.items:name", CantMoveOut("self.items")), ("best:name", MustBeMut("best", 9)), ("words:name", MoveType("words")), ("words:name", MustBeMut("words", 20)), ("words@L17-18:branch_line", Lent("words from L17", Shared)), ("best@L8:dot", Anything)],
        lines: &[Usable("words", 18, 23), Usable("best", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "generics_cage_release",
        note: "the path that binds `cat` and the one that returns are named alike (\"On this path\"); no path does both",
        says: &[("cage@L28:dot", NoUse("cage")), ("cat@L28:dot", Sometimes(&Gets("cat"))), ("cat@L28:dot", Anything)],
        lines: &[Unusable("cage", 28, 30), Usable("cage", 27, 28)],
        ..PROGRAM
    },
    Program {
        id: "generics_display_question",
        note: "the arrays are built there from constants; nothing is copied",
        says: &[("self:name", CopyType("self")), ("self:name", NotMut("self")), ("f:name", MoveType("f")), ("f:name", HoldsMutRef("f")), ("text:name", MoveType("text")), ("m:name", MustBeMut("m", 16)), ("m@L16-18:line", NoUse("m"))],
        lines: &[Unusable("m", 16, 18), Unusable("row", 19, 21)],
        ..PROGRAM
    },
    Program {
        id: "generics_from_chain",
        says: &[("today@L19:dot", NoUse("today")), ("report@L20:dot", NoUse("report"))],
        lines: &[Unusable("today", 19, 22), Unusable("report", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "generics_impl_iterator_borrows",
        says: &[("words@L8-9:line", NoChange("words")), ("words@L14:dot", Moves("words", "drop"))],
        lines: &[Usable("words", 8, 9), Unusable("words", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "generics_impl_trait_consumes",
        says: &[("guest@L18:dot", NoUse("guest")), ("line@L13:dot", NoUse("line")), ("line@L20:dot", MayDrop("line"))],
        ..PROGRAM
    },
    Program {
        id: "generics_impl_trait_counter",
        says: &[("text@L9:dot", NoUse("text"))],
        lines: &[Notch("word", 21), Notch("line", 21)],
        ..PROGRAM
    },
    Program {
        id: "generics_keep_or",
        says: &[("fallback@L6:dot", MayDrop("fallback")), ("name@L15:dot", NoUse("name"))],
        lines: &[NoNotch("fallback", 6)],
        ..PROGRAM
    },
    Program {
        id: "generics_largest_copy",
        says: &[("list:name", CopyType("list")), ("list:name", NotMut("list")), ("best:name", MustBeMut("best", 5)), ("ages:name", MoveType("ages"))],
        lines: &[Notch("ages", 18), Usable("ages", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "generics_negate_copy",
        says: &[("paid@L25:dot", Ends("paid", Shared))],
        lines: &[Usable("price", 23, 28), Usable("change", 26, 28), NoNotch("change", 28)],
        ..PROGRAM
    },
    Program {
        id: "generics_pair_into_larger",
        says: &[("names@L21:dot", NoUse("names")), ("numbers@L23:dot", NoUse("numbers"))],
        lines: &[Usable("names", 19, 21), Unusable("names", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "generics_sorted_pair",
        says: &[("pair@L17:dot", NoUse("pair"))],
        lines: &[Notch("a", 20), Notch("b", 20)],
        ..PROGRAM
    },
    Program {
        id: "generics_stack_limit",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.items:name", CantMoveOut("self.items")), ("item:name", MoveType("item")), ("item:name", NotMut("item")), ("stack:name", MustBeMut("stack", 17)), ("stack@L17-18:branch_line", Lent("stack from L17", Mutable)), ("item@L10:dot", NoUse("item"))],
        lines: &[Unusable("item", 10, 13), Usable("stack", 19, 20)],
        ..PROGRAM
    },
    Program {
        id: "iter_all_or_give_back",
        says: &[("crates@L7:dot", Ends("crates", Shared)), ("crates@L8:dot", Moves("crates", ""))],
        lines: &[Notch("crates", 11), Notch("crates₂", 20)],
        ..PROGRAM
    },
    Program {
        id: "iter_any_early_return",
        says: &[("scores@L2:dot", Ends("scores", Shared)), ("scores>caller@L5:arrow", Moves("scores", "caller"))],
        lines: &[Usable("scores", 2, 3), Notch("scores", 3)],
        ..PROGRAM
    },
    Program {
        id: "iter_any_in_loop",
        says: &[("guest@L4:dot", Borrows("guest", Shared)), ("banned@L4:dot", Ends("banned", Shared))],
        lines: &[Usable("banned", 4, 5), NoStop("banned", 6)],
        ..PROGRAM
    },
    Program {
        id: "iter_boxed_by_direction",
        note: "one end of the borrow, told twice, as the checker's work and not as Rust's rule",
        says: &[("walk@L9:dot", Moves("walk", "enumerate")), ("steps@L7-8:line", NoChange("steps"))],
        // Right: "After the loop, the immutable borrow of steps ends here."
        lines: &[Usable("steps", 11, 14), Unusable("walk", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "iter_by_ref_header",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass",
        says: &[("lines@L5-7:line", Lent("lines", Mutable))],
        // Right: "On each pass, line now holds …" and "After the loop, …"
        lines: &[Unusable("lines", 5, 7), Usable("letter", 3, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_collect_result",
        note: "the closure returns parse's result, not parse_all",
        says: &[("numbers@L3:dot", NoUse("numbers")), ("parse>caller@L2:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "iter_countdown_consumed",
        says: &[("launch@L18:dot", NoUse("launch")), ("launch.left@L16:dot", Ends("launch", Mutable))],
        lines: &[Usable("self.left", 9, 12), Unusable("launch", 18, 26)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_first_two",
        says: &[("deck@L6-8:line", NoUse("deck")), ("deck@L8:dot", Ends("deck", Mutable))],
        lines: &[Unusable("deck", 6, 7), Usable("deck", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_held",
        says: &[("letters@L3-5:line", NoUse("letters")), ("taken@L5:dot", NoUse("taken")), ("kept@L9-11:line", MayBeGone("kept"))],
        lines: &[NoNotch("kept", 11)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_loop_moves",
        says: &[("inbox@L4-5:line", NoUse("inbox")), ("mail@L8:dot", Moves("mail", "push"))],
        lines: &[Unusable("inbox", 4, 6), Unusable("mail", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "iter_drain_with_break",
        says: &[("line@L6-7:line", NoUse("line")), ("line@L8-9:line", NoUse("line")), ("line@L11:dot", Ends("line", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "iter_enumerate_find_index",
        lines: &[Usable("items", 12, 18), Notch("cup", 16), Notch("items", 18)],
        ..PROGRAM
    },
    Program {
        id: "iter_fibonacci_break",
        note: "the tuple is built there from constants; nothing is copied",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.pair:name", CopyType("self.pair")), ("a:name", NotMut("a")), ("small:name", MoveType("small")), ("found:name", MustBeMut("found", 19)), ("evens:name", MustBeMut("evens", 17)), ("fib@L14:dot", NoUse("fib"))],
        lines: &[Unusable("fib", 14, 24), NoStop("evens", 20)],
        ..PROGRAM
    },
    Program {
        id: "iter_filter_map_keeps_bad",
        says: &[("input:name", MoveType("input")), ("input:name", NotMut("input")), ("bad:name", MustBeMut("bad", 6)), ("word:name", CopyType("word")), ("bad@L14-16:line", NoUse("bad")), ("bad@L13:dot", Ends("bad", Mutable))],
        lines: &[Usable("input", 3, 15), Unusable("input", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "iter_filter_with_capture",
        says: &[("size:name", CopyType("size")), ("size:name", NotMut("size")), ("mine:name", MoveType("mine")), ("s.style:name", CantMoveOut("s.style")), ("mine@L16-17:line", Lent("mine", Shared)), ("styles@L18-20:line", NoUse("styles"))],
        lines: &[Unusable("shoes", 15, 21), Unusable("mine", 18, 21)],
        ..PROGRAM
    },
    Program {
        id: "iter_find_mut_or_push",
        note: "the closure returns and finishes here, not add",
        says: &[("items:name", MoveType("items")), ("items:name", MustBeMut("items", 16)), ("name:name", CopyType("name")), ("name:name", NotMut("name")), ("items@L8-9:line", NoUse("*items")), ("eq>caller@L7:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "iter_first_error_wins",
        note: "`map_err` gets the Result that `parse` returned; there is no result \"for **entry\"",
        says: &[("entries@L12:dot", Ends("entries", Shared))],
        // Right: "map_err takes ownership of parse's result."
        lines: &[Notch("hours", 8), Usable("entries", 11, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_flat_map_teams",
        note: "the inner closure's parameter `name` is printed over the line of `teams`",
        says: &[("teams@L4-7:line", Lent("teams from L4", Shared)), ("teams@L7:dot", Ends("teams", Shared))],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("teams", 7, 13), Notch("players", 13), HeaderClear("name")],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_longest_word",
        note: "`best` is the closure's parameter; `longest` goes on",
        says: &[("text@L9-11:line", Lent("text", Shared)), ("text@L11-12:line", Lent("text", Shared))],
        lines: &[Unusable("words", 11, 18)],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_page_owned",
        says: &[("header:name", MoveType("header")), ("header:name", NotMut("header")), ("bullet:name", CopyType("bullet")), ("header@L5:dot", Moves("header", "fold")), ("lines@L12:dot", Ends("lines", Shared))],
        lines: &[Unusable("header", 5, 15), Usable("lines", 5, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_string_in_loop",
        says: &[("text>caller@L6:arrow", Moves("text", "caller")), ("lines@L3-9:line", NoChange("lines"))],
        lines: &[Notch("joined", 9), Usable("lines", 3, 4)],
        ..PROGRAM
    },
    Program {
        id: "iter_fold_then_branch",
        says: &[("prices@L3:dot", Ends("prices", Shared)), ("price@L3:dot", Gets("price"))],
        lines: &[Usable("prices", 3, 5), Notch("prices", 6)],
        ..PROGRAM
    },
    Program {
        id: "iter_for_each_builds_line",
        says: &[("guests:name", MoveType("guests")), ("guests:name", NotMut("guests")), ("min:name", CopyType("min")), ("line:name", MustBeMut("line", 5)), ("line@L8:dot", Ends("line", Mutable)), ("guests@L8:dot", Ends("guests", Shared))],
        lines: &[Usable("line", 8, 12), Usable("min", 3, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_held_while_pushing",
        note: "`done` holds references into `queue`: after the move on L14 a read of `done` is E0505",
        says: &[("queue@L4-5:line", Lent("queue", Shared)), ("tasks@L10:dot", NoUse("tasks"))],
        lines: &[Unusable("queue", 14, 16), Solid("done", 11, 14), Unusable("done", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "iter_into_iter_break",
        note: "found is used after the loop",
        says: &[("files@L4:dot", NoUse("files")), ("file@L6:dot", NoUse("file")), ("file@L10:dot", Drops("file"))],
        lines: &[NoStop("found", 7)],
        ..PROGRAM
    },
    Program {
        id: "iter_into_iter_for_struct",
        says: &[("mix@L20-22:line", Lent("mix", Shared)), ("mix@L24:dot", NoUse("mix"))],
        lines: &[Unusable("mix", 24, 30), Unusable("song", 26, 27)],
        ..PROGRAM
    },
    Program {
        id: "iter_lazy_map_with_break",
        says: &[("numbers:name", MoveType("numbers")), ("numbers:name", NotMut("numbers")), ("calls:name", CopyType("calls")), ("calls:name", MustBeMut("calls", 4)), ("calls@L9:dot", Sometimes(&Ends("calls", Mutable))), ("doubled@L8:dot", Moves("doubled", ""))],
        lines: &[Unusable("calls", 7, 9), Usable("calls", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_list_by_reference",
        note: "the field is built from a fresh reference; nothing is copied",
        says: &[("train@L19-20:line", Lent("train", Shared)), ("cars@L20:dot", NoUse("cars"))],
        lines: &[Unusable("tail", 18, 24)],
        ..PROGRAM
    },
    Program {
        id: "iter_loop_over_borrow",
        says: &[("playlist@L11:dot", Ends("playlist", Shared))],
        lines: &[Usable("playlist", 3, 13), Notch("playlist", 13)],
        ..PROGRAM
    },
    Program {
        id: "iter_map_filter_held",
        note: "the closure returns the product, not main",
        says: &[
            ("warm@L4:dot", NoUse("warm")),
            ("temps@L5-7:line", NoChange("temps")),
            ("doubled@L7-10:line", NoUse("doubled")),
            ("*>caller@L5:arrow", Anything),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_max_by_key_let_else",
        says: &[("people:name", MoveType("people")), ("people:name", MustBeMut("people", 17)), ("retired:name", CopyType("retired")), ("retired:name", NotMut("retired")), ("oldest.name:name", CantMoveOut("oldest.name")), ("people@L16:dot", Ends("people", Shared)), ("people@L12:dot", Ends("people", Shared))],
        lines: &[Notch("people", 14), Notch("people", 19)],
        ..PROGRAM
    },
    Program {
        id: "iter_max_min_fold",
        note: "the closure returns len's result, not main",
        says: &[
            ("words@L4-5:line", NoChange("words")),
            ("longest@L8-12:line", NoUse("longest")),
            ("words@L10:dot", NoUse("words")),
            ("len>caller@L3:arrow", Anything),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_mut_first_then_rest",
        says: &[("lamps@L4-6:line", Lent("lamps", Mutable))],
        lines: &[Unusable("lamps", 3, 9), Usable("lamps", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_mut_names_in_pattern",
        says: &[("name@L7:dot", Borrows("name", Shared)), ("name@L10:dot", Ends("name", Shared))],
        lines: &[Notch("name", 7), Notch("name", 11)],
        ..PROGRAM
    },
    Program {
        id: "iter_next_if_digits",
        says: &[("letters@L8:dot", Moves("letters", "collect")), ("text@L8:dot", Ends("text", Shared))],
        lines: &[Usable("text", 3, 10), Unusable("text", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "iter_next_then_into_iter",
        says: &[
            ("names@L3-5:line", NoChange("names")),
            ("names@L5-7:line", NoChange("names")),
            ("names@L9:dot", Moves("names", "into_iter")),
            ("first@L9-12:line", NoUse("first")),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_own_next_method",
        says: &[("labels@L18-21:line", Lent("labels", Shared)), ("countdown@L21:dot", NoUse("countdown"))],
        lines: &[Usable("self.left", 9, 12), Unusable("countdown", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "iter_own_pairs",
        says: &[("words@L16-17:line", Lent("words", Shared)), ("pairs@L21-24:line", NoUse("pairs"))],
        lines: &[Unusable("joined", 22, 24), Unusable("pairs", 22, 24)],
        ..PROGRAM
    },
    Program {
        id: "iter_pairs_by_reference",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `name` is still used below",
        says: &[("players:name", MoveType("players")), ("players:name", NotMut("players")), ("best:name", CopyType("best")), ("best:name", MustBeMut("best", 11)), ("high:name", MustBeMut("high", 10)), ("best@L11:dot", Gets("best")), ("players@L13:dot", Ends("players", Shared))],
        denies: &[("name@L9:dot", Ends("*name", Shared))],
        // Right: which pass's `name` is meant.
        lines: &[Usable("players", 3, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_partition_early_return",
        says: &[("people@L3:dot", NoUse("people")), ("adults@L7:dot", Drops("adults"))],
        lines: &[Notch("adults", 7), Notch("adults", 10)],
        ..PROGRAM
    },
    Program {
        id: "iter_paused_then_counted",
        says: &[("reading@L10:dot", Moves("reading", "count")), ("chapters@L10:dot", Ends("chapters", Shared))],
        lines: &[Usable("reading", 7, 10), Usable("chapters", 10, 13)],
        ..PROGRAM
    },
    Program {
        id: "iter_peek_break",
        note: "peek() hands out a reference into `chars`; the borrow ends when `next` was last read",
        says: &[("chars@L4-5:branch_line", NoUse("chars"))],
        lines: &[Usable("chars", 2, 4), Usable("chars", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "iter_peek_for_comma",
        note: "one borrow of `fruits`, so \"The immutable borrow\" is clear. With a second one, the text names the reference (`tooltip_v2/two_borrows.rs`)",
        says: &[("iter@L10-14:line", NoUse("iter")), ("fruits@L10:dot", Ends("fruits", Shared))],
        lines: &[Usable("fruits", 10, 14), Unusable("iter", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "iter_peekable_digits",
        note: "`next` is read again on L12 when the test is false; the text doesn't say which outcome it means",
        says: &[("input@L3-5:line", Lent("input", Shared)), ("chars@L8-9:branch_line", Lent("chars from L8", Mutable)), ("next@L9:dot", Anything)],
        lines: &[Unusable("number", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "iter_peekable_runs",
        says: &[("digits:name", MoveType("digits")), ("digits:name", NotMut("digits")), ("iter:name", MustBeMut("iter", 5)), ("runs:name", MustBeMut("runs", 11)), ("digit:name", CopyType("digit")), ("digits@L5-7:line", NoChange("digits")), ("digits@L14:dot", NoUse("digits")), ("runs@L13-15:line", NoUse("runs"))],
        ..PROGRAM
    },
    Program {
        id: "iter_return_into_iter",
        says: &[("squares@L9:dot", Moves("squares", "into_iter")), ("square@L16:dot", Ends("square", Shared))],
        lines: &[Unusable("squares", 9, 10), Usable("sum", 13, 22)],
        ..PROGRAM
    },
    Program {
        id: "iter_returned_filter",
        note: "`filter` gets the iterator that `iter` returned; there is no result \"for *names\"",
        says: &[("names:name", MoveType("names")), ("names:name", MustBeMut("names", 13)), ("name:name", CopyType("name")), ("name:name", NotMut("name")), ("found:name", MustBeMut("found", 9)), ("names@L12:dot", Ends("names", Shared)), ("first@L11-15:line", NoUse("first"))],
        // Right: "filter takes ownership of the iterator."
        lines: &[Usable("names", 12, 15), Unusable("found", 12, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_rev_take_collect",
        says: &[("log@L3-4:line", NoChange("log")), ("newest@L8:dot", NoUse("newest")), ("recent@L7-11:line", NoUse("recent"))],
        ..PROGRAM
    },
    Program {
        id: "iter_shortest_from_first",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `word` is still used below",
        says: &[("words:name", MoveType("words")), ("words:name", NotMut("words")), ("shortest:name", CopyType("shortest")), ("shortest:name", MustBeMut("shortest", 8)), ("list:name", MustBeMut("list", 10)), ("words@L12:dot", Ends("words", Shared)), ("word@L10:dot", Ends("**word", Shared))],
        // Right: which pass's `word` is meant.
        lines: &[Usable("words", 3, 14)],
        ..PROGRAM
    },
    Program {
        id: "iter_take_while_captures",
        note: "`cost` is the closure's parameter; `main` goes on",
        says: &[("costs:name", CopyType("costs")), ("costs:name", NotMut("costs")), ("budget:name", MustBeMut("budget", 6)), ("bought:name", MoveType("bought")), ("budget@L10:dot", Ends("budget", Mutable))],
        lines: &[Usable("budget", 11, 12), Usable("costs", 2, 16)],
        ..PROGRAM
    },
    Program {
        id: "iter_zip_by_hand",
        note: "`last` keeps a reference into `names`, so a read after the move on L13 is E0505; `count` gets the iterator, not a result \"for names\"",
        says: &[("seats@L4:dot", Moves("seats", "zip")), ("pairs@L12-15:line", NoUse("pairs"))],
        // Right: "You can't use last after the move on L13", and "count takes ownership of the iterator."
        lines: &[Unusable("seats", 4, 15), Unusable("names", 13, 15), Unusable("last", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "iter_zip_mut_with_continue",
        says: &[
            ("totals@L4-5:line", NoUse("totals")),
            ("bonus@L4-5:line", NoChange("bonus")),
            ("totals@L6-7:line", NoUse("totals")),
            ("totals@L9:dot", Ends("totals", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "iter_zip_scores_best",
        says: &[("names@L5-7:line", Lent("names from L5", Shared))],
        lines: &[Usable("scores", 11, 12), Usable("names", 11, 16)],
        ..PROGRAM
    },
    Program {
        id: "jumps_break_block_value",
        says: &[("nick@L6:dot", NoUse("nick")), ("name@L12-14:line", MayBeGone("name")), ("nick@L12-14:line", MayBeGone("nick"))],
        lines: &[NoNotch("name", 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_break_outer",
        note: "grid is an array that is still held after the loop",
        says: &[("grid:name", CopyType("grid")), ("grid:name", NotMut("grid")), ("found:name", MustBeMut("found", 7)), ("grid@L6:dot", Ends("grid", Shared)), ("grid@L12:dot", Ends("grid", Shared))],
        lines: &[NoStop("grid", 8)],
        ..PROGRAM
    },
    Program {
        id: "jumps_break_with_value",
        says: &[("words:name", MoveType("words")), ("words:name", MustBeMut("words", 6)), ("tries:name", CopyType("tries")), ("tries:name", MustBeMut("tries", 5)), ("long:name", NotMut("long")), ("w@L10:dot", NoUse("w")), ("long@L7:dot", Gets("long")), ("long@L10:dot", Gets("long"))],
        lines: &[Usable("words", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_continue_outer",
        says: &[("row@L5-6:line", NoChange("row")), ("row@L9-10:line", NoChange("row")), ("row@L11:dot", NoUse("row"))],
        ..PROGRAM
    },
    Program {
        id: "jumps_drain_with_limit",
        says: &[("mail@L12:dot", Moves("mail", "push")), ("inbox@L14:dot", Ends("inbox", Shared))],
        lines: &[Notch("mail", 6), Notch("mail", 10)],
        ..PROGRAM
    },
    Program {
        id: "jumps_inner_loop_gives_value",
        says: &[("word@L10:dot", Drops("word")), ("word@L8:dot", Moves("word", "grown"))],
        lines: &[Notch("word", 10), NoNotch("word", 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_block_moves",
        says: &[("config:name", MoveType("config")), ("config:name", NotMut("config")), ("value:name", CopyType("value")), ("fallback@L12-14:line", MayBeGone("fallback")), ("config@L8-9:branch_line", Lent("config from L8", Shared))],
        lines: &[Usable("config", 12, 14), Usable("color", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_block_moves_in_loop",
        note: "on the Ok path `input` is held at `break 'check`, and dropped on L14",
        says: &[("inputs:name", MoveType("inputs")), ("inputs:name", NotMut("inputs")), ("total:name", CopyType("total")), ("total:name", MustBeMut("total", 13)), ("bad:name", MustBeMut("bad", 10)), ("input@L10:dot", Moves("input", "push")), ("input@L13-14:line", MayBeGone("input"))],
        lines: &[Leads("input", 7, 14), Unusable("input", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_continue_owned",
        says: &[("mails@L5:dot", NoUse("mails")), ("mail@L12:dot", NoUse("mail"))],
        lines: &[Usable("mail", 5, 6), Unusable("mail", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_find",
        says: &[("shelves@L5-6:line", Lent("shelves", Shared))],
        lines: &[Usable("place", 8, 9), NoStop("place", 9), Usable("shelves", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_leaves_game",
        says: &[("log@L7:dot", Borrows("log", Mutable))],
        lines: &[NoStop("log", 9), NoStop("lives", 9), Notch("rolls", 16)],
        ..PROGRAM
    },
    Program {
        id: "jumps_label_loop_gives_owned",
        note: "L11 is reached only when the test is false; the pass that breaks leaves `tree`'s scope on L9",
        says: &[("rows@L9:dot", Ends("rows", Shared)), ("found@L13:dot", Gets("found"))],
        denies: &[("tree@L11:dot", Sometimes(&Scope("tree")))],
        // Right: that sentence at the `break` on L9.
        lines: &[Usable("rows", 14, 17), Unusable("found", 9, 14)],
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
        says: &[("stock@L5-6:line", Lent("stock", Shared)), ("stock@L8-9:line", Lent("stock from L5", Shared))],
        lines: &[Usable("stock", 5, 6), Usable("count", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_as_argument",
        says: &[("name@L9:dot", Gets("name")), ("winner@L3:dot", Drops("winner"))],
        lines: &[Notch("other", 10), Usable("queue", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_gives_option",
        says: &[("ticket@L8:dot", Moves("ticket", "")), ("vip@L13:dot", NoUse("vip"))],
        lines: &[Notch("ticket", 11), Usable("tickets", 11, 17)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_gives_reference",
        says: &[("names@L13-14:line", NoChange("names")), ("first_long@L15-18:line", NoUse("first_long"))],
        lines: &[Usable("names", 15, 18), Unusable("first_long", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_gives_tuple",
        note: "`text` and `count` are the first variables of these names, so nothing is shadowed",
        says: &[("line@L8:dot", NoUse("line"))],
        denies: &[("text@L8-10:line", NoUse("text")), ("count@L8-10:line", NoUse("count"))],
        // Right: "text has no value yet", as for a plain `let`.
        lines: &[Unusable("line", 10, 12), NoNotch("line", 12)],
        ..PROGRAM
    },
    Program {
        id: "jumps_loop_match_state",
        note: "`mode` is written where the arms join, and the `Done` arm never writes it",
        says: &[("mode@L9:dot", Anything)],
        denies: &[("mode@L9:dot", Gets("mode"))],
        lines: &[Usable("mode", 7, 8), Usable("mode", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_match_guard_break",
        says: &[("bids:name", MoveType("bids")), ("bids:name", NotMut("bids")), ("budget:name", CopyType("budget")), ("chosen:name", MustBeMut("chosen", 9)), ("bids@L6-8:line", NoChange("bids"))],
        lines: &[Usable("chosen", 5, 7), Usable("chosen", 11, 12), NoStop("chosen", 8)],
        ..PROGRAM
    },
    Program {
        id: "jumps_retry_loop",
        says: &[("text@L9:dot", NoUse("text")), ("log@L11:dot", Ends("log", Mutable))],
        lines: &[Usable("log", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_retry_message",
        says: &[("returned@L12:dot", NoUse("returned"))],
        lines: &[Usable("message", 12, 13), Usable("attempt", 15, 17), Unusable("returned", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "jumps_return_from_nested_loops",
        says: &[("group@L3:dot", NoUse("group")), ("word@L5:dot", NoUse("word"))],
        lines: &[Usable("word", 3, 5), Unusable("groups", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "jumps_return_owned_from_nested_loop",
        note: "`enumerate` gets the iterator that `into_iter` returned; there is no result \"for names\"",
        says: &[("name@L9:dot", Moves("name", ""))],
        // Right: "enumerate takes ownership of the iterator."
        lines: &[Notch("name", 5), Unusable("names", 2, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_assign_before_break",
        note: "each `break` takes `verdict` to the end of the loop, but no line leads there",
        says: &[("verdict@L9:dot", Gets("verdict")), ("verdict@L14:dot", Gets("verdict"))],
        lines: &[Unusable("verdict", 7, 9), Usable("verdict", 17, 19)],
        known_wrong_lines: &[Leads("verdict", 9, 17), Leads("verdict", 14, 17)],
        ..PROGRAM
    },
    Program {
        id: "lets_assign_in_every_arm",
        says: &[("grade@L9:dot", Gets("grade")), ("grade@L14:dot", Moves("grade", ""))],
        lines: &[Usable("grade", 12, 14), Unusable("grade", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "lets_assign_or_leave",
        note: "`map_err` gets the Result that `parse` returned; there is no result \"for *digits\"",
        says: &[("number@L5:dot", Gets("number")), ("row@L7:dot", Ends("row", Shared))],
        // Right: "map_err takes ownership of parse's result."
        lines: &[Usable("number", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_block_value_borrow",
        note: "the borrow is from L4, the variable from L2; two \"from\" in a row name neither",
        says: &[("words@L14:dot", NoUse("words")), ("first@L6:dot", Ends("*first", Shared)), ("words@L6-12:line", Lent("words from L2", Shared))],
        lines: &[Unusable("longest", 14, 19)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_borrow_and_copy",
        note: "the payload of form.age is a constant; nothing is copied",
        says: &[("form.name@L10-11:line", NoChange("form.name")), ("form@L15-17:line", NoUse("form")), ("form@L15-17:line", Gone("form.name"))],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_borrow_ends_by_test",
        note: "when the second test fails the borrow ends on L4, not L3: a push between L3 and L4 is E0502",
        says: &[("lines@L3:dot", Ends("lines", Shared))],
        // Right: told on L4, and on L5 for the third test.
        lines: &[Usable("lines", 7, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_borrow_then_push",
        note: "when the second test fails the borrow ends on L4, not L3: a push between L3 and L4 is E0502. No line \
            leaves the chain at L4 or L5",
        says: &[("lines:name", MoveType("lines")), ("lines:name", MustBeMut("lines", 8)), ("line:name", CopyType("line")), ("line:name", NotMut("line")), ("lines@L7:dot", Ends("lines", Shared))],
        // Right: told on L4, and on L5 for the third test.
        lines: &[Forks("lines", 5, 7), Forks("lines", 4, 7), Usable("lines", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_drops_payload",
        note: "after drop(w) nothing is left to drop at the brace, so the notch is not for every arrival",
        says: &[("w@L6:dot", Moves("w", "drop"))],
        owed: &[("w@L7:dot", Drops("w"))],
        lines: &[NoNotch("word", 8)],
        known_wrong_lines: &[NoNotch("w", 7)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_in_else_if",
        note: "on the lane that skips the else-if branch, L6-7 is reached only when `answer` is Ok: nothing was moved; no line leaves the chain where a later test fails",
        says: &[("problem@L9:dot", Moves("problem", "")), ("answer@L12-13:line", MayBeGone("answer"))],
        denies: &[("answer@L6-8:line", MayBeGone("answer"))],
        // Right: "answer owns its Result." until the failed test joins on L7.
        lines: &[Forks("answer", 3, 6), Unusable("answer", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_moves_before_test",
        note: "on the lane that skips the branch, L4-5 is reached only when `coupon` is None: nothing was moved",
        says: &[("coupon@L10-13:line", MayBeGone("coupon")), ("code@L8:dot", Sometimes(&Drops("code")))],
        denies: &[("coupon@L4-5:line", MayBeGone("coupon"))],
        // Right: "coupon owns its Option.", with a solid line, until the failed test joins on L5.
        lines: &[Unusable("coupon", 10, 13), NoNotch("coupon", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_moves_payload",
        note: "after push(task) nothing is left to drop on L13",
        says: &[("task@L12:dot", Moves("task", "push"))],
        known_wrong_lines: &[NoNotch("task", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_none_moves_nothing",
        note: "on the lane that skips the branch, L4-5 is reached only when `coupon` is None: nothing was moved",
        says: &[("coupon@L4:dot", On("Some", &NoUse("coupon")))],
        denies: &[("coupon@L4-5:line", MayBeGone("coupon"))],
        // Right: "coupon owns its Option.", with a solid line, until the failed test joins on L5.
        lines: &[Notch("code", 8), NoNotch("coupon", 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_on_ref_vec",
        says: &[("view@L5:call", Anything)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_payload_dropped_by_test",
        note: "the second sentence belongs to the two failed tests, and doesn't say so",
        says: &[("input@L8-9:line", MayBeGone("input"))],
        // Right: "When a later test fails, text goes out of scope …".
        lines: &[Notch("text", 8), NoNotch("input", 9)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_remove_and_parse",
        note: "three paths end `text`'s scope; the second sentence belongs to the two failed tests, and doesn't say so; no line leaves the chain where a later test fails",
        says: &[("text@L6:dot", Gets("text")), ("size@L11:dot", Gets("size"))],
        // Right: "When a later test fails, text goes out of scope …".
        lines: &[Notch("text", 12), Usable("settings", 6, 14)],
        known_wrong_lines: &[Forks("size", 7, 10), Forks("size", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_take_and_put_back",
        says: &[("mail@L9:dot", Moves("mail", "")), ("mail@L11:dot", MayDrop("mail"))],
        lines: &[Unusable("mail", 10, 11), Usable("pending", 9, 16)],
        ..PROGRAM
    },
    Program {
        id: "lets_chain_two_parameters",
        note: "when the second test fails, `last` is whole and goes on to L7",
        says: &[("name:name", MoveType("name")), ("name:name", NotMut("name")), ("first@L6-8:line", MayBeGone("first"))],
        lines: &[Leads("last", 3, 8), Usable("last", 6, 8), Notch("last₂", 5)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_break_in_loop",
        lines: &[Usable("stack", 6, 7), Notch("top", 8), NoStop("stack", 5)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_break_queue",
        says: &[("queue:name", MoveType("queue")), ("queue:name", MustBeMut("queue", 5)), ("handled:name", MustBeMut("handled", 10)), ("job:name", NotMut("job")), ("job@L10:dot", NoUse("job")), ("job@L10:dot", Moves("job", "push"))],
        lines: &[Unusable("job", 10, 11), Usable("queue", 5, 9)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue",
        note: "names is used after the loop",
        says: &[("lines@L4:dot", NoUse("lines")), ("name@L11:dot", NoUse("name"))],
        lines: &[Notch("names", 17), NoStop("names", 12)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue_get_or_insert",
        note: "`continue` on L6 goes back to the `for`: no line of this pass goes on from there",
        says: &[("lines:name", CopyType("lines")), ("lines:name", NotMut("lines")), ("title:name", MoveType("title")), ("title:name", MustBeMut("title", 8)), ("kept:name", MoveType("kept")), ("kept:name", HoldsMutRef("kept")), ("title@L10:dot", Ends("title", Mutable))],
        // Right: the lane ends at the `continue`; it must not come back at L7.
        lines: &[Unusable("title", 8, 10), Usable("title", 10, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue_owned",
        says: &[("name@L9:dot", Moves("name", "push"))],
        lines: &[Unusable("rows", 4, 5), Unusable("name", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_continue_then_borrow",
        note: "`continue` on L5 goes back to the `for`: no line of this pass goes on from there",
        says: &[("title:name", MoveType("title")), ("title:name", NotMut("title")), ("word:name", CopyType("word")), ("title@L7-8:line", NoChange("title"))],
        // Right: the lane ends at the `continue`; it must not come back at L6.
        lines: &[Usable("title", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_borrows",
        says: &[("short@L11-12:line", Lent("short", Shared)), ("long@L13:dot", NoUse("long"))],
        lines: &[Unusable("long", 13, 15), Unusable("greeting", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_literals",
        note: "every arm gives `chosen` its value, but the lines of the later arms stop short of the join",
        lines: &[Notch("chosen", 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_moves_first",
        note: "every arm gives `chosen` its value, but the lines of the later arms stop short of the join",
        says: &[("name@L5:dot", Moves("name", "chosen"))],
        lines: &[Unusable("name", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_moves_second",
        says: &[("name@L10-12:line", MayBeGone("name")), ("name@L12:dot", MayDrop("name")), ("name@L12:dot", Scope("name"))],
        lines: &[Unusable("name", 10, 12), Usable("label", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_two_moves",
        note: "the last arm gives `chosen` its value too, but its line stops short of the join",
        says: &[("x@L6:dot", Moves("x", "chosen")), ("y@L8:dot", Moves("y", "chosen"))],
        lines: &[Unusable("x", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_if_two_parameters",
        says: &[("first@L9:dot", MayDrop("first")), ("first@L3:dot", NoUse("first"))],
        lines: &[Unusable("first", 3, 4), Unusable("second", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_mut_row",
        note: "true of one outcome of the test only; the text does not say which",
        says: &[("board@L20-22:line", Lent("board", Mutable)), ("board@L24-25:line", Lent("board.cells", Shared)), ("cell@L25:dot", Anything)],
        lines: &[Unusable("board", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_owned_field",
        says: &[("parcel@L8-9:line", Gone("parcel")), ("label@L12:dot", Moves("label", "")), ("p@L16:dot", NoUse("p"))],
        ..PROGRAM
    },
    Program {
        id: "lets_else_parse",
        says: &[("text@L2:dot", Ends("*text", Shared))],
        ..PROGRAM
    },
    Program {
        id: "lets_else_parse_ok",
        says: &[("fields@L4-5:line", Lent("fields", Shared))],
        lines: &[Usable("largest", 7, 8), Usable("value", 7, 10), Notch("fields", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_return_error",
        says: &[("item@L10:dot", Ends("item", Shared))],
        lines: &[Unusable("order", 14, 18), Usable("item", 8, 10), Notch("item", 11)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_take_field_logout",
        says: &[("session.user@L7:dot", Borrows("session.user", Mutable)), ("user@L11:dot", Moves("user", "push"))],
        lines: &[Unusable("user", 7, 10), NoNotch("user", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_tuple_moves_in_loop",
        note: "a pass that matches None leaves on L11; on the other path `pair` is held from L12 to L18",
        says: &[
            ("pair@L12-13:line", NoUse("pair")),
            ("pair@L12-13:line", Gone("pair.0")),
            ("pair@L12-13:line", StillUsable("pair.1")),
            ("word@L17:dot", Moves("word", "push")),
        ],
        // Right: told at the `continue` on L11.
        lines: &[Leads("pair", 12, 18), Notch("word", 15), Usable("kept", 18, 20)],
        ..PROGRAM
    },
    Program {
        id: "lets_else_two_in_loop",
        says: &[("line@L11-12:line", Lent("line", Shared))],
        lines: &[Usable("line", 7, 8), Usable("count", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "lets_if_as_argument",
        says: &[("winner@L11-13:line", MayBeGone("winner")), ("winner@L13:dot", MayDrop("winner")), ("winner@L13:dot", Scope("winner"))],
        lines: &[Unusable("winner", 11, 13), Notch("message", 3)],
        ..PROGRAM
    },
    Program {
        id: "lets_if_value_literals",
        note: "nothing is shadowed, so there is no \"new\" grade",
        says: &[("grade@L6-7:line", NoUse("grade"))],
        ..PROGRAM
    },
    Program {
        id: "lets_late_init_else_returns",
        lines: &[Unusable("engine", 3, 5), Usable("engine", 11, 12), Notch("engine", 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_late_owner_for_format",
        note: "a String has no parts, so \"as a whole\" says nothing",
        says: &[("exact@L15:dot", MayDrop("exact")), ("exact@L9:dot", Borrows("exact", Shared))],
        // Right: "…, so you can't read it."
        lines: &[Unusable("exact", 10, 15)],
        ..PROGRAM
    },
    Program {
        id: "lets_owner_outside_the_if",
        note: "a String has no parts, so \"as a whole\" says nothing; a borrow's end told as the checker's work, not as Rust's rule",
        says: &[("args:name", CopyType("args")), ("args:name", NotMut("args")), ("name:name", MustBeMut("name", 9)), ("typed:name", MoveType("typed")), ("typed@L14:dot", MayDrop("typed")), ("typed@L9-10:line", Lent("typed from L9", Shared))],
        // Right: "…, so you can't read it", and "… the immutable borrow of typed ends when the call in println! returns."
        lines: &[Unusable("typed", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "lets_skip_with_continue",
        note: "`task` has no value in the `else` (E0381)",
        says: &[("task@L15:dot", Moves("task", "")), ("plan@L15:dot", Borrows("plan", Mutable))],
        // Right: no solid line in the lane that ends at the `continue`.
        lines: &[Usable("task", 14, 15), Unusable("task", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "lets_while_let_chain",
        says: &[("top@L7:dot", Ends("top", Shared))],
        lines: &[Notch("stack", 10), Usable("stack", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_caller_owns_buffer",
        says: &[("buffer@L19:dot", Borrows("buffer", Mutable))],
        lines: &[Unusable("buffer", 16, 17), Usable("buffer", 17, 21)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_copy_field_last",
        note: "`editor` holds a `&mut` to `text`; after text.push('.') a read of `editor.edits` is E0499",
        says: &[("text:name", MoveType("text")), ("text:name", MustBeMut("text", 8)), ("count:name", CopyType("count")), ("count:name", NotMut("count")), ("editor.text:name", MoveType("editor.text")), ("editor@L10-13:line", NoUse("editor")), ("text@L8-10:line", NoUse("text"))],
        lines: &[Unusable("text", 8, 10), Unusable("editor.edits", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_editor_holds_mut",
        note: "a read of editor.edits after L19 keeps text mutably borrowed",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.text:name", CantMoveOut("self.text")), ("self.edits:name", CopyType("self.edits")), ("word:name", NotMut("word")), ("text:name", MoveType("text")), ("text:name", MustBeMut("text", 15)), ("editor:name", MustBeMut("editor", 16)), ("text@L15-18:line", NoUse("text")), ("editor@L18-21:line", NoUse("editor")), ("editor.edits@L18-21:line", NoUse("editor.edits"))],
        lines: &[Unusable("editor.edits", 19, 21)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_excerpt",
        says: &[("novel@L19-21:line", NoChange("novel")), ("novel@L21-23:line", NoChange("novel"))],
        lines: &[Notch("novel", 24)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_field_write_after_view",
        note: "after job.left = 5 a read of `view.name` is E0506",
        says: &[("view:name", MoveType("view")), ("view:name", HoldsMutRef("view")), ("view.name:name", CantMoveOut("view.name")), ("job:name", MoveType("job")), ("job:name", MustBeMut("job", 8)), ("job.left:name", CopyType("job.left")), ("job@L8-9:line", NoUse("job")), ("job@L10:dot", Ends("job", Mutable))],
        lines: &[Unusable("job", 8, 10), Unusable("view.name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_find_mut",
        note: "the reference returned on L9 may still borrow *items on L10",
        says: &[
            ("items@L10-11:line", NoUse("items")),
            ("items@L7-8:line", NoUse("*items")),
            ("items@L20-21:line", NoUse("items")),
            ("items@L10-11:line", Lent("items", Mutable)),
        ],
        lines: &[Unusable("items", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_longer_of_two",
        says: &[("first@L14-17:line", Lent("first", Shared)), ("first@L18:dot", NoUse("first"))],
        lines: &[Unusable("first", 18, 19), Unusable("winner", 18, 19)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_longest",
        says: &[("a:name", CopyType("a")), ("a:name", NotMut("a")), ("first:name", MoveType("first")), ("best:name", MustBeMut("best", 14)), ("first@L10-11:line", NoChange("first")), ("second@L10-11:line", NoChange("second")), ("first@L16:dot", NoUse("first"))],
        lines: &[Notch("second", 12)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_nearest_or_error",
        note: "the closure returns the String, not the function",
        says: &[("wanted:name", CopyType("wanted")), ("wanted:name", NotMut("wanted")), ("nearest:name", MustBeMut("nearest", 8)), ("name@L7:dot", Ends("*name", Shared))],
        lines: &[Usable("nearest", 8, 9), Usable("names", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_parser",
        says: &[("line@L15-17:line", NoChange("line")), ("line@L17-18:line", NoChange("line"))],
        lines: &[Notch("line", 21)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_reborrow_two_calls",
        says: &[("numbers@L17-18:line", Lent("numbers", Shared)), ("numbers@L16:dot", Ends("numbers", Mutable))],
        lines: &[Usable("list", 1, 3), Unusable("last", 19, 20)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_ref_moved_in_loop",
        says: &[("words:name", MoveType("words")), ("words:name", NotMut("words")), ("found:name", CopyType("found")), ("found:name", MustBeMut("found", 5)), ("words@L6-7:line", NoChange("words"))],
        lines: &[Unusable("found", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_return_first_mut",
        says: &[("values:name", MoveType("values")), ("values:name", MustBeMut("values", 9)), ("first:name", MoveType("first")), ("first:name", HoldsMutRef("first"))],
        note: "`values` is reborrowed until the return, but its line is missing for one row",
        lines: &[Unusable("values", 2, 4)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_return_item",
        note: "while the loop's borrow lasts, `&items` is E0502; `item.name` can still be changed after the `if`",
        says: &[("items@L9-10:line", NoUse("items")), ("items@L6-7:line", NoUse("*items")), ("items@L9-10:line", Lent("items", Mutable))],
        lines: &[Unusable("items", 6, 10)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_return_reborrow",
        note: "`text` is reborrowed until the return, but its line is missing for one row",
        lines: &[Unusable("text", 2, 4)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_tuple_of_slices",
        says: &[("family@L12:dot", Ends("*family", Shared))],
        lines: &[Usable("full", 10, 19), Unusable("given", 17, 19), Unusable("family", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_two_parameters",
        says: &[("main:name", CopyType("main")), ("main:name", NotMut("main")), ("log:name", MoveType("log")), ("log:name", MustBeMut("log", 16)), ("main_name@L16-18:line", NoChange("main_name")), ("backup@L16:dot", Ends("backup", Shared))],
        lines: &[Notch("backup", 17)],
        ..PROGRAM
    },
    Program {
        id: "lifetimes_value_outlives_key",
        says: &[("key@L20:dot", Ends("key", Shared))],
        lines: &[Notch("key", 21), Usable("host", 21, 23)],
        ..PROGRAM
    },
    Program {
        id: "loops_copy_str_out",
        note: "`name` went out of scope at the end of the loop body",
        lines: &[Usable("chosen", 6, 7), Usable("bids", 6, 8), Notch("bids", 8)],
        absent_marks: &["name@L7:dot"],
        says: &[("bids:name", MoveType("bids")), ("bids:name", NotMut("bids")), ("chosen:name", CopyType("chosen")), ("chosen:name", MustBeMut("chosen", 5)), ("chosen@L5:dot", Gets("chosen"))],
        ..PROGRAM
    },
    Program {
        id: "loops_if_field_of_item",
        note: "true of one outcome of the test only; the text does not say which",
        lines: &[Usable("cells", 11, 12), Usable("cells", 7, 8)],
        says: &[("cells:name", MoveType("cells")), ("cells:name", NotMut("cells")), ("cell:name", CopyType("cell")), ("cell@L8:dot", Anything)],
        ..PROGRAM
    },
    Program {
        id: "maps_and_modify",
        says: &[("item@L7:dot", Moves("item", "entry")), ("stock@L7-9:line", NoUse("stock")), ("left@L10:dot", Gets("left"))],
        ..PROGRAM
    },
    Program {
        id: "maps_borrowed_words_by_letter",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass; `continue` on L8 goes back to the `for`, so no line of this pass goes on from there; `or_default` gets the entry",
        says: &[("words@L11:dot", Ends("words", Shared)), ("groups@L17:dot", Ends("groups", Mutable))],
        // Right: "On each pass, …" and "After the loop, …", "or_default takes ownership of the entry", and the lane ends at the `continue`.
        lines: &[Unusable("words", 15, 20), Unusable("groups", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "maps_cache_early_return",
        says: &[("self.known@L10:dot", Ends("self.known", Shared)), ("self.known@L15:dot", Borrows("self.known", Mutable))],
        lines: &[Usable("self.misses", 9, 17), Usable("squares", 21, 24)],
        ..PROGRAM
    },
    Program {
        id: "maps_contains_key_else_move",
        says: &[("name@L9:dot", Moves("name", "insert")), ("name@L10:dot", NoUse("name"))],
        lines: &[Usable("name", 7, 8), Unusable("name", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "maps_contains_key_skip",
        says: &[("word>insert@L10:arrow", Copies("word", "")), ("lengths@L10:dot", Borrows("lengths", Mutable))],
        lines: &[Usable("lengths", 9, 10), Usable("word", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "maps_contains_then_insert",
        says: &[("page@L6:dot", Moves("page", "insert")), ("cache@L13-14:line", NoUse("cache"))],
        ..PROGRAM
    },
    Program {
        id: "maps_count_then_winner",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass; `or_insert` gets the entry",
        says: &[("votes@L15:dot", Ends("votes", Shared)), ("votes@L18:dot", Borrows("votes", Mutable))],
        // Right: "On each pass, …", and "or_insert takes ownership of the entry."
        lines: &[Usable("votes", 4, 19)],
        ..PROGRAM
    },
    Program {
        id: "maps_entry_counts",
        note: "a variable called `the` is printed with a capital",
        says: &[("counts@L7-8:line", NoUse("counts")), ("counts@L11-12:line", NoChange("counts"))],
        ..PROGRAM
    },
    Program {
        id: "maps_entry_match",
        says: &[
            ("users:name", MoveType("users")),
            ("users:name", MustBeMut("users", 20)),
            ("age:name", CopyType("age")),
            ("age:name", NotMut("age")),
            ("slot:name", MustBeMut("slot", 7)),
            ("name@L5:dot", Moves("name", "entry")),
            ("users@L6-7:line", NoUse("*users")),
            ("slot@L7:dot", Borrows("slot", Mutable)),
            ("slot@L11:dot", Moves("slot", "insert")),
        ],
        ..PROGRAM
    },
    Program {
        id: "maps_entry_with_coach",
        note: "`or_insert_with` gets the entry; there is no result \"for teams\"",
        says: &[("player@L8:dot", Moves("player", "push"))],
        // Right: "or_insert_with takes ownership of the entry."
        lines: &[Unusable("teams", 7, 9), Usable("teams", 9, 17)],
        // The fn mark of a returned value has no data-rv-to.
        ..PROGRAM
    },
    Program {
        id: "maps_get_mut_else_insert",
        note: "the loop holds an iterator over the array; IntoIter is its type, not something it owns",
        says: &[("totals@L7-8:line", Lent("totals from L7", Mutable))],
        // Right: "The loop holds this iterator."
        lines: &[Unusable("totals", 7, 8), Usable("totals", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "maps_get_mut_let_else_withdraw",
        says: &[("accounts@L7-8:line", NoUse("*accounts")), ("accounts@L4:dot", Ends("*accounts", Mutable))],
        lines: &[Unusable("accounts", 10, 12), Notch("accounts", 21)],
        ..PROGRAM
    },
    Program {
        id: "maps_get_mut_question",
        says: &[("bank@L4-5:line", NoUse("*bank"))],
        ..PROGRAM
    },
    Program {
        id: "maps_get_or_default_ref",
        says: &[("scores@L11-12:line", NoChange("scores"))],
        ..PROGRAM
    },
    Program {
        id: "maps_group_by_letter",
        says: &[("names@L6:dot", NoUse("names")), ("groups@L8-9:line", NoUse("groups")), ("groups@L11-13:line", NoChange("groups"))],
        ..PROGRAM
    },
    Program {
        id: "maps_index_of_names",
        says: &[("names@L9:dot", Ends("names", Shared)), ("names@L11:dot", Ends("names", Mutable))],
        lines: &[Usable("names", 4, 16), Usable("found", 9, 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_insert_keeps_order",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass",
        says: &[("key@L11:dot", Moves("key", "insert")), ("key@L9:dot", Ends("key", Shared))],
        // Right: "On each pass, …" and "After the loop, …"
        lines: &[Usable("ages", 4, 16), Notch("ages", 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_insert_previous_in_loop",
        says: &[("guest@L8:dot", Moves("guest", "insert")), ("previous@L10:dot", Moves("previous", "push"))],
        lines: &[Unusable("guest", 8, 12), NoNotch("previous", 11)],
        ..PROGRAM
    },
    Program {
        id: "maps_insert_returns_old",
        says: &[("new@L7:dot", NoUse("new")), ("old@L12-14:line", MayBeGone("old"))],
        lines: &[NoNotch("old", 14)],
        ..PROGRAM
    },
    Program {
        id: "maps_nested_entry",
        note: "both calls get an entry; there is no result \"for house\"",
        says: &[("things@L7-8:line", NoUse("*things")), ("house@L14:dot", Borrows("house", Mutable))],
        // Right: "or_default takes ownership of the entry."
        lines: &[Unusable("house", 6, 8), Usable("house", 8, 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_occupied_entry_removed",
        says: &[("slot@L11:dot", Moves("slot", "remove_entry")), ("title@L7:dot", Moves("title", "entry"))],
        lines: &[Unusable("loans", 7, 11), Notch("book", 13)],
        ..PROGRAM
    },
    Program {
        id: "maps_or_default_held",
        says: &[("hits:name", MoveType("hits")), ("hits:name", MustBeMut("hits", 6)), ("page:name", CopyType("page")), ("page:name", NotMut("page")), ("count:name", MoveType("count")), ("count:name", HoldsMutRef("count")), ("hits@L6-7:line", Lent("hits", Mutable)), ("hits@L10:dot", Ends("hits", Mutable))],
        lines: &[Unusable("hits", 6, 10), Unusable("count", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "maps_or_default_push",
        says: &[("teams:name", MoveType("teams")), ("teams:name", MustBeMut("teams", 9)), ("name:name", CopyType("name")), ("name:name", NotMut("name")), ("letter>entry@L9:arrow", Copies("letter", ""))],
        lines: &[Usable("teams", 9, 11), Usable("letter", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "maps_pop_first_put_back",
        says: &[("task@L11:dot", Moves("task", "insert")), ("task@L14:dot", Moves("task", "push"))],
        lines: &[Usable("tasks", 4, 17), Usable("done", 8, 17)],
        ..PROGRAM
    },
    Program {
        id: "maps_range_mut_split_off",
        says: &[("events@L11:dot", Ends("events", Mutable)), ("events@L14:dot", Ends("events", Shared))],
        lines: &[Unusable("events", 8, 11), Notch("evening", 15)],
        ..PROGRAM
    },
    Program {
        id: "maps_remove_change_reinsert",
        says: &[("note@L8:dot", Gets("note")), ("notes@L14-15:line", Lent("notes from L14", Shared))],
        lines: &[Unusable("note", 12, 14), Usable("notes", 7, 17)],
        ..PROGRAM
    },
    Program {
        id: "maps_restock_low",
        says: &[("stock:name", MoveType("stock")), ("stock:name", MustBeMut("stock", 6)), ("ordered:name", MustBeMut("ordered", 11)), ("name:name", CopyType("name")), ("name:name", NotMut("name")), ("count:name", MoveType("count")), ("count:name", HoldsMutRef("count")), ("stock@L6-7:line", Lent("stock", Mutable))],
        lines: &[Unusable("stock", 6, 12), Usable("stock", 12, 16)],
        ..PROGRAM
    },
    Program {
        id: "maps_take_or_remove",
        says: &[("shelf@L8:dot", Borrows("*shelf", Mutable))],
        lines: &[Unusable("shelf", 4, 6), Notch("shelf", 22)],
        ..PROGRAM
    },
    Program {
        id: "maps_values_mut",
        says: &[("prices@L5-6:line", NoUse("prices")), ("prices@L8-9:line", NoUse("prices")), ("prices@L11:dot", Ends("prices", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "maps_values_mut_in_branch",
        says: &[("stock@L7:dot", Borrows("stock", Mutable)), ("stock@L7-8:branch_line", NoUse("stock"))],
        lines: &[Unusable("stock", 7, 8), Usable("stock", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "maps_values_mut_until_break",
        note: "`debts` is used after the loop, so its line must not end at the `break`",
        says: &[("debts@L6-7:line", NoUse("debts")), ("debts@L7:dot", Sometimes(&Ends("debts", Mutable)))],
        lines: &[Unusable("debts", 6, 7), NoStop("debts", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_assigns_itself_enum",
        note: "a read of `hand` after L9 or L10 is E0382: the new value arrives where the arms join",
        lines: &[Usable("hand", 13, 14), Notch("old", 12)],
        says: &[("hand@L13:dot", Gets("hand"))],
        denies: &[("hand@L7:dot", Gets("hand"))],
        ..PROGRAM
    },
    Program {
        id: "match_assigns_itself_option",
        note: "`slot` is written where the arms join, after L6, not on the row of the `match`",
        says: &[("slot:name", MoveType("slot")), ("slot:name", MustBeMut("slot", 3)), ("text:name", NotMut("text")), ("slot@L6:dot", Gets("slot"))],
        denies: &[("slot@L3:dot", Gets("slot"))],
        lines: &[Usable("slot", 7, 8), Notch("slot", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_assigns_keep_arm",
        note: "`best` is written where the arms join, after L8",
        lines: &[Usable("best", 9, 11), Notch("best", 11)],
        says: &[("best@L8:dot", Gets("best"))],
        denies: &[("best@L5:dot", Moves("name", "best")), ("best@L5:dot", Gets("best"))],
        ..PROGRAM
    },
    Program {
        id: "match_at_ranges",
        note: "nothing is shadowed",
        lines: &[Notch("label", 14)],
        ..PROGRAM
    },
    Program {
        id: "match_at_struct_variant",
        says: &[("job@L8:dot", Moves("job", "slow")), ("job@L12:dot", NoUse("job"))],
        lines: &[Notch("slow", 11)],
        ..PROGRAM
    },
    Program {
        id: "match_best_so_far",
        note: "`best` is written where the arms join, not on the row of the `match`",
        says: &[("players:name", MoveType("players")), ("players:name", NotMut("players")), ("best:name", MustBeMut("best", 5)), ("points:name", CopyType("points")), ("best@L13-14:line", NoUse("best")), ("name@L10:dot", MayDrop("name")), ("best@L9:dot", Gets("best"))],
        denies: &[("best@L5:dot", Moves("name", "best")), ("best@L5:dot", Gets("best"))],
        lines: &[Unusable("players", 4, 14)],
        ..PROGRAM
    },
    Program {
        id: "match_block_arms_give_values",
        says: &[("order@L14-16:line", MayBeGone("order")), ("note@L12:dot", Moves("note", "served"))],
        lines: &[NoNotch("order", 16), Notch("served", 16)],
        ..PROGRAM
    },
    Program {
        id: "match_boxed_expression",
        says: &[("e:name", CopyType("e")), ("e:name", NotMut("e")), ("two:name", MoveType("two")), ("two@L18:dot", NoUse("two"))],
        ..PROGRAM
    },
    Program {
        id: "match_chars_break_at_comma",
        note: "a borrow's end told as the checker's work, not as Rust's rule; a dot of `c` stands between the lanes on L8",
        // Right: "… the immutable borrow of digits ends when the call in println! returns."
        lines: &[Usable("digits", 4, 16), NoLooseDot("c", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_continue_value",
        lines: &[Unusable("input", 8, 12), Usable("text", 8, 11)],
        ..PROGRAM
    },
    Program {
        id: "match_err_catch_all",
        note: "only `Missing` reaches L15, and it owns nothing",
        says: &[("text@L14:dot", Gets("text"))],
        // Right: "error goes out of scope."
        lines: &[Notch("text", 14)],
        known_wrong_lines: &[NoNotch("error", 15)],
        ..PROGRAM
    },
    Program {
        id: "match_error_variants",
        says: &[("result@L24-27:line", MayBeGone("result")), ("result@L23:dot", NoUse("result"))],
        lines: &[Usable("balance", 19, 27)],
        ..PROGRAM
    },
    Program {
        id: "match_field_ref_returns_early",
        note: "on L7-8 `card` borrows wallet.card, so a mutable borrow of `wallet` is E0502 there",
        says: &[("wallet.card@L8:dot", Ends("wallet.card", Shared))],
        // Right: the restriction stands on every piece of the line, as on L7.
        lines: &[Notch("wallet.card", 21), Usable("wallet", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_fails_next_arm_moves",
        says: &[("parcel@L9-11:line", MayBeGone("parcel"))],
        lines: &[Unusable("parcel", 9, 11), NoNotch("parcel", 11)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_moves_string",
        note: "not checked: when the guard fails, only a grey line leads from L5 to L6; no line for the failed guard; nothing is shadowed",
        says: &[("input@L11-13:line", MayBeGone("input"))],
        lines: &[NoNotch("input", 13)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_on_number",
        note: "no line for the failed guard",
        says: &[("scores@L15:dot", NoUse("scores")), ("score@L3:dot", Anything)],
        ..PROGRAM
    },
    Program {
        id: "match_guard_on_ref_vec",
        says: &[("words@L6:dot", Ends("words", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_struct_partly_moved",
        note: "a failed guard goes on to the third arm, which moves `note` and leaves `item`",
        says: &[("order@L15-17:line", MayBeGone("order")), ("order.item@L17:dot", MayDrop("order.item"))],
        lines: &[Leads("order", 9, 11), Unusable("order.item", 15, 17), Unusable("order.note", 15, 17)],
        // The line is there, with a small arc over the second arm. But those
        // strokes have no id, so this check can't follow them.
        ..PROGRAM
    },
    Program {
        id: "match_guard_then_break_moves",
        note: "a failed guard goes on to the second arm with `password` held; after the loop (L15-16) it may be moved",
        says: &[("password@L7:dot", Moves("password", "opened")), ("password@L17:dot", MayDrop("password"))],
        lines: &[Usable("password", 10, 13), Unusable("password", 16, 17), Unusable("password", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "match_guards_then_move",
        says: &[("password@L12-14:line", MayBeGone("password"))],
        lines: &[Unusable("word", 8, 9), Unusable("password", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_if_let_guard_fails",
        note: "a failed `if let` guard goes on to L8, but no line leads there",
        says: &[("name@L7:dot", NoUse("name"))],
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
        says: &[("command@L9:dot", Ends("command", Shared))],
        lines: &[Usable("command", 10, 12), Usable("volume", 10, 11), Notch("command", 12)],
        ..PROGRAM
    },
    Program {
        id: "match_loop_last_arm_moves",
        note: "after `s` took the String, `&text` is E0382 at the end of that arm",
        says: &[("text@L6:dot", NoUse("text")), ("text@L5-6:line", Anything), ("text@L6-7:line", NoUse("text")), ("text@L6-7:line", Gone("text"))],
        lines: &[Notch("s", 6)],
        ..PROGRAM
    },
    Program {
        id: "match_loop_message_moves",
        says: &[("message@L10:dot", NoUse("message")), ("text@L11:dot", NoUse("text"))],
        lines: &[Unusable("message", 10, 13), Unusable("text", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "match_loop_result_moves",
        says: &[("parsed>message@L8:arrow", Moves("parsed", "")), ("message@L8:dot", Moves("message", "push"))],
        lines: &[Usable("parsed", 4, 5), Unusable("parsed", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_field_refill",
        note: "the `None` arm runs only when the field holds None: there is no old String to drop",
        lines: &[Unusable("self.weapon", 7, 8)],
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.weapon:name", CantMoveOut("self.weapon")), ("hero:name", MoveType("hero")), ("hero:name", MustBeMut("hero", 16)), ("self.weapon@L10:dot", Gets("self.weapon"))],
        owed: &[("self.weapon@L10:dot", NoDrop("self.weapon"))], // (In the None arm: nothing is there to drop.)
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_enum",
        says: &[("self.light@L14-16:branch_line", Lent("self.light", Mutable)), ("level>self.light@L16:arrow", Ends("self.light", Mutable))],
        lines: &[Unusable("self.light", 14, 16), Usable("lamp", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_guard_refill",
        note: "the borrow is over in the None arm: rustc accepts `self.water = Some(9)` there. On L8-9 it lives in \
            `level`, so a read of `self` is E0502. A failed guard goes on to the Some(_) arm",
        says: &[("self.water@L8-9:line", Lent("self.water", Mutable)), ("self.water@L13:dot", Gets("self.water"))],
        denies: &[("self@L15-16:line", NoUse("self.water"))],
        // Right: "self holds a mutable reference here.", and a solid line.
        lines: &[Unusable("self.water", 8, 9), Usable("self.water", 17, 18), Unusable("self", 8, 9)],
        known_wrong_lines: &[Solid("self", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_none_arm",
        note: "rustc accepts `self.water = Some(9)` and `&mut *self` in the None arm: the borrow is over there",
        says: &[("self@L8-9:line", Lent("self.water", Mutable))],
        denies: &[("self@L11-12:line", NoUse("self.water"))],
        // Right: "self holds a mutable reference here.", and a solid line.
        lines: &[Unusable("self", 8, 9)],
        known_wrong_lines: &[Solid("self", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_option",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.coupon:name", CantMoveOut("self.coupon")), ("cart:name", MoveType("cart")), ("cart:name", MustBeMut("cart", 21)), ("self.coupon@L7-8:branch_line", Lent("self.coupon", Mutable)), ("code@L9:dot", Borrows("*code", Mutable))],
        lines: &[Unusable("self.coupon", 8, 10), Usable("self.coupon", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "match_mut_self_field_push_or_fill",
        note: "once the borrow in `list` is over the field can be changed (L15-16); in the None arm the match has \
            shown that the old value holds nothing to drop",
        says: &[("item@L9:dot", Moves("item", "push")), ("item@L13:dot", Moves("item", ""))],
        lines: &[Unusable("self.items", 8, 10), NoNotch("item", 17)],
        known_wrong_lines: &[Solid("self.items", 15, 16), NoNotch("self.items", 13)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_option",
        says: &[("lines:name", MoveType("lines")), ("lines:name", MustBeMut("lines", 10)), ("text:name", NotMut("text")), ("text@L12:dot", Gets("text"))],
        lines: &[Usable("lines", 9, 10), Usable("lines", 16, 18), Notch("lines", 18)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_owner_choice",
        says: &[("nickname@L11-13:line", MayBeGone("nickname")), ("name@L11-13:line", MayBeGone("name"))],
        lines: &[Unusable("nickname", 11, 13), Usable("shown", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_tuple_parameter",
        note: "the value is built from constants; nothing is copied",
        says: &[("window@L11:dot", NoUse("window"))],
        lines: &[Unusable("window", 11, 15), Notch("title", 15)],
        ..PROGRAM
    },
    Program {
        id: "match_nested_value",
        says: &[("nick@L5:dot", Anything), ("name@L10-12:line", MayBeGone("name"))],
        lines: &[Notch("shown", 12), Usable("shown", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "match_none_arm_fills_in_loop",
        says: &[("old@L6:dot", Gets("old"))],
        lines: &[Usable("best", 3, 4), Usable("best", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_none_arm_fills_then_returns",
        says: &[("title>text@L4:arrow", Gets("text")), ("title@L5:dot", Gets("title")), ("title@L5:dot", NoDrop("title"))],
        denies: &[("title@L5:dot", Drops("title"))],
        lines: &[Usable("title", 6, 7), Usable("title", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_none_assigns_shortest",
        note: "the `None` arm runs only when `shortest` holds None: there is no old value to drop",
        says: &[("shortest@L8:dot", NoDrop("shortest")), ("words:name", CopyType("words")), ("words:name", NotMut("words")), ("shortest:name", MoveType("shortest")), ("shortest:name", MustBeMut("shortest", 7)), ("shortest@L7:dot", Drops("shortest")), ("shortest@L8:dot", Gets("shortest"))],
        lines: &[Usable("shortest", 4, 5), Usable("shortest", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "match_none_with_two_guards",
        note: "no line for the failed guard on L10; a dot of the second guard stands in the lane of the first arm, where no line is",
        says: &[("command@L24:dot", NoUse("command"))],
        lines: &[Usable("notes", 22, 30), Notch("notes", 30), NoLooseDot("line", 11)],
        ..PROGRAM
    },
    Program {
        id: "match_on_field_reference",
        note: "a capital letter in the middle of a sentence",
        says: &[("pet@L14:dot", Ends("pet.nickname", Shared)), ("pets@L12:dot", Moves("pets", ""))],
        // Right: "…, both borrows end when println! returns."
        lines: &[Usable("pet", 12, 19), Notch("pet", 19)],
        ..PROGRAM
    },
    Program {
        id: "match_pair_after_loop",
        note: "the match tests two values, `left` for None and `right` for Some; no value matches both",
        says: &[("left:name", MoveType("left")), ("left:name", NotMut("left")), ("round:name", CopyType("round")), ("right@L7:dot", Moves("right", ""))],
        // Right: "When left is None and right matches Some, …", or both patterns with their places.
        lines: &[Notch("item", 8), Unusable("left", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_pair_of_options",
        says: &[("left@L4:dot", NoUse("left")), ("right@L4:dot", NoUse("right"))],
        lines: &[Unusable("left", 8, 10), Unusable("right", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "match_payload_then_break",
        says: &[("prize@L7:dot", NoUse("prize"))],
        lines: &[Unusable("prize", 7, 8), NoStop("found", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_ref_binding",
        note: "no line for the failed guard",
        says: &[
            ("user@L10-11:line", NoChange("user")),
            ("user@L12-13:line", NoChange("user")),
            ("user@L14-16:line", NoUse("user")),
            ("user@L14-16:line", Gone("user.nick")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_ref_field_binding",
        note: "`item` is bound by the `Some` arm: naming it on L5 is E0425",
        lines: &[Usable("slot", 4, 5)],
        ..PROGRAM
    },
    Program {
        id: "match_ref_in_pattern",
        note: "no line for the failed guard",
        says: &[("shapes@L22:dot", Ends("shapes", Shared))],
        lines: &[Usable("shapes", 18, 24)],
        known_wrong_lines: &[Forks("shape", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "match_ref_mut_guard",
        note: "slot is None in this arm, so nothing is dropped; no line for the failed guard",
        says: &[("slot@L10:dot", NoDrop("slot")), ("slot@L10:dot", Gets("slot"))],
        known_wrong_lines: &[NoNotch("slot", 10)],
        ..PROGRAM
    },
    Program {
        id: "match_refill_cup",
        says: &[("cup:name", MoveType("cup")), ("cup:name", MustBeMut("cup", 7)), ("hour:name", CopyType("hour")), ("hour:name", NotMut("hour")), ("cup@L5:dot", NoUse("cup"))],
        lines: &[Unusable("cup", 6, 7), Usable("cup", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "match_refill_when_none",
        note: "in the None arm there is no old String to drop",
        says: &[("slot@L8:dot", Drops("slot")), ("slot@L5:dot", Gets("slot")), ("slot@L5:dot", NoDrop("slot"))],
        denies: &[("slot@L5:dot", Drops("slot"))],
        lines: &[NoNotch("slot", 5), Notch("slot", 8)],
        ..PROGRAM
    },
    Program {
        id: "match_result_replaces_parameter",
        note: "`text` is written after both arms, on L10; \"On this path\" stands for two opposite arms",
        says: &[("text@L8:dot", Ends("text", Shared)), ("text@L10:dot", Drops("text"))],
        // Right: "In the Some((start, _)) arm, …" and "In the None arm, …", on L10.
        lines: &[Notch("text", 10), Unusable("title", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "match_return_in_loop",
        note: "the loop ends on L14 when the list runs out; `distance` can be read there, but its line starts a row later",
        says: &[("step@L11:dot", NoUse("step"))],
        lines: &[Unusable("steps", 8, 17), Unusable("steps", 20, 21), Usable("distance", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "match_same_name_on_field",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("desk", 11, 16), Told("desk", 11), Told("n", 13)],
        ..PROGRAM
    },
    Program {
        id: "match_same_name_one_prints",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("size", 7, 12), Told("size", 7), Told("n", 9)],
        ..PROGRAM
    },
    Program {
        id: "match_same_name_two_arms",
        note: "`match &…` with one name in two arms and a bare `println!` in one of them: the page loses every explanation",
        // Right: texts as in a page with two different names.
        lines: &[Usable("size", 7, 12), Told("size", 7), Told("n", 9)],
        ..PROGRAM
    },
    Program {
        id: "match_state_in_variable",
        note: "`hand` is written where the arms join: a read after L10 is E0382",
        says: &[("hand:name", MoveType("hand")), ("hand:name", MustBeMut("hand", 8)), ("old:name", NotMut("old")), ("hand@L18-19:line", MayBeGone("hand")), ("hand@L14:dot", Gets("hand"))],
        denies: &[("hand@L8:dot", Gets("hand"))],
        lines: &[Usable("hand", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "match_step_writes_one_field",
        says: &[
            ("self.health@L9:dot", Gets("self.health")),
            ("game@L26-28:line", NoUse("game")),
            ("game@L26-28:line", Gone("game.log")),
            ("game@L26-28:line", StillUsable("game.health")),
        ],
        lines: &[Notch("log", 28), NoNotch("game", 28)],
        ..PROGRAM
    },
    Program {
        id: "match_tuple_field_partly_moved",
        note: "the caption's second sentence starts in lowercase; no line for the failed guard",
        says: &[("name@L8:dot", Gets("name"))],
        // Right: "entry.0 was moved out, and the String in entry.1 may have been."
        lines: &[Forks("entry.1", 4, 5), Unusable("entry.1", 7, 10), Usable("entry.2", 7, 10)],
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
        lines: &[Leads("command", 5, 9), Usable("command", 3, 5), Usable("commands", 2, 14)],
        ..PROGRAM
    },
    Program {
        id: "match_words_middle_arm_moves",
        note: "the \"rain\" test on L6 reads `weather` again",
        says: &[("note@L6:dot", Moves("note", "drop")), ("note@L8-9:line", MayBeGone("note"))],
        // Right: the line runs on from the first test to the second.
        lines: &[Leads("weather", 5, 6), Unusable("note", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "match_words_move_then_reset",
        note: "`command` is read again by the \"send\" test on L11. On L15 the second sentence belongs to the passes \
            that don't `continue`, and doesn't say so",
        says: &[("draft@L11:dot", Moves("draft", "push"))],
        denies: &[("command@L15:dot", Scope("command"))],
        // Right: the first sentence on L9, at the `continue`.
        lines: &[Leads("command", 7, 11), Usable("draft", 14, 17)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_champion",
        says: &[("champion:name", MoveType("champion")), ("champion:name", MustBeMut("champion", 14)), ("record:name", CopyType("record")), ("record:name", MustBeMut("record", 13)), ("name:name", NotMut("name")), ("champion@L14:dot", Ends("champion", Mutable)), ("former@L14:dot", Borrows("former", Mutable))],
        lines: &[Usable("champion", 5, 11), Usable("champion", 12, 17)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_enum_in_loop",
        says: &[("file@L12:dot", NoUse("file")), ("phase@L10:dot", Ends("phase", Mutable))],
        lines: &[Usable("phase", 8, 10), Usable("phase", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_field",
        says: &[("player:name", MoveType("player")), ("player:name", HoldsMutRef("player")), ("player.name:name", CantMoveOut("player.name")), ("new_weapon:name", MoveType("new_weapon")), ("new_weapon:name", NotMut("new_weapon")), ("hero:name", MustBeMut("hero", 14)), ("new_weapon@L7:dot", NoUse("new_weapon")), ("old@L9:dot", NoUse("old"))],
        lines: &[Notch("hero", 16), Notch("stick", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_keeps_old_name",
        says: &[("old@L16:dot", Drops("old")), ("self.name@L12:dot", Ends("self.name", Mutable))],
        lines: &[Usable("self.name", 8, 16), Notch("old", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_self_field",
        says: &[("color@L11:dot", NoUse("color")), ("self.light@L10:dot", Ends("self.light", Mutable))],
        lines: &[Usable("self.light", 13, 14), Usable("lamp", 20, 22)],
        ..PROGRAM
    },
    Program {
        id: "mem_replace_state",
        note: "read after the Draft sentence, but the move runs in the other arm",
        says: &[("state:name", MoveType("state")), ("state:name", HoldsMutRef("state")), ("old:name", MoveType("old")), ("old:name", NotMut("old")), ("post:name", MustBeMut("post", 19)), ("post@L20-21:line", NoChange("post")), ("state@L14:dot", Gets("state"))],
        denies: &[("state@L11:dot", Moves("state", "state")), ("state@L11:dot", Gets("state"))],
        lines: &[NoNotch("old", 15)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_buffers",
        says: &[("current@L9:dot", Ends("current", Mutable))],
        lines: &[Notch("current", 16), Notch("next", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_in_branch",
        says: &[("a@L9-10:line", NoChange("a")), ("b@L7:dot", Ends("b", Mutable))],
        lines: &[Notch("a", 13), Notch("b", 13)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_rows_each_pass",
        says: &[("current@L10:dot", Ends("current", Mutable)), ("current@L8:dot", Ends("current", Shared))],
        lines: &[Usable("current", 8, 15), Usable("next", 8, 15)],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_then_move_and_refill",
        says: &[("long@L8:dot", NoUse("long"))],
        lines: &[Unusable("long", 8, 10), Unusable("short", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_batch",
        says: &[("full@L10:dot", Ends("full", Shared))],
        lines: &[Usable("batch", 9, 12), Notch("full", 12)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_batches",
        says: &[("full@L10:dot", NoUse("full")), ("batch@L15-17:line", MayBeGone("batch"))],
        lines: &[NoNotch("batch", 17)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_items_put_back",
        says: &[("self.items@L16:dot", Ends("*self", Mutable))],
        lines: &[Usable("items", 14, 18), Notch("self.items", 18)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_paragraphs",
        says: &[("text:name", CopyType("text")), ("text:name", NotMut("text")), ("group:name", MoveType("group")), ("group:name", MustBeMut("group", 7)), ("groups:name", MustBeMut("groups", 7)), ("group@L13:dot", Moves("group", "push")), ("group@L16:dot", MayDrop("group"))],
        lines: &[Usable("group", 7, 12), Unusable("group", 14, 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_queue_and_print",
        says: &[("self.queue@L10:dot", Ends("self.queue", Mutable)), ("page@L12:dot", Drops("page"))],
        lines: &[Usable("self.queue", 9, 18), Notch("page", 16)],
        ..PROGRAM
    },
    Program {
        id: "mem_take_through_parameter",
        says: &[("done@L6:dot", Moves("done", "push")), ("word@L15:dot", Ends("word", Mutable))],
        lines: &[Usable("word", 15, 22), NoNotch("done", 8)],
        ..PROGRAM
    },
    Program {
        id: "methods_account",
        says: &[("amount:name", CopyType("amount")), ("amount:name", NotMut("amount")), ("self.owner:name", CantMoveOut("self.owner")), ("line:name", MoveType("line")), ("acct:name", MustBeMut("acct", 15)), ("acct@L16:dot", Ends("acct", Shared))],
        lines: &[Usable("acct", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "methods_borrow_through_self_held",
        note: "while `cell` is used, a read of `self` is E0502",
        says: &[
            ("self:name", MoveType("self")),
            ("self:name", HoldsMutRef("self")),
            ("self.cells:name", CantMoveOut("self.cells")),
            ("self.moves:name", CopyType("self.moves")),
            ("at:name", NotMut("at")),
            ("board:name", MoveType("board")),
            ("board:name", MustBeMut("board", 19)),
            ("self@L11-12:line", NoUse("self")),
            ("self.cells@L8-9:line", Lent("self.cells", Mutable)),
            ("self@L11-12:line", Lent("self.cells", Mutable)),
        ],
        lines: &[Unusable("self.cells", 8, 9), Unusable("self", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "methods_borrow_through_self_loop",
        says: &[("self.beds@L8-9:line", Lent("self.beds", Shared)), ("self.beds>beds@L8:arrow", Gets("beds"))],
        lines: &[Usable("self.beds", 8, 9), Usable("self.watered", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_by_mut",
        says: &[("page.lines@L14:dot", Ends("page", Mutable))],
        lines: &[Usable("page", 14, 16), Usable("text", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_by_value",
        says: &[("table:name", CopyType("table")), ("table:name", NotMut("table")), ("self:name", MoveType("self")), ("self:name", MustBeMut("self", 11)), ("query@L19:dot", Moves("query", "limit")), ("self>caller@L12:arrow", Moves("self", "caller"))],
        lines: &[NoNotch("self", 13), Notch("query₂", 21)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_in_branch",
        says: &[("text@L20-22:line", MayBeGone("text")), ("req@L19:dot", NoUse("req"))],
        lines: &[Usable("req", 20, 21)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_kept_step",
        says: &[("builder@L24-25:line", NoUse("builder"))],
        lines: &[Unusable("builder", 24, 25), Unusable("step", 26, 28), Unusable("builder", 26, 28)],
        ..PROGRAM
    },
    Program {
        id: "methods_builder_moved_in_branch",
        says: &[("base@L23:dot", NoUse("base")), ("url@L9:dot", Ends("*url", Shared))],
        lines: &[Unusable("base", 26, 28), Notch("req", 28)],
        ..PROGRAM
    },
    Program {
        id: "methods_child_or_insert",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.folders:name", CantMoveOut("self.folders")), ("i:name", CopyType("i")), ("i:name", NotMut("i")), ("here:name", MustBeMut("here", 21)), ("root:name", MoveType("root")), ("root:name", MustBeMut("root", 19)), ("root@L19-20:line", Lent("root", Mutable))],
        lines: &[Unusable("root", 19, 23), Usable("root", 23, 25), Notch("root", 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_consume_ticket",
        says: &[("ticket@L17:dot", NoUse("ticket")), ("self@L11:dot", NoUse("self")), ("ticket@L21-22:line", MayBeGone("ticket"))],
        lines: &[NoNotch("ticket", 22)],
        ..PROGRAM
    },
    Program {
        id: "methods_deref_to_vec",
        says: &[("names@L22-23:branch_line", Lent("names from L22", Mutable))],
        lines: &[Usable("names", 20, 22), Usable("count", 21, 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_editor_undo",
        says: &[("more:name", CopyType("more")), ("more:name", NotMut("more")), ("old:name", MoveType("old")), ("editor:name", MustBeMut("editor", 22)), ("old@L13:dot", NoUse("old"))],
        lines: &[Unusable("old", 13, 14), Usable("editor", 22, 23), NoStop("editor", 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_find_slot_then_log",
        says: &[("items@L11-13:line", NoUse("*items")), ("self.log@L13:dot", Ends("self.log", Mutable))],
        lines: &[Unusable("self.items", 11, 12), Usable("slot", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "methods_finish_takes_self",
        note: "one scope end, told twice",
        says: &[("title:name", CopyType("title")), ("title:name", NotMut("title")), ("line:name", MoveType("line")), ("report:name", MustBeMut("report", 23)), ("self.title@L12:dot", Moves("self.title", "text"))],
        denies: &[("self@L18:dot", Scope("self"))],
        // Right: told once.
        lines: &[Usable("text", 12, 17), NoNotch("self", 18)],
        ..PROGRAM
    },
    Program {
        id: "methods_get_mut_or_add",
        says: &[("counter@L24-25:line", NoUse("counter"))],
        lines: &[Usable("self.words", 6, 8), Unusable("counter", 24, 25), Usable("counter", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "methods_get_mut_question",
        says: &[("ana@L22:dot", NoUse("ana")), ("self.accounts@L11:dot", Ends("self.accounts", Mutable))],
        lines: &[Unusable("self.accounts", 11, 12), Unusable("ana", 22, 28)],
        ..PROGRAM
    },
    Program {
        id: "methods_heading_or_title",
        note: "true of one outcome of the test only; the text does not say which",
        says: &[("doc@L20-21:line", NoUse("doc")), ("doc@L22-23:line", Lent("doc", Shared)), ("line@L8:dot", Anything)],
        lines: &[Unusable("title", 22, 24)],
        ..PROGRAM
    },
    Program {
        id: "methods_hit_current_player",
        note: "the field is built there from a constant; nothing is copied",
        says: &[("game@L25-26:branch_line", Lent("game from L25", Mutable)), ("ana@L24:dot", NoUse("ana"))],
        lines: &[Unusable("ana", 24, 29)],
        ..PROGRAM
    },
    Program {
        id: "methods_if_let_field_copy",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.limit:name", CopyType("self.limit")), ("limit:name", NotMut("limit")), ("timer:name", MoveType("timer")), ("timer:name", MustBeMut("timer", 18))],
        lines: &[Usable("self.ticks", 8, 9), Usable("timer", 17, 18), NoNotch("timer", 20)],
        ..PROGRAM
    },
    Program {
        id: "methods_if_let_field_ref",
        says: &[("self:name", CopyType("self")), ("self:name", NotMut("self")), ("self.title:name", CantMoveOut("self.title")), ("song:name", MoveType("song"))],
        lines: &[Usable("self", 8, 9), Unusable("album", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "methods_index_by_name",
        note: "the array is built there from constants; nothing is copied",
        says: &[("board@L20-21:line", Lent("board", Shared)), ("names@L19:dot", NoUse("names"))],
        lines: &[Unusable("names", 19, 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_index_grid",
        says: &[("row:name", CopyType("row")), ("row:name", NotMut("row")), ("corner:name", MoveType("corner")), ("corner:name", HoldsMutRef("corner")), ("grid:name", MoveType("grid")), ("grid:name", MustBeMut("grid", 20)), ("grid@L21-22:line", Lent("grid", Mutable))],
        lines: &[Unusable("corner", 23, 25), Usable("grid", 22, 25), Notch("grid", 25)],
        ..PROGRAM
    },
    Program {
        id: "methods_linked_stack",
        says: &[("old@L11:dot", NoUse("old")), ("node@L15-17:line", NoUse("node")), ("node@L15-17:line", Gone("node.next"))],
        ..PROGRAM
    },
    Program {
        id: "methods_match_mut_option_field",
        note: "the `None` arm runs only when the field holds None: there is no old String to drop",
        says: &[("self.weapon@L9:dot", Gets("self.weapon"))],
        lines: &[Usable("self.weapon", 10, 12), Usable("self.name", 10, 12)],
        owed: &[("self.weapon@L9:dot", NoDrop("self.weapon"))], // (In the None arm: nothing is there to drop.)
        ..PROGRAM
    },
    Program {
        id: "methods_move_task_to_done",
        says: &[("task@L11:dot", Moves("task", "push")), ("self.open@L8:dot", Ends("self.open", Shared))],
        lines: &[Usable("self.done", 7, 15), Usable("index", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "methods_mut_call_before_condition",
        note: "no path does both, and the text does not say which path is meant",
        lines: &[Usable("cat", 11, 12), Notch("cat", 13), Usable("cage", 10, 11)],
        says: &[("cat@L11:dot", Sometimes(&Gets("cat")))],
        ..PROGRAM
    },
    Program {
        id: "methods_replace_field",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.title:name", CantMoveOut("self.title")), ("ok:name", CopyType("ok")), ("ok:name", NotMut("ok")), ("artist:name", MoveType("artist")), ("song:name", MustBeMut("song", 16)), ("title@L10:dot", NoUse("title")), ("song@L20:dot", NoUse("song"))],
        ..PROGRAM
    },
    Program {
        id: "methods_sell_from_shop",
        note: "the closure returns the comparison, not sell",
        says: &[
            ("self.items@L9:dot", Borrows("self.items", Mutable)),
            ("shop@L18-19:line", NoChange("shop")),
            ("shop.items@L18-19:line", NoChange("shop.items")),
        ],
        ..PROGRAM
    },
    Program {
        id: "methods_sell_one_item",
        note: "the next pass still holds `self.items`: rustc rejects a read of `self` on L16 (E0502)",
        says: &[("shop@L25:dot", Borrows("shop", Mutable)), ("self.items@L14:dot", Ends("self.items", Mutable))],
        // Right: drawn and told as on L12.
        lines: &[Unusable("self.items", 12, 14), Unusable("self", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "methods_skip_returns_reference",
        says: &[("player@L20-21:line", Lent("player from L20", Mutable))],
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
        says: &[("self.words@L8:dot", Ends("self.words", Shared))],
        // Right: a filled line.
        lines: &[Unusable("self.words", 13, 14), Usable("counter", 18, 23), Solid("self.words", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "methods_take_field_in_loop",
        says: &[("self.page@L8:dot", Borrows("self.page", Mutable))],
        lines: &[Usable("self.page", 8, 9), Usable("printer", 17, 18)],
        ..PROGRAM
    },
    Program {
        id: "methods_take_field_or_return",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.guest:name", CantMoveOut("self.guest")), ("guest:name", MoveType("guest")), ("guest:name", NotMut("guest")), ("seat:name", MustBeMut("seat", 18)), ("self.guest@L10:dot", Borrows("self.guest", Mutable)), ("guest@L12:dot", Moves("guest", "unwrap"))],
        lines: &[Usable("guest", 10, 11), Unusable("guest", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "methods_transfer_two_accounts",
        says: &[("ann@L27:dot", Moves("ann", "")), ("self.accounts@L17:dot", Ends("self.accounts", Mutable))],
        lines: &[Unusable("self.accounts", 12, 14), Unusable("ann", 27, 30)],
        ..PROGRAM
    },
    Program {
        id: "moves_add_owned_text",
        says: &[("hello@L19:dot", NoUse("hello")), ("greeting@L20:dot", NoUse("greeting"))],
        lines: &[Unusable("hello", 19, 22), Unusable("world", 19, 22)],
        ..PROGRAM
    },
    Program {
        id: "moves_add_with_reference",
        says: &[("other:name", CopyType("other")), ("other:name", NotMut("other")), ("other.terms:name", CantMoveOut("other.terms")), ("mine:name", MoveType("mine")), ("mine:name", HoldsMutRef("mine")), ("self:name", MoveType("self")), ("self:name", MustBeMut("self", 10)), ("sum@L22:dot", NoUse("sum"))],
        lines: &[Usable("a", 21, 24), Usable("b", 21, 24), Unusable("sum", 22, 24)],
        ..PROGRAM
    },
    Program {
        id: "moves_array_of_structs",
        says: &[("reds@L17-19:line", MayBeGone("reds")), ("blues@L17-19:line", MayBeGone("blues"))],
        lines: &[Unusable("teams", 16, 19), Usable("teams", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "moves_body_in_else_clone_in_if",
        says: &[("letter@L13-15:line", MayBeGone("letter")), ("letter.body@L16:dot", MayDrop("letter.body"))],
        lines: &[Usable("letter.to", 13, 16), Unusable("letter.body", 13, 16)],
        ..PROGRAM
    },
    Program {
        id: "moves_clone_for_each_call",
        says: &[("settings@L20:dot", Ends("settings", Shared)), ("settings@L10:dot", Drops("settings"))],
        lines: &[Usable("settings", 17, 23), Notch("settings", 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_copy_old_level",
        says: &[("level@L4:dot", Copies("level", ""))],
        lines: &[Usable("level", 3, 15), Usable("before", 4, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_destructure_config",
        says: &[("config@L12-13:line", NoUse("config")), ("host@L16:dot", NoUse("host"))],
        lines: &[Notch("tags", 18)],
        ..PROGRAM
    },
    Program {
        id: "moves_every_else_if_arm",
        says: &[("x@L7:dot", Moves("x", "chosen")), ("y@L9:dot", Moves("y", "chosen"))],
        ..PROGRAM
    },
    Program {
        id: "moves_field_and_restore",
        says: &[
            ("player@L10-11:line", NoUse("player")),
            ("player@L10-11:line", Gone("player.weapon")),
            ("player@L14-16:line", NoUse("player")),
            ("player@L14-16:line", Gone("player.name")),
        ],
        lines: &[Usable("player", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_field_in_branch",
        says: &[("address:name", MoveType("address")), ("address:name", NotMut("address")), ("person.age:name", CopyType("person.age")), ("person@L19-20:line", MayBeGone("person")), ("person.email@L19-21:line", MayBeGone("person.email"))],
        ..PROGRAM
    },
    Program {
        id: "moves_field_on_early_return",
        says: &[("reply@L8-9:line", NoUse("reply")), ("reply@L8-9:line", Gone("reply.error")), ("reply.body@L9:dot", Drops("reply.body"))],
        lines: &[Usable("reply.error", 10, 11), Unusable("reply.body", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "moves_field_refilled_each_pass",
        says: &[("tray@L10-11:line", NoUse("tray")), ("tray@L10-11:line", Gone("tray.cup")), ("tray@L10-11:line", StillUsable("tray.spoons"))],
        lines: &[Unusable("tray.cup", 10, 11), Usable("tray.cup", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_flush_buffer",
        says: &[("buffer:name", MoveType("buffer")), ("buffer:name", MustBeMut("buffer", 8)), ("lines:name", MustBeMut("lines", 7)), ("symbol:name", CopyType("symbol")), ("symbol:name", NotMut("symbol")), ("buffer@L15-17:line", MayBeGone("buffer")), ("buffer@L17:dot", MayDrop("buffer")), ("buffer@L17:dot", Scope("buffer"))],
        lines: &[Unusable("buffer", 7, 8), Unusable("buffer", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_from_and_back",
        says: &[("leader@L11:dot", NoUse("leader")), ("leader@L8:dot", Gets("leader"))],
        lines: &[Unusable("names", 23, 27), Unusable("group", 25, 27)],
        ..PROGRAM
    },
    Program {
        id: "moves_give_and_take_back",
        says: &[("greeting@L13:dot", NoUse("greeting"))],
        lines: &[NoNotch("text", 4), Usable("len", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_give_guests_back",
        says: &[("guests@L4:dot", Moves("guests", ""))],
        lines: &[Unusable("guests", 12, 16), Notch("guests₃", 16)],
        // The fn mark of a returned value has no data-rv-to.
        ..PROGRAM
    },
    Program {
        id: "moves_keep_longest_line",
        says: &[("line@L10:dot", Moves("line", "")), ("longest@L10:dot", Drops("longest"))],
        lines: &[Notch("line", 8), Notch("longest", 10)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init",
        says: &[("level:name", CopyType("level")), ("level:name", NotMut("level")), ("title:name", MoveType("title"))],
        note: "on the else path title never had a value",
        denies: &[("title@L10-12:line", Gone("title"))],
        lines: &[Unusable("title", 10, 12), Notch("greeting", 12)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_by_match",
        says: &[("title@L7:dot", Gets("title"))],
        lines: &[Unusable("title", 3, 5), Usable("title", 7, 9), Usable("title", 18, 19)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_holder",
        says: &[("cleaned@L10-11:line", NoUse("cleaned")), ("cleaned@L12:dot", MayDrop("cleaned"))],
        lines: &[Unusable("cleaned", 3, 4), Usable("cleaned", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_in_branch",
        note: "when level is 2 or less, `title` never had a value",
        says: &[("title@L6:dot", Moves("title", "drop"))],
        denies: &[("title@L7-9:line", Gone("title"))],
        lines: &[Unusable("title", 7, 9)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_in_loop",
        note: "the String goes to `guess`; `next` only borrows `rest`",
        says: &[("guesses@L5:dot", NoUse("guesses")), ("guess@L10:dot", NoUse("guess"))],
        lines: &[Usable("winner", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_late_init_or_return",
        lines: &[Usable("engine", 4, 5), Usable("engine", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "moves_nested_struct_field",
        says: &[
            ("p:name", MoveType("p")),
            ("p:name", HoldsMutRef("p")),
            ("p.home:name", CantMoveOut("p.home")),
            ("home.street:name", MoveType("home.street")),
            ("old:name", NotMut("old")),
            ("kim:name", MustBeMut("kim", 17)),
            ("p@L10-12:line", Lent("p.home", Mutable)),
            ("kim@L18-19:line", NoUse("kim")),
            ("kim@L18-19:line", Gone("kim.home.city")),
            ("kim@L18-19:line", StillUsable("kim.name")),
        ],
        lines: &[Unusable("home", 16, 20), Notch("old", 20)],
        ..PROGRAM
    },
    Program {
        id: "moves_parameter_returned_early",
        says: &[("full@L10:dot", NoUse("full"))],
        lines: &[Notch("name", 3), Notch("name", 11), Unusable("name", 15, 17)],
        ..PROGRAM
    },
    Program {
        id: "moves_previous_word",
        says: &[("previous@L9-10:line", MayBeGone("previous")), ("word@L10:dot", NoUse("word"))],
        lines: &[Unusable("previous", 6, 8), Unusable("word", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "moves_print_before_send",
        says: &[("message@L12:dot", Moves("message", "send")), ("unsent@L14:dot", Gets("unsent"))],
        lines: &[Unusable("message", 12, 16), Notch("unsent", 14)],
        ..PROGRAM
    },
    Program {
        id: "moves_reassign_on_one_path",
        says: &[("draft@L8:dot", Moves("draft", "store"))],
        lines: &[Unusable("draft", 8, 9), Usable("draft", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "moves_refill_in_loop",
        note: "not checked: no line of its own leads from the loop's end to what follows",
        says: &[("buffer@L6:dot", NoUse("buffer"))],
        lines: &[Unusable("buffer", 6, 7), Notch("buffer", 13)],
        ..PROGRAM
    },
    Program {
        id: "moves_shelf_or_receipt",
        says: &[("book@L3:dot", Moves("book", "push"))],
        lines: &[Notch("book", 6), Unusable("book", 3, 4)],
        ..PROGRAM
    },
    Program {
        id: "moves_sold_and_refilled_in_loop",
        says: &[("basket:name", MoveType("basket")), ("basket:name", MustBeMut("basket", 7)), ("sold:name", MustBeMut("sold", 6)), ("day:name", CopyType("day")), ("day:name", NotMut("day")), ("basket@L6:dot", NoUse("basket")), ("basket@L7:dot", Gets("basket"))],
        lines: &[Unusable("basket", 6, 7), NoNotch("basket", 7)],
        ..PROGRAM
    },
    Program {
        id: "moves_struct_update_default",
        says: &[
            ("base@L15-16:line", NoUse("base")),
            ("base@L15-16:line", Gone("base.tags")),
            ("base@L15-16:line", StillUsable("base.host")),
            ("base@L18:dot", Gone("base.tags")),
            ("base@L18:dot", Drops("base.host")),
        ],
        lines: &[Usable("base", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "moves_struct_update_part",
        says: &[
            ("ana@L13-14:line", NoUse("ana")),
            ("ana@L13-14:line", Gone("ana.email")),
            ("ana@L13-14:line", StillUsable("ana.name")),
            ("ana@L22:dot", Gone("ana.email")),
            ("ana@L22:dot", Drops("ana.name")),
        ],
        lines: &[Usable("ana.name", 13, 22), Notch("email", 22)],
        ..PROGRAM
    },
    Program {
        id: "moves_swap_in_loop",
        note: "not checked: no line of its own leads from the loop's end to what follows",
        says: &[("current@L5:dot", NoUse("current"))],
        lines: &[Unusable("current", 5, 6), Notch("current", 12)],
        ..PROGRAM
    },
    Program {
        id: "moves_tuple_fields",
        says: &[
            ("pair@L3-5:line", NoUse("pair")),
            ("pair@L3-5:line", Gone("pair.0")),
            ("point@L7-8:line", NoChange("point")),
            ("point@L9-11:line", NoUse("point")),
            ("point@L9-11:line", Gone("point.1")),
            ("pair@L11:dot", Gone("pair.0")),
            ("pair@L11:dot", Drops("pair.1")),
        ],
        ..PROGRAM
    },
    Program {
        id: "moves_tuple_fields_exchanged",
        says: &[("pair@L10-12:line", NoUse("pair")), ("pair@L10-12:line", Gone("pair.0")), ("pair@L10-12:line", StillUsable("pair.1"))],
        lines: &[Unusable("pair.0", 5, 6), Usable("pair.1", 8, 12)],
        ..PROGRAM
    },
    Program {
        id: "moves_tuple_struct_flip",
        says: &[
            ("a:name", MoveType("a")),
            ("a:name", NotMut("a")),
            ("self.0:name", CantMoveOut("self.0")),
            ("first:name", MoveType("first")),
            ("first:name", HoldsMutRef("first")),
            ("words:name", MustBeMut("words", 13)),
            ("flipped@L16-17:line", NoUse("flipped")),
            ("flipped@L16-17:line", Gone("flipped.0")),
            ("flipped@L16-17:line", StillUsable("flipped.1")),
            ("flipped@L21:dot", Gone("flipped.0")),
            ("flipped@L21:dot", Drops("flipped.1")),
        ],
        lines: &[Unusable("first", 15, 21), Unusable("words", 15, 21)],
        ..PROGRAM
    },
    Program {
        id: "mutex_guard_in_block",
        says: &[
            ("total@L6-8:line", NoChange("total")),
            ("guard@L8:dot", Drops("guard")),
            ("guard@L13:dot", NoUse("guard")),
            ("total@L14:dot", NoUse("total")),
        ],
        ..PROGRAM
    },
    Program {
        id: "mutex_guard_in_condition_continue",
        says: &[("tickets@L6-7:branch_line", NoChange("tickets")), ("(temporary)@L8:dot", Drops("(temporary)"))],
        lines: &[Usable("tickets", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "mutex_statement_temporary",
        says: &[("next@L10-13:line", MayBeGone("next"))],
        lines: &[NoNotch("next", 13), Usable("jobs", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "mutex_try_lock",
        says: &[("n:name", CopyType("n")), ("n:name", NotMut("n")), ("guard:name", MoveType("guard")), ("store@L15-17:line", NoChange("store")), ("list@L10:dot", Drops("list"))],
        ..PROGRAM
    },
    Program {
        id: "mutex_while_let_temporary",
        says: &[("queue@L6-7:line", NoChange("queue")), ("queue@L8:dot", Ends("queue", Shared))],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_chain",
        says: &[("answer@L6:dot", NoUse("answer")), ("text@L2:dot", Ends("text", Shared))],
        lines: &[Unusable("answer", 6, 11), Usable("next", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_filter",
        says: &[("raw@L6:dot", NoUse("raw")), ("result@L16-17:line", MayBeGone("result"))],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_in_loop",
        says: &[("inputs@L7-9:line", NoChange("inputs")), ("input>and_then@L8:arrow", Copies("*input", ""))],
        lines: &[Usable("input", 8, 10), Usable("inputs", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_and_then_moves_string",
        says: &[("typed@L10:dot", Moves("typed", "and_then"))],
        lines: &[Unusable("name", 5, 6), Unusable("typed", 10, 15)],
        ..PROGRAM
    },
    Program {
        id: "option_as_mut_field",
        note: "name keeps part of *self mutably borrowed on L7",
        says: &[("self@L7-8:line", NoUse("self")), ("self@L7-8:line", Lent("self.captain", Mutable))],
        lines: &[Unusable("self", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_as_mut_kept",
        note: "a read of `self` is E0502 here, and the text names no limit",
        says: &[
            ("self@L7-8:line", NoUse("self")),
            ("note@L8-10:branch_line", NoUse("note")),
            ("note@L8-10:branch_line", Gone("note")),
            ("self@L7-8:line", Lent("self.note", Mutable)),
        ],
        lines: &[Usable("note", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_as_mut_rename",
        note: "while `name` is used, a read of `*self` is E0502",
        says: &[("self.captain@L6-7:line", Lent("self.captain", Mutable))],
        lines: &[Unusable("self.captain", 6, 7), Unusable("self", 6, 7), Notch("s", 14)],
        ..PROGRAM
    },
    Program {
        id: "option_as_ref_map",
        note: "the closure returns len's result, not main",
        says: &[("length:name", CopyType("length")), ("length:name", NotMut("length")), ("loud:name", MoveType("loud")), ("profile@L8-9:line", NoChange("profile")), ("profile.bio@L8-9:line", NoChange("profile.bio")), ("len>caller@L6:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "option_as_ref_or_title",
        says: &[("task@L19:dot", Ends("task", Shared)), ("label@L17:dot", Gets("label"))],
        lines: &[Usable("task", 14, 21), Notch("task.note", 16)],
        ..PROGRAM
    },
    Program {
        id: "option_cheapest_guard_keeps",
        note: "no line for the failed guard",
        says: &[("offers:name", MoveType("offers")), ("offers:name", MustBeMut("offers", 19)), ("offer:name", CopyType("offer")), ("offer:name", NotMut("offer")), ("best.shop:name", CantMoveOut("best.shop")), ("offers@L23:dot", Ends("offers", Shared))],
        lines: &[Usable("offers", 23, 26), Notch("offers", 21)],
        known_wrong_lines: &[Forks("best", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "option_default_settings",
        says: &[("settings@L13-14:line", NoUse("settings")), ("settings@L15:dot", NoUse("settings"))],
        lines: &[Unusable("saved", 20, 22), Notch("guest", 22)],
        ..PROGRAM
    },
    Program {
        id: "option_else_if_let",
        note: "the later arms are not joined to the line after the let; nothing is shadowed",
        says: &[("first@L11-13:line", MayBeGone("first"))],
        lines: &[Leads("chosen", 8, 12), Leads("chosen", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "option_field_grown_by_take",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.text:name", CantMoveOut("self.text")), ("word:name", CopyType("word")), ("word:name", NotMut("word")), ("old:name", MoveType("old")), ("old:name", MustBeMut("old", 9)), ("draft:name", MustBeMut("draft", 20)), ("old@L11:dot", Moves("old", "")), ("self.text@L14:dot", Gets("self.text"))],
        lines: &[NoNotch("old", 12)],
        ..PROGRAM
    },
    Program {
        id: "option_field_toggled_by_take",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.song:name", CantMoveOut("self.song")), ("title:name", MoveType("title")), ("title:name", NotMut("title")), ("player:name", MustBeMut("player", 19)), ("self.song@L7:dot", Borrows("self.song", Mutable)), ("self.song@L13:dot", Gets("self.song"))],
        lines: &[Notch("title", 11), Notch("player", 22)],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_returned",
        note: "the closure returns the String, not the function; while the borrow in `html` is used, a read of `self` is E0502",
        says: &[
            ("self:name", MoveType("self")),
            ("self:name", HoldsMutRef("self")),
            ("self.cache:name", CantMoveOut("self.cache")),
            ("page:name", MoveType("page")),
            ("page:name", MustBeMut("page", 14)),
            ("self@L6-9:line", NoUse("self")),
            ("self.cache@L6-7:line", Lent("self.cache", Mutable)),
            ("self@L6-9:line", Lent("self.cache", Mutable)),
        ],
        lines: &[Unusable("self", 6, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_with",
        note: "the returned reference keeps *self borrowed on L10; the closure returns the String, not get",
        says: &[
            ("self@L10-11:line", NoUse("self")),
            ("cache@L15-16:line", NoUse("cache")),
            ("self@L10-11:line", Lent("self.value", Mutable)),
            ("String::from>caller@L10:arrow", Anything),
        ],
        lines: &[Unusable("self", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_with_branch",
        says: &[("nickname@L8-9:line", NoUse("nickname")), ("name@L8-9:line", NoChange("name"))],
        lines: &[Unusable("nickname", 8, 9), Usable("nickname", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "option_get_or_insert_with_loop",
        says: &[("log@L7-8:line", NoUse("log")), ("list>log@L8:arrow", Ends("log", Mutable))],
        lines: &[Unusable("log", 7, 8), Usable("log", 8, 10)],
        ..PROGRAM
    },
    Program {
        id: "option_if_let_else_if_let",
        says: &[("email@L12-14:line", MayBeGone("email"))],
        lines: &[Unusable("address", 6, 7), Unusable("number", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "option_if_let_else_moves",
        note: "nothing is shadowed",
        says: &[("gift@L9-11:line", MayBeGone("gift")), ("backup@L9-11:line", MayBeGone("backup"))],
        lines: &[NoNotch("backup", 11)],
        ..PROGRAM
    },
    Program {
        id: "option_if_let_moves_then_refills",
        says: &[("parcel@L7-8:branch_line", MayBeGone("parcel"))],
        lines: &[Unusable("parcel", 6, 8), Usable("parcel", 8, 13)],
        ..PROGRAM
    },
    Program {
        id: "option_insert_borrow_in_branch",
        lines: &[Unusable("cached", 5, 7), Usable("cached", 7, 11)],
        ..PROGRAM
    },
    Program {
        id: "option_insert_then_replace",
        says: &[("previous@L10-12:line", MayBeGone("previous")), ("selected@L4-6:line", NoUse("selected"))],
        lines: &[Unusable("choice", 4, 12), Unusable("current", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_lend_or_refuse",
        note: "`other` borrows `book.reader` to L11, so `book` can't be borrowed mutably; IntoIter is the iterator's type, not something it owns",
        says: &[("reader@L13:dot", Moves("reader", ""))],
        // Right: "While the immutable reborrow from L10 lasts, you can't …", and "The loop holds this iterator."
        lines: &[Notch("reader", 8), Notch("reader", 11)],
        ..PROGRAM
    },
    Program {
        id: "option_literal_payload",
        note: "the payload is the constant 30; nothing is copied",
        lines: &[Usable("form.age", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "option_map_function",
        note: "the closure returns the String, not main",
        says: &[("empty@L8:dot", NoUse("empty")), ("String::from>caller@L8:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "option_min_max_refs",
        note: "`low` is read again after the loop on one outcome of the test; the text doesn't say which outcome it means",
        says: &[("values:name", CopyType("values")), ("values:name", NotMut("values")), ("iter:name", MoveType("iter")), ("iter:name", MustBeMut("iter", 3)), ("temps@L18-19:branch_line", Lent("temps from L18", Shared)), ("low@L7:dot", Anything)],
        lines: &[Usable("low", 4, 7), Usable("temps", 17, 22)],
        ..PROGRAM
    },
    Program {
        id: "option_nested_if_let_both_move",
        note: "the sentence means the String; `last` has no field 0 a reader knows about",
        says: &[("last@L12-14:line", MayBeGone("last"))],
        // Right: "On the path where last wasn't moved, Rust drops the String it holds, if any."
        lines: &[Unusable("first", 12, 14), Notch("last₂", 7)],
        ..PROGRAM
    },
    Program {
        id: "option_nested_if_let_no_else",
        note: "L8 is a closing brace: `first` was moved on L4. `last` has no field 0 a reader knows about",
        says: &[("first@L4:dot", On("Some", &NoUse("first"))), ("last@L7-8:line", MayBeGone("last"))],
        denies: &[("first@L8:dot", On("Some", &NoUse("first")))],
        // Right: L8 says what the join means ("only some incoming paths …"), L9 "Rust drops the String in last, if any".
        lines: &[Notch("last₂", 7), Unusable("first", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_or_else_with_default",
        says: &[("v@L7:dot", Ends("*v", Shared))],
        lines: &[Unusable("default", 7, 13), Usable("key", 7, 9), Usable("key", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "option_parameter_early_return",
        says: &[("greeting@L9:dot", NoUse("greeting"))],
        lines: &[Notch("name₂", 5), Usable("greeting", 2, 5), NoNotch("greeting", 10)],
        ..PROGRAM
    },
    Program {
        id: "option_park_or_give_back",
        note: "the next pass still holds `self.slots`: rustc rejects a read of `self` on L11 (E0502)",
        says: &[("car@L9:dot", Moves("car", "")), ("car@L13:dot", Moves("car", ""))],
        // Right: drawn and told as on L7.
        lines: &[Unusable("self.slots", 7, 9), NoNotch("car", 14), Unusable("self", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_assigned_later",
        says: &[("words@L7:dot", NoUse("words"))],
        lines: &[Unusable("found", 7, 9), Usable("found", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_kept_from_loop",
        note: "`found` still borrows from `words`; after drop(words) a read of `found` is E0505",
        says: &[("words@L9-10:line", NoChange("words")), ("words@L13:dot", Moves("words", "drop"))],
        lines: &[Unusable("found", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_set_in_branch",
        note: "`found` may still borrow from `words`; after drop(words) a read of `found` is E0505",
        says: &[("words@L6-7:line", NoChange("words")), ("words@L8:dot", NoUse("words"))],
        lines: &[Unusable("found", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_ref_to_either",
        says: &[("pick@L6-8:line", NoUse("pick")), ("a@L4-5:line", NoChange("a"))],
        lines: &[Unusable("pick", 6, 8), Notch("b", 8)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_and_as_ref",
        says: &[("guest@L4:dot", NoUse("guest")), ("seat@L9-10:line", NoChange("seat")), ("now@L10-13:line", NoUse("now"))],
        ..PROGRAM
    },
    Program {
        id: "option_replace_field",
        says: &[
            ("self:name", MoveType("self")),
            ("self:name", HoldsMutRef("self")),
            ("self.guest:name", CantMoveOut("self.guest")),
            ("previous:name", MoveType("previous")),
            ("previous:name", NotMut("previous")),
            ("now:name", CopyType("now")),
            ("seat:name", MustBeMut("seat", 17)),
            ("previous@L9:dot", Drops("previous")),
            ("previous@L11:dot", NoUse("previous")),
            ("seat@L22-23:line", NoChange("seat")),
            ("seat.guest@L22-23:line", NoChange("seat.guest")),
        ],
        ..PROGRAM
    },
    Program {
        id: "option_replace_field_old_shown",
        says: &[("book@L7:dot", Moves("book", "replace")), ("old@L7:dot", On("Some", &Gets("old")))],
        lines: &[Unusable("book", 7, 12), Notch("old", 9)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_in_loop",
        says: &[("item@L4:dot", Moves("item", "replace"))],
        lines: &[Unusable("item", 4, 8), Usable("shelf", 4, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_or_return",
        says: &[("holder@L3:dot", Borrows("holder", Mutable)), ("second@L8:dot", Gets("second"))],
        lines: &[Usable("holder", 3, 9), Notch("second", 10)],
        ..PROGRAM
    },
    Program {
        id: "option_replace_self_field",
        note: "`item` is bound by the `Some` arm: naming it on the row of the `match` is E0425",
        says: &[("slot@L24-25:line", Lent("slot", Shared)), ("old@L11:dot", NoUse("old"))],
        lines: &[Unusable("new", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "option_spare_or_return",
        lines: &[NoNotch("tank", 3), Usable("tank", 7, 9), Notch("tank", 10)],
        ..PROGRAM
    },
    Program {
        id: "option_take_field",
        says: &[("first@L15-18:line", MayBeGone("first"))],
        lines: &[NoNotch("first", 18), Notch("second", 18)],
        ..PROGRAM
    },
    Program {
        id: "option_take_guest_in_loop",
        note: "the drawing and rustc disagree there; the lines\' author has it",
        says: &[("seat.guest@L13:dot", Borrows("seat.guest", Mutable)), ("guest@L14:dot", Moves("guest", "push"))],
        lines: &[Unusable("seats", 9, 16), Usable("seats", 24, 28)],
        ..PROGRAM
    },
    Program {
        id: "option_take_in_nested_if",
        says: &[("snack:name", MoveType("snack")), ("snack:name", MustBeMut("snack", 7)), ("hungry:name", CopyType("hungry")), ("hungry:name", NotMut("hungry")), ("eaten:name", MustBeMut("eaten", 8)), ("snack@L7:dot", Borrows("snack", Mutable)), ("food@L8:dot", Moves("food", "push"))],
        lines: &[Usable("snack", 8, 16), Notch("snack", 16)],
        ..PROGRAM
    },
    Program {
        id: "option_take_matching_card",
        says: &[("other:name", CopyType("other")), ("other:name", NotMut("other")), ("self.cards:name", CantMoveOut("self.cards")), ("hand:name", MoveType("hand")), ("hand:name", MustBeMut("hand", 24)), ("hand.cards@L24:dot", Ends("hand", Mutable))],
        lines: &[Usable("hand", 26, 28), Usable("wanted", 23, 28), Notch("hand", 28)],
        ..PROGRAM
    },
    Program {
        id: "option_take_or_backup",
        says: &[("backup:name", MoveType("backup")), ("backup:name", MustBeMut("backup", 4)), ("main_copy:name", NotMut("main_copy")), ("notes@L9-11:line", MayBeGone("notes")), ("text@L8:dot", NoUse("text"))],
        lines: &[Unusable("main_copy", 4, 11), Unusable("notes", 6, 9)],
        ..PROGRAM
    },
    Program {
        id: "option_take_or_new_label",
        says: &[("saved:name", MoveType("saved")), ("saved:name", MustBeMut("saved", 15)), ("label:name", NotMut("label")), ("label@L7:dot", Ends("label", Shared)), ("saved@L15:dot", Ends("saved", Mutable))],
        lines: &[NoNotch("label", 10), Usable("saved", 14, 18)],
        ..PROGRAM
    },
    Program {
        id: "option_take_then_unwrap",
        note: "`take` only borrows `slot`; what `unwrap` takes ownership of goes to `pet`",
        lines: &[Usable("slot", 3, 5), Notch("pet", 5)],
        ..PROGRAM
    },
    Program {
        id: "option_take_until_empty",
        says: &[("bar@L8-9:line", MayBeGone("bar")), ("bar@L9:dot", MayDrop("bar")), ("bar@L9:dot", Scope("bar"))],
        lines: &[Unusable("bar", 7, 8), Usable("current", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "option_take_voucher",
        says: &[("voucher@L18:dot", Borrows("voucher", Mutable)), ("code@L5:dot", Gets("code"))],
        lines: &[Usable("voucher", 14, 22), Notch("code", 8)],
        ..PROGRAM
    },
    Program {
        id: "option_two_slots_swap_in_loop",
        note: "the match tests two values, `left` for None and `right` for Some; no value matches both",
        says: &[("left:name", MoveType("left")), ("left:name", MustBeMut("left", 6)), ("right:name", MustBeMut("right", 6)), ("round:name", CopyType("round")), ("round:name", NotMut("round")), ("right@L6:dot", Drops("right")), ("left@L12:dot", Moves("left", ""))],
        // Right: "When left is None and right matches Some, …", or both patterns with their places.
        lines: &[Unusable("right", 12, 17)],
        ..PROGRAM
    },
    Program {
        id: "option_widest_row",
        note: "L2 has no pattern",
        says: &[("rows:name", MoveType("rows")), ("rows:name", MustBeMut("rows", 13)), ("widest:name", CopyType("widest")), ("widest:name", MustBeMut("widest", 5)), ("cell:name", NotMut("cell")), ("widest@L5:dot", Gets("widest"))],
        // Right: "When ? takes the early exit, this function needs no more direct uses of rows."
        lines: &[Usable("rows", 12, 20)],
        ..PROGRAM
    },
    Program {
        id: "question_box_dyn_error",
        says: &[("numbers@L9:dot", Ends("numbers", Shared))],
        lines: &[Usable("numbers", 7, 9), Notch("numbers", 10), Notch("numbers", 14)],
        ..PROGRAM
    },
    Program {
        id: "question_collect_results",
        note: "the closure passed to map_err returns the String",
        lines: &[Unusable("parsed", 12, 13), Notch("message", 15)],
        ..PROGRAM
    },
    Program {
        id: "question_copied_price",
        says: &[("prices:name", MoveType("prices")), ("prices:name", MustBeMut("prices", 14)), ("price:name", CopyType("price")), ("price:name", NotMut("price")), ("prices@L5:dot", Ends("*prices", Shared)), ("large@L7:dot", Moves("large", "insert"))],
        lines: &[Usable("price", 5, 9), Usable("prices", 12, 20)],
        ..PROGRAM
    },
    Program {
        id: "question_error_returns_input",
        lines: &[Unusable("name", 11, 12), Unusable("name", 13, 14), Unusable("name", 19, 21)],
        ..PROGRAM
    },
    Program {
        id: "question_from_error",
        says: &[("text@L9:dot", Ends("text", Shared)), ("e@L5:dot", Ends("e", Shared))],
        lines: &[Notch("text", 12)],
        ..PROGRAM
    },
    Program {
        id: "question_from_on_two_errors",
        says: &[("n>caller@L18:arrow", Copies("n", ""))],
        lines: &[Usable("n", 14, 17), Unusable("error", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "question_from_owned_text",
        says: &[("name@L17:dot", Moves("name", "check"))],
        lines: &[Unusable("reason", 8, 9), Notch("trouble", 25)],
        ..PROGRAM
    },
    Program {
        id: "question_from_str",
        says: &[("other@L24-26:line", MayBeGone("other")), ("line@L19:dot", NoUse("line"))],
        lines: &[Unusable("line", 19, 26), Usable("pair", 18, 25)],
        ..PROGRAM
    },
    Program {
        id: "question_in_loop",
        says: &[("words@L6:dot", NoUse("words")), ("w@L7:dot", NoUse("w")), ("good@L8:dot", NoUse("good")), ("kept@L10:dot", NoUse("kept"))],
        ..PROGRAM
    },
    Program {
        id: "question_in_main",
        says: &[("line@L14:dot", Moves("line", "")), ("words@L10:dot", Ends("words from L8", Shared))],
        ..PROGRAM
    },
    Program {
        id: "question_inside_argument",
        says: &[("title@L18:dot", Moves("title", "clean"))],
        lines: &[Notch("body₂", 20)],
        ..PROGRAM
    },
    Program {
        id: "question_leaves_loop_keeps_log",
        note: "the success value is copied to `number`, not from or to `line`",
        says: &[("log@L10:dot", Borrows("*log", Mutable)), ("log@L19:dot", Ends("log", Mutable))],
        // Right: told on `number`.
        lines: &[Usable("log", 17, 22), Notch("bad", 22)],
        ..PROGRAM
    },
    Program {
        id: "question_lend_book",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.books:name", CantMoveOut("self.books")), ("title:name", CopyType("title")), ("title:name", NotMut("title")), ("ana:name", MoveType("ana")), ("library:name", MustBeMut("library", 23)), ("ana@L23:dot", NoUse("ana")), ("dune@L21:dot", NoUse("dune"))],
        lines: &[Unusable("self", 10, 16), Unusable("dune", 21, 27), Unusable("ana", 23, 27)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err",
        says: &[("r@L15-16:line", NoChange("r"))],
        lines: &[Notch("r", 19)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err_in_loop",
        says: &[("n@L4:dot", Anything)],
        lines: &[Usable("sum", 5, 7)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err_match",
        lines: &[Usable("text", 10, 11), Notch("message", 11)],
        ..PROGRAM
    },
    Program {
        id: "question_map_err_returns_input",
        note: "the closure returns the String, not the function",
        says: &[("text@L4:dot", NoUse("text"))],
        lines: &[Usable("text", 2, 4), Notch("text", 8)],
        ..PROGRAM
    },
    Program {
        id: "question_match_return",
        lines: &[NoNotch("text", 12)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or",
        note: "the closure returns the comparison, not find",
        says: &[("names@L9:dot", Ends("names", Shared)), ("eq>caller@L2:arrow", Anything)],
        lines: &[Notch("names", 13)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or_borrowed",
        lines: &[Usable("user", 5, 8), Usable("user", 14, 15), Unusable("user", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or_field",
        says: &[("user.email>ok_or@L6:arrow", Moves("user.email", "ok_or"))],
        lines: &[Unusable("user", 6, 7), Unusable("email", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "question_ok_or_in_loop",
        says: &[("letter@L4:dot", Anything)],
        lines: &[Usable("letters", 5, 6), Unusable("letters", 7, 8)],
        ..PROGRAM
    },
    Program {
        id: "question_on_copy_option_in_loop",
        says: &[("stack@L3:dot", Borrows("*stack", Mutable))],
        lines: &[Usable("stack", 15, 18), Notch("stack", 18)],
        ..PROGRAM
    },
    Program {
        id: "question_on_option_field",
        says: &[("root@L14:dot", NoUse("root"))],
        lines: &[Notch("mid", 16)],
        ..PROGRAM
    },
    Program {
        id: "question_on_self_field_take",
        says: &[("self.paper@L8:dot", Borrows("self.paper", Mutable)), ("page@L10:dot", Moves("page", "push"))],
        lines: &[Notch("sheet", 12), Notch("printer.paper", 19)],
        ..PROGRAM
    },
    Program {
        id: "question_own_error",
        says: &[("value@L16:dot", Ends("*value", Shared))],
        lines: &[Unusable("err", 8, 9), Usable("value", 15, 16), NoNotch("err", 9)],
        ..PROGRAM
    },
    Program {
        id: "question_own_the_end",
        note: "L8 is not on the way out from L5",
        says: &[("ending@L7:dot", Moves("ending", "")), ("path@L3:dot", Ends("*path", Shared))],
        denies: &[("ending@L8:dot", Scope("ending"))],
        // Right: that sentence on L5.
        lines: &[Notch("ending", 5)],
        ..PROGRAM
    },
    Program {
        id: "question_owned_strings",
        says: &[("out@L11:dot", NoUse("out")), ("line@L5:dot", Ends("*line", Shared))],
        lines: &[Usable("out", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "question_parse_twice",
        says: &[("a@L3:dot", Ends("*a", Shared)), ("input@L10:dot", Ends("input", Shared))],
        lines: &[Notch("input", 15)],
        ..PROGRAM
    },
    Program {
        id: "question_pop_and_parse",
        says: &[("part@L6:dot", NoUse("part"))],
        lines: &[Usable("parts", 3, 4), Notch("parts", 10), Unusable("parts", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "question_steps_in_loop",
        says: &[("other@L10:dot", Ends("*other", Shared))],
        lines: &[Usable("route", 23, 29), Usable("position", 17, 19), Notch("route", 29)],
        ..PROGRAM
    },
    Program {
        id: "question_then_break_in_loop",
        note: "a pass that doesn't break goes on to L17, where `name` is used",
        says: &[("cart@L13:dot", Sometimes(&Drops("cart"))), ("cart@L22:dot", Moves("cart", ""))],
        // Right: the line runs on past the `if`.
        lines: &[Leads("name", 13, 17), Usable("cart", 10, 20), Notch("cart", 20), Usable("name", 14, 17)],
        // The fn mark of a returned value has no data-rv-to.
        ..PROGRAM
    },
    Program {
        id: "question_then_break_smallest",
        note: "after the `break`, L14 returns `seen`; a pass that doesn't break goes on to L12",
        says: &[("seen@L8:dot", Sometimes(&Scope("seen"))), ("seen@L14:dot", Moves("seen", ""))],
        // Right: the line runs on past the `if`, and no bar at the `break`.
        lines: &[Usable("seen", 10, 14), NoStop("seen", 10)],
        ..PROGRAM
    },
    Program {
        id: "question_then_continue_in_loop",
        note: "a pass that doesn't `continue` goes on to L12, where `name` is used",
        says: &[("names:name", CopyType("names")), ("names:name", NotMut("names")), ("cart:name", MoveType("cart")), ("cart:name", MustBeMut("cart", 12)), ("cart@L8:dot", Sometimes(&Scope("cart")))],
        // Right: the line runs on past the `if`.
        lines: &[Leads("name", 8, 12), Usable("cart", 6, 14), Usable("name", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "question_tries_backup",
        says: &[("name:name", CopyType("name")), ("name:name", NotMut("name")), ("reason:name", MoveType("reason")), ("reason@L14:dot", Drops("reason"))],
        lines: &[Notch("reason", 15), Notch("text", 18)],
        ..PROGRAM
    },
    Program {
        id: "question_twice_on_one_iterator",
        note: "the `?` that succeeded is the one on L14, and L15 has its own; `map_err` gets the Result; only `Missing` reaches L24, and it owns nothing",
        says: &[("parts@L14:dot", Borrows("parts", Mutable)), ("x@L16:dot", Copies("x", ""))],
        denies: &[("parts@L15:dot", Sometimes(&Ends("parts", Mutable)))],
        // Right: "When the ? on L14 succeeds, …", "map_err takes ownership of parse's result", and nothing is dropped on L24.
        lines: &[Usable("parts", 13, 15), Notch("text", 23)],
        known_wrong_lines: &[NoNotch("error", 24)],
        ..PROGRAM
    },
    Program {
        id: "question_twice_smallest",
        note: "the `?` that succeeded is the one on L3; the borrow ends before the `?` of L4 is tested",
        says: &[("parts@L3:dot", Borrows("parts", Mutable))],
        denies: &[("parts@L4:dot", Sometimes(&Ends("parts", Mutable)))],
        // Right: "When the ? on L3 succeeds, …"
        lines: &[Usable("parts", 2, 4)],
        ..PROGRAM
    },
    Program {
        id: "question_two_parses",
        says: &[("width@L16:dot", Gets("width"))],
        lines: &[Usable("w", 15, 16), Unusable("e", 8, 9), Usable("width", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "question_wraps_parse_error",
        says: &[("age@L14:dot", Copies("age", "")), ("text@L10:dot", Ends("*text", Shared))],
        lines: &[Usable("ages", 18, 27), Notch("ages", 27)],
        ..PROGRAM
    },
    Program {
        id: "queues_front_mut",
        note: "job is invalid after pop_front, so its fields are too",
        says: &[("jobs:name", MoveType("jobs")), ("jobs:name", MustBeMut("jobs", 10)), ("job:name", MoveType("job")), ("job:name", HoldsMutRef("job")), ("job.name:name", CantMoveOut("job.name")), ("job.left:name", CopyType("job.left")), ("jobs@L12-13:line", NoUse("jobs"))],
        lines: &[Unusable("job.left", 15, 16), Unusable("job.name", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "queues_pop_front_or_return",
        says: &[("name>caller@L10:arrow", Moves("name", "caller"))],
        lines: &[Usable("line", 14, 16), Notch("line", 17)],
        ..PROGRAM
    },
    Program {
        id: "queues_pop_front_retry",
        says: &[("job@L8:dot", Moves("job", "push"))],
        lines: &[Unusable("job", 8, 9), Usable("jobs", 11, 13)],
        ..PROGRAM
    },
    Program {
        id: "queues_push_and_continue",
        lines: &[Notch("task", 10), Notch("task", 13), Usable("queue", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "queues_rotate_until",
        says: &[("players:name", MoveType("players")), ("players:name", MustBeMut("players", 8)), ("turn:name", CopyType("turn")), ("turn:name", MustBeMut("turn", 7)), ("winner:name", NotMut("winner")), ("players@L16:dot", Ends("players", Shared))],
        lines: &[Notch("players", 17), Usable("players", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "queues_serve_until_name",
        says: &[("name@L12:dot", Moves("name", "push")), ("self.waiting@L10:dot", Borrows("self.waiting", Mutable))],
        lines: &[Usable("stop", 11, 14), Unusable("name", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "rc_get_mut",
        says: &[("score:name", MoveType("score")), ("score:name", MustBeMut("score", 5)), ("value:name", MoveType("value")), ("value:name", HoldsMutRef("value")), ("copy:name", NotMut("copy")), ("score@L5-6:line", NoUse("score")), ("score@L14:dot", Drops("score")), ("copy@L14:dot", Drops("copy"))],
        ..PROGRAM
    },
    Program {
        id: "rc_get_mut_when_alone",
        says: &[("score@L7-8:branch_line", NoUse("score")), ("value>score@L8:arrow", Ends("score", Mutable))],
        lines: &[Unusable("score", 7, 8), Usable("score", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "rc_list_shared_tail",
        note: "`tail` is an Rc; `shared` still owns the list",
        says: &[("left@L20-21:line", MayBeGone("left")), ("tail@L19:dot", Ends("tail", Shared))],
        lines: &[Usable("shared", 10, 21)],
        ..PROGRAM
    },
    Program {
        id: "rc_make_mut",
        says: &[("mine@L6-8:line", NoUse("mine")), ("mine@L10:dot", Drops("mine"))],
        lines: &[Usable("yours", 6, 9)],
        ..PROGRAM
    },
    Program {
        id: "rc_make_mut_in_branch",
        says: &[("list:name", MoveType("list")), ("list:name", MustBeMut("list", 7)), ("copy:name", NotMut("copy")), ("own:name", MoveType("own")), ("own:name", HoldsMutRef("own")), ("list@L7-8:branch_line", NoUse("list")), ("own>list@L8:arrow", Ends("list", Mutable))],
        lines: &[Unusable("list", 7, 8), Usable("list", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "rc_refcell_account",
        note: "partner is still held after the loop and dropped on L16",
        says: &[("partner@L8-9:line", NoChange("partner")), ("money@L11:dot", Drops("money")), ("account@L16:dot", Drops("account"))],
        ..PROGRAM
    },
    Program {
        id: "rc_shared_config",
        says: &[("config@L16:dot", NoUse("config")), ("web@L19:dot", NoUse("web"))],
        lines: &[Notch("db", 21)],
        ..PROGRAM
    },
    Program {
        id: "rc_try_unwrap",
        note: "an Rc: \"Its Rc is dropped.\"",
        says: &[("other@L7:dot", NoUse("other")), ("shared@L8:dot", NoUse("shared"))],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_parent",
        note: "parent still owns the String; only p's Rc is dropped",
        says: &[("found@L20-21:line", MayBeGone("found")), ("parent@L21:dot", Drops("parent"))],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_upgrade",
        note: "an Rc and a Weak: neither end is said to be one",
        says: &[("owner@L9:dot", NoUse("owner"))],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_upgrade_after_drop",
        says: &[("owner@L9:dot", Moves("owner", "drop")), ("owner@L5:dot", Ends("owner", Shared))],
        lines: &[Unusable("owner", 9, 14), Usable("watcher", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_upgrade_loop",
        lines: &[Usable("text", 10, 11), Notch("text", 12), Usable("first", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "refcell_drop_guard",
        says: &[("balance@L5-6:line", NoChange("balance")), ("account@L10:dot", NoUse("account"))],
        lines: &[Usable("balance", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "refcell_guard_continue",
        says: &[("queue@L5-6:line", NoChange("queue"))],
        lines: &[Notch("queue", 11)],
        ..PROGRAM
    },
    Program {
        id: "refcell_guard_in_condition_nested",
        says: &[("words@L5-6:branch_line", NoChange("words"))],
        lines: &[Usable("words", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "refcell_guard_in_while_let",
        says: &[("queue@L5-6:line", NoChange("queue"))],
        lines: &[Notch("queue", 11)],
        ..PROGRAM
    },
    Program {
        id: "refcell_into_inner",
        says: &[("log@L6:dot", Drops("log")), ("log@L8:dot", NoUse("log")), ("log@L14:dot", NoUse("log"))],
        ..PROGRAM
    },
    Program {
        id: "refcell_match_on_borrow",
        lines: &[Notch("queue", 14), Usable("queue", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "refcell_swap_through_guards",
        says: &[("left@L6-12:line", NoChange("left")), ("right@L7-10:line", NoChange("right")), ("b@L10:dot", NoUse("b"))],
        ..PROGRAM
    },
    Program {
        id: "results_all_problems",
        says: &[("numbers@L14-15:line", MayBeGone("numbers")), ("problems@L15:dot", MayDrop("problems"))],
        lines: &[Unusable("numbers", 14, 15), Unusable("problems", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "results_match_two_errors",
        says: &[("step@L27:dot", Moves("step", "")), ("first@L28:dot", Ends("first", Shared))],
        lines: &[Notch("first", 29), Notch("second", 29)],
        ..PROGRAM
    },
    Program {
        id: "results_order_paid_or_short",
        says: &[("wallet:name", MoveType("wallet")), ("wallet:name", MustBeMut("wallet", 24)), ("bag:name", MoveType("bag")), ("bag:name", MustBeMut("bag", 25)), ("name:name", CopyType("name")), ("name:name", NotMut("name")), ("order@L17:dot", NoDrop("order"))],
        lines: &[Notch("order", 13), Usable("wallet", 20, 30)],
        ..PROGRAM
    },
    Program {
        id: "results_send_until_ok",
        says: &[("message@L12:dot", NoUse("message"))],
        lines: &[NoNotch("message", 14), Unusable("message", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "results_store_or_return",
        says: &[("name@L5:dot", Drops("name"))],
        lines: &[Notch("name", 5), Usable("names", 14, 22)],
        ..PROGRAM
    },
    Program {
        id: "results_window_or_reason",
        note: "no line for the failed guard",
        says: &[("title@L18:dot", Moves("title", "")), ("bad@L27-28:line", MayBeGone("bad"))],
        lines: &[Notch("reason", 27)],
        known_wrong_lines: &[Leads("text", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "rwlock_read_in_block",
        says: &[("now>speed@L8:arrow", Ends("speed", Shared))],
        lines: &[Usable("speed", 4, 13), Notch("change", 12), Notch("now", 8)],
        ..PROGRAM
    },
    Program {
        id: "rwlock_read_then_write",
        says: &[("settings@L6-8:line", NoChange("settings")), ("theme@L8:dot", Drops("theme"))],
        ..PROGRAM
    },
    Program {
        id: "rwlock_write_in_loop",
        says: &[("list@L11:dot", Moves("list", "drop")), ("names@L11:dot", Ends("names", Shared))],
        lines: &[Unusable("name", 10, 12), Unusable("list", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "sets_first_repeat",
        note: "repeated may hold a reference into words, which L18 moves",
        says: &[("words@L14-15:line", NoChange("words")), ("words@L18:dot", NoUse("words")), ("repeated@L18-19:line", NoUse("repeated"))],
        lines: &[Unusable("repeated", 18, 19)],
        ..PROGRAM
    },
    Program {
        id: "sets_insert_or_skip",
        says: &[("seen:name", MoveType("seen")), ("seen:name", MustBeMut("seen", 7)), ("unique:name", MustBeMut("unique", 11)), ("name:name", NotMut("name")), ("name@L7:dot", Ends("name", Shared)), ("name@L11:dot", Moves("name", "push"))],
        lines: &[Usable("name", 7, 8), Unusable("name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "sets_intersection",
        says: &[("mine@L6-7:line", NoChange("mine")), ("yours@L6-7:line", NoChange("yours")), ("both@L7-11:line", NoUse("both"))],
        ..PROGRAM
    },
    Program {
        id: "sets_remove_found",
        says: &[("open@L5:dot", Ends("open", Shared)), ("first@L6:dot", NoUse("first"))],
        lines: &[Usable("open", 5, 11), Unusable("first", 7, 9)],
        ..PROGRAM
    },
    Program {
        id: "sets_take",
        says: &[("tag@L7:dot", NoUse("tag")), ("copy@L12:dot", NoUse("copy"))],
        lines: &[Notch("removed", 11)],
        ..PROGRAM
    },
    Program {
        id: "shadow_arm_payload_twice",
        says: &[("value@L12-14:line", MayBeGone("value"))],
        lines: &[Notch("value₂", 8), NoNotch("value", 14)],
        ..PROGRAM
    },
    Program {
        id: "shadow_in_branch_else_returns",
        says: &[("title@L5:dot", Ends("title", Shared))],
        lines: &[Usable("title", 11, 14), Notch("title", 14)],
        ..PROGRAM
    },
    Program {
        id: "shadow_in_loop_value",
        note: "`total` has its value from L14 on; the borrow is from L3, the variable from L2",
        says: &[("line@L14-15:line", Lent("line from L2", Shared))],
        lines: &[Usable("part₂", 12, 13), Usable("total", 14, 15)],
        ..PROGRAM
    },
    Program {
        id: "shadow_inner_block",
        says: &[("name@L14-16:line", MayBeGone("name"))],
        lines: &[NoNotch("name", 16)],
        ..PROGRAM
    },
    Program {
        id: "shadow_moved_twice",
        says: &[("line@L6:dot", NoUse("line")), ("s@L2:dot", NoUse("s"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_parse_guess",
        note: "garbled name of the shadowed guess",
        says: &[("guess@L14:dot", Drops("guess")), ("guess@L3-5:line", Lent("guess from L2", Shared))],
        ..PROGRAM
    },
    Program {
        id: "shadow_scopes",
        says: &[("price@L4:dot", Ends("price", Shared))],
        lines: &[Usable("price", 2, 3), Notch("price", 16)],
        ..PROGRAM
    },
    Program {
        id: "slices_array_of_strings",
        says: &[
            ("names:name", MoveType("names")),
            ("names:name", NotMut("names")),
            ("a:name", CopyType("a")),
            ("pair@L12-14:line", NoUse("pair")),
            ("pair@L12-14:line", Gone("pair.0")),
            ("pair@L12-14:line", StillUsable("pair.1")),
            ("names@L7-14:line", NoUse("names")),
        ],
        lines: &[Unusable("first", 9, 14), Unusable("last", 9, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_bubble_sort",
        says: &[("names@L7:dot", Borrows("*names", Mutable)), ("names@L20:dot", Ends("names", Mutable))],
        lines: &[Usable("names", 19, 22), Notch("names", 22)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_best_week",
        note: "the borrow that ends on L11 is one an earlier pass left in `best`; `sum` gets the iterator; the dot on L14 has no line and no text",
        says: &[("steps:name", MoveType("steps")), ("steps:name", MustBeMut("steps", 17)), ("best:name", CopyType("best")), ("best:name", MustBeMut("best", 13)), ("week:name", NotMut("week")), ("steps@L16:dot", Ends("steps", Shared))],
        denies: &[("week@L11:dot", Ends("*week", Shared))],
        // Right: "sum takes ownership of the iterator", and which pass's `week` is meant.
        lines: &[Usable("steps", 2, 19), NoLooseDot("week", 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_keep_last",
        note: "`last` still borrows from `codes`; after drop(codes) a read of `last` is E0505",
        says: &[("codes@L4-5:line", NoChange("codes")), ("last@L9-11:line", NoUse("last"))],
        lines: &[Unusable("codes", 10, 11), Unusable("last", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_mut_rows",
        says: &[("pixels@L11:dot", Ends("pixels", Mutable)), ("row@L6-7:line", NoUse("row"))],
        lines: &[Unusable("pixels", 4, 11), Usable("pixels", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_rows",
        note: "`rows` holds slices of `letters`: after drop(letters) a read of `rows` is E0505",
        says: &[("letters@L4-5:line", Lent("letters", Shared)), ("letters@L13:dot", NoUse("letters"))],
        lines: &[Unusable("letters", 13, 14), Unusable("rows", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_totals",
        says: &[("rain@L4-6:line", NoChange("rain"))],
        lines: &[Usable("rain", 4, 5), Usable("total", 8, 9), Notch("rain", 12)],
        ..PROGRAM
    },
    Program {
        id: "slices_chunks_windows",
        note: "data is used after the loop",
        says: &[("data@L3-4:line", NoUse("data")), ("data@L5:dot", Sometimes(&Ends("data", Mutable))), ("data@L10-12:line", NoChange("data"))],
        lines: &[NoStop("data", 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_command_patterns",
        note: "`log` is used on L5 and L6 on another outcome; the text doesn't say which it means",
        says: &[("new@L6:dot", Ends("*new", Shared)), ("log@L3:dot", Anything)],
        lines: &[Usable("log", 14, 18), Notch("log", 18)],
        ..PROGRAM
    },
    Program {
        id: "slices_copy_row_up",
        note: "`last` borrows `*below` to L10, on every pass, so `below` can't be borrowed mutably",
        says: &[("rows@L11:dot", Ends("rows", Mutable)), ("last@L10:dot", Ends("*last", Shared))],
        // Right: "While the immutable reborrow from L5 lasts, you can't change *below through below."
        lines: &[Unusable("rows", 4, 11), Usable("rows", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_double_ends",
        note: "while `first` and `last` are used, a read of `values` is E0502",
        says: &[("values@L2-3:line", NoUse("values")), ("scores@L12:dot", Ends("scores", Mutable))],
        lines: &[Unusable("values", 2, 3), Unusable("values", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_get_disjoint_swap",
        says: &[("lamps:name", MoveType("lamps")), ("lamps:name", MustBeMut("lamps", 14)), ("a:name", CopyType("a")), ("a:name", NotMut("a")), ("left:name", HoldsMutRef("left")), ("kept@L8:dot", Copies("kept", "")), ("lamps@L14:dot", Ends("lamps", Mutable))],
        lines: &[Unusable("lamps", 5, 8), Usable("lamps", 13, 17)],
        ..PROGRAM
    },
    Program {
        id: "slices_largest_ref",
        says: &[("list:name", CopyType("list")), ("list:name", NotMut("list")), ("best:name", MustBeMut("best", 5)), ("numbers:name", MoveType("numbers")), ("numbers:name", MustBeMut("numbers", 16)), ("numbers@L17-18:line", NoChange("numbers"))],
        lines: &[Usable("numbers", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "slices_pattern_ends_or_else",
        lines: &[Unusable("queue", 4, 7), Usable("queue", 8, 13), Arrow("queue", "last", 4)],
        ..PROGRAM
    },
    Program {
        id: "slices_pattern_ends_smallest",
        note: "the pattern borrows both elements, but only `first` gets an arrow",
        says: &[("names@L3-4:line", Lent("names", Mutable))],
        // Right: an arrow like that of `first`.
        lines: &[Unusable("names", 3, 4), Usable("names", 4, 6), Arrow("names", "last", 3)],
        ..PROGRAM
    },
    Program {
        id: "slices_pattern_swap_ends",
        note: "the pattern borrows both elements, but only `first` gets an arrow; learners don't know the \"temporary reference\"",
        says: &[("names:name", MoveType("names")), ("names:name", MustBeMut("names", 3)), ("shortest:name", CopyType("shortest")), ("shortest:name", NotMut("shortest")), ("first:name", MoveType("first")), ("first:name", HoldsMutRef("first")), ("c@L13:dot", Moves("c", "drop"))],
        // Right: "last now holds a mutable reference", with an arrow like that of `first`.
        lines: &[Unusable("names", 8, 10), Unusable("names", 11, 14), Arrow("names", "last", 8)],
        ..PROGRAM
    },
    Program {
        id: "slices_patterns",
        says: &[("first@L5:dot", Gets("first")), ("words@L11:dot", Ends("words", Shared))],
        lines: &[Notch("words", 15)],
        ..PROGRAM
    },
    Program {
        id: "slices_return_mut_param",
        note: "rustc accepts a write to `values[0]` on L5",
        // Right: a filled line.
        lines: &[Usable("kept", 5, 8), Solid("values", 4, 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_sort_rest_behind_first",
        lines: &[Unusable("line", 6, 10), Usable("line", 15, 21)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_at_mut",
        says: &[("scores@L3:dot", Borrows("scores", Mutable)), ("scores@L8:dot", Ends("scores", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "slices_split_at_mut_swap_ends",
        says: &[("back@L7-8:line", NoUse("*back"))],
        lines: &[Unusable("names", 6, 8), Usable("names", 15, 17)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_at_mut_until_break",
        says: &[("totals@L4-5:line", Lent("totals", Mutable)), ("totals@L11:dot", Ends("totals", Mutable))],
        lines: &[Unusable("totals", 3, 11), Usable("totals", 11, 14)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_first_let_else",
        note: "a variable keeps its spelling: `argument` is not `Argument`",
        says: &[("words@L6-7:line", NoChange("words")), ("words@L10:dot", Moves("words", "drop"))],
        lines: &[Unusable("command", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "slices_split_first_mut",
        says: &[("rest@L3:dot", NoUse("rest")), ("values@L2-3:line", NoUse("*values")), ("values@L6:dot", Ends("*values", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "slices_split_first_recursion",
        says: &[("rest@L3:dot", Gets("rest"))],
        lines: &[Usable("numbers", 9, 10), Notch("numbers", 11)],
        ..PROGRAM
    },
    Program {
        id: "slices_squeeze_repeats",
        note: "rustc accepts a write to `values[0]` on L5",
        says: &[("values:name", MoveType("values")), ("values:name", MustBeMut("values", 17)), ("kept:name", CopyType("kept")), ("kept:name", MustBeMut("kept", 9)), ("i:name", NotMut("i")), ("values@L18:dot", Ends("values", Mutable))],
        // Right: a filled line.
        lines: &[Unusable("values", 17, 18), Usable("values", 18, 21), Solid("values", 4, 6)],
        ..PROGRAM
    },
    Program {
        id: "slices_sum_recursive",
        says: &[("boxed@L15:dot", Ends("*boxed", Shared))],
        lines: &[Unusable("numbers", 14, 16), Usable("numbers", 11, 14), Notch("boxed", 16)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_count_rises",
        says: &[("steepest@L19-21:line", NoUse("steepest"))],
        lines: &[Usable("rises", 2, 3), Usable("depths", 13, 20), Unusable("steepest", 20, 21)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_deepest_fall",
        note: "the borrow that ends is one an earlier pass left in `deepest`; no line for the failed guard",
        says: &[("prices@L16:dot", Ends("prices", Shared)), ("deepest@L13:dot", Gets("deepest"))],
        denies: &[("pair@L11:dot", Ends("*pair", Shared))],
        // Right: which pass's `pair` is meant.
        lines: &[Usable("falls", 3, 19)],
        known_wrong_lines: &[Forks("deepest", 11, 12), Forks("pair", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_first_drop",
        says: &[("temps:name", MoveType("temps")), ("temps:name", MustBeMut("temps", 16)), ("margin:name", CopyType("margin")), ("margin:name", NotMut("margin")), ("temps@L13-14:line", Lent("temps from L13", Shared))],
        lines: &[Usable("temps", 15, 18), Notch("temps", 18)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_return",
        says: &[("numbers@L12:dot", Ends("numbers", Shared)), ("numbers@L13:dot", Moves("numbers", "drop"))],
        lines: &[Unusable("numbers", 13, 14), Usable("numbers", 15, 16)],
        ..PROGRAM
    },
    Program {
        id: "slices_windows_until_drop",
        note: "`heights` is used after the loop, so its line must not end at the `break`",
        says: &[("heights@L4-5:line", NoChange("heights"))],
        lines: &[Usable("heights", 4, 5), NoStop("climbs", 6), NoStop("heights", 6)],
        ..PROGRAM
    },
    Program {
        id: "strings_build_and_view",
        says: &[("words@L9:dot", Ends("words", Shared)), ("line@L10-11:line", NoChange("line"))],
        lines: &[Usable("line", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "strings_build_beside_then_assign",
        note: "the borrow that ends there is one an earlier pass left behind; this pass's `word` is still used below",
        says: &[("line:name", MoveType("line")), ("line:name", MustBeMut("line", 16)), ("short:name", MustBeMut("short", 11)), ("previous:name", CopyType("previous")), ("word:name", NotMut("word")), ("short@L16:dot", Moves("short", ""))],
        denies: &[("word@L9:dot", Ends("*word", Shared))],
        // Right: which pass's `word` is meant.
        lines: &[Notch("line", 16), Usable("line", 3, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_capitalize",
        says: &[("words@L16-19:line", Lent("words", Shared)), ("out@L8:dot", NoUse("out"))],
        lines: &[Usable("words", 16, 21), Notch("title", 21)],
        ..PROGRAM
    },
    Program {
        id: "strings_char_indices",
        says: &[("tail@L14:dot", Gets("tail")), ("word@L16-17:line", NoChange("word"))],
        ..PROGRAM
    },
    Program {
        id: "strings_char_indices_break",
        note: "`text` is used after the loop, so its line must not end at the `break`",
        says: &[("text@L4-5:line", NoChange("text")), ("i>split@L6:arrow", Copies("i", ""))],
        lines: &[NoStop("split", 7), NoStop("text", 7)],
        ..PROGRAM
    },
    Program {
        id: "strings_char_indices_return",
        says: &[("text:name", CopyType("text")), ("text:name", NotMut("text")), ("room:name", MoveType("room")), ("i>caller@L4:arrow", Copies("i", ""))],
        lines: &[Usable("text", 2, 3), Usable("room", 12, 13), Notch("room", 14)],
        ..PROGRAM
    },
    Program {
        id: "strings_collect_words",
        note: "the closure returns and finishes here, not main",
        says: &[("text@L3-8:line", NoChange("text")), ("words@L8-11:line", NoUse("words")), ("to_string>caller@L8:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "strings_concat_plus",
        note: "the closure returns next's result, not main; nothing is shadowed",
        says: &[("first:name", MoveType("first")), ("first:name", NotMut("first")), ("w:name", CopyType("w")), ("first@L4:dot", NoUse("first")), ("next>caller@L6:arrow", Anything)],
        lines: &[Unusable("full", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "strings_count_runs",
        says: &[("letters@L8:dot", Moves("letters", "")), ("result@L5:dot", Moves("result", ""))],
        lines: &[Unusable("letters", 8, 19), Usable("last", 6, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_first_word",
        says: &[("s:name", CopyType("s")), ("s:name", NotMut("s")), ("sentence:name", MoveType("sentence")), ("sentence:name", MustBeMut("sentence", 15)), ("sentence@L13-14:line", Lent("sentence", Shared))],
        lines: &[Unusable("word", 15, 17), Usable("sentence", 13, 17), Notch("sentence", 17)],
        ..PROGRAM
    },
    Program {
        id: "strings_first_word_match",
        says: &[("line@L10-12:line", NoChange("line"))],
        lines: &[Usable("line", 13, 14), Notch("line", 16)],
        ..PROGRAM
    },
    Program {
        id: "strings_get_mut_range",
        says: &[("name@L2-3:line", NoUse("*name")), ("name@L3:dot", Ends("*name", Mutable)), ("names@L10-12:line", NoUse("names"))],
        ..PROGRAM
    },
    Program {
        id: "strings_heading_then_insert",
        note: "one end of the borrow, told twice, as the checker's work and not as Rust's rule",
        says: &[("page@L3:dot", Ends("page", Shared)), ("page@L13:dot", Borrows("page", Mutable))],
        // Right: "… the immutable borrow of page ends when the call in println! returns."
        lines: &[Notch("page", 10), Usable("page", 12, 15)],
        ..PROGRAM
    },
    Program {
        id: "strings_join_with_and",
        note: "`enumerate` gets the iterator that `iter` returned; there is no result \"for *names\"",
        says: &[("result@L11:dot", Moves("result", "")), ("names@L17:dot", Borrows("names", Mutable))],
        // Right: "enumerate takes ownership of the iterator."
        lines: &[Usable("names", 15, 20), Notch("all", 20)],
        ..PROGRAM
    },
    Program {
        id: "strings_lines_then_move",
        says: &[("lines@L6:dot", Moves("lines", "last"))],
        lines: &[Usable("letter", 3, 10), Unusable("letter", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "strings_longest_line",
        says: &[("text:name", MoveType("text")), ("text:name", NotMut("text")), ("longest:name", CopyType("longest")), ("longest:name", MustBeMut("longest", 9)), ("text@L4-5:line", NoChange("text")), ("text@L6-7:line", NoChange("text")), ("text@L13:dot", Moves("text", "into_bytes"))],
        ..PROGRAM
    },
    Program {
        id: "strings_longest_word",
        says: &[("word:name", CopyType("word")), ("word:name", NotMut("word")), ("owned:name", MoveType("owned")), ("word@L4:dot", Ends("*word", Shared))],
        lines: &[Usable("best", 7, 9), Unusable("text", 17, 19), Unusable("best", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "strings_markdown_line",
        says: &[("page@L20:dot", Ends("page", Shared))],
        lines: &[Usable("page", 16, 22), Unusable("html", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "strings_pig_latin",
        says: &[("phrase@L16-18:line", Lent("phrase", Shared))],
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
        says: &[("line:name", MoveType("line")), ("line:name", NotMut("line")), ("previous:name", CopyType("previous")), ("previous:name", MustBeMut("previous", 9)), ("previous@L9:dot", Gets("previous"))],
        denies: &[("word@L7:dot", Ends("*word", Shared))],
        // Right: which pass's `word` is meant.
        lines: &[Usable("line", 2, 11)],
        ..PROGRAM
    },
    Program {
        id: "strings_replace_in_loop",
        says: &[("comment@L14:dot", Borrows("comment", Mutable))],
        lines: &[Notch("comment", 8), Notch("stars", 10)],
        ..PROGRAM
    },
    Program {
        id: "strings_rest_after_comma",
        says: &[("fields@L11-13:line", NoUse("fields")), ("line@L11:dot", Ends("line", Shared))],
        lines: &[Unusable("line", 12, 13), Usable("rest", 4, 10)],
        ..PROGRAM
    },
    Program {
        id: "strings_return_local_owned",
        says: &[("text@L10:dot", Moves("text", "")), ("text@L8:dot", Drops("text"))],
        lines: &[Notch("text", 8), Usable("name", 14, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_reuse_line_buffer",
        says: &[("buffer@L8:dot", Sometimes(&Ends("buffer", Shared)))],
        lines: &[Usable("buffer", 11, 17), Notch("buffer", 17)],
        ..PROGRAM
    },
    Program {
        id: "strings_split_once",
        says: &[("line@L10-11:line", NoChange("line")), ("line@L14:dot", NoUse("line")), ("pair@L12-16:line", NoUse("pair"))],
        ..PROGRAM
    },
    Program {
        id: "strings_split_unit",
        says: &[("size@L17:dot", Drops("size"))],
        lines: &[Notch("size", 17), Unusable("doubled", 17, 19)],
        ..PROGRAM
    },
    Program {
        id: "strings_trim_shadow",
        note: "garbled name of the shadowed input",
        says: &[("raw@L15:dot", NoUse("raw")), ("input@L4:dot", Drops("input")), ("input@L2-3:line", Lent("input from L1", Shared))],
        ..PROGRAM
    },
    Program {
        id: "strings_trim_through_mut",
        says: &[("line@L11-13:line", NoUse("line"))],
        lines: &[Usable("input", 2, 5), Unusable("answer", 16, 18)],
        ..PROGRAM
    },
    Program {
        id: "strings_wrap_lines",
        says: &[("width:name", CopyType("width")), ("width:name", NotMut("width")), ("line:name", MoveType("line")), ("line:name", MustBeMut("line", 7)), ("line@L6:dot", NoUse("line")), ("line@L6:dot", Moves("line", "push")), ("line@L7:dot", Gets("line"))],
        lines: &[Usable("lines", 18, 23), NoNotch("line", 7)],
        ..PROGRAM
    },
    Program {
        id: "structs_clone_title_then_push",
        says: &[("title@L18-19:line", MayBeGone("title")), ("book@L14:dot", Moves("book", "push"))],
        lines: &[Notch("thickest", 17), Unusable("book", 14, 19)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_array",
        note: "both fields are built there from constants; nothing is copied",
        lines: &[Usable("board", 6, 8), NoNotch("board", 8)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_borrow_until_break",
        note: "the borrow of `hero.health` ends only on the way that leaves early, so that way needs a lane of its own",
        says: &[("hero.health@L11:dot", Ends("hero.health", Mutable)), ("hero.health@L11:dot", Gets("hero.health"))],
        // Right: split at the `if`, as the line of `hero.health` does.
        lines: &[Unusable("hero", 8, 11), Usable("hero.bag", 7, 17)],
        known_wrong_lines: &[OtherLane("hero", 12, 15)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_borrow_until_return",
        note: "the borrow of `hero.health` ends only on the way that leaves early, so that way needs a lane of its own",
        says: &[("hero.health@L10:dot", Ends("hero.health", Mutable)), ("hero.health@L10:dot", Gets("hero.health"))],
        // Right: split at the `if`, as the line of `hero.health` does.
        lines: &[OtherLane("hero.health", 10, 14), Unusable("hero", 8, 10), Notch("hero", 12), OtherLane("hero", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_read_until_break",
        note: "the borrow of `hero.health` ends only on the way that leaves early, so that way needs a lane of its own; here the line of the field doesn't split either",
        says: &[("hero.health@L11:dot", Ends("hero.health", Shared))],
        // Right: both split at the `if`.
        lines: &[Usable("hero.bag", 7, 19)],
        known_wrong_lines: &[OtherLane("hero", 13, 16), OtherLane("hero.health", 13, 16)],
        ..PROGRAM
    },
    Program {
        id: "structs_field_some_ref",
        note: "the field is built from a fresh reference; nothing is copied",
        lines: &[Usable("name", 6, 8), Notch("name", 8), NoNotch("cars", 8)],
        ..PROGRAM
    },
    Program {
        id: "structs_parser_owns_text",
        note: "`word` borrows `self.text` to L10: rustc rejects `&mut *self` on L9 (E0502)",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.text:name", CantMoveOut("self.text")), ("self.errors:name", CopyType("self.errors")), ("place:name", NotMut("place")), ("text:name", MoveType("text")), ("parser:name", MustBeMut("parser", 25)), ("self.text@L10:dot", Ends("self.text", Shared))],
        // Right: "While the immutable reborrow from L9 lasts, you can't assign to self.text through self."
        lines: &[Unusable("text", 23, 27), Usable("self.errors", 8, 17)],
        ..PROGRAM
    },
    Program {
        id: "structs_read_entry_before_push",
        says: &[("diary:name", MoveType("diary")), ("diary:name", MustBeMut("diary", 17)), ("diary.entries:name", CantMoveOut("diary.entries")), ("text:name", CopyType("text")), ("text:name", NotMut("text")), ("diary.entries@L8:dot", Ends("diary.entries", Shared)), ("diary.entries@L11:dot", Borrows("diary.entries", Mutable))],
        lines: &[Usable("diary.entries", 6, 13), Usable("diary", 16, 20)],
        ..PROGRAM
    },
    Program {
        id: "structs_score_while_reading_questions",
        says: &[("quiz.score@L18:dot", Gets("quiz.score")), ("quiz.questions@L16-17:line", Lent("quiz.questions from L16", Shared))],
        lines: &[Usable("quiz.score", 16, 25), Unusable("sum", 14, 25)],
        ..PROGRAM
    },
    Program {
        id: "structs_two_fields_loop_break",
        note: "\"it\" can mean `hero` or `hero.health`; the line of `hero` doesn't split at the `if` on L12 (stated in `structs_field_borrow_until_break`)",
        says: &[
            ("health:name", MoveType("health")),
            ("health:name", HoldsMutRef("health")),
            ("item:name", MoveType("item")),
            ("item:name", NotMut("item")),
            ("hero:name", MustBeMut("hero", 9)),
            ("hero.health:name", CopyType("hero.health")),
            ("hero.health@L13:dot", Ends("hero.health", Mutable)),
            ("hero.health@L13:dot", Gets("hero.health")),
            ("hero.bag@L12:dot", Ends("hero.bag", Mutable)),
        ],
        denies: &[("hero@L15-17:line", Lent("hero.health", Mutable))],
        // Right: "…, you can't use hero as a whole."
        lines: &[Usable("hero", 17, 19), Unusable("hero.health", 9, 11)],
        ..PROGRAM
    },
    Program {
        id: "temps_bind_the_line",
        says: &[("line:name", MoveType("line")), ("line:name", NotMut("line")), ("colour:name", CopyType("colour")), ("lower@L12:dot", Ends("lower", Shared))],
        lines: &[Usable("lower", 4, 13), Usable("line", 3, 13)],
        ..PROGRAM
    },
    Program {
        id: "temps_bind_the_list",
        says: &[("rows@L14:dot", Ends("rows", Shared)), ("rows@L10:dot", Drops("rows"))],
        lines: &[Notch("rows", 10), Usable("rows", 12, 17)],
        // The fn mark of a returned value has no data-rv-to.
        ..PROGRAM
    },
    Program {
        id: "temps_builder_in_two_steps",
        says: &[("query@L19:dot", Borrows("query", Mutable)), ("query.parts@L22:dot", Ends("query", Mutable))],
        lines: &[Usable("query", 18, 25)],
        ..PROGRAM
    },
    Program {
        id: "temps_extended_by_let",
        note: "the id has a space in it",
        lines: &[Notch("lines", 16)],
        says: &[("lines@L15:dot", Ends("lines", Shared))],
        ..PROGRAM
    },
    Program {
        id: "temps_in_statement",
        says: &[("name@L3-6:line", NoChange("name")), ("name@L6-7:line", NoChange("name")), ("name@L9:dot", NoUse("name"))],
        ..PROGRAM
    },
    Program {
        id: "threads_arc_clone_loop",
        says: &[("menu:name", MoveType("menu")), ("menu:name", NotMut("menu")), ("waiters:name", MustBeMut("waiters", 9)), ("table:name", CopyType("table")), ("menu@L8:dot", Ends("menu", Shared))],
        lines: &[Unusable("copy", 11, 12), Unusable("waiters", 13, 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_arc_mutex",
        note: "an Arc: \"Its Arc is dropped.\"",
        says: &[("handles:name", MoveType("handles")), ("handles:name", MustBeMut("handles", 13)), ("handle:name", NotMut("handle")), ("num:name", MustBeMut("num", 11)), ("handle@L13:dot", NoUse("handle")), ("handles@L15:dot", NoUse("handles"))],
        ..PROGRAM
    },
    Program {
        id: "threads_arc_try_unwrap",
        says: &[("log@L14:dot", NoUse("log")), ("log@L14:dot", Moves("log", "Arc::try_unwrap"))],
        ..PROGRAM
    },
    Program {
        id: "threads_channel",
        says: &[("owned@L9:dot", NoUse("owned")), ("word@L14:dot", NoUse("word")), ("handle@L16:dot", NoUse("handle"))],
        ..PROGRAM
    },
    Program {
        id: "threads_channel_basic",
        says: &[("tx@L7:dot", NoUse("tx")), ("rx@L11:dot", Ends("rx", Shared))],
        lines: &[Unusable("tx", 10, 14), Unusable("greeting", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_channel_loop",
        says: &[("sender@L6:dot", Moves("sender", "")), ("receiver@L11:dot", Moves("receiver", ""))],
        lines: &[Unusable("sender", 10, 11), Unusable("receiver", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "threads_channel_moves_text",
        says: &[("note@L6:dot", Moves("note", "send"))],
        lines: &[Unusable("note", 9, 14), Unusable("sender", 10, 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_clone_before_move",
        says: &[("for_thread@L7:dot", NoUse("for_thread")), ("handle@L10-12:line", MayBeGone("handle"))],
        lines: &[NoNotch("handle", 12), Usable("message", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "threads_clone_for_thread",
        says: &[("worker@L12:dot", Moves("worker", "join"))],
        lines: &[Usable("title", 5, 16), Unusable("for_thread", 10, 16)],
        ..PROGRAM
    },
    Program {
        id: "threads_give_data_back",
        note: "`unwrap` gets the Result that `join` returned; there is no result \"for handle\"",
        says: &[("scores@L6:dot", Moves("scores", ""))],
        // Right: "unwrap takes ownership of join's result."
        lines: &[Unusable("scores", 10, 12), Notch("scores₂", 14)],
        ..PROGRAM
    },
    Program {
        id: "threads_job_parameter",
        says: &[("essay@L14:dot", Moves("essay", ""))],
        lines: &[Unusable("essay", 14, 19), Usable("title", 13, 19)],
        ..PROGRAM
    },
    Program {
        id: "threads_join_all",
        says: &[("names@L6:dot", NoUse("names")), ("name@L7:dot", NoUse("name")), ("handles@L14:dot", NoUse("handles"))],
        ..PROGRAM
    },
    Program {
        id: "threads_join_results",
        says: &[("parts@L6:dot", NoUse("parts")), ("handles@L11:dot", NoUse("handles"))],
        lines: &[Unusable("parts", 6, 18), Unusable("handle", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "threads_many_producers",
        says: &[("rx@L15:dot", NoUse("rx"))],
        lines: &[Unusable("tx", 13, 20), Unusable("rx", 15, 20)],
        ..PROGRAM
    },
    Program {
        id: "threads_maybe_background",
        note: "the closure's end is marked in the middle column, though `notes` runs in the branch's lane; `unwrap` gets the Result that `join` returned",
        says: &[("notes@L6:dot", Moves("notes", ""))],
        // Right: in the lane of L6 and L7.
        lines: &[Notch("notes", 16), Notch("note", 9)],
        known_wrong_lines: &[SameLane("notes", 6, 10)],
        ..PROGRAM
    },
    Program {
        id: "threads_move_in_branch",
        says: &[("letter@L7:dot", Moves("letter", "")), ("courier@L8:dot", Moves("courier", "join"))],
        lines: &[Unusable("letter", 7, 9), Usable("letter", 10, 11)],
        ..PROGRAM
    },
    Program {
        id: "threads_move_vec",
        says: &[("numbers@L6:dot", NoUse("numbers")), ("handle@L13:dot", NoUse("handle"))],
        lines: &[Notch("label", 17)],
        ..PROGRAM
    },
    Program {
        id: "threads_return_from_closure",
        note: "the second loop runs after the first; nothing waits for \"another\" iterator in each pass; `unwrap` gets the Result that `join` returned",
        says: &[("job@L8:dot", Moves("job", ""))],
        // Right: "On each pass, …", and "unwrap takes ownership of join's result."
        lines: &[Unusable("workers", 17, 21), Usable("letters", 16, 21)],
        ..PROGRAM
    },
    Program {
        id: "threads_rwlock_config",
        note: "`config` is an Arc; only the last owner drops the RwLock",
        says: &[("config@L12-14:line", NoChange("config")), ("reader@L7:dot", NoUse("reader"))],
        lines: &[Unusable("reader", 10, 18)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_finds_winner",
        note: "the inner closure's variables are printed over the lines of `tickets` and `winner`",
        says: &[("tickets:name", MoveType("tickets")), ("tickets:name", NotMut("tickets")), ("lucky:name", CopyType("lucky")), ("winner:name", MustBeMut("winner", 7)), ("winner@L16:dot", Ends("winner", Mutable)), ("tickets@L16:dot", Ends("tickets", Shared))],
        // Right: the inner closure's variables have columns of their own.
        lines: &[Usable("winner", 16, 21), Usable("tickets", 7, 16), HeaderClear("index"), HeaderClear("ticket")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_in_loop",
        says: &[("words@L9:dot", Ends("words", Shared))],
        lines: &[Usable("words", 9, 12), Usable("total", 9, 11), Notch("words", 13)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_loop_and_count",
        note: "the inner closure's variable `room` is printed over the line of `rooms`",
        says: &[("rooms@L14:dot", Ends("rooms", Shared))],
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("rooms", 5, 17), HeaderClear("room")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_move_in_loop",
        says: &[("greeting@L12:dot", Ends("greeting", Shared)), ("greeting@L13:dot", Moves("greeting", "push"))],
        lines: &[Usable("cities", 6, 15), Unusable("greeting", 13, 15)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_mutates",
        says: &[("numbers@L8:dot", Ends("numbers", Mutable)), ("numbers@L6:dot", Borrows("numbers", Mutable))],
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
        says: &[("prices@L12:dot", Ends("prices", Shared)), ("worker@L11:dot", Moves("worker", "join"))],
        // Right: the inner closure has a column of its own.
        lines: &[Usable("prices", 4, 14), Usable("discount", 5, 14), Clear("worker", 11), HeaderClear("worker")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_two_fields",
        says: &[
            ("report.lines@L14:dot", Ends("report.lines", Mutable)),
            ("report@L16-18:line", NoUse("report")),
            ("report@L16-18:line", Gone("report.title")),
            ("report@L16-18:line", StillUsable("report.lines")),
        ],
        lines: &[Notch("report.lines", 18)],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_two_halves",
        note: "true, but \"unique borrow\" is not a term learners know; `n` is printed over the line of `numbers`",
        says: &[("numbers@L14:dot", Ends("numbers", Mutable))],
        // Right: "The closure borrows *left mutably."
        lines: &[Unusable("numbers", 6, 14), Usable("numbers", 14, 17), HeaderClear("n")],
        ..PROGRAM
    },
    Program {
        id: "threads_scope_two_readers",
        lines: &[Notch("scores", 18), Usable("scores", 16, 17)],
        ..PROGRAM
    },
    Program {
        id: "threads_take_join_handle",
        says: &[("worker@L21:dot", Ends("worker", Mutable))],
        lines: &[Unusable("handle", 19, 22), Usable("worker", 20, 21), Notch("worker", 22)],
        ..PROGRAM
    },
    Program {
        id: "threads_try_recv",
        says: &[("job@L6:dot", Moves("job", "send")), ("rx@L11:dot", Ends("rx", Either))],
        lines: &[Unusable("job", 8, 9), Unusable("tx", 9, 18)],
        ..PROGRAM
    },
    Program {
        id: "vecs_append_extend",
        says: &[("extra@L7:dot", NoUse("extra")), ("more@L5:dot", Ends("more", Mutable))],
        lines: &[Usable("more", 5, 6), Notch("more", 11)],
        ..PROGRAM
    },
    Program {
        id: "vecs_choose_list_to_push",
        says: &[("done:name", MoveType("done")), ("done:name", MustBeMut("done", 7)), ("later:name", MustBeMut("later", 9)), ("tasks:name", NotMut("tasks")), ("list:name", MoveType("list")), ("list:name", HoldsMutRef("list")), ("done@L10-11:line", Lent("done", Mutable)), ("tasks@L5:dot", NoUse("tasks"))],
        lines: &[Unusable("task", 11, 12), Notch("done", 14)],
        ..PROGRAM
    },
    Program {
        id: "vecs_clone_out_of_index",
        says: &[("names@L6:dot", Ends("*names", Shared)), ("name@L8:dot", Moves("name", ""))],
        lines: &[Usable("names", 12, 16), Notch("names", 16)],
        ..PROGRAM
    },
    Program {
        id: "vecs_collect_then_extend",
        says: &[("tasks@L9:dot", Ends("tasks", Shared)), ("extra@L10:dot", Moves("extra", "extend"))],
        lines: &[Usable("tasks", 3, 12), Unusable("extra", 10, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_copy_last_then_push",
        says: &[("last@L5:dot", Gets("last")), ("readings@L10:dot", Borrows("readings", Mutable))],
        lines: &[Usable("readings", 3, 14), Usable("last", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_dedup_each_row",
        says: &[("rows@L3-5:line", NoUse("rows")), ("row@L4:dot", Borrows("*row", Mutable))],
        lines: &[Unusable("rows", 3, 6), Usable("rows", 8, 9)],
        ..PROGRAM
    },
    Program {
        id: "vecs_dedup_in_branch",
        says: &[("visits:name", MoveType("visits")), ("visits:name", MustBeMut("visits", 5)), ("before:name", CopyType("before")), ("before:name", NotMut("before")), ("visits@L5:dot", Borrows("visits", Mutable))],
        lines: &[Usable("visits", 5, 8), Usable("before", 5, 6), Notch("visits", 9)],
        ..PROGRAM
    },
    Program {
        id: "vecs_finish_first_match",
        lines: &[Unusable("task", 25, 30), Usable("board", 26, 30), Notch("found", 30)],
        ..PROGRAM
    },
    Program {
        id: "vecs_first_mut_returned",
        note: "the line of values is missing on L6-7",
        says: &[("values:name", MoveType("values")), ("values:name", MustBeMut("values", 12)), ("values@L12-14:line", NoUse("values"))],
        lines: &[Unusable("values", 5, 6), Unusable("values", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_grid_rows",
        says: &[("grid:name", MoveType("grid")), ("grid:name", MustBeMut("grid", 3)), ("cell:name", CopyType("cell")), ("cell:name", NotMut("cell")), ("grid@L4-6:line", NoUse("grid")), ("grid@L7-8:line", NoChange("grid")), ("grid@L12:dot", Ends("grid", Shared))],
        ..PROGRAM
    },
    Program {
        id: "vecs_insert_sorted",
        says: &[("scores@L4:dot", Ends("scores", Shared))],
        lines: &[Unusable("scores", 9, 10), Usable("scores", 2, 9)],
        ..PROGRAM
    },
    Program {
        id: "vecs_last_then_pop",
        says: &[("stack@L4-5:branch_line", Lent("stack from L4", Shared))],
        lines: &[Unusable("top", 9, 10), NoStop("stack", 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_last_then_push",
        says: &[("stack@L7-8:line", NoUse("stack"))],
        lines: &[Usable("stack", 5, 6)],
        ..PROGRAM
    },
    Program {
        id: "vecs_newtype_route",
        says: &[("sum:name", CopyType("sum")), ("sum:name", MustBeMut("sum", 7)), ("total:name", NotMut("total")), ("route:name", MoveType("route")), ("route:name", MustBeMut("route", 17)), ("route@L21-22:line", Lent("route", Shared)), ("route@L19:dot", Ends("route", Shared))],
        lines: &[Usable("route", 17, 20), Usable("route", 21, 22)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_and_push_back",
        says: &[("name@L6:dot", Moves("name", ""))],
        lines: &[Unusable("name", 6, 8), Notch("name", 10), NoNotch("name", 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_and_split",
        says: &[("text@L10-11:line", MayBeGone("text")), ("text@L11:dot", MayDrop("text")), ("text@L11:dot", Scope("text"))],
        lines: &[Usable("pending", 4, 5), Unusable("text", 9, 10)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_through_last_mut",
        note: "after jobs.pop() a read of `job.name` is E0499",
        says: &[("jobs@L10:dot", Ends("jobs", Mutable)), ("jobs@L11:dot", Borrows("jobs", Mutable))],
        lines: &[Notch("jobs", 15), Unusable("job.name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_through_shared",
        note: "after jobs.pop() a read of `job.name` is E0502",
        says: &[("jobs@L11:dot", Borrows("jobs", Mutable))],
        lines: &[Unusable("job.name", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_two_and_merge",
        says: &[("first@L9:dot", Moves("first", "push"))],
        lines: &[Notch("first", 6), NoNotch("first", 10), Notch("second", 10)],
        ..PROGRAM
    },
    Program {
        id: "vecs_pop_while_top_smaller",
        says: &[("stack@L5-6:line", Lent("stack from L5", Shared)), ("stack@L6:dot", Ends("stack", Shared))],
        lines: &[Usable("stack", 6, 14)],
        ..PROGRAM
    },
    Program {
        id: "vecs_position_remove",
        note: "the closure returns eq's result, not main; nothing is shadowed",
        says: &[("names@L3:dot", Ends("names", Shared)), ("gone@L9:dot", NoUse("gone")), ("eq>caller@L3:arrow", Anything)],
        ..PROGRAM
    },
    Program {
        id: "vecs_remember_the_index",
        note: "`map` gets the iterator that `split` returned; there is no result \"for **row\"",
        says: &[("best@L11:dot", Gets("best")), ("numbers@L8:dot", Ends("numbers", Shared))],
        // Right: "map takes ownership of the iterator."
        lines: &[Usable("rows", 3, 18), Notch("numbers", 13)],
        ..PROGRAM
    },
    Program {
        id: "vecs_retain_closure_rows",
        note: "the closure runs while retain borrows prices mutably, so prices can't be read there either",
        says: &[("removed@L12:dot", Ends("removed", Mutable))],
        lines: &[Usable("prices", 3, 5), Unusable("prices", 5, 12), Usable("prices", 12, 14)],
        ..PROGRAM
    },
    Program {
        id: "vecs_retain_first_seen",
        note: "the caption is right and the line is not: rustc rejects a read of `numbers` in the closure (E0502)",
        says: &[("seen@L10:dot", Ends("seen", Mutable))],
        // Right: drawn as mutably borrowed.
        lines: &[Usable("numbers", 10, 14), Unusable("numbers", 4, 10)],
        ..PROGRAM
    },
    Program {
        id: "vecs_retain_small",
        note: "inside the closure even a read of `prices` is E0502",
        says: &[("limit@L6:dot", Ends("limit", Shared)), ("prices@L6:dot", Ends("prices", Mutable))],
        lines: &[Usable("prices", 3, 4), Unusable("prices", 4, 6), Usable("prices", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_sort_by_wanted_order",
        note: "the inner closure's parameter `size` is printed over the line of `order`",
        // Right: the inner closure's header has a column of its own.
        lines: &[Usable("shirts", 6, 10), Notch("shirts", 10), HeaderClear("size")],
        ..PROGRAM
    },
    Program {
        id: "vecs_sort_counting_comparisons",
        says: &[("words@L4-7:line", Lent("words", Mutable)), ("comparisons@L7:dot", Ends("comparisons", Mutable))],
        lines: &[Usable("comparisons", 7, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_sort_then_let_else",
        says: &[("players:name", MoveType("players")), ("players:name", MustBeMut("players", 11)), ("best:name", CopyType("best")), ("best:name", NotMut("best")), ("best.name:name", CantMoveOut("best.name")), ("players@L12-13:line", NoChange("players")), ("players@L15:dot", Drops("players"))],
        lines: &[Notch("players", 15), Notch("players", 18)],
        ..PROGRAM
    },
    Program {
        id: "vecs_split_by_index",
        says: &[("planks@L6:dot", Ends("planks", Shared))],
        lines: &[Usable("planks", 3, 15), Usable("half", 9, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_stack_calculator",
        says: &[("stack@L5:dot", Drops("stack")), ("stack@L6:dot", Drops("stack"))],
        ..PROGRAM
    },
    Program {
        id: "vecs_swap_remove_loop",
        says: &[("numbers@L12:dot", Ends("numbers", Mutable))],
        lines: &[Usable("numbers", 6, 7)],
        ..PROGRAM
    },
    Program {
        id: "vecs_swap_remove_or_return",
        says: &[("cards@L5:dot", Borrows("cards", Mutable)), ("cards@L12:dot", Moves("cards", "pick"))],
        lines: &[Unusable("card", 7, 8), Unusable("cards", 12, 13)],
        ..PROGRAM
    },
    Program {
        id: "vecs_swap_remove_while",
        says: &[("teams@L6:dot", Borrows("teams", Mutable)), ("gone@L6:dot", Gets("gone"))],
        lines: &[Usable("teams", 6, 8), Usable("teams", 11, 12)],
        ..PROGRAM
    },
    Program {
        id: "vecs_take_field",
        says: &[("self:name", MoveType("self")), ("self:name", HoldsMutRef("self")), ("self.messages:name", CantMoveOut("self.messages")), ("self.read:name", CopyType("self.read")), ("messages:name", MoveType("messages")), ("messages:name", NotMut("messages")), ("inbox:name", MustBeMut("inbox", 16)), ("self.messages@L8:dot", Ends("self.messages", Mutable)), ("messages@L10:dot", NoUse("messages"))],
        ..PROGRAM
    },
    Program {
        id: "vecs_transfer_by_index",
        says: &[("accounts@L12:dot", Anything), ("accounts@L22:dot", Ends("accounts", Mutable))],
        lines: &[Usable("accounts", 21, 24)],
        ..PROGRAM
    },
];

fn corpus() -> Corpus {
    Corpus { name: "LEARNER", folder: "learner", programs: LEARNER.iter().collect() }
}

/// The table and the folder name the same programs, and every entry checks
/// something.
#[test]
fn learner_table_matches_the_folder() {
    let corpus = corpus();
    let mut problems = corpus.table_problems();
    problems.extend(corpus.files().difference(&corpus.ids()).map(|f| format!("{f}.rs has no entry")));
    assert!(problems.is_empty(), "LEARNER table:\n  {}", problems.join("\n  "));
}

#[test]
fn learner_corpus() {
    corpus().check_figures();
}
