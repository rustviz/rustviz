//! What the programs of `rustviz-plugin/tests/` were written for: facts that
//! a page has to tell somewhere (`says`) or nowhere (`denies`), kept from the
//! table of the old texts. A program whose marks are asked one by one stands
//! in `regressions/`.

mod common;

use common::facts::{Fact::*, How::*};
use common::figures::{Corpus, Program, PROGRAM};

const FIXTURES: &[Program] = &[
    Program {
        id: "adapter_loops_on_mut_1066",
        says: &[("", Borrows("self.b", Shared)), ("", Gets("b"))],
        ..PROGRAM
    },
    Program {
        id: "advanced_deref",
        says: &[("", Borrows("y", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "aggregate_alias_1657",
        denies: &[("", Moves("x", "aliased")), ("", Moves("b", "h"))],
        ..PROGRAM
    },
    Program {
        id: "aggregate_operand_loans_1657",
        says: &[("", Gets("h")), ("", Gets("r"))],
        denies: &[("", Moves("ptr", "fields.1"))],
        ..PROGRAM
    },
    Program {
        id: "aggregate_raw_coercion_1657",
        denies: &[("", Moves("source", "ptr"))],
        ..PROGRAM
    },
    Program {
        id: "aggregate_reborrow_1657",
        denies: &[
            ("", Moves("r", "h")), ("", Moves("s", "pair")), ("", Moves("m", "both")),
            ("", Moves("source", "ptr")),
        ],
        ..PROGRAM
    },
    Program {
        id: "aliasing1",
        says: &[
            ("", Gets("x")), ("", Gets("a")), ("", Borrows("x", Shared)), ("", Gets("b")),
            ("", Borrows("b", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "aliasing2",
        says: &[("", Ends("x", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "anonymous_call",
        says: &[("", Borrows("z", Mutable)), ("", Drops("z"))],
        ..PROGRAM
    },
    Program {
        id: "anonymous_copy2caller",
        says: &[("", Gets("x")), ("", Gets("z"))],
        ..PROGRAM
    },
    Program {
        id: "anonymous_copy_source",
        denies: &[("", Moves("c", "Some"))],
        ..PROGRAM
    },
    Program {
        id: "anonymous_fnparam",
        says: &[("", Gets("y")), ("", Gets("c")), ("", Copies("z", ""))],
        ..PROGRAM
    },
    Program {
        id: "approx_async_135",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "approx_loop_one_pass_853",
        says: &[("", Gets("w"))],
        ..PROGRAM
    },
    Program {
        id: "approx_method_chain_687",
        says: &[("", Borrows("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "arm_binding_value_1327",
        says: &[
            ("", Copies("x1", "")), ("", Copies("x2", "")), ("", Moves("x3", "r3")),
            ("", Ends("s3", Mutable)), ("", Copies("x4", "")), ("", Ends("s4", Shared)),
            ("", Copies("y6", "")),
        ],
        denies: &[("", Copies("x7", ""))],
        ..PROGRAM
    },
    Program {
        id: "arm_local_lender_outer_holder_1498",
        says: &[("", Drops("x2")), ("", Drops("s4"))],
        denies: &[("", NoUse("x2")), ("", NoUse("s4"))],
        ..PROGRAM
    },
    Program {
        id: "arm_ref_binding_value_1327",
        says: &[("", Ends("o1", Shared)), ("", Copies("x2", ""))],
        ..PROGRAM
    },
    Program {
        id: "arm_ref_handoff_1333",
        says: &[
            ("", Moves("x", "r")), ("", Scope("x")), ("", Moves("x2", "r2")),
            ("", Ends("s2", Mutable)), ("", Moves("y3", "r3")), ("", Scope("y3")),
        ],
        ..PROGRAM
    },
    Program {
        id: "array_elem_mut_ref_1319",
        denies: &[("", Borrows("k", Mutable)), ("", Borrows("k", Shared))],
        ..PROGRAM
    },
    Program {
        id: "array_literal_moves",
        says: &[
            ("", Moves("s", "a")), ("", Moves("t", "a")), ("", Copies("x", "")), ("", Gets("zeros")),
            ("", Moves("p", "ps")), ("", Drops("ps")),
        ],
        denies: &[("", Drops("s")), ("", Drops("p.name"))],
        ..PROGRAM
    },
    Program {
        id: "array_of_mut_refs_1330",
        says: &[("", Borrows("t", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "array_of_strings_drop",
        says: &[
            ("", Drops("names")), ("", Drops("moved")), ("", Drops("again")), ("", Moves("gone", "")),
        ],
        denies: &[("", Drops("first")), ("", Drops("second")), ("", Drops("nums"))],
        ..PROGRAM
    },
    Program {
        id: "arrow_hops_over_dots",
        says: &[("", Ends("x", Mutable)), ("", Copies("y", "")), ("", Moves("p", "q"))],
        ..PROGRAM
    },
    Program {
        id: "arrow_tail_off_source_dot",
        says: &[("", Moves("s", "t")), ("", Gets("b")), ("", Gets("c"))],
        ..PROGRAM
    },
    Program {
        id: "arrow_tracks_1300",
        says: &[("", Borrows("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "assert_call_dot",
        says: &[
            ("", Gets("n")), ("", Gets("m")), ("", Gets("r1")), ("", Borrows("n", Shared)),
            ("", Gets("r2")), ("", Borrows("m", Shared)), ("", Ends("n", Shared)),
            ("", Ends("m", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "assign_arm_ref_binding_1327",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "assign_block_reborrow_1486",
        says: &[("", Gets("v")), ("", Gets("v2")), ("", Gets("y"))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_holder_1455",
        says: &[("", Gets("v"))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_keeps_ref_1430",
        says: &[("", Ends("s", Mutable))],
        denies: &[("", Copies("best", ""))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_mut_ref_arms_1393",
        says: &[("", Gets("m")), ("", Ends("t", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_reborrow_arm_1431",
        says: &[("", Gets("m")), ("", Gets("n")), ("", Scope("w"))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_reborrow_holder_1482",
        says: &[("", Gets("v")), ("", Gets("w")), ("", Gets("v2")), ("", Scope("r2")), ("", Scope("r"))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_ref_1335",
        says: &[("", Scope("y")), ("", Ends("b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_ref_arms_1393",
        says: &[("", Ends("v", Shared))],
        denies: &[("", NoUse("r"))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_struct_fields_1483",
        denies: &[("", Copies("r", ""))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_value_1006",
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "assign_branch_vec_holder_1477",
        says: &[("", Gets("v")), ("", Gets("w")), ("", Gets("y"))],
        ..PROGRAM
    },
    Program {
        id: "assign_diverging_rhs_1142",
        says: &[("", Drops("b")), ("", Drops("p.f")), ("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "assign_field_of_method_result",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "assign_unmodelled_place",
        says: &[("", Borrows("u", Mutable))],
        denies: &[("", Drops("a")), ("", Drops("b")), ("", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "assigned_again_value_841",
        says: &[("", Moves("p", "q")), ("", Moves("m", "n"))],
        denies: &[("", Copies("p", "")), ("", Copies("m", ""))],
        ..PROGRAM
    },
    Program {
        id: "bare_call_return_792",
        denies: &[("", Moves("Some", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_alias",
        says: &[
            ("", Gets("x")), ("", Gets("a")), ("", Borrows("x", Shared)), ("", Gets("b")),
            ("", Borrows("b", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_deref2",
        says: &[
            ("", Gets("y")), ("", Gets("x")), ("", Borrows("y", Shared)), ("", Copies("x", "")),
            ("", Copies("*c", "")), ("", Ends("y", Shared)),
        ],
        denies: &[("", Moves("x", "c"))],
        ..PROGRAM
    },
    Program {
        id: "basic_deref4",
        says: &[
            ("", Gets("x")), ("", Borrows("x", Mutable)), ("", Moves("y", "z")),
            ("", Ends("x", Mutable)),
        ],
        denies: &[("", Copies("y", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_deref5",
        says: &[
            ("", Gets("x")), ("", Gets("y")), ("", Borrows("x", Shared)), ("", Gets("z")),
            ("", Ends("x", Shared)), ("", Gets("c")), ("", Borrows("c", Shared)),
            ("", Copies("*y", "")), ("", Copies("*z", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_deref6",
        says: &[
            ("", Gets("x")), ("", Gets("y")), ("", Borrows("x", Shared)), ("", Gets("z")),
            ("", Gets("c")), ("", Borrows("c", Shared)), ("", Ends("x", Shared)),
            ("", Copies("*y", "")), ("", Copies("*z", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_for",
        says: &[("", Gets("i")), ("", Borrows("i", Shared))],
        ..PROGRAM
    },
    Program {
        id: "basic_for2",
        says: &[
            ("", Gets("animal")), ("", Borrows("animal", Shared)),
            ("", Sometimes(&Ends("animals", Either))), ("", Drops("animals")),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_for3",
        says: &[
            ("", Borrows("animals", Shared)), ("", Ends("animals", Shared)), ("", Drops("animals")),
            ("", Gets("index")), ("", Gets("animal")), ("", Borrows("animal", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_if",
        says: &[("", Gets("x")), ("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_if10",
        says: &[("", Gets("x")), ("", Borrows("x", Shared)), ("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_if11",
        says: &[("", Gets("x")), ("", Copies("x", "")), ("", Copies("y", ""))],
        denies: &[
            ("", Moves("x", "y")), ("", Moves("y", "z")), ("", Moves("x", "c")),
            ("", Moves("c", "b")),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_if2",
        says: &[("", Gets("x")), ("", Borrows("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "basic_if3",
        says: &[("", Moves("x", "take_ownership")), ("", Drops("s"))],
        denies: &[("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_if4",
        says: &[("", Gets("x")), ("", Copies("x", ""))],
        denies: &[("", Moves("x", "y"))],
        ..PROGRAM
    },
    Program {
        id: "basic_if5",
        says: &[("", Gets("x")), ("", Borrows("x", Shared)), ("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_if6",
        says: &[("", Gets("a")), ("", Borrows("a", Shared))],
        ..PROGRAM
    },
    Program {
        id: "basic_if8",
        says: &[
            ("", Gets("x")), ("", Gets("y")), ("", Copies("y", "")), ("", Copies("x", "")),
            ("", Borrows("x", Shared)),
        ],
        denies: &[("", Moves("y", "x")), ("", Moves("x", "y"))],
        ..PROGRAM
    },
    Program {
        id: "basic_if9",
        says: &[
            ("", Gets("x")), ("", Gets("y")), ("", Copies("y", "")), ("", Copies("x", "")),
            ("", Borrows("x", Shared)), ("", Borrows("y", Shared)),
        ],
        denies: &[("", Moves("y", "x")), ("", Moves("x", "y"))],
        ..PROGRAM
    },
    Program {
        id: "basic_match",
        says: &[("", Scope("z")), ("", Scope("y")), ("", Scope("x"))],
        ..PROGRAM
    },
    Program {
        id: "basic_match3",
        says: &[("", Scope("z")), ("", Scope("y")), ("", Scope("x"))],
        ..PROGRAM
    },
    Program {
        id: "basic_match4",
        says: &[("", Copies("c", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_mutref",
        says: &[("", Ends("x", Mutable)), ("", Gets("y"))],
        ..PROGRAM
    },
    Program {
        id: "basic_mutref2",
        says: &[
            ("", Gets("x")), ("", Borrows("x", Mutable)), ("", Moves("y", "z")),
            ("", Ends("x", Mutable)),
        ],
        denies: &[("", Copies("y", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_mutref3",
        says: &[
            ("", Gets("x")), ("", Borrows("x", Mutable)), ("", Moves("y", "z")),
            ("", Ends("x", Mutable)),
        ],
        denies: &[("", Copies("y", ""))],
        ..PROGRAM
    },
    Program {
        id: "basic_ref",
        says: &[("", Gets("y")), ("", Ends("x", Shared)), ("", Borrows("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "basic_ref2",
        says: &[
            ("", Gets("x")), ("", Gets("y")), ("", Borrows("x", Shared)), ("", Gets("z")),
            ("", Ends("x", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_ref3",
        says: &[
            ("", Gets("x")), ("", Gets("y")), ("", Borrows("x", Shared)), ("", Copies("y", "")),
            ("", Ends("x", Shared)),
        ],
        denies: &[("", Moves("y", "z"))],
        ..PROGRAM
    },
    Program {
        id: "basic_ref4",
        says: &[("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "basic_ref5",
        says: &[
            ("", Gets("x")), ("", Gets("c")), ("", Gets("y")), ("", Borrows("x", Shared)),
            ("", Borrows("y", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "basic_struct",
        says: &[("", Gets("c")), ("", Borrows("z", Shared)), ("", Ends("z", Shared))],
        ..PROGRAM
    },
    Program {
        id: "binop_operand_copies",
        says: &[
            ("", Copies("x", "")), ("", Copies("a.y", "")), ("", Copies("a.x", "")),
            ("", Copies("y", "")),
        ],
        denies: &[("", Moves("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "block_break_and_tail_move_1504",
        says: &[("", Sometimes(&Gets("t4")))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "block_break_local_1288",
        says: &[("", Drops("g.bio"))],
        ..PROGRAM
    },
    Program {
        id: "block_tail_copy_order",
        says: &[("", Gets("t")), ("", Scope("t")), ("", Gets("u")), ("", Scope("u"))],
        ..PROGRAM
    },
    Program {
        id: "blocks_basic",
        says: &[("", Borrows("z", Mutable)), ("", Borrows("outer", Shared))],
        denies: &[("", Drops("z")), ("", Copies("z", ""))],
        ..PROGRAM
    },
    Program {
        id: "book/c4_07_first_word_loop",
        says: &[("", Gets("i"))],
        ..PROGRAM
    },
    Program {
        id: "book/c4_09_first_word_str",
        says: &[("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "borrow_elem_vec_of_refs_894",
        says: &[
            ("", Gets("r")), ("", Ends("words", Shared)), ("", Drops("words")), ("", Gets("e")),
            ("", Ends("names", Shared)), ("", Drops("tags")),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_empty_block",
        says: &[("", Gets("_r"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_end_join_else",
        says: &[("", Ends("x", Shared)), ("", Gets("c"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_end_join_one_branch",
        says: &[("", Ends("x", Shared)), ("", Gets("c"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_end_nll",
        says: &[
            ("", Ends("p", Shared)), ("", Ends("a", Shared)), ("", Ends("b", Shared)),
            ("", Ends("c", Mutable)), ("", Ends("d", Mutable)), ("", Ends("x", Mutable)),
            ("", Ends("w", Mutable)), ("", Ends("u", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_end_nll_call_deref",
        says: &[("", Ends("p", Shared)), ("", Ends("a", Shared)), ("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "borrow_end_other_path",
        says: &[("", Ends("x", Shared)), ("", Gets("c"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_end_two_lenders",
        says: &[("", Ends("a", Shared)), ("", Ends("b", Shared)), ("", Gets("r")), ("", Scope("b"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_ends_at_condition_exit_1525",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_field_overwrite_direct",
        says: &[
            ("", Borrows("t", Shared)), ("", Ends("s", Shared)), ("", Borrows("b", Shared)),
            ("", Ends("a", Shared)), ("", Ends("x", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_into_element",
        says: &[
            ("", Gets("v")), ("", Ends("u", Shared)), ("", Gets("w")), ("", Ends("c", Mutable)),
            ("", Drops("c")),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_made_in_arm_match",
        says: &[
            ("", Gets("c")), ("", Ends("x", Shared)), ("", Ends("y", Shared)),
            ("", Ends("z", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_moved_on",
        says: &[
            ("", Borrows("s", Mutable)), ("", Borrows("t", Shared)), ("", Ends("s", Mutable)),
            ("", Ends("t", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_nodrop_referent",
        says: &[("", Gets("r")), ("", Gets("n")), ("", Gets("z")), ("", Gets("m"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_of_temporary_same_line",
        says: &[("", Gets("r")), ("", Gets("m"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_stored_by_call",
        says: &[
            ("", Borrows("t", Shared)), ("", Borrows("s", Shared)), ("", Borrows("u", Shared)),
            ("", Ends("t", Shared)), ("", Ends("b", Mutable)), ("", Gets("hold.r")),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_stored_through_local_ref",
        says: &[
            ("", Ends("t", Shared)), ("", Ends("s", Shared)), ("", Ends("b", Shared)),
            ("", Borrows("hold", Mutable)), ("", Gets("hold.r")), ("", Ends("o.inner", Mutable)),
        ],
        denies: &[("", Borrows("hold.r", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "borrow_struct_field_overwrite_call",
        says: &[
            ("", Gets("o.inner.r")), ("", Ends("s", Shared)), ("", Ends("u", Mutable)),
            ("", Ends("a", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_struct_field_overwrite_var",
        says: &[
            ("", Moves("other.r", "o.inner.r")), ("", Moves("m.r", "p.inner.r")),
            ("", Moves("o2.inner.r", "o.inner.r")), ("", Ends("s", Shared)), ("", Ends("u", Mutable)),
            ("", Drops("u")), ("", Ends("a", Shared)), ("", Ends("e", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_struct_moved_holder",
        says: &[
            ("", Moves("other.r", "hold.r")), ("", Moves("o.inner.r", "o2.inner.r")),
            ("", Gets("hold.r")), ("", Ends("p", Shared)), ("", Ends("w", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_struct_moved_over",
        says: &[("", Ends("a", Shared)), ("", Gets("hold.r"))],
        ..PROGRAM
    },
    Program {
        id: "borrow_struct_overwrite_call",
        says: &[("", Gets("hold.r")), ("", Gets("h.r")), ("", Ends("e", Shared))],
        ..PROGRAM
    },
    Program {
        id: "borrow_struct_overwrite_whole",
        says: &[
            ("", Ends("s", Shared)), ("", Ends("a", Shared)), ("", Ends("x", Shared)),
            ("", Ends("y", Shared)), ("", Ends("u", Mutable)), ("", Ends("s", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_through_aggregate_1340",
        says: &[
            ("", Gets("q1.0")), ("", Gets("q2.0")), ("", Gets("q6.0")), ("", Gets("q7.0")),
            ("", Gets("e8.0")), ("", Ends("v", Shared)), ("", Gets("z1")), ("", Gets("x2")),
        ],
        ..PROGRAM
    },
    Program {
        id: "borrow_wording_1909",
        says: &[("", Ends("a", Shared)), ("", Borrows("a", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "box",
        says: &[("", Borrows("b", Shared)), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "box_contents_returned_1191",
        says: &[("", Moves("*b", "caller")), ("", Scope("b")), ("", Moves("*b", "_a"))],
        denies: &[("", Moves("*b", "Some")), ("", Moves("*b", "the"))],
        ..PROGRAM
    },
    Program {
        id: "box_deref_call_lender_1505",
        says: &[("", Ends("b", Shared)), ("", Gets("h.r"))],
        ..PROGRAM
    },
    Program {
        id: "box_deref_reborrow_holders",
        says: &[
            ("", Ends("b", Shared)), ("", Ends("c", Shared)), ("", Ends("d", Shared)),
            ("", Ends("e", Mutable)), ("", Gets("p.1")), ("", Gets("q.1")), ("", Gets("r")),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_deref_write_1345",
        says: &[
            ("", Moves("u", "*b")), ("", Drops("b")), ("", Drops("b3")), ("", Moves("o", "*b2")),
            ("", Moves("o2", "*b4")), ("", Drops("b4")),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_field_move",
        says: &[("", Moves("b.name", "take")), ("", Gone("b.name")), ("", Drops("b.tag"))],
        ..PROGRAM
    },
    Program {
        id: "box_field_move_all",
        denies: &[("", StillUsable("b.name")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "box_field_move_branch",
        denies: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "box_field_move_param",
        denies: &[("", StillUsable("b.name")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "box_holds_mut_ref_1282",
        says: &[
            ("", Drops("k1")), ("", Drops("k2")), ("", Drops("k3")), ("", Moves("k4", "k5")),
            ("", Drops("k5")), ("", Drops("k7")), ("", Drops("k8")), ("", Drops("k9")),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_list_while_let_2018",
        says: &[("", Gone("n.next")), ("", Drops("n.val"))],
        ..PROGRAM
    },
    Program {
        id: "box_list_while_let_link_only_2018",
        denies: &[("", StillUsable("n.next"))],
        ..PROGRAM
    },
    Program {
        id: "box_partial_move_890",
        says: &[
            ("", Moves("b2.0", "s")), ("", Copies("b2.1", "")), ("", Gone("b2.0")),
            ("", Moves("bp.a", "a")), ("", Drops("bp.b")), ("", Gone("bp.a")),
            ("", Moves("bq.s", "s2")), ("", Gone("bq.s")), ("", Moves("b4.0", "x")),
            ("", Moves("b4.1", "y")), ("", Moves("bo.pair.0", "s3")), ("", Gone("bo.pair.0")),
        ],
        denies: &[("", Drops("b4.0"))],
        ..PROGRAM
    },
    Program {
        id: "box_partial_move_match_892",
        says: &[
            ("", Moves("b7.0", "s7")), ("", Copies("b7.1", "")), ("", Gone("b7.0")),
            ("", Moves("b2.0", "s")), ("", Copies("b2.1", "")), ("", Gone("b2.0")),
            ("", Moves("b3.0", "s3")), ("", Copies("b3.1", "")), ("", Gone("b3.0")),
            ("", Moves("bp.a", "a")), ("", Drops("bp.b")), ("", Gone("bp.a")),
            ("", Moves("bq.b", "b")), ("", Ends("bq.a", Shared)), ("", Drops("bq.a")),
            ("", Gone("bq.b")),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_payload_reassign_893",
        says: &[
            ("", Drops("bm.0")), ("", Drops("bm")), ("", Moves("o", "*b2")), ("", Drops("b2.0")),
            ("", Drops("b2")), ("", Drops("b3.0")), ("", Drops("b3")), ("", Drops("bp.a")),
            ("", Drops("bp")),
        ],
        denies: &[("", Drops("o.0"))],
        ..PROGRAM
    },
    Program {
        id: "box_payload_whole_move_898",
        says: &[
            ("", Moves("*b1", "x")), ("", Moves("b1.0", "s")), ("", Moves("*b2", "x")),
            ("", Moves("*b3", "x")), ("", Gone("b3.0")), ("", Moves("*b4", "take")),
            ("", Gone("b4.0")),
        ],
        denies: &[
            ("", StillUsable("b1.0")), ("", Drops("b1.0")), ("", Drops("b3.0")), ("", Drops("b4.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "box_plain_contents_scope_end_929",
        says: &[("", Moves("*b", "take"))],
        denies: &[("", Drops("b")), ("", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "box_rebox_contents_1423",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "box_reboxed_after_deref_move_1145",
        says: &[("", Drops("g"))],
        ..PROGRAM
    },
    Program {
        id: "box_zst_drop_1608",
        denies: &[("", Drops("Token"))],
        ..PROGRAM
    },
    Program {
        id: "boxed_closure_borrow_1104",
        says: &[("", Gets("self")), ("", Borrows("self.n", Shared)), ("", Gets("g"))],
        ..PROGRAM
    },
    Program {
        id: "boxed_closure_drop_1107",
        says: &[("", Gets("m")), ("", Ends("w", Shared))],
        ..PROGRAM
    },
    Program {
        id: "branch_call_ref_if",
        says: &[("", Gets("x"))],
        denies: &[("", Copies("first_word", ""))],
        ..PROGRAM
    },
    Program {
        id: "branch_call_ref_method",
        says: &[("", Gets("f")), ("", Gets("t"))],
        ..PROGRAM
    },
    Program {
        id: "branch_dead_loan_move_1178",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "branch_destructure_lenders_1405",
        says: &[("", Gets("a")), ("", Gets("b"))],
        ..PROGRAM
    },
    Program {
        id: "branch_holder_1435",
        says: &[
            ("", Gets("t")), ("", Gets("a")), ("", Gets("v")), ("", Gets("m")), ("", Gets("q")),
            ("", Gets("g")), ("", Gets("w")), ("", Ends("u", Shared)), ("", Ends("s", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "branch_holder_lenders_1404",
        says: &[("", Gets("v")), ("", Drops("v")), ("", Gets("hold.o"))],
        ..PROGRAM
    },
    Program {
        id: "branch_hover_per_segment",
        says: &[
            ("", Gets("c")), ("", Gets("r")), ("", Borrows("s", Shared)), ("", Ends("s", Shared)),
            ("", Borrows("r", Shared)), ("", Drops("s")),
        ],
        ..PROGRAM
    },
    Program {
        id: "branch_ref_if_addr",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "branch_value_local_994",
        says: &[
            ("", Moves("y", "w")), ("", NoDrop("y")), ("", Drops("h")), ("", NoDrop("s")),
            ("", Moves("k", "")),
        ],
        denies: &[("", Drops("x")), ("", Drops("z")), ("", Drops("y")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "break_out_after_move_1156",
        denies: &[("", Drops("k")), ("", Drops("m"))],
        ..PROGRAM
    },
    Program {
        id: "calcLength",
        says: &[
            ("", Gets("len")), ("", Borrows("s1", Shared)), ("", Borrows("len", Shared)),
            ("", Drops("s1")),
        ],
        ..PROGRAM
    },
    Program {
        id: "call_arg_branch_value_1174",
        says: &[("", NoDrop("y")), ("", NoDrop("x"))],
        denies: &[("", Drops("x")), ("", Drops("y")), ("", Drops("e")), ("", Drops("g"))],
        ..PROGRAM
    },
    Program {
        id: "call_arg_element_copy_1170",
        denies: &[("", Copies("v", "")), ("", Copies("w", ""))],
        ..PROGRAM
    },
    Program {
        id: "call_arg_inner_call_1161",
        says: &[("", Moves("config", "run")), ("", Moves("s", "tag"))],
        denies: &[("", Moves("config", "std::process::exit")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "call_in_iter_loop",
        says: &[
            ("", Borrows("v", Shared)), ("", Borrows("w", Shared)), ("", Borrows("s", Shared)),
            ("", Borrows("t", Shared)), ("", Ends("v", Shared)), ("", Drops("v")),
        ],
        ..PROGRAM
    },
    Program {
        id: "call_reborrow_kinds",
        says: &[("", Moves("y", "take")), ("", Borrows("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "call_result_len_and_tuple_field",
        denies: &[("", Copies("len", ""))],
        ..PROGRAM
    },
    Program {
        id: "call_while_shared",
        says: &[
            ("", Borrows("v", Shared)), ("", Ends("v", Shared)), ("", Sometimes(&Ends("v", Either))),
            ("", Drops("v")),
        ],
        denies: &[("", Moves("v", ""))],
        ..PROGRAM
    },
    Program {
        id: "cast_let_binding",
        says: &[("", Gets("n")), ("", Gets("c"))],
        ..PROGRAM
    },
    Program {
        id: "cell_ref_return",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "chain_writes_1082",
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "chained_field_assign_move",
        says: &[("", Moves("s", "p.name.first")), ("", Drops("p.name.first"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "closure_arg_move_captures",
        denies: &[
            ("", Drops("v")), ("", Drops("s")), ("", Drops("p.name")),
            ("", Moves("p", "thread::spawn")), ("", Drops("f")),
        ],
        ..PROGRAM
    },
    Program {
        id: "closure_arg_ref_captures",
        says: &[("", Borrows("k", Shared)), ("", Borrows("count", Mutable)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "closure_borrow_imm",
        says: &[("", Ends("s", Shared)), ("", Scope("f")), ("", Gets("f"))],
        denies: &[("", Moves("s", "f")), ("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "closure_borrow_mut",
        says: &[("", Ends("s", Mutable)), ("", Scope("f")), ("", Gets("f"))],
        denies: &[("", Moves("s", "f")), ("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "closure_call_move_arg",
        says: &[("", Gets("consume")), ("", Scope("consume"))],
        denies: &[("", Drops("s")), ("", Drops("consume"))],
        ..PROGRAM
    },
    Program {
        id: "closure_call_mutref_arg",
        says: &[("", Borrows("s", Mutable)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "closure_call_result",
        says: &[("", Gets("y"))],
        denies: &[("", Copies("add_one", ""))],
        ..PROGRAM
    },
    Program {
        id: "closure_call_shared_ref_arg",
        says: &[("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "closure_capture_drops_1148",
        says: &[
            ("", Gets("f")), ("", Drops("g")), ("", Drops("h")), ("", Gets("k")), ("", Scope("k")),
            ("", Moves("m", "n")), ("", Drops("n")),
        ],
        denies: &[("", Drops("f")), ("", Drops("k"))],
        ..PROGRAM
    },
    Program {
        id: "closure_capture_through_ref",
        says: &[("", Borrows("t", Mutable)), ("", Borrows("n", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "closure_captures_ref_var_1180",
        says: &[("", Borrows("r", Shared))],
        ..PROGRAM
    },
    Program {
        id: "closure_disjoint_field_capture",
        says: &[("", Drops("p.nick")), ("", Ends("q.nick", Shared)), ("", Moves("q.name", "r"))],
        ..PROGRAM
    },
    Program {
        id: "closure_field_call",
        says: &[("", Gets("n")), ("", Moves("t", "adder"))],
        denies: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "closure_field_call_once",
        says: &[("", Drops("e"))],
        denies: &[("", StillUsable("h.f")), ("", Drops("h")), ("", Drops("h.f"))],
        ..PROGRAM
    },
    Program {
        id: "closure_field_capture_through_ref_1093",
        says: &[("", Gets("self"))],
        ..PROGRAM
    },
    Program {
        id: "closure_kept_by_callee",
        says: &[("", Gets("h")), ("", Scope("h")), ("", Drops("m"))],
        denies: &[("", Drops("h"))],
        ..PROGRAM
    },
    Program {
        id: "closure_move_multi",
        says: &[("", Scope("f"))],
        ..PROGRAM
    },
    Program {
        id: "closure_move_single",
        says: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "closure_moved_in_branch_1158",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "closure_moved_or_copied",
        says: &[
            ("", Copies("g", "")), ("", Moves("g2", "h2")), ("", Moves("g3", "h3")),
            ("", Drops("h3")),
        ],
        denies: &[("", Drops("h2"))],
        ..PROGRAM
    },
    Program {
        id: "closure_owning_still_resource",
        says: &[("", Drops("own"))],
        ..PROGRAM
    },
    Program {
        id: "closure_return_move",
        denies: &[("", Drops("s")), ("", Drops("label"))],
        ..PROGRAM
    },
    Program {
        id: "closure_tuple_element_capture",
        says: &[("", Drops("t.1")), ("", Ends("u.1", Shared)), ("", Moves("u.0", "r"))],
        ..PROGRAM
    },
    Program {
        id: "closure_value_not_resource",
        says: &[
            ("", Ends("f", Shared)), ("", Borrows("pr", Shared)), ("", Ends("pr", Shared)),
            ("", Borrows("push", Mutable)),
        ],
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "closure_whole_struct_capture",
        denies: &[("", Drops("p.nick"))],
        ..PROGRAM
    },
    Program {
        id: "closure_with_cond",
        says: &[("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "coerced_reborrow_end_1369",
        says: &[("", Ends("c8", Shared))],
        ..PROGRAM
    },
    Program {
        id: "collect_push_borrows",
        says: &[("", Gets("words")), ("", Gets("refs")), ("", Drops("refs"))],
        denies: &[("", Moves("collect", "words"))],
        ..PROGRAM
    },
    Program {
        id: "collection_drop_holds",
        says: &[
            ("", Drops("words")), ("", Drops("pair")), ("", Drops("queue")), ("", Drops("slice")),
            ("", Drops("maybe")), ("", Drops("boxed")), ("", Drops("keys")), ("", Drops("vals")),
            ("", Drops("rows")), ("", Moves("gone", "")), ("", Drops("nums")),
        ],
        denies: &[("", Drops("maybe_num"))],
        ..PROGRAM
    },
    Program {
        id: "collection_drop_holds_exit",
        says: &[("", Drops("v")), ("", Drops("m"))],
        ..PROGRAM
    },
    Program {
        id: "collection_drop_holds_flag",
        says: &[("", Moves("maybe", "")), ("", Drops("_v"))],
        denies: &[("", Drops("words"))],
        ..PROGRAM
    },
    Program {
        id: "comparison_operand_borrows",
        says: &[("", Borrows("a", Shared)), ("", Copies("i", "")), ("", Copies("n", ""))],
        denies: &[("", Borrows("i", Shared))],
        ..PROGRAM
    },
    Program {
        id: "comparison_reads",
        says: &[("", Copies("t", "")), ("", Copies("lim", "")), ("", Gets("z"))],
        ..PROGRAM
    },
    Program {
        id: "compound_assign",
        says: &[
            ("", Copies("x", "")), ("", Copies("acc", "")), ("", Borrows("s", Mutable)),
            ("", Borrows("t", Shared)), ("", Drops("s")), ("", Copies("by", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "cond_last_use_ends_borrow_1409",
        says: &[
            ("", Ends("s", Shared)), ("", Ends("s", Mutable)), ("", Ends("v", Shared)),
            ("", Ends("o", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "cond_with_closure",
        says: &[("", Moves("s", "consume"))],
        ..PROGRAM
    },
    Program {
        id: "cond_with_for_loop",
        says: &[("", Moves("s", "consume")), ("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "cond_with_move_closure",
        says: &[("", Moves("s", "consume")), ("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "conditional_literal_ctor_part_1267",
        denies: &[
            ("", Moves("d", "_t.0")), ("", Moves("g", "_w.s")), ("", Drops("d")), ("", Drops("e")),
            ("", Drops("f")), ("", Drops("g")), ("", Drops("h")), ("", Drops("i")), ("", Drops("j")),
            ("", Drops("k")),
        ],
        ..PROGRAM
    },
    Program {
        id: "conditional_literal_part_1256",
        says: &[("", Moves("f", "_p.b")), ("", Moves("f", "_g")), ("", Moves("f", "_q.1"))],
        denies: &[("", Drops("d")), ("", Drops("e"))],
        ..PROGRAM
    },
    Program {
        id: "cons_list_nested",
        says: &[("", Moves("list", "_l")), ("", Drops("_l"))],
        denies: &[("", Drops("list")), ("", Moves("Cons", "list"))],
        ..PROGRAM
    },
    Program {
        id: "cons_list_qualified_nested",
        says: &[("", Moves("list", "_l")), ("", Drops("_l"))],
        denies: &[("", Drops("list"))],
        ..PROGRAM
    },
    Program {
        id: "const_basic",
        says: &[("", Copies("x", ""))],
        denies: &[("", Moves("N", "x"))],
        ..PROGRAM
    },
    Program {
        id: "copy2Caller",
        says: &[("", Gets("x")), ("", Copies("y", ""))],
        denies: &[("", Moves("y", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "copy_field_assign",
        says: &[("", Gets("p.x")), ("", Copies("z", ""))],
        ..PROGRAM
    },
    Program {
        id: "copy_owner_tooltip",
        says: &[("", Gets("n")), ("", Copies("n", ""))],
        denies: &[("", Moves("n", "read"))],
        ..PROGRAM
    },
    Program {
        id: "copy_part_borrow_value_1233",
        says: &[
            ("", Gets("e")), ("", Gets("f")), ("", Gets("g")), ("", Gets("sl")), ("", Gets("h")),
            ("", Gets("x")),
        ],
        ..PROGRAM
    },
    Program {
        id: "copy_return_param",
        says: &[("", Copies("x", "")), ("", Copies("big", ""))],
        denies: &[("", Moves("x", "caller")), ("", Moves("big", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "copy_scope_end_uniform",
        says: &[("", Scope("x")), ("", Scope("d.n")), ("", Drops("d.data"))],
        ..PROGRAM
    },
    Program {
        id: "copy_value_wording",
        says: &[
            ("", Borrows("m", Shared)), ("", Gets("r")), ("", Ends("m", Shared)),
            ("", Borrows("k", Mutable)), ("", Ends("k", Mutable)), ("", Gets("w")),
        ],
        denies: &[("", Copies("p.x", ""))],
        ..PROGRAM
    },
    Program {
        id: "crfix2_rawptr_len",
        says: &[("", Borrows("p", Shared))],
        ..PROGRAM
    },
    Program {
        id: "crfix2_repeat_array_slot",
        says: &[("", Borrows("t", Shared))],
        ..PROGRAM
    },
    Program {
        id: "crfix2_shadow_clone",
        says: &[("", Borrows("s₂", Shared))],
        ..PROGRAM
    },
    Program {
        id: "crfix2_twophase_push_len",
        says: &[("", Borrows("u", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "crfix2_underscore_names",
        says: &[("", Gets("_1")), ("", Borrows("_0", Shared))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_cond_and_legs",
        says: &[("", On("y.len() < 10 is true", &Borrows("s.value", Shared)))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_if_no_else_label",
        says: &[("", On("s.len() > 0 is false", &Moves("s", "t")))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_index_borrow_two_lines",
        says: &[("", Gets("first"))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_labeled_continue_break",
        says: &[("", Scope("j")), ("", Scope("i"))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_multiline_pattern_label",
        says: &[("", Moves("o", ""))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_rc_drop_note_clone_sibling",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_rc_drop_note_sibling",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_return_struct_field_move",
        says: &[("", Moves("s", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_scope_end_refcell_arms",
        says: &[("", Drops("g"))],
        ..PROGRAM
    },
    Program {
        id: "crfix3_scope_end_same_name_loop",
        says: &[("", Drops("g"))],
        ..PROGRAM
    },
    Program {
        id: "ctor_call_result_783",
        denies: &[
            ("", Moves("make", "the")), ("", Moves("Some", "")), ("", Moves("Err", "")),
            ("", Moves("Ok", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "ctor_cond_assign_holder_1470",
        says: &[("", Gets("h"))],
        ..PROGRAM
    },
    Program {
        id: "ctor_cond_holder_1457",
        says: &[("", Ends("u", Shared)), ("", Gets("km")), ("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "ctor_let_950",
        says: &[
            ("", Moves("g", "y")), ("", Moves("b", "")), ("", Moves("c", "q")), ("", Moves("d", "")),
            ("", Moves("k", "u")), ("", Moves("m", "wrap")),
        ],
        denies: &[
            ("", Moves("g", "W")), ("", Moves("b", "W2")), ("", Moves("c", "W2")),
            ("", Moves("d", "W2")), ("", Moves("e", "W")), ("", Moves("h", "Some")),
            ("", Moves("k", "W")), ("", Moves("d", "q")), ("", Moves("m", "v")),
        ],
        ..PROGRAM
    },
    Program {
        id: "ctor_literals_768",
        says: &[("", Borrows("s", Shared)), ("", Moves("m2", ""))],
        denies: &[("", Moves("Some", "")), ("", Moves("Err", ""))],
        ..PROGRAM
    },
    Program {
        id: "ctor_not_actor_873",
        says: &[
            ("", Gets("o")), ("", Drops("t.0")), ("", Gets("pt.0")), ("", Copies("pt.0", "")),
            ("", Scope("pt")),
        ],
        denies: &[
            ("", Moves("Some", "o")), ("", Moves("Some", "o2")), ("", Moves("None", "n")),
            ("", Moves("Marker", "k")), ("", Moves("Wrapper", "t")),
        ],
        ..PROGRAM
    },
    Program {
        id: "ctor_payload_copy_866",
        says: &[("", Copies("z", ""))],
        ..PROGRAM
    },
    Program {
        id: "ctor_ref_assign_875",
        says: &[("", Ends("z", Shared)), ("", Gets("t"))],
        ..PROGRAM
    },
    Program {
        id: "ctor_returned_literal_1185",
        says: &[("", Moves("s", "caller")), ("", Moves("t", "caller"))],
        denies: &[("", Moves("s", "Some")), ("", Moves("t", "Some")), ("", Moves("s", "Ok"))],
        ..PROGRAM
    },
    Program {
        id: "ctor_scrutinee_807",
        denies: &[
            ("", Drops("h")), ("", Drops("w")), ("", Moves("f", "Some")), ("", Moves("h", "Some")),
            ("", Moves("g", "Some")), ("", Moves("b", "Some")), ("", Moves("w", "Wrapper")),
        ],
        ..PROGRAM
    },
    Program {
        id: "cursor_as_mut_2023",
        says: &[("", Borrows("n.next", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "cursor_as_mut_main_2023",
        denies: &[("", Drops("head"))],
        ..PROGRAM
    },
    Program {
        id: "cursor_cons_ref_2023",
        says: &[("", Copies("list", ""))],
        ..PROGRAM
    },
    Program {
        id: "cursor_for_list_iter_2023",
        says: &[("", Gets("v")), ("", Copies("*v", ""))],
        ..PROGRAM
    },
    Program {
        id: "cursor_loop_match_2023",
        says: &[("", Copies("n.val", "")), ("", Gets("cur"))],
        ..PROGRAM
    },
    Program {
        id: "cursor_nested_option_box_2023",
        says: &[("", Borrows("n.leaf", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "cursor_take_2023",
        says: &[("", Gets("cur")), ("", Scope("cur"))],
        ..PROGRAM
    },
    Program {
        id: "dead_loan_note_sibling_branch_1153",
        says: &[("", Borrows("s", Mutable)), ("", Borrows("t", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "dead_loan_write_796",
        says: &[("", Ends("x", Shared)), ("", Ends("s", Shared))],
        denies: &[("", Borrows("but", Shared))],
        ..PROGRAM
    },
    Program {
        id: "deep_nested_if",
        says: &[("", Moves("s", "consume"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_copy",
        says: &[("", Gets("x")), ("", Copies("x", ""))],
        denies: &[("", Moves("x", "y"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_loop",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_loop_break",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_maybe",
        denies: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_maybe_held_1036",
        denies: &[("", Drops("s")), ("", Drops("t")), ("", Drops("u")), ("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_one_branch",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "deferred_init_two_ifs",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "deref_assign_copy",
        says: &[("", Copies("y", "")), ("", Copies("*w", "")), ("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "deref_assign_wording",
        says: &[
            ("", Copies("y", "")), ("", Moves("t", "*ra")), ("", Moves("u", "*b")), ("", Drops("b")),
            ("", Moves("q2", "*rq")), ("", Copies("*z", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "deref_basic",
        says: &[
            ("", Gets("y")), ("", Borrows("y", Mutable)), ("", Copies("*x", "")),
            ("", Ends("y", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "deref_coercion_holders",
        says: &[
            ("", Ends("s", Shared)), ("", Ends("v", Shared)), ("", Ends("s", Mutable)),
            ("", Gets("r")),
        ],
        ..PROGRAM
    },
    Program {
        id: "deref_destructure_886",
        denies: &[("", Copies("*bx", "")), ("", Copies("*rp", "")), ("", Copies("*rw", ""))],
        ..PROGRAM
    },
    Program {
        id: "deref_method_result_assign",
        says: &[
            ("", Borrows("map", Mutable)), ("", Moves("k", "entry")), ("", Drops("v")),
            ("", Drops("map")),
        ],
        ..PROGRAM
    },
    Program {
        id: "deref_write_drops_old",
        says: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "derive_debug",
        says: &[("", Borrows("rect1", Shared))],
        ..PROGRAM
    },
    Program {
        id: "destructure_assign_literal_temp_1387",
        says: &[("", Moves("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "destructure_assign_parts",
        says: &[
            ("", Moves("b", "a")), ("", Moves("c", "b")), ("", Drops("c")), ("", Moves("s", "a")),
            ("", NoDrop("t")), ("", Moves("q", "p")), ("", Moves("p", "q")),
            ("", Moves("q.name", "p.name")), ("", Moves("p.name", "q.name")), ("", Drops("p.name")),
            ("", Drops("q.name")), ("", Gets("x")), ("", Gets("y")),
        ],
        denies: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "destructure_assign_parts_1412",
        says: &[
            ("", Moves("p.a", "s")), ("", Moves("p.b", "t")), ("", Moves("q.a", "u")),
            ("", Gone("q.a")), ("", Drops("q.b")), ("", Moves("tp.1", "v")), ("", Gone("tp.1")),
            ("", Drops("tp.0")), ("", Moves("w.0", "w0")), ("", Copies("w.1", "")),
            ("", Moves("r.a", "x")), ("", Moves("hold.n", "m")), ("", Gone("hold.n")),
            ("", Ends("bb", Shared)),
        ],
        denies: &[
            ("", Drops("p.a")), ("", Drops("p.b")), ("", Drops("w.0")), ("", Drops("r.a")),
            ("", Moves("p", "s")), ("", Moves("tp", "v")), ("", Copies("w", "")),
            ("", Drops("hold.n")),
        ],
        ..PROGRAM
    },
    Program {
        id: "destructure_assign_temporary_leftover",
        denies: &[("", Moves("make_w", "n"))],
        ..PROGRAM
    },
    Program {
        id: "destructure_cycle_1343",
        says: &[("", Ends("w", Mutable)), ("", Ends("u", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "destructuring_assign_block_1253",
        says: &[("", Moves("s", "x")), ("", Moves("t", "x"))],
        ..PROGRAM
    },
    Program {
        id: "destructuring_assign_branches_1253",
        denies: &[("", Drops("s")), ("", Drops("t")), ("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "destructuring_assign_loop_1253",
        says: &[("", Moves("s", "x")), ("", Moves("u", "y"))],
        ..PROGRAM
    },
    Program {
        id: "diverging_branch_stops",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "downgrade_ends_1414",
        says: &[("", Ends("s3", Mutable)), ("", Gets("t.0")), ("", Gets("h.r")), ("", Gets("s"))],
        ..PROGRAM
    },
    Program {
        id: "dyn_unsize_ref_var_947",
        says: &[
            ("", Gets("dd")), ("", Borrows("gd", Shared)), ("", Borrows("dd", Shared)),
            ("", Borrows("gw2", Mutable)), ("", Gets("dw")), ("", Borrows("k2", Shared)),
            ("", Gets("d2")), ("", Ends("k2", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "e2_if_let_split_once",
        says: &[("", Gets("keys"))],
        ..PROGRAM
    },
    Program {
        id: "early_return_field_1141",
        says: &[
            ("", Drops("o.inner.tag")), ("", Drops("w.bio")),
            ("", On("the function returns through the `return` at L43 when d is false", &Gone("e.bio"))),
            ("", On("the function returns through the `return` at L43 when d is false", &Drops("e.name"))),
            ("", On("the function returns through the `return` at L43 when d is true", &Gone("e.name"))),
            ("", On("the function returns through the `return` at L43 when d is true", &Drops("e.bio"))),
            ("", Drops("b.bio")),
        ],
        ..PROGRAM
    },
    Program {
        id: "edition2024/box_contents_moved_by_chain_940",
        says: &[("", NoDrop("w"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/box_partial_move_chain_892",
        says: &[("", Moves("b5.0", "s5")), ("", Copies("b5.1", "")), ("", Gone("b5.0"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_assigns_moved_603",
        says: &[("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_assigns_ref_603",
        says: &[("", Ends("t", Shared)), ("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_assigns_ref_after_603",
        says: &[("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_assigns_ref_lenders_1068",
        says: &[("", Ends("c", Shared)), ("", Ends("d", Shared))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_assigns_ref_no_else_603",
        says: &[("", Ends("b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_last_use_borrow_end_1279",
        says: &[("", Ends("b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_move_then_assign_603",
        denies: &[("", Drops("z"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/chain_multiline_split_1291",
        says: &[("", Drops("x")), ("", Sometimes(&Drops("x")))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/ctor_let_chain_949",
        denies: &[
            ("", Moves("f", "Some")), ("", Moves("h", "Some")), ("", Moves("k", "Some")),
            ("", Moves("o", "Some")),
        ],
        ..PROGRAM
    },
    Program {
        id: "edition2024/dead_else_987",
        says: &[
            ("", Moves("f", "x")), ("", NoUse("g")), ("", Drops("g")), ("", Moves("p", "x")),
            ("", NoUse("r")), ("", Drops("r")), ("", Moves("s1", "y")), ("", NoUse("s2")),
            ("", Drops("s2")), ("", Drops("y")), ("", Drops("h")), ("", Moves("k", "take")),
        ],
        denies: &[
            ("", Moves("g", "drop")), ("", Moves("g", "")), ("", Moves("r", "take")),
            ("", Moves("s2", "y")), ("", Drops("f")),
        ],
        ..PROGRAM
    },
    Program {
        id: "edition2024/dead_else_review_1873",
        says: &[("", NoUse("kept")), ("", NoUse("partial.1"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain",
        says: &[("", Copies("b", "")), ("", Scope("b")), ("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_assign_no_else",
        says: &[("", Drops("z"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_assign_owner",
        says: &[("", Drops("z"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_box_write",
        says: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_call_borrow_else",
        says: &[("", Ends("x", Mutable)), ("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_call_move",
        says: &[("", Moves("s", "take"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_closure_move",
        says: &[("", NoDrop("f"))],
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_copy_first",
        says: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_deref_write",
        says: &[("", Drops("n"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_elem_write",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_else_move",
        says: &[("", NoDrop("x"))],
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_field_move",
        says: &[("", Drops("p.id")), ("", NoDrop("p.name"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_first_part",
        says: &[("", Moves("s", "wrap")), ("", NoDrop("s"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_fnonce_call",
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_inline_read",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_irrefutable_move",
        denies: &[("", Drops("pair.0"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_move",
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_no_else_move",
        says: &[("", NoDrop("x"))],
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_pop_and_copy",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/if_let_chain_reused_name",
        says: &[("", NoDrop("p"))],
        denies: &[("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/irrefutable_iflet_inline_995",
        says: &[("", Moves("f", "x")), ("", Drops("y")), ("", Moves("s", "t"))],
        denies: &[
            ("", Drops("a")), ("", Drops("s1")), ("", Drops("f")), ("", Drops("p")),
            ("", Borrows("g", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "edition2024/irrefutable_iflet_literal_981",
        says: &[("", Moves("f", "x")), ("", Moves("g", "take"))],
        denies: &[
            ("", Drops("f")), ("", Drops("s")), ("", Drops("a")), ("", Drops("g")), ("", Drops("m")),
        ],
        ..PROGRAM
    },
    Program {
        id: "edition2024/loop_always_breaks_1467",
        says: &[("", Gets("u"))],
        denies: &[("", Drops("b")), ("", Drops("m"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/manually_drop_chain_1147",
        denies: &[("", Drops("mc"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/progen_1967_6607_let_chain_projected_release",
        denies: &[("", Copies("r3", ""))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/progen_1968_6607_repointed_copy_hold_end",
        says: &[("", Copies("r", ""))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/scrutinee_temp_split_chain_1386",
        denies: &[("", Moves("make_res", "s"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/scrutinee_temp_taken_chain_1367",
        denies: &[("", NoDrop("later"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/shared_name_in_chain_969",
        says: &[("", NoDrop("w"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/temporary_let_chain_partly_moved",
        denies: &[("", Moves("res", "u")), ("", Moves("res", "w")), ("", Moves("pair", "a"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/tuple_let_chain_971",
        says: &[
            ("", Moves("f", "x")), ("", Moves("s", "")), ("", Moves("g", "y")), ("", Moves("k", "z")),
        ],
        denies: &[("", Drops("m"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/while_cond_move_968",
        says: &[("", NoDrop("v"))],
        denies: &[("", Drops("s")), ("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "edition2024/while_let_chain",
        says: &[("", Copies("t", ""))],
        ..PROGRAM
    },
    Program {
        id: "element_box_field_borrow_1176",
        says: &[("", Gets("first")), ("", Borrows("b.name", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "else_if_condition_row_1380",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "else_if_let_binding",
        says: &[("", Scope("y")), ("", Scope("x"))],
        denies: &[("", NoUse("y"))],
        ..PROGRAM
    },
    Program {
        id: "else_if_let_name_reuse",
        says: &[
            ("", Ends("a", Shared)), ("", Gets("x")), ("", Ends("b", Shared)),
            ("", Ends("d", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "else_if_let_same_name",
        says: &[("", Scope("z"))],
        denies: &[("", NoUse("z"))],
        ..PROGRAM
    },
    Program {
        id: "else_if_let_same_name_else_let",
        says: &[("", Gets("z"))],
        ..PROGRAM
    },
    Program {
        id: "else_on_join_line",
        says: &[
            ("", Drops("_s")), ("", Gets("c")), ("", Borrows("s", Shared)), ("", Moves("s", "take")),
        ],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "ended_borrow_join_legs_1370",
        denies: &[("", NoUse("s")), ("", NoUse("r"))],
        ..PROGRAM
    },
    Program {
        id: "enum_drop_holds",
        says: &[
            ("", Drops("b")), ("", Drops("c")), ("", Drops("e")), ("", Drops("f")), ("", Drops("g")),
            ("", Drops("i")),
        ],
        denies: &[("", Drops("d")), ("", Drops("h"))],
        ..PROGRAM
    },
    Program {
        id: "enum_param",
        says: &[("", Gets("s")), ("", Moves("c", "area"))],
        ..PROGRAM
    },
    Program {
        id: "exchange_two_mut_refs_1249",
        says: &[("", Ends("b", Shared)), ("", Ends("h", Shared))],
        ..PROGRAM
    },
    Program {
        id: "exit_after_nested_reinit_1135",
        says: &[("", Drops("b")), ("", Drops("d")), ("", Drops("e"))],
        ..PROGRAM
    },
    Program {
        id: "exit_arm_binding_nested_return",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_arm_local_return",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_borrowed_owner_mut_arm",
        says: &[("", Ends("t", Mutable)), ("", Drops("t")), ("", Ends("u", Shared))],
        ..PROGRAM
    },
    Program {
        id: "exit_borrowed_owner_panic",
        says: &[("", Ends("t", Shared)), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_borrowed_owner_return",
        says: &[("", Ends("t", Shared)), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_branch_local_return",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_if_let_no_else_return",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_if_let_scrutinee_move_return",
        denies: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "exit_if_no_else_nested",
        says: &[("", Drops("t")), ("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "exit_if_no_else_one_line",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_if_no_else_panic",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "exit_if_no_else_return",
        says: &[("", Moves("t", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "exit_maybe_init_1436",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "exit_outer_borrow_loop",
        says: &[("", Ends("t", Shared)), ("", Ends("u", Shared))],
        ..PROGRAM
    },
    Program {
        id: "exit_outer_borrow_return",
        says: &[
            ("", Ends("t", Shared)), ("", Ends("u", Shared)), ("", Ends("v", Mutable)),
            ("", Drops("v")),
        ],
        ..PROGRAM
    },
    Program {
        id: "exit_outer_borrow_unused",
        says: &[
            ("", Ends("t", Shared)), ("", Ends("s", Shared)), ("", Ends("a", Shared)),
            ("", Ends("b", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "exit_panic_drops",
        says: &[("", Drops("t")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "exit_return_after_nested_if",
        says: &[("", Drops("s")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_return_borrowed_value",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "exit_return_in_let_if",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "exit_unreachable_else",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "extend_stores_borrow",
        says: &[("", Gets("refs")), ("", Gets("more"))],
        ..PROGRAM
    },
    Program {
        id: "field_arms_lenders_1402",
        says: &[("", Ends("s1", Shared)), ("", Ends("s2", Shared))],
        ..PROGRAM
    },
    Program {
        id: "field_arms_lenders_assign_1402",
        says: &[
            ("", Ends("r1", Shared)), ("", Ends("f1", Shared)), ("", Ends("g1", Shared)),
            ("", Ends("h2", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "field_arms_lenders_siblings_1402",
        says: &[
            ("", Ends("a1", Shared)), ("", Ends("a2", Shared)), ("", Ends("b1", Shared)),
            ("", Ends("b2", Shared)), ("", Ends("c1", Shared)), ("", Ends("m1", Mutable)),
            ("", Ends("n1", Shared)), ("", Gets("f.a")), ("", Ends("l1", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "field_borrow_through_ref_1073",
        says: &[
            ("", Borrows("self.items", Mutable)), ("", Gets("self")),
            ("", Borrows("self.items", Shared)), ("", Borrows("r.items", Mutable)), ("", Gets("r")),
        ],
        ..PROGRAM
    },
    Program {
        id: "field_compound_assign_through_ref",
        says: &[("", Copies("k", ""))],
        ..PROGRAM
    },
    Program {
        id: "field_lenders_1354",
        says: &[("", Ends("s1", Shared))],
        ..PROGRAM
    },
    Program {
        id: "field_method_call",
        says: &[("", Borrows("r.s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "field_of_method_result_assign",
        says: &[("", Drops("v"))],
        denies: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "field_read_through_ref",
        says: &[
            ("", Copies("p.x", "")), ("", Borrows("p.name", Shared)), ("", Copies("r.x", "")),
            ("", Gets("s")),
        ],
        denies: &[("", Copies("self", ""))],
        ..PROGRAM
    },
    Program {
        id: "field_through_box_2025",
        says: &[
            ("", Copies("b.x", "")), ("", Copies("rr.x", "")), ("", Copies("bb.x", "")),
            ("", Copies("n.val", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "field_value_borrow_find_closure_1100",
        says: &[("", Gets("r")), ("", Gets("m")), ("", Gets("self"))],
        ..PROGRAM
    },
    Program {
        id: "field_write_in_arm_end_659",
        says: &[("", Ends("s", Shared)), ("", Ends("s4", Shared))],
        ..PROGRAM
    },
    Program {
        id: "fields_maybe_all_moved_1583",
        says: &[("", Gone("p.b"))],
        ..PROGRAM
    },
    Program {
        id: "fn_called_twice",
        says: &[("", Moves("s1", "id")), ("", Moves("s2", "id")), ("", Drops("b"))],
        denies: &[("", Drops("s1")), ("", Drops("s2"))],
        ..PROGRAM
    },
    Program {
        id: "fn_item_local",
        says: &[("", Gets("f")), ("", Scope("f")), ("", Copies("a", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_pointer_local_call",
        says: &[("", Gets("f"))],
        denies: &[("", Moves("f", "t"))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_first_word",
        says: &[("", Borrows("my_string", Shared)), ("", Gets("word")), ("", Ends("my_string", Shared))],
        denies: &[("", Copies("first_word", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_iter_next",
        says: &[("", Ends("v", Shared))],
        denies: &[("", Borrows("it", Shared))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_longest",
        says: &[("", Ends("string1", Shared)), ("", Ends("string2", Shared))],
        denies: &[("", Copies("longest", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_longest_literal",
        says: &[("", Ends("string1", Shared))],
        denies: &[("", Copies("longest", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_methods",
        says: &[("", Ends("v", Shared)), ("", Ends("scores", Shared)), ("", Borrows("team", Shared))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_mut",
        says: &[("", Gets("x")), ("", Ends("v", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_reassign",
        says: &[("", Gets("r"))],
        denies: &[("", Copies("longest", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_struct_field",
        says: &[("", Gets("e.part"))],
        denies: &[("", Copies("first_sentence", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_through_param",
        denies: &[("", Copies("first_word", "")), ("", Copies("unwrap", ""))],
        ..PROGRAM
    },
    Program {
        id: "fn_ret_ref_unrelated_arg",
        says: &[("", Ends("a", Shared)), ("", Borrows("b", Shared))],
        denies: &[("", Copies("pick_first", ""))],
        ..PROGRAM
    },
    Program {
        id: "fnmut_call_unchanged",
        says: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "fnonce_call_conditional",
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "fnonce_call_copy_result",
        denies: &[("", Copies("g", "")), ("", Drops("g"))],
        ..PROGRAM
    },
    Program {
        id: "fnonce_call_drops_capture",
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "fnonce_call_nested_1140",
        denies: &[
            ("", Copies("f", "")), ("", Copies("g", "")), ("", Copies("h", "")),
            ("", Copies("k", "")), ("", Copies("m", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "fnonce_call_returns_capture",
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "fnonce_call_value_tail_1526",
        denies: &[("", Drops("c2")), ("", Drops("c3")), ("", Drops("c4"))],
        ..PROGRAM
    },
    Program {
        id: "fnonce_closure_moved_to_binding",
        denies: &[("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "for_array_borrow",
        says: &[
            ("", Gets("x")), ("", Borrows("s", Shared)), ("", Sometimes(&Ends("arr", Either))),
            ("", Drops("s")),
        ],
        ..PROGRAM
    },
    Program {
        id: "for_break_borrow_end",
        says: &[
            ("", Gets("a")), ("", Sometimes(&Ends("v", Either))), ("", Gets("d")), ("", Gets("s")),
            ("", Sometimes(&Ends("u", Either))), ("", Ends("u", Shared)), ("", Drops("u")),
        ],
        denies: &[("", Moves("v", "")), ("", Moves("w", ""))],
        ..PROGRAM
    },
    Program {
        id: "for_break_drops",
        denies: &[("", Copies("n", ""))],
        ..PROGRAM
    },
    Program {
        id: "for_consumed_ref_elems_1519",
        says: &[("", Sometimes(&Ends("words", Either)))],
        denies: &[("", Borrows("w", Shared))],
        ..PROGRAM
    },
    Program {
        id: "for_copy_arrow",
        says: &[("", Moves("a", "")), ("", Moves("pts", ""))],
        denies: &[("", Moves("names", "s")), ("", Moves("pts", "p"))],
        ..PROGRAM
    },
    Program {
        id: "for_copy_elems_1372",
        says: &[("", Moves("ys", ""))],
        ..PROGRAM
    },
    Program {
        id: "for_destructure_1390",
        says: &[("", Moves("names", ""))],
        ..PROGRAM
    },
    Program {
        id: "for_element_move",
        says: &[("", Moves("words", ""))],
        denies: &[("", Moves("words", "w"))],
        ..PROGRAM
    },
    Program {
        id: "for_element_move_forms",
        says: &[("", Moves("arr", "")), ("", Gets("w"))],
        denies: &[
            ("", Moves("arr", "w")), ("", Moves("more", "w")), ("", Moves("pairs", "w")),
            ("", Moves("drained", "w")),
        ],
        ..PROGRAM
    },
    Program {
        id: "for_head_moved_1129_1164",
        says: &[
            ("", Ends("v", Mutable)), ("", Moves("t.names", "")), ("", Moves("pair.0", "")),
            ("", Moves("self.names", "")),
        ],
        denies: &[("", Drops("self.names")), ("", Drops("t.names")), ("", Drops("pair.0"))],
        ..PROGRAM
    },
    Program {
        id: "for_iter_chain_borrow_end",
        says: &[
            ("", Ends("names", Shared)), ("", Ends("nums", Shared)), ("", Ends("words", Shared)),
            ("", Ends("tags", Mutable)), ("", Ends("s", Shared)), ("", Borrows("names", Shared)),
            ("", Borrows("nums", Shared)), ("", Borrows("words", Shared)), ("", Borrows("s", Shared)),
            ("", Gets("n")), ("", Gets("c")),
        ],
        ..PROGRAM
    },
    Program {
        id: "for_iter_method_borrow_1347",
        says: &[("", Sometimes(&Ends("q.items", Either))), ("", Borrows("v", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "for_iterator_drop",
        says: &[("", Moves("v", "")), ("", Moves("n", ""))],
        denies: &[
            ("", Drops("it3")), ("", Drops("v")), ("", Moves("into_iter", "")), ("", Moves("q", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "for_method_head_label",
        says: &[("", Sometimes(&Ends("w", Either)))],
        ..PROGRAM
    },
    Program {
        id: "for_moved_mut_binding_1511",
        says: &[("", Borrows("v", Mutable)), ("", Borrows("a", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "for_over_iterator_var",
        says: &[("", Borrows("s", Shared))],
        denies: &[("", Moves("w", "s")), ("", Moves("it2", "s"))],
        ..PROGRAM
    },
    Program {
        id: "for_pattern_rest_drop_1434",
        denies: &[("", NoDrop("element"))],
        ..PROGRAM
    },
    Program {
        id: "for_range",
        says: &[
            ("", Gets("i")), ("", Copies("i", "")), ("", Gets("_t")), ("", Borrows("s", Shared)),
            ("", Drops("s")),
        ],
        denies: &[("", Moves("i", "read"))],
        ..PROGRAM
    },
    Program {
        id: "for_ref_copy_str",
        says: &[
            ("", Ends("words", Shared)), ("", Ends("tags", Mutable)), ("", Drops("tags")),
            ("", Sometimes(&Ends("names", Either))),
        ],
        ..PROGRAM
    },
    Program {
        id: "for_ref_holder_1389",
        says: &[
            ("", Ends("a", Mutable)), ("", Ends("b", Mutable)), ("", Ends("d", Shared)),
            ("", Ends("e", Mutable)),
        ],
        denies: &[("", Borrows("more", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "for_ref_pattern_borrow",
        says: &[
            ("", Ends("v", Shared)), ("", Ends("pairs", Shared)), ("", Borrows("nums", Shared)),
            ("", Ends("nums", Shared)), ("", Ends("marks", Shared)), ("", Ends("w", Mutable)),
            ("", Gets("y")), ("", Gets("n")),
        ],
        ..PROGRAM
    },
    Program {
        id: "for_tuple_pattern_borrow",
        says: &[("", Ends("m", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "for_tuple_pattern_move",
        says: &[("", Moves("pairs", "")), ("", Moves("ids", ""))],
        denies: &[("", Drops("pairs")), ("", Drops("ids"))],
        ..PROGRAM
    },
    Program {
        id: "for_var_call_result",
        says: &[("", Gets("c")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "for_var_range",
        says: &[("", Gets("i")), ("", Scope("n"))],
        ..PROGRAM
    },
    Program {
        id: "freefn_call_in_println",
        says: &[("", Borrows("r", Shared))],
        ..PROGRAM
    },
    Program {
        id: "fubatch1_closure_capture_drops",
        says: &[("", Moves("v", "")), ("", Moves("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "fubatch1_rt23_mem_swap_references",
        says: &[("", Ends("a", Shared)), ("", Ends("b", Shared)), ("", Gets("r1")), ("", Gets("r2"))],
        ..PROGRAM
    },
    Program {
        id: "fubatch1_rt37_mut_mut_repoint_inner",
        says: &[("", Ends("b", Mutable)), ("", Ends("a", Mutable)), ("", Borrows("r1", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "fubatch1_rt38_shared_of_mut_vs_mut_of_shared",
        says: &[("", Ends("b", Shared)), ("", Ends("a", Shared)), ("", Gets("r_shared"))],
        ..PROGRAM
    },
    Program {
        id: "fubatch4_cond_assign_ref_loop_slant",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "generic_by_value_ref",
        says: &[("", Ends("s", Shared))],
        denies: &[("", Copies("id", "")), ("", Copies("Some", ""))],
        ..PROGRAM
    },
    Program {
        id: "generic_fn",
        says: &[("", Moves("s", "id"))],
        ..PROGRAM
    },
    Program {
        id: "generic_fn_param_call",
        says: &[("", Gets("f"))],
        ..PROGRAM
    },
    Program {
        id: "get_mut_param_967",
        says: &[("", Gets("v"))],
        ..PROGRAM
    },
    Program {
        id: "guard_arm_pairing_row_1441",
        says: &[("", NoDrop("y"))],
        ..PROGRAM
    },
    Program {
        id: "hashmap_entry_count",
        says: &[("", Gets("text")), ("", Drops("map"))],
        ..PROGRAM
    },
    Program {
        id: "hide_marker_fn",
        says: &[("", Moves("s", "helper"))],
        denies: &[("", Drops("some_string"))],
        ..PROGRAM
    },
    Program {
        id: "holder_borrows_1094",
        says: &[
            ("", Moves("v", "")), ("", Gets("arr")), ("", Borrows("c", Shared)),
            ("", Gets("shelf.items")),
        ],
        ..PROGRAM
    },
    Program {
        id: "holder_closure_capture",
        denies: &[("", Moves("map", "lens"))],
        ..PROGRAM
    },
    Program {
        id: "holder_closure_ref",
        denies: &[("", Moves("map", "it"))],
        ..PROGRAM
    },
    Program {
        id: "holder_consumed",
        denies: &[("", Moves("iter", "it"))],
        ..PROGRAM
    },
    Program {
        id: "holder_drop_call",
        says: &[("", Moves("refs", ""))],
        ..PROGRAM
    },
    Program {
        id: "holder_drop_resource",
        says: &[("", Drops("refs")), ("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "holder_iflet_call",
        says: &[("", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "holder_iter_get",
        says: &[("", Ends("v", Shared))],
        denies: &[("", Moves("iter", "it")), ("", Copies("get", ""))],
        ..PROGRAM
    },
    Program {
        id: "holder_iter_mut",
        denies: &[("", Moves("iter_mut", "it"))],
        ..PROGRAM
    },
    Program {
        id: "holder_match_pattern",
        says: &[("", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "holder_moved",
        says: &[("", Moves("it2", "consume"))],
        denies: &[("", Drops("it2"))],
        ..PROGRAM
    },
    Program {
        id: "holder_moved_borrow_1198_1199",
        says: &[
            ("", Ends("s", Shared)), ("", Ends("s2", Shared)), ("", Gets("x")),
            ("", Moves("other.r", "o.inner.r")),
        ],
        ..PROGRAM
    },
    Program {
        id: "holder_moved_into_call_1448",
        says: &[("", Ends("v", Shared)), ("", Ends("v", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "holder_reassign",
        denies: &[("", Moves("iter", "it"))],
        ..PROGRAM
    },
    Program {
        id: "holder_ref_ends_first",
        says: &[("", Gets("third"))],
        ..PROGRAM
    },
    Program {
        id: "holder_ref_param_iter",
        denies: &[("", Moves("iter", "it"))],
        ..PROGRAM
    },
    Program {
        id: "holder_ref_param_iter_mut",
        denies: &[("", Moves("iter_mut", "it"))],
        ..PROGRAM
    },
    Program {
        id: "holder_return_clear_of_leg_1476",
        says: &[("", Gets("pair"))],
        ..PROGRAM
    },
    Program {
        id: "holder_scrutinee_1447",
        says: &[("", Gets("e")), ("", Ends("v", Shared)), ("", Ends("v", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "holder_struct_from_call",
        says: &[("", Gets("ex.part"))],
        ..PROGRAM
    },
    Program {
        id: "holder_tuple_literal_1459",
        says: &[
            ("", Ends("a", Shared)), ("", Ends("b", Shared)), ("", Ends("c", Shared)),
            ("", Ends("g", Shared)), ("", Gets("mn")),
        ],
        ..PROGRAM
    },
    Program {
        id: "if_arm_on_split_line",
        says: &[("", Moves("s", "take"))],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_as_let_rhs",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "if_body_on_split_line",
        says: &[
            ("", Drops("_s")), ("", Gets("c")), ("", Moves("s", "take")), ("", Borrows("s", Shared)),
        ],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_borrow_in_body",
        says: &[("", Gets("n")), ("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "if_branch_nested_decls",
        says: &[("", Drops("z")), ("", Gets("n"))],
        denies: &[("", NoUse("z")), ("", NoUse("n"))],
        ..PROGRAM
    },
    Program {
        id: "if_else_arm_columns",
        says: &[
            ("", Drops("_s")), ("", Gets("c")), ("", Moves("s", "take")), ("", Borrows("s", Shared)),
        ],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_else_both_return",
        says: &[("", Moves("q", "caller")), ("", Moves("b", "caller"))],
        denies: &[("", Drops("q")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "if_else_move_both",
        says: &[("", Moves("s", "consume"))],
        ..PROGRAM
    },
    Program {
        id: "if_else_move_join",
        says: &[("", Moves("s", "consume"))],
        ..PROGRAM
    },
    Program {
        id: "if_else_mut_reassign",
        says: &[("", Moves("s", "consume"))],
        ..PROGRAM
    },
    Program {
        id: "if_exit_borrow_end",
        says: &[("", Sometimes(&Ends("v", Either))), ("", Ends("t", Shared))],
        denies: &[("", Moves("v", "")), ("", Moves("t", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_let_binding_borrow",
        says: &[("", Borrows("x", Shared)), ("", Gets("a"))],
        denies: &[("", Moves("x", "a")), ("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_let_binding_copy",
        denies: &[("", Moves("y", "b"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_binding_move",
        denies: &[("", Copies("name", "")), ("", Copies("opt", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_let_copy_and_move_out_of_scrutinee",
        denies: &[("", Moves("msg", "n")), ("", Copies("msg", ""))],
        ..PROGRAM
    },
    Program {
        id: "if_let_inside_body",
        says: &[("", Gets("n")), ("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_no_else",
        says: &[("", Borrows("x", Shared)), ("", Drops("x"))],
        denies: &[("", Moves("Some", "opt"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_no_else_move",
        says: &[("", Moves("s", "take")), ("", NoDrop("opt"))],
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_scrutinee_move",
        denies: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_scrutinee_move_else_move",
        says: &[("", Moves("t", ""))],
        denies: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_struct_fields_unused",
        says: &[("", Gets("p.x")), ("", Gets("p.y"))],
        denies: &[("", Moves("Some", "o")), ("", NoUse("p.x")), ("", NoUse("p.y"))],
        ..PROGRAM
    },
    Program {
        id: "if_let_with_macro",
        says: &[("", Borrows("x", Shared)), ("", Scope("x"))],
        ..PROGRAM
    },
    Program {
        id: "if_no_else",
        says: &[("", Moves("s", "consume"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "if_no_else_partial_move",
        says: &[("", Moves("p.name", "n")), ("", Drops("p.nick"))],
        ..PROGRAM
    },
    Program {
        id: "if_no_else_read_only",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "iflet_call_borrow_else",
        says: &[
            ("", Ends("x", Mutable)), ("", Drops("x")), ("", Ends("v", Mutable)), ("", Drops("v")),
            ("", Ends("w", Mutable)), ("", Drops("w")), ("", Drops("t")),
        ],
        ..PROGRAM
    },
    Program {
        id: "iflet_copy_ref_out_of_option",
        says: &[("", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "iflet_tuple_pattern",
        says: &[("", Drops("key"))],
        denies: &[
            ("", Drops("x")), ("", Drops("y")), ("", Drops("p")), ("", Drops("q")),
            ("", Drops("entry")),
        ],
        ..PROGRAM
    },
    Program {
        id: "inclusive_range_loop_enters",
        says: &[("", Scope("s"))],
        ..PROGRAM
    },
    Program {
        id: "index_assign",
        denies: &[("", Drops("s")), ("", Drops("p.name"))],
        ..PROGRAM
    },
    Program {
        id: "index_assign_through_ref",
        says: &[("", Ends("v", Mutable))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "index_copy_read",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "inherent_method_one_field",
        says: &[("", Borrows("h", Shared)), ("", Scope("h"))],
        denies: &[("", Drops("h"))],
        ..PROGRAM
    },
    Program {
        id: "inherent_method_receivers",
        says: &[
            ("", Drops("inner")), ("", Borrows("c", Mutable)), ("", Borrows("c", Shared)),
            ("", Ends("p", Shared)), ("", Borrows("pair", Shared)), ("", Drops("pair.0")),
            ("", Borrows("pt", Shared)),
        ],
        denies: &[("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "inherent_method_rectangle",
        says: &[("", Borrows("r", Shared)), ("", Scope("r"))],
        denies: &[("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "inherent_method_unit_struct",
        says: &[("", Borrows("m", Shared)), ("", Borrows("n", Shared))],
        denies: &[("", Moves("Marker", "m"))],
        ..PROGRAM
    },
    Program {
        id: "inline_exit_1004",
        says: &[("", Moves("f", "x")), ("", Moves("p", "y"))],
        denies: &[("", Borrows("g", Shared)), ("", Borrows("q", Shared)), ("", Borrows("b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "inline_exit_nested_1013",
        says: &[
            ("", Moves("f", "x")), ("", Drops("g")), ("", Moves("p", "y")), ("", Drops("q")),
            ("", Drops("b")), ("", Moves("d", "w")),
        ],
        denies: &[
            ("", Borrows("g", Shared)), ("", Borrows("q", Shared)), ("", Borrows("e", Shared)),
            ("", Borrows("h", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "inner_block_before_all_exit_1139",
        says: &[("", Drops("b")), ("", Drops("d")), ("", Drops("e")), ("", Drops("f"))],
        ..PROGRAM
    },
    Program {
        id: "intR12_chain_part_conditions",
        says: &[
            ("", On("stop is true", &Moves("s", ""))),
            ("", On("stop is true", &Borrows("v", Mutable))), ("", On("a is true", &Moves("s", ""))),
            ("", Gets("ok")),
        ],
        ..PROGRAM
    },
    Program {
        id: "interior_mut_calls",
        says: &[("", Borrows("c", Shared)), ("", Borrows("hits", Shared)), ("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "interior_mut_lend",
        says: &[
            ("", Borrows("c", Shared)), ("", Borrows("r", Shared)), ("", Borrows("shared", Shared)),
            ("", Borrows("s", Shared)), ("", Borrows("m", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "interior_mut_opaque",
        says: &[
            ("", Borrows("fns", Shared)), ("", Borrows("c", Shared)), ("", Borrows("cells", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "interior_mut_user_borrow_mut",
        says: &[("", Borrows("counter", Shared))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_closure_break",
        denies: &[("", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_replace_referent",
        says: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_review_closure",
        denies: &[("", Moves("c", "z"))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_review_drop",
        says: &[("", Drops("b")), ("", NoDrop("p.0"))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_review_exits",
        denies: &[("", Copies("b", ""))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_sibling_move",
        says: &[("", Gets("tp.1"))],
        ..PROGRAM
    },
    Program {
        id: "issue_1909_skipped_tail",
        denies: &[("", Drops("tp.0"))],
        ..PROGRAM
    },
    Program {
        id: "iter_holder_copied_1399",
        says: &[("", Gets("refs")), ("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "iter_next_into_holder_1395",
        says: &[("", Gets("refs"))],
        ..PROGRAM
    },
    Program {
        id: "iter_on_mut_ref_1059",
        says: &[
            ("", Gets("v")), ("", Borrows("self.items", Mutable)),
            ("", Borrows("self.items", Shared)), ("", Gets("self")),
        ],
        ..PROGRAM
    },
    Program {
        id: "join_after_early_exit",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1595_struct_arm_parts_moved",
        says: &[("", NoUse("de.a")), ("", Gone("op.a"))],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1632_extend_field_loan",
        says: &[("", Gets("z"))],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1689_kept_field_loans",
        says: &[("", Borrows("s.0", Shared)), ("", Gets("v"))],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/1699_try_projected_place",
        says: &[("", Gone("nested")), ("", Scope("moved"))],
        denies: &[("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/call_slot_transfers_1898",
        says: &[("", Borrows("q", Shared))],
        ..PROGRAM
    },
    Program {
        id: "known_bugs/projected_receiver_loans_1898",
        says: &[("", Gets("empty")), ("", Gets("a.0"))],
        ..PROGRAM
    },
    Program {
        id: "labeled_block_pattern_1226",
        says: &[
            ("", Moves("s", "x")), ("", Moves("t", "x")), ("", Moves("u", "a")),
            ("", Moves("v", "a")),
        ],
        ..PROGRAM
    },
    Program {
        id: "labeled_block_value_1134",
        says: &[
            ("", Moves("b", "x")), ("", Moves("f", "take")), ("", Moves("g", "take")),
            ("", Gets("r")), ("", Ends("h", Shared)), ("", Copies("m", "")), ("", Moves("p", "w")),
        ],
        ..PROGRAM
    },
    Program {
        id: "labeled_loop",
        says: &[("", Gets("n")), ("", Copies("n", ""))],
        denies: &[("", Moves("n", "read"))],
        ..PROGRAM
    },
    Program {
        id: "lent_fork_join_dots_1371",
        says: &[("", Ends("v", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "let_copy_assigned_after_return_930",
        says: &[("", Gets("n")), ("", Gets("m"))],
        ..PROGRAM
    },
    Program {
        id: "let_ctor_conditional_1225",
        denies: &[
            ("", Moves("d", "_x")), ("", Moves("e", "_x")), ("", Moves("f", "_y")),
            ("", Moves("g", "_y")), ("", Drops("d")), ("", Drops("e")), ("", Drops("h")),
            ("", Drops("j")),
        ],
        ..PROGRAM
    },
    Program {
        id: "let_else_borrow_ends_in_else_1573",
        says: &[("", Gets("total")), ("", Gets("s"))],
        ..PROGRAM
    },
    Program {
        id: "let_else_exit_drops_906",
        says: &[("", Drops("p.b")), ("", Gone("q.a")), ("", Drops("q.b"))],
        denies: &[("", Drops("o")), ("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "let_else_holder_1446",
        says: &[("", Gets("f"))],
        ..PROGRAM
    },
    Program {
        id: "let_else_holder_return_1458",
        says: &[("", Ends("u", Mutable)), ("", Drops("v")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "let_else_move_1133",
        says: &[("", Moves("a", ""))],
        ..PROGRAM
    },
    Program {
        id: "let_else_nested_exit_1500",
        says: &[("", Drops("o")), ("", Drops("p")), ("", Drops("q"))],
        ..PROGRAM
    },
    Program {
        id: "let_else_nested_part_899",
        says: &[("", Moves("t.0", "")), ("", Copies("t.1", "")), ("", NoDrop("t")), ("", Drops("p.b"))],
        denies: &[("", Copies("u", ""))],
        ..PROGRAM
    },
    Program {
        id: "let_else_repoint_unused_1579",
        says: &[("", Ends("v", Shared)), ("", Ends("o", Shared)), ("", Ends("s2", Shared))],
        ..PROGRAM
    },
    Program {
        id: "let_else_slice_1934",
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "let_else_temp_fork_1481",
        denies: &[("", Moves("res", "v")), ("", Moves("opt_pair", "b"))],
        ..PROGRAM
    },
    Program {
        id: "let_if_else_arm_columns",
        says: &[("", Gets("c")), ("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "let_pattern_literal_temp_scopes",
        says: &[("", Moves("b", "")), ("", Moves("c", "")), ("", Copies("j", ""))],
        denies: &[("", Moves("b", "x")), ("", Drops("b")), ("", Drops("d")), ("", Moves("i", ""))],
        ..PROGRAM
    },
    Program {
        id: "let_pattern_literal_unbound_moves",
        says: &[
            ("", Moves("t", "")), ("", Moves("n", "")), ("", Moves("m", "x")), ("", Drops("z")),
            ("", Gets("name")), ("", Gets("k")), ("", Drops("x")),
        ],
        denies: &[
            ("", Moves("n", "x")), ("", Drops("s")), ("", Drops("t")), ("", Drops("c")),
            ("", Drops("d")), ("", Drops("f")), ("", Drops("g")), ("", Drops("h")), ("", Drops("m")),
            ("", Drops("n")), ("", Drops("q")), ("", Drops("r")), ("", Drops("u")), ("", Drops("w")),
        ],
        ..PROGRAM
    },
    Program {
        id: "let_ref_arms_1069",
        says: &[
            ("", Ends("t", Shared)), ("", Ends("s", Shared)), ("", Ends("b", Mutable)),
            ("", Ends("a", Mutable)), ("", Drops("b")), ("", Ends("x", Shared)),
            ("", Ends("y", Shared)), ("", Ends("z", Shared)), ("", Ends("p", Shared)),
            ("", Ends("q", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "let_ref_binding_borrows",
        says: &[
            ("", Gets("r")), ("", Borrows("s", Shared)), ("", Drops("w")), ("", Gets("name")),
            ("", Ends("p.name", Shared)), ("", Gets("k")),
        ],
        denies: &[
            ("", Drops("u")), ("", Copies("s", "")), ("", Moves("w", "m")), ("", Copies("p", "")),
            ("", Copies("x", "")), ("", Copies("u", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "let_ref_then_owner_same_name",
        says: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "let_tuple_branch_value_1007",
        denies: &[
            ("", Drops("t")), ("", Drops("t.0")), ("", Drops("t.1")), ("", Moves("h", "b")),
            ("", Moves("k", "a")), ("", Moves("p", "y")), ("", Moves("q", "x")),
            ("", Moves("r", "y")), ("", Moves("s", "x")), ("", Drops("pr")), ("", Drops("pr.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "let_tuple_wild_branch_1011",
        says: &[
            ("", Moves("f", "a")), ("", Moves("h", "a")), ("", Moves("p", "")), ("", Moves("r", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "let_x_block_break_skip_1507",
        denies: &[("", Drops("s2"))],
        ..PROGRAM
    },
    Program {
        id: "lifetime_excerpt",
        says: &[("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "literal_elem_binding_1281",
        says: &[("", Gets("a")), ("", Gets("b")), ("", Gets("s")), ("", Moves("t", "s"))],
        ..PROGRAM
    },
    Program {
        id: "literal_holds_refs_1433",
        says: &[
            ("", Gets("pairs")), ("", Gets("shared")), ("", Gets("r")), ("", Gets("x")),
            ("", Gets("y")),
        ],
        ..PROGRAM
    },
    Program {
        id: "loan_returned_in_one_arm_1417",
        says: &[("", Ends("b", Shared)), ("", Ends("b", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "loop_back_edge_move_992",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "loop_body",
        says: &[
            ("", Gets("n")), ("", Copies("n", "")), ("", Gets("_t")), ("", Borrows("s", Shared)),
            ("", Drops("s")),
        ],
        denies: &[("", Moves("n", "read"))],
        ..PROGRAM
    },
    Program {
        id: "loop_body_local_drop",
        denies: &[("", Drops("moved"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_after_move",
        denies: &[("", Drops("s")), ("", Drops("t")), ("", Drops("u")), ("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_destructure_init_1396",
        says: &[("", Gets("n"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_join_1296",
        says: &[("", Moves("j", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_reassign_drop",
        says: &[("", Drops("r")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_ref_lender",
        says: &[
            ("", Ends("a", Mutable)), ("", Ends("b", Shared)), ("", Ends("c", Mutable)),
            ("", Drops("c")), ("", Ends("d", Mutable)), ("", Drops("d")), ("", Ends("e", Shared)),
            ("", Ends("f", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "loop_break_several_fallthrough",
        says: &[("", Moves("k", "r")), ("", Moves("j", "r")), ("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_several_locals",
        says: &[("", Drops("r")), ("", Drops("w")), ("", Drops("v"))],
        denies: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_several_receivers",
        says: &[("", Drops("r")), ("", Moves("p", "take")), ("", Copies("k", "")), ("", Scope("m"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_several_tuple",
        says: &[("", Moves("x", "s")), ("", Moves("y", "s")), ("", Drops("s")), ("", Gets("n"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_several_values",
        says: &[("", Moves("b", "r")), ("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value",
        says: &[("", Gets("_t")), ("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_cond_receivers",
        says: &[("", Moves("s", "r")), ("", Moves("z", "take")), ("", Drops("r"))],
        denies: &[("", Drops("x")), ("", Drops("z"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_in_branch",
        says: &[("", Drops("r")), ("", Drops("q"))],
        denies: &[("", Drops("a")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_labelled",
        says: &[("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_local",
        says: &[("", Drops("r")), ("", Drops("q"))],
        denies: &[("", Moves("j", "the"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_moved",
        says: &[("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_outer_var",
        says: &[("", Drops("r"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "loop_break_value_receivers",
        says: &[("", Moves("k", "r")), ("", Moves("z", "take")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "loop_exit_kept_1000",
        says: &[
            ("", Gets("s")), ("", Drops("s")), ("", Drops("r")), ("", Gets("p")),
            ("", Gets("p.name")), ("", Gets("p.n")), ("", Drops("p")), ("", Drops("p.name")),
        ],
        ..PROGRAM
    },
    Program {
        id: "loop_given_round_1001",
        says: &[("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "loop_move_before_break_980",
        says: &[("", NoDrop("s")), ("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "loop_value_returned_1171",
        says: &[
            ("", Moves("s", "caller")), ("", Moves("a", "caller")), ("", Moves("b", "caller")),
            ("", Moves("d", "caller")), ("", Moves("h", "caller")),
        ],
        denies: &[("", Drops("s")), ("", Drops("d"))],
        ..PROGRAM
    },
    Program {
        id: "loop_var_in_branch",
        says: &[("", Gets("i"))],
        ..PROGRAM
    },
    Program {
        id: "loop_var_name_reuse",
        says: &[
            ("", Sometimes(&Ends("v", Either))), ("", Ends("v", Shared)), ("", Ends("w", Shared)),
            ("", Ends("u", Shared)), ("", Gets("s")), ("", Ends("o", Shared)),
            ("", Ends("t", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "macro_dbg",
        says: &[("", Borrows("a", Shared)), ("", Ends("b", Shared)), ("", Copies("x", ""))],
        denies: &[("", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "macro_format_args_borrow",
        denies: &[("", Moves("s", "println")), ("", Borrows("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "macro_match_arm_body",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "macro_rhs_acquire_line",
        says: &[("", Drops("words"))],
        denies: &[("", Moves("words", ""))],
        ..PROGRAM
    },
    Program {
        id: "manually_drop_by_hand",
        says: &[("", Drops("h.b")), ("", Drops("s"))],
        denies: &[("", Drops("md")), ("", Moves("m2", "ManuallyDrop::take")), ("", Drops("m2"))],
        ..PROGRAM
    },
    Program {
        id: "manually_drop_local",
        says: &[("", Drops("h.b"))],
        denies: &[("", Drops("md")), ("", Drops("h.a"))],
        ..PROGRAM
    },
    Program {
        id: "manually_drop_maybe_moved_1147",
        says: &[("", Gone("s.a"))],
        denies: &[
            ("", Drops("md")), ("", Drops("ma")), ("", Drops("ml")), ("", Drops("mi")),
            ("", Drops("mo")), ("", Drops("u.m")), ("", Drops("s.m")), ("", Drops("t.m")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_arm_binding_if_same_line",
        says: &[("", Moves("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_hover_per_segment",
        says: &[("", Gets("n")), ("", Gets("first")), ("", Borrows("v", Shared)), ("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_let_local",
        says: &[("", Gets("first"))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_let_owned_move",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_macro_body",
        says: &[("", Drops("s")), ("", Scope("n")), ("", Drops("e"))],
        denies: &[("", Moves("Ok", "res"))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_macro_ref_binding",
        says: &[("", Ends("opt", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_nested_if_let",
        says: &[("", Gets("y")), ("", Scope("x"))],
        denies: &[("", NoUse("y"))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_on_split_line",
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_arm_with_let",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "match_binding_end_in_nested_arm_1513",
        says: &[("", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "match_call_borrow_arms",
        says: &[
            ("", Ends("x", Mutable)), ("", Drops("x")), ("", Ends("v", Mutable)), ("", Drops("v")),
            ("", Ends("w", Mutable)), ("", Drops("w")), ("", Ends("t", Shared)), ("", Drops("t")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_copy_ref_out_of_option",
        says: &[("", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_copy_ref_out_of_tuple",
        says: &[("", Copies("pair.0", "")), ("", Copies("pair.1", ""))],
        denies: &[("", Copies("pair", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_diverging_arm",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "match_five_arms",
        says: &[("", Drops("_s")), ("", Gets("n")), ("", Borrows("s", Shared))],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_assigns_247",
        says: &[("", Drops("z"))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_assigns_call_ref_1068",
        denies: &[("", NoUse("r"))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_assigns_ref_603",
        denies: &[("", NoUse("r"))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_assigns_ref_after_603",
        says: &[("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_borrow",
        says: &[("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_lends_mut_248",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_let_chain",
        says: &[("", Drops("words")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "match_guard_reads_binding",
        says: &[("", Drops("t")), ("", Moves("opt", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_if_let_guard",
        says: &[("", Scope("m")), ("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "match_on_borrow_binding_1235",
        says: &[
            ("", Gets("s")), ("", Borrows("t", Shared)), ("", Borrows("t", Mutable)),
            ("", Copies("r", "")), ("", Drops("t")),
        ],
        denies: &[
            ("", Copies("t", "")), ("", Moves("t", "s")), ("", Copies("v", "")),
            ("", Copies("p.name", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_on_temporary_one_line",
        says: &[("", Moves("c", "")), ("", Moves("d", ""))],
        denies: &[("", Drops("c")), ("", Drops("d")), ("", Moves("c", "Some")), ("", Moves("Some", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_on_temporary_variants",
        denies: &[
            ("", Drops("d")), ("", Moves("b", "Some")), ("", Moves("c", "Some")), ("", Drops("b")),
            ("", Drops("c")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_one_arm",
        says: &[("", Moves("s", "x")), ("", Borrows("x", Shared)), ("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "match_range_pattern",
        says: &[("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_ref_binding_last_use",
        says: &[("", Borrows("t.0", Shared)), ("", Ends("t.0", Shared)), ("", Borrows("t.0", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "match_ref_binding_last_use_arms",
        says: &[("", Borrows("o", Shared)), ("", Ends("o", Shared)), ("", Borrows("o", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "match_ref_guard_unused",
        says: &[("", Borrows("o", Shared)), ("", Ends("o", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_ref_mut_guard_last_use",
        says: &[("", Borrows("o", Mutable)), ("", Ends("o", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "match_scrutinee_move",
        denies: &[("", Drops("v")), ("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "match_shared_ref_binding_last_use",
        says: &[("", Borrows("t", Shared)), ("", Ends("t", Shared))],
        ..PROGRAM
    },
    Program {
        id: "match_str_literal_arms",
        says: &[("", Gets("msg"))],
        ..PROGRAM
    },
    Program {
        id: "match_three_arm_columns",
        says: &[("", Drops("_s")), ("", Gets("n")), ("", Borrows("s", Shared))],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_three_arms_nested_middle",
        says: &[
            ("", Drops("_s")), ("", Gets("n")), ("", Moves("s", "consume")),
            ("", Borrows("s", Shared)),
        ],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "match_tuple_destructure",
        says: &[
            ("", Borrows("x", Shared)), ("", Borrows("y", Shared)), ("", Drops("x")),
            ("", Drops("y")), ("", Moves("pair.0", "x")), ("", Moves("pair.1", "y")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_tuple_literal_moves",
        says: &[
            ("", Moves("t.0", "first")), ("", Copies("t.1.0", "")), ("", Moves("t.1.1", "second")),
            ("", Drops("second")),
        ],
        ..PROGRAM
    },
    Program {
        id: "match_unchanged_merge",
        says: &[("", Drops("opt"))],
        ..PROGRAM
    },
    Program {
        id: "match_with_guard",
        says: &[("", Copies("n", "")), ("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "maybe_held_if_1034",
        says: &[("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "maybe_held_then_exit_1533",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "maybe_moved_into_loop_1012",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "maybe_moved_returned_1037",
        denies: &[("", Drops("q"))],
        ..PROGRAM
    },
    Program {
        id: "mem_drop_states_drop",
        says: &[("", Moves("s", "drop")), ("", Moves("s", "")), ("", Copies("n", ""))],
        denies: &[("", Moves("n", ""))],
        ..PROGRAM
    },
    Program {
        id: "mem_swap_ref_vars_1230",
        says: &[("", Ends("b", Shared)), ("", Ends("c", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "method_addrof_receiver",
        says: &[("", Borrows("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "method_arg_unnamed_receiver",
        denies: &[("", Drops("item"))],
        ..PROGRAM
    },
    Program {
        id: "method_autoref_receiver",
        says: &[
            ("", Borrows("s", Shared)), ("", Borrows("s", Mutable)), ("", Borrows("v", Mutable)),
            ("", Borrows("*b", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "method_call_in_println",
        says: &[("", Borrows("r", Shared))],
        ..PROGRAM
    },
    Program {
        id: "method_call_in_unnamed_receiver_arg",
        says: &[("", Borrows("s", Shared)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "method_chain_args",
        says: &[
            ("", Moves("n", "push")), ("", Borrows("opt", Mutable)),
            ("", Moves("default", "unwrap_or")), ("", Drops("opt")), ("", Borrows("needle", Shared)),
        ],
        denies: &[("", Drops("n")), ("", Drops("default")), ("", Moves("opt", "unwrap_or"))],
        ..PROGRAM
    },
    Program {
        id: "method_chain_ref_copy_result",
        says: &[("", Scope("k")), ("", Scope("w")), ("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "method_chain_temporaries",
        says: &[("", Borrows("b", Mutable)), ("", Borrows("s", Shared)), ("", Drops("s"))],
        denies: &[("", Moves("s", "into_bytes"))],
        ..PROGRAM
    },
    Program {
        id: "method_named_like_var",
        says: &[("", Gets("len")), ("", Borrows("s", Shared))],
        denies: &[("", Copies("len", ""))],
        ..PROGRAM
    },
    Program {
        id: "move_closure_copy_capture",
        says: &[("", Drops("f")), ("", Drops("p.name")), ("", Gets("g")), ("", Scope("g"))],
        denies: &[("", Drops("g"))],
        ..PROGRAM
    },
    Program {
        id: "move_into_call_same_line_borrow_end",
        says: &[("", Moves("s", "takes")), ("", Ends("t", Shared))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "move_into_call_shared_line",
        says: &[("", Moves("b", "take"))],
        denies: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "move_mutref",
        says: &[("", Moves("r", "r2")), ("", Gets("r2"))],
        ..PROGRAM
    },
    Program {
        id: "move_return",
        says: &[("", Moves("s", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "mutAssignOp",
        says: &[("", Gets("x")), ("", Borrows("x", Mutable)), ("", Gets("z")), ("", Gets("z2"))],
        ..PROGRAM
    },
    Program {
        id: "mutRef",
        says: &[
            ("", Gets("x")), ("", Borrows("x", Mutable)), ("", Copies("*y", "")),
            ("", Ends("x", Mutable)), ("", Borrows("x", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "mut_borrow_of_ref_var_914",
        says: &[
            ("", Borrows("m", Mutable)), ("", Gets("k")), ("", Borrows("x", Mutable)),
            ("", Gets("r")), ("", Gets("q")), ("", Gets("s")),
        ],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_moved_holder_1237",
        says: &[
            ("", Borrows("s", Mutable)), ("", Borrows("t", Mutable)), ("", Borrows("u", Mutable)),
            ("", Borrows("v", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_moved_into_loop_1365",
        says: &[("", Borrows("w", Mutable)), ("", Ends("w", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_moved_into_result_1128",
        says: &[
            ("", Moves("r1", "id")), ("", Borrows("s", Mutable)), ("", Moves("r5", "k5")),
            ("", Moves("r6", "k6.0")), ("", Drops("k4")),
        ],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_param_into_holder_1289",
        says: &[("", Drops("k"))],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_param_moved_1205",
        says: &[("", Moves("r", "id"))],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_passed_as_shared_1329",
        denies: &[("", Copies("r", ""))],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_to_ref_write_end_904",
        says: &[("", Gets("x")), ("", Gets("y")), ("", Gets("m")), ("", Gets("o")), ("", Gets("refs"))],
        ..PROGRAM
    },
    Program {
        id: "mut_ref_to_shared_temp_1131",
        says: &[("", Gets("r")), ("", Ends("x", Shared)), ("", Ends("z", Shared))],
        ..PROGRAM
    },
    Program {
        id: "mutableReferences",
        says: &[("", Borrows("s", Mutable)), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "mutref_after_shared_borrows",
        says: &[("", Gets("r3"))],
        ..PROGRAM
    },
    Program {
        id: "mutref_coerced_reborrow",
        denies: &[("", Moves("r", "r2"))],
        ..PROGRAM
    },
    Program {
        id: "mutref_moved_into_generic",
        says: &[("", Moves("y", "take")), ("", Ends("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "mutref_moved_on",
        says: &[
            ("", Moves("r", "r2")), ("", Moves("r2", "r3")), ("", Ends("s", Mutable)),
            ("", Moves("q", "q2")), ("", Ends("t", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "mutref_param_push_str",
        says: &[("", Gets("some_string"))],
        ..PROGRAM
    },
    Program {
        id: "mutref_self_method",
        says: &[("", Gets("self"))],
        ..PROGRAM
    },
    Program {
        id: "mv_back",
        says: &[("", Moves("s", "y")), ("", Moves("c", "s₂"))],
        denies: &[("", Drops("c")), ("", Copies("s", "")), ("", Copies("c", ""))],
        ..PROGRAM
    },
    Program {
        id: "n30_let_else_continue",
        says: &[("", Gets("keys"))],
        ..PROGRAM
    },
    Program {
        id: "nested_arm_lender_end_1418",
        says: &[("", Ends("v", Shared)), ("", Moves("t", ""))],
        ..PROGRAM
    },
    Program {
        id: "nested_arm_local_borrowed_1522",
        says: &[("", Drops("p")), ("", Drops("p.b")), ("", Drops("s4"))],
        ..PROGRAM
    },
    Program {
        id: "nested_block_in_branch_scope_end",
        says: &[("", Drops("u")), ("", Drops("w")), ("", Drops("m")), ("", Drops("k"))],
        ..PROGRAM
    },
    Program {
        id: "nested_ext_temp_field_1346",
        denies: &[("", Borrows("age", Shared)), ("", Borrows("name", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "nested_fields_params_patterns",
        says: &[
            ("", Copies("r.tl.x", "")), ("", Copies("m.tl.y", "")), ("", Copies("n.tl.x", "")),
            ("", Copies("t.tl.y", "")),
        ],
        denies: &[("", Moves("Some", "k")), ("", Moves("Some", "o"))],
        ..PROGRAM
    },
    Program {
        id: "nested_match_arm_binding",
        says: &[("", Gets("x"))],
        denies: &[("", NoUse("x"))],
        ..PROGRAM
    },
    Program {
        id: "nested_struct_borrow",
        says: &[("", Gets("p")), ("", Ends("r.a.b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nested_struct_move",
        says: &[("", Moves("r.a.b", "x"))],
        ..PROGRAM
    },
    Program {
        id: "nested_struct_moved_into_fn",
        says: &[("", Drops("i.v"))],
        denies: &[("", Drops("o.inner.v")), ("", Drops("q.inner.v"))],
        ..PROGRAM
    },
    Program {
        id: "nested_struct_passref",
        says: &[("", Borrows("r.a", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_argument_owner",
        says: &[("", Borrows("copy", Shared)), ("", Borrows("t", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_callee_short_names",
        says: &[("", Moves("s", "")), ("", Moves("t", "")), ("", Moves("u", "")), ("", Moves("w", ""))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_neon_p03_callee_name",
        says: &[("", Moves("fallback", ""))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_neon_p07_opened_drop",
        says: &[("", NoDrop("self"))],
        denies: &[("", Drops("self"))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_neon_p18_whole_move",
        says: &[("", NoDrop("rec"))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_neon_p23_excerpt_region",
        says: &[("", Ends("excerpt", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_neon_p40_argument_owner",
        says: &[("", Borrows("copy", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_opened_drop",
        denies: &[("", Drops("self")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_receiver_element",
        says: &[("", Borrows("*boxed", Shared)), ("", Borrows("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nfix1_whole_move_scope_end",
        says: &[
            ("", NoDrop("rec")), ("", Drops("rec")), ("", Gone("rec.name")), ("", Drops("rec.body")),
        ],
        ..PROGRAM
    },
    Program {
        id: "nll_two_borrows",
        says: &[("", Ends("x", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "no_drop_iter",
        says: &[("", Scope("it2")), ("", Borrows("it2", Shared)), ("", Drops("w"))],
        denies: &[("", Drops("it2"))],
        ..PROGRAM
    },
    Program {
        id: "no_drop_reassign_branch",
        says: &[("", Scope("p"))],
        denies: &[("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "non_ascii_names_1160",
        says: &[
            ("", Moves("café", "t")), ("", Moves("t", "länge")), ("", Gets("n")),
            ("", Gets("p.größe")),
        ],
        denies: &[("", Drops("café"))],
        ..PROGRAM
    },
    Program {
        id: "non_copy_struct_move",
        says: &[("", Gets("p")), ("", Scope("p"))],
        denies: &[("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "nrfix4_index_fn_in_index",
        says: &[("", Borrows("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "nrfix4_protocol_by_occurrence",
        says: &[("", Borrows("w", Shared))],
        ..PROGRAM
    },
    Program {
        id: "one_row_arm_event_solid_1373",
        says: &[("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "oneline_if_repoint_1188",
        says: &[("", Ends("d", Shared)), ("", Ends("k", Shared))],
        ..PROGRAM
    },
    Program {
        id: "operator_not_actor_908",
        says: &[
            ("", Copies("item", "")), ("", Copies("x", "")), ("", Copies("y", "")),
            ("", Copies("b", "")), ("", Gets("lt")), ("", Gets("sum")), ("", Borrows("s1", Shared)),
            ("", Moves("s1", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "operator_result_destination_1351",
        says: &[("", Moves("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "operator_result_struct_fields",
        says: &[("", Drops("c.label")), ("", Drops("flipped.samples"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_arm",
        says: &[("", Moves("r", "s")), ("", Drops("s")), ("", Moves("r", ""))],
        denies: &[("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_arms",
        says: &[
            ("", Moves("o", "s")), ("", Drops("s")), ("", Gets("t")), ("", Drops("r")),
            ("", Copies("n", "")), ("", Moves("o", "")),
        ],
        denies: &[("", Drops("o"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_different_fields",
        says: &[("", Moves("p.a", "x")), ("", Drops("p.b")), ("", Gone("p.a"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_different_places",
        says: &[("", Moves("t.0", "x")), ("", Drops("t.1")), ("", Gone("t.0"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_different_places_copy",
        says: &[("", Gets("x")), ("", Scope("t.0")), ("", Copies("t.0", "")), ("", Copies("t.1", ""))],
        denies: &[("", Moves("t.0", "x"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_different_values",
        says: &[("", Drops("x")), ("", Moves("b", ""))],
        denies: &[("", Moves("None", "a")), ("", Moves("b", "x")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_if_let",
        says: &[("", Drops("s")), ("", Moves("r", ""))],
        denies: &[("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_if_let_different_places",
        says: &[
            ("", NoUse("u.1")), ("", Drops("x")), ("", Moves("u.0", "x")), ("", Drops("u.1")),
            ("", Gone("u.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_if_let_different_values_else",
        says: &[("", NoDrop("t.0")), ("", Moves("t.0", "")), ("", Moves("t.1", ""))],
        denies: &[("", Drops("t.0")), ("", Drops("t.1")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_if_let_ref_different_places",
        says: &[("", Drops("t.0")), ("", Drops("t.1"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_if_let_struct_different_places",
        says: &[
            ("", Drops("x")), ("", Drops("x.n")), ("", NoDrop("t.0")), ("", Moves("t.0", "")),
            ("", Moves("t.1", "")),
        ],
        denies: &[("", Drops("t.0")), ("", Drops("t.1")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_if_let_tuple_scrutinee",
        says: &[("", Moves("b", ""))],
        denies: &[("", Moves("None", "a")), ("", Moves("b", "x"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_join_review",
        says: &[
            ("", Moves("t.1", "x")), ("", Moves("t.2", "x")), ("", Moves("t.3", "y")),
            ("", Moves("t.1.0", "x")), ("", Moves("t.2.0", "x")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_different_fields_reassign",
        says: &[("", Moves("p.a", "x")), ("", Drops("p.b")), ("", Drops("p.a"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_different_places",
        says: &[("", Drops("x")), ("", Moves("u.0", "x")), ("", Drops("u.1")), ("", Gone("u.0"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_different_places_copy",
        says: &[("", Gets("y")), ("", Scope("t.0")), ("", Copies("t.0", "")), ("", Copies("t.1", ""))],
        denies: &[("", Copies("t", ""))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_else_ref_different_places",
        says: &[("", Drops("t.0")), ("", Drops("t.1"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_else_struct_different_places",
        says: &[("", Drops("x.n")), ("", NoDrop("t.0"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_reassign_holds",
        says: &[("", Moves("p.a", "x")), ("", Gets("p.a")), ("", Drops("x")), ("", Drops("p.b"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_shadowed_name",
        says: &[
            ("", Moves("u.0", "x₂")), ("", Drops("u.1")), ("", Moves("t.0", "x₂")),
            ("", Drops("t.1")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_let_struct_different_places",
        says: &[
            ("", Drops("x.n")), ("", Moves("t.0", "x")), ("", Drops("t.1")),
            ("", Moves("t.0.n", "x.n")), ("", Drops("t.1.n")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_nested_fields",
        says: &[("", Moves("t.1.a", "x")), ("", Drops("t.1.b")), ("", Gone("t.1.a"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_nested_if_let",
        says: &[
            ("", NoDrop("t.1.0")), ("", Moves("t.1.0", "")), ("", Moves("t.1.1", "")),
            ("", Copies("t.0", "")),
        ],
        denies: &[("", Drops("t.1.0")), ("", Drops("t.1.1"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_nested_let",
        says: &[
            ("", Moves("t.0", "a")), ("", Moves("t.1.0", "x")), ("", Drops("t.1.1")),
            ("", Gone("t.1.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_nested_match",
        says: &[
            ("", Moves("t.0", "a")), ("", Moves("t.1.0", "x")), ("", Drops("t.1.1")),
            ("", Gone("t.1.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_nested_ref",
        says: &[("", Borrows("t.1.0", Shared))],
        denies: &[("", Moves("t.1", "x"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_nested_two",
        says: &[("", Moves("t.0.0", "x")), ("", Drops("t.0.1")), ("", Gone("t.0.0"))],
        denies: &[("", Copies("t.1", ""))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_ref_different_places",
        says: &[("", Gets("x")), ("", Drops("t.0")), ("", Drops("t.1"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_ref_last_use",
        says: &[("", Borrows("t.1", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_ref_mut_different_places",
        says: &[("", Borrows("t.0", Mutable)), ("", Borrows("t.0", Shared))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_ref_through_refs",
        says: &[("", Borrows("n.0", Shared))],
        denies: &[("", Moves("None", "a"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_ref_tuple_scrutinee",
        denies: &[("", Moves("None", "a")), ("", Borrows("a", Shared))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_shadow",
        says: &[("", Moves("r", "s₂")), ("", Drops("s₂")), ("", Drops("s")), ("", Moves("r", ""))],
        denies: &[("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_shadowed_name",
        says: &[("", Moves("u.0", "x")), ("", Drops("u.1"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_struct_different_places",
        says: &[
            ("", Gets("x.k")), ("", Gets("z")), ("", Moves("t.0", "x")), ("", Drops("t.1")),
            ("", Moves("t.0.n", "x.n")), ("", Moves("u.0", "y")), ("", Drops("t.1.n")),
            ("", Copies("c.0", "")), ("", Copies("c.1", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_three_places",
        says: &[
            ("", Moves("t.0", "x")), ("", Drops("t.1")), ("", Drops("t.2")), ("", Gone("t.0")),
            ("", Scope("t")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_tuple_different_places",
        says: &[
            ("", Moves("t.0", "x")), ("", Drops("t.1")), ("", Moves("t.0.0", "x.0")),
            ("", Drops("t.1.0")), ("", Drops("t.1.1")),
        ],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_tuple_scrutinee",
        says: &[("", Moves("b", ""))],
        denies: &[("", Drops("a")), ("", Drops("b")), ("", Moves("None", "a")), ("", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_tuple_scrutinee_nested",
        denies: &[("", Drops("c")), ("", Drops("u.0")), ("", Moves("b", "y"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_tuple_scrutinee_struct",
        says: &[("", Drops("x.n"))],
        denies: &[("", Drops("a")), ("", Drops("a.n")), ("", Drops("b.n"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_while_let_different_places",
        says: &[("", Moves("u.0", "x")), ("", Drops("u.1")), ("", Gone("u.0"))],
        ..PROGRAM
    },
    Program {
        id: "or_pattern_while_let_ref_different_places",
        says: &[("", Gets("t.0")), ("", Gets("t.1"))],
        ..PROGRAM
    },
    Program {
        id: "outer_mut_ref_end_in_if_arm",
        says: &[("", Ends("s", Mutable)), ("", Borrows("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "outer_ref_end_in_if_arm",
        says: &[("", Ends("s", Shared)), ("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "outer_ref_end_in_match_arm",
        says: &[("", Ends("s", Shared)), ("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "outer_ref_end_in_nested_if",
        says: &[("", Ends("s", Shared)), ("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "outlives_bound_1125",
        says: &[
            ("", Ends("s1", Shared)), ("", Ends("t1", Shared)), ("", Ends("t2", Shared)),
            ("", Ends("s3", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "overlapping_borrow_regions",
        says: &[("", Ends("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "ownershipFunctions",
        says: &[("", Moves("s", "takes_ownership")), ("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "p4_owner_segments_review",
        says: &[("", Borrows("v", Mutable)), ("", NoUse("left"))],
        ..PROGRAM
    },
    Program {
        id: "param_patterns",
        says: &[
            ("", Borrows("a", Shared)), ("", Scope("b")), ("", Scope("y")),
            ("", Borrows("name", Shared)), ("", Drops("name")),
        ],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "param_ref_binding_own",
        says: &[("", Moves("s1", "whole")), ("", Moves("t", "part"))],
        ..PROGRAM
    },
    Program {
        id: "param_writes_1046",
        says: &[("", Ends("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "partial_move_if_branches",
        says: &[("", Gone("r.a")), ("", Drops("r.b"))],
        ..PROGRAM
    },
    Program {
        id: "partial_move_one_arm_struct",
        says: &[("", Drops("p.b"))],
        ..PROGRAM
    },
    Program {
        id: "pattern_columns_lenders_1201_1222",
        says: &[("", Ends("o", Shared)), ("", Ends("a", Shared)), ("", Ends("b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "pattern_fixes_1169_1181_1177",
        denies: &[("", Moves("s", "")), ("", Moves("p.name", ""))],
        ..PROGRAM
    },
    Program {
        id: "pattern_let_else_struct_ref",
        says: &[("", Ends("s", Shared)), ("", Ends("t", Shared))],
        ..PROGRAM
    },
    Program {
        id: "pattern_let_tuple_call_lenders",
        says: &[("", Ends("c", Shared)), ("", Ends("d", Shared))],
        ..PROGRAM
    },
    Program {
        id: "pattern_mutref_field_iflet",
        says: &[("", Moves("p.part", "r")), ("", Ends("s", Mutable))],
        denies: &[("", Moves("p", "r"))],
        ..PROGRAM
    },
    Program {
        id: "pattern_mutref_field_let",
        says: &[("", Moves("p.part", "r")), ("", Ends("s", Mutable))],
        denies: &[("", Moves("p", "r"))],
        ..PROGRAM
    },
    Program {
        id: "pattern_mutref_field_match",
        says: &[("", Moves("p.part", "r")), ("", Ends("s", Mutable))],
        denies: &[("", Moves("p", "r"))],
        ..PROGRAM
    },
    Program {
        id: "pattern_ref_field_iflet",
        says: &[("", Copies("p.part", "")), ("", Ends("s", Shared))],
        denies: &[("", Copies("p", ""))],
        ..PROGRAM
    },
    Program {
        id: "pattern_ref_field_let",
        says: &[("", Copies("p.part", "")), ("", Ends("s", Shared))],
        denies: &[("", Copies("p", ""))],
        ..PROGRAM
    },
    Program {
        id: "pattern_ref_field_match",
        says: &[("", Copies("p.part", "")), ("", Ends("s", Shared))],
        denies: &[("", Copies("p", ""))],
        ..PROGRAM
    },
    Program {
        id: "pattern_ref_into_call_lenders_1368",
        says: &[
            ("", Ends("a1", Shared)), ("", Ends("b1", Shared)), ("", Ends("a4", Shared)),
            ("", Ends("b4", Shared)), ("", Ends("a5", Shared)), ("", Ends("b5", Shared)),
            ("", Ends("a6", Mutable)), ("", Ends("b6", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "pattern_ref_several_lenders",
        says: &[("", Ends("a", Shared)), ("", Ends("b", Shared))],
        ..PROGRAM
    },
    Program {
        id: "pattern_struct_fields_scope",
        says: &[
            ("", Drops("x.name")), ("", Scope("x.n")), ("", Scope("y.n")), ("", Gets("z.part")),
            ("", Scope("z.part")), ("", Scope("z.k")),
        ],
        denies: &[
            ("", Moves("Some", "m")), ("", Moves("Some", "o")), ("", NoUse("y.n")),
            ("", NoUse("z.part")), ("", NoUse("z.k")),
        ],
        ..PROGRAM
    },
    Program {
        id: "pattern_struct_ref_field",
        says: &[
            ("", Gets("o")), ("", Ends("s", Shared)), ("", Gets("m.part")), ("", Gets("p")),
            ("", Ends("t", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "pattern_struct_ref_fields",
        says: &[("", Copies("x.part", "")), ("", Gets("w"))],
        ..PROGRAM
    },
    Program {
        id: "pattern_tuple_ref_elements",
        says: &[
            ("", Ends("c", Shared)), ("", Ends("d", Shared)), ("", Ends("a", Shared)),
            ("", Ends("b", Shared)), ("", Ends("e", Shared)), ("", Ends("f", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "place_without_column",
        says: &[("", Moves("s", "u.0"))],
        denies: &[("", NoDrop("name")), ("", Drops("t.1"))],
        ..PROGRAM
    },
    Program {
        id: "pointer_into_holder_1382",
        says: &[("", Gets("refs"))],
        ..PROGRAM
    },
    Program {
        id: "process_exit_no_drops_1172",
        says: &[("", Drops("log")), ("", Drops("tag"))],
        denies: &[("", Drops("e")), ("", Drops("t")), ("", Drops("u")), ("", Drops("m"))],
        ..PROGRAM
    },
    Program {
        id: "push_mut_refs",
        says: &[("", Gets("slots"))],
        ..PROGRAM
    },
    Program {
        id: "push_owned_not_holder",
        says: &[("", Drops("names"))],
        ..PROGRAM
    },
    Program {
        id: "rc_branch",
        says: &[("", Drops("r"))],
        ..PROGRAM
    },
    Program {
        id: "rc_clone",
        says: &[("", Drops("r2")), ("", Borrows("r", Shared))],
        ..PROGRAM
    },
    Program {
        id: "rc_clone_by_callee",
        says: &[("", Drops("r")), ("", Drops("s")), ("", Drops("t")), ("", Moves("a", ""))],
        denies: &[("", Moves("Maker", "m"))],
        ..PROGRAM
    },
    Program {
        id: "rc_fields",
        says: &[
            ("", Drops("p.shared")), ("", Drops("m.shared")), ("", Drops("c.hits")), ("", Drops("p")),
            ("", Drops("c")), ("", Drops("m")), ("", Drops("m.name")),
        ],
        denies: &[("", Moves("clone", "r")), ("", Moves("clone", "m.shared"))],
        ..PROGRAM
    },
    Program {
        id: "rc_handles",
        says: &[
            ("", Drops("b")), ("", Drops("c")), ("", Drops("s")), ("", Drops("t")), ("", Drops("w")),
        ],
        denies: &[("", Moves("clone", "c"))],
        ..PROGRAM
    },
    Program {
        id: "rc_inside",
        says: &[
            ("", Drops("o")), ("", Drops("b")), ("", Drops("c")), ("", Drops("ao")),
            ("", Drops("wo")), ("", Drops("v")), ("", Drops("h")), ("", Moves("d", "")),
            ("", Drops("mixed")), ("", Drops("keyed")), ("", Drops("n")),
        ],
        ..PROGRAM
    },
    Program {
        id: "rc_inside_drop_1629",
        says: &[("", Moves("o", "")), ("", Moves("v", "")), ("", Moves("w", "")), ("", Moves("t", ""))],
        ..PROGRAM
    },
    Program {
        id: "rc_inside_flag",
        says: &[("", Moves("o", "")), ("", Moves("v", ""))],
        ..PROGRAM
    },
    Program {
        id: "rc_inside_tuple",
        says: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "rc_refcell_deref_assign",
        says: &[("", Borrows("value", Shared))],
        ..PROGRAM
    },
    Program {
        id: "rc_weak_clone",
        says: &[("", Drops("w2"))],
        denies: &[("", Moves("clone", "w2"))],
        ..PROGRAM
    },
    Program {
        id: "read_ref_through_element_ref",
        says: &[("", Copies("*b", ""))],
        denies: &[("", Copies("*rr", "")), ("", Copies("*rrr", ""))],
        ..PROGRAM
    },
    Program {
        id: "read_through_element_ref",
        denies: &[("", Copies("*slots", "")), ("", Copies("*boxes", "")), ("", Copies("*grid", ""))],
        ..PROGRAM
    },
    Program {
        id: "reassign_after_arm_mut_1515",
        says: &[("", Ends("s", Mutable)), ("", Ends("s2", Mutable)), ("", Ends("s3", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "reassign_after_maybe_move",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "reassign_after_maybe_move_match",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "reassign_after_maybe_move_no_else",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "reassign_after_nested_maybe_move",
        says: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "reassign_branch_value_1010",
        says: &[("", Moves("u", ""))],
        ..PROGRAM
    },
    Program {
        id: "reassign_co_lender_shared_1493",
        says: &[("", Gets("r")), ("", Ends("b", Shared)), ("", Ends("b2", Shared))],
        ..PROGRAM
    },
    Program {
        id: "reassign_same_loan_1497_1517",
        denies: &[("", Copies("r", "")), ("", Copies("r2", ""))],
        ..PROGRAM
    },
    Program {
        id: "reassign_with_drop",
        says: &[("", Moves("x", "y"))],
        ..PROGRAM
    },
    Program {
        id: "reborrow",
        says: &[("", Ends("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "reborrow_chain_ends_1415",
        says: &[("", Gets("h.r"))],
        ..PROGRAM
    },
    Program {
        id: "reborrow_copy_in_match_arm_1527",
        denies: &[("", Borrows("but", Shared))],
        ..PROGRAM
    },
    Program {
        id: "reborrow_explicit_deref_into_call_1332",
        says: &[("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "reborrow_kinds",
        says: &[
            ("", Gets("rd2")), ("", Borrows("rb", Mutable)), ("", Gets("rb2")),
            ("", Borrows("c", Shared)), ("", Borrows("rd", Shared)), ("", Borrows("a", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "reborrow_outlives_repoint_1182",
        says: &[
            ("", Ends("c", Shared)), ("", Ends("p", Shared)), ("", Ends("e", Shared)),
            ("", Ends("g", Mutable)), ("", Ends("g2", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "reborrow_through_ref_wording",
        says: &[("", Gets("r")), ("", Gets("q"))],
        ..PROGRAM
    },
    Program {
        id: "ref_binding_borrows_owned",
        says: &[("", Drops("name"))],
        denies: &[("", Copies("opt", "")), ("", Moves("name", "n")), ("", Copies("num", ""))],
        ..PROGRAM
    },
    Program {
        id: "ref_binding_name_reused",
        says: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "ref_cast_borrow_1175",
        says: &[
            ("", Borrows("arr", Mutable)), ("", Borrows("arr", Shared)), ("", Borrows("t", Mutable)),
            ("", Gets("r")), ("", Borrows("s", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "ref_coerced_to_raw_ptr_1251",
        says: &[("", Gets("p")), ("", Gets("q")), ("", Gets("s.p")), ("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "ref_copy_into_holder_1384",
        says: &[("", Gets("refs")), ("", Borrows("t1", Shared))],
        ..PROGRAM
    },
    Program {
        id: "ref_copy_outlives_scope_913",
        says: &[("", Gets("v4")), ("", Ends("t", Shared))],
        ..PROGRAM
    },
    Program {
        id: "ref_copy_referent_wording",
        says: &[
            ("", Gets("y")), ("", Gets("z")), ("", Gets("n")), ("", Gets("k")), ("", Gets("s")),
            ("", Gets("q")), ("", Copies("*k", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "ref_end_on_other_path_1425",
        says: &[
            ("", Ends("s1", Mutable)), ("", Ends("s2", Mutable)), ("", Ends("s3", Mutable)),
            ("", Ends("s4", Shared)), ("", Ends("s5", Mutable)), ("", Ends("s6", Mutable)),
            ("", Ends("s8", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "ref_into_adapter_1076",
        says: &[("", Ends("q", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "ref_move_copy_wording",
        says: &[("", Moves("r", "r2")), ("", Drops("s"))],
        denies: &[("", Moves("r", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "ref_move_fields_2024",
        says: &[("", Moves("r", "r2"))],
        ..PROGRAM
    },
    Program {
        id: "ref_name_reuse_pointee_kind",
        says: &[("", Gets("x")), ("", Gets("w"))],
        ..PROGRAM
    },
    Program {
        id: "ref_pattern_whole_880",
        says: &[("", Copies("*r", ""))],
        ..PROGRAM
    },
    Program {
        id: "ref_reassign_co_lenders_1432",
        says: &[("", Gets("r")), ("", Ends("b", Shared)), ("", Ends("a", Shared))],
        ..PROGRAM
    },
    Program {
        id: "ref_reassign_reads_rhs_first",
        says: &[("", Copies("*r", ""))],
        ..PROGRAM
    },
    Program {
        id: "ref_reassign_wording",
        says: &[("", Gets("u"))],
        ..PROGRAM
    },
    Program {
        id: "ref_reassigned_other_ref_dead_1439",
        says: &[
            ("", Ends("s1", Shared)), ("", Ends("s2", Shared)), ("", Ends("s3", Shared)),
            ("", Ends("s4", Shared)), ("", Ends("s7", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "ref_static_lender_mut",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "ref_subpattern_copy_874",
        says: &[("", Gets("w"))],
        denies: &[("", Copies("orr", "")), ("", Copies("op", "")), ("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "ref_swap_keeps_borrow",
        says: &[
            ("", Ends("x", Shared)), ("", Ends("y", Shared)), ("", Ends("b", Shared)),
            ("", Ends("u", Mutable)), ("", Ends("w", Mutable)),
        ],
        ..PROGRAM
    },
    Program {
        id: "ref_unknown_lender_end",
        says: &[("", Gets("r")), ("", Copies("*b", ""))],
        ..PROGRAM
    },
    Program {
        id: "ref_var_call_arg_938",
        says: &[
            ("", Borrows("x", Shared)), ("", Borrows("m", Shared)), ("", Borrows("m", Mutable)),
            ("", Borrows("w", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "ref_write_through_local_mut_ref_1361",
        says: &[
            ("", Borrows("t", Shared)), ("", Borrows("b", Shared)), ("", Gets("refs")),
            ("", Borrows("t1", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "refcell_deref_assign_move",
        denies: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "refcell_deref_assign_op",
        says: &[("", Borrows("c", Shared)), ("", Scope("c"))],
        denies: &[("", Drops("c"))],
        ..PROGRAM
    },
    Program {
        id: "refs_array_literal",
        says: &[
            ("", Gets("pair")), ("", Copies("pair", "")), ("", Ends("a", Shared)),
            ("", Ends("b", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "refs_vec_literal",
        says: &[("", Gets("refs"))],
        ..PROGRAM
    },
    Program {
        id: "refs_vec_mut",
        says: &[("", Gets("slots"))],
        ..PROGRAM
    },
    Program {
        id: "repoint_chain_one_return_1479",
        says: &[("", Ends("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "repoint_if_chain_806",
        says: &[
            ("", Gets("c")), ("", Ends("x", Shared)), ("", Ends("y", Shared)),
            ("", Ends("z", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "repoint_if_chain_read_middle_806",
        says: &[
            ("", Gets("c")), ("", Ends("x", Shared)), ("", Ends("y", Shared)),
            ("", Ends("z", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "repoint_match_arms_806",
        says: &[
            ("", Gets("c")), ("", Ends("x", Shared)), ("", Ends("y", Shared)),
            ("", Ends("z", Shared)), ("", Ends("w", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "repoint_match_read_first_806",
        says: &[
            ("", Gets("c")), ("", Ends("x", Shared)), ("", Ends("y", Shared)),
            ("", Ends("z", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "repoint_ref_cond_call_loan_1557",
        says: &[("", Gets("r")), ("", Gets("r2"))],
        ..PROGRAM
    },
    Program {
        id: "returnValues",
        says: &[
            ("", Moves("s2", "takes_and_gives_back")), ("", Drops("s1")),
            ("", Moves("some_string", "caller")),
        ],
        denies: &[
            ("", Drops("s2")), ("", Copies("gives_ownership", "")), ("", Copies("s2", "")),
            ("", Copies("takes_and_gives_back", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "return_deref_copy",
        says: &[("", Copies("*r", ""))],
        ..PROGRAM
    },
    Program {
        id: "return_deref_copy_early",
        says: &[("", Copies("*r", ""))],
        ..PROGRAM
    },
    Program {
        id: "return_deref_copy_ref",
        says: &[("", Copies("*r", "")), ("", Copies("**y", ""))],
        ..PROGRAM
    },
    Program {
        id: "return_early_in_if",
        says: &[("", Moves("s", "caller")), ("", Drops("s")), ("", Moves("t", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "return_elem_reborrow",
        says: &[("", Ends("v", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "return_element_copy",
        says: &[("", Drops("w"))],
        denies: &[
            ("", Copies("v", "")), ("", Copies("w", "")), ("", Copies("PRIMES", "")),
            ("", Copies("ORIGIN", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "return_explicit_last",
        says: &[
            ("", Moves("s", "caller")), ("", Copies("n", "")), ("", Moves("name", "caller")),
            ("", Scope("age")), ("", Scope("n")),
        ],
        denies: &[("", Drops("s")), ("", Drops("name"))],
        ..PROGRAM
    },
    Program {
        id: "return_if_in_branch",
        says: &[("", Moves("p", "caller")), ("", Moves("q", "caller"))],
        ..PROGRAM
    },
    Program {
        id: "return_if_value",
        says: &[
            ("", Moves("s", "caller")), ("", Moves("t", "caller")), ("", Moves("p", "caller")),
            ("", Moves("q", "caller")),
        ],
        ..PROGRAM
    },
    Program {
        id: "return_in_arm_drops",
        says: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "return_in_match_arm",
        says: &[("", Moves("s", "caller")), ("", NoDrop("s"))],
        ..PROGRAM
    },
    Program {
        id: "return_nested_place",
        says: &[("", Drops("ws"))],
        denies: &[("", Copies("GRID", ""))],
        ..PROGRAM
    },
    Program {
        id: "return_ref_param_reborrow",
        says: &[("", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "return_ref_param_whole",
        says: &[("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "return_shared_ref",
        says: &[("", Moves("t", "caller")), ("", Gets("p"))],
        denies: &[
            ("", Copies("s", "")), ("", Moves("s", "caller")), ("", Moves("r", "caller")),
            ("", Copies("first_word", "")), ("", Copies("pick", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "return_static_ref",
        denies: &[("", Copies("PRIMES", "")), ("", Copies("ORIGIN", "")), ("", Copies("ODDS", ""))],
        ..PROGRAM
    },
    Program {
        id: "return_tail_if",
        says: &[("", Moves("s", "caller")), ("", Copies("x", ""))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "return_tail_if_nested",
        says: &[("", Moves("s", "caller")), ("", Moves("t", "caller")), ("", Moves("u", "caller"))],
        denies: &[("", Drops("u")), ("", Drops("s")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "return_tail_match",
        says: &[("", Moves("s", "caller")), ("", Moves("t", "caller"))],
        denies: &[("", Drops("s")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "return_value_to_caller",
        says: &[("", Moves("s", "caller")), ("", Copies("n", ""))],
        ..PROGRAM
    },
    Program {
        id: "returningOwnership",
        says: &[
            ("", Moves("s1", "calculate_length")), ("", Gets("len")), ("", Borrows("len", Shared)),
            ("", Borrows("s2", Shared)), ("", Drops("s2")),
        ],
        denies: &[("", Drops("s1")), ("", Copies("calculate_length", "")), ("", Copies("s1", ""))],
        ..PROGRAM
    },
    Program {
        id: "rtfix1_rt12_struct_update_from_box",
        says: &[("", Gone("boxed.name"))],
        ..PROGRAM
    },
    Program {
        id: "rtfix1_rt13_mut_self_returning_shared_ref",
        says: &[("", Gets("v"))],
        ..PROGRAM
    },
    Program {
        id: "rtfix1_rt16_method_option_mut_chain",
        says: &[("", Gets("self")), ("", Gets("holder.item"))],
        ..PROGRAM
    },
    Program {
        id: "rtfix1_rt18_iter_mut_break_keep_ref",
        says: &[("", Gets("target")), ("", Gone("target"))],
        ..PROGRAM
    },
    Program {
        id: "rtfix1_rt29_shadow_while_borrowed",
        says: &[("", Gets("label₄"))],
        ..PROGRAM
    },
    Program {
        id: "rv3_1957_shared_payload_swap",
        says: &[("", Copies("*first", "")), ("", Copies("*second", ""))],
        ..PROGRAM
    },
    Program {
        id: "rv3_closure_call_results",
        denies: &[("", Moves("c", "caller")), ("", Moves("c", "z")), ("", Moves("c", "next"))],
        ..PROGRAM
    },
    Program {
        id: "rv3_direct_value_flow",
        says: &[
            ("", Gets("n")), ("", Copies("shared", "")), ("", Moves("moved", "take")),
            ("", Moves("right", "caller")), ("", Moves("owned", "caller")),
        ],
        denies: &[
            ("", Moves("reuse", "touch")), ("", Moves("owned", "Ok")),
            ("", Moves("pending", "caller")),
        ],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1716_closure_unique_capture_of_struct",
        says: &[("", Ends("h", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1784_try_before_loop_assign",
        denies: &[("", NoDrop("holds"))],
        ..PROGRAM
    },
    Program {
        id: "rv3_issues/1804_or_pattern_sibling_bindings",
        says: &[
            ("", Moves("t.1", "x")), ("", Moves("t.2", "x")), ("", Moves("t.2", "y")),
            ("", Moves("t.1", "y")),
        ],
        ..PROGRAM
    },
    Program {
        id: "rv3_part_loan_arms",
        says: &[("", Borrows("h.raw", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "rv3_part_loan_titles",
        says: &[("", Gets("s"))],
        ..PROGRAM
    },
    Program {
        id: "rv3_review_value_arguments",
        says: &[
            ("", Copies("shared", "")), ("", Moves("left", "take")), ("", Moves("right", "")),
            ("", Moves("second", "inspect")), ("", Copies("r", "")),
        ],
        denies: &[("", Moves("right", "take")), ("", Moves("second", "take_first"))],
        ..PROGRAM
    },
    Program {
        id: "same_line_borrows_1529",
        denies: &[("", Borrows("but", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "same_line_events_one_dot",
        says: &[("", Borrows("a", Shared)), ("", Borrows("s", Shared)), ("", Ends("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "same_name_bindings_1400",
        says: &[("", Gets("e"))],
        ..PROGRAM
    },
    Program {
        id: "same_name_copy_kinds_share",
        says: &[("", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "same_name_drop_kinds_split",
        says: &[("", Drops("x")), ("", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "scrutinee_literal_move_1362",
        denies: &[("", Moves("x", "s")), ("", Moves("y", "t"))],
        ..PROGRAM
    },
    Program {
        id: "scrutinee_literal_temps_954",
        denies: &[("", Moves("v", "a"))],
        ..PROGRAM
    },
    Program {
        id: "scrutinee_temp_split_1386",
        denies: &[
            ("", Moves("make_opt", "r")), ("", Moves("make_res", "s")), ("", Moves("make_q", "s")),
            ("", Moves("make_q", "tag")),
        ],
        ..PROGRAM
    },
    Program {
        id: "scrutinee_temp_taken_1367",
        denies: &[("", Moves("make_opt", "r")), ("", Moves("make_p", "name"))],
        ..PROGRAM
    },
    Program {
        id: "scrutinee_temp_wording_794",
        says: &[("", Moves("x", "")), ("", Moves("f", ""))],
        denies: &[
            ("", Drops("h")), ("", Moves("f", "Some")), ("", Moves("g", "Some")),
            ("", Moves("h", "Some")),
        ],
        ..PROGRAM
    },
    Program {
        id: "self_assign_1021",
        says: &[
            ("", Moves("v", "caller")), ("", Drops("w")), ("", Drops("t")), ("", Drops("p.name")),
            ("", Drops("p")),
        ],
        ..PROGRAM
    },
    Program {
        id: "self_field_reassign_1411",
        says: &[("", Drops("q")), ("", Drops("q.a")), ("", Drops("q.b"))],
        ..PROGRAM
    },
    Program {
        id: "self_method_into_iter",
        says: &[("", Moves("s1", "")), ("", Drops("s2"))],
        denies: &[("", Drops("v")), ("", Drops("s1"))],
        ..PROGRAM
    },
    Program {
        id: "self_method_option",
        says: &[
            ("", Copies("c", "")), ("", Borrows("s", Shared)), ("", Borrows("c", Shared)),
            ("", Drops("s")),
        ],
        denies: &[
            ("", Drops("maybe")), ("", Drops("r")), ("", Moves("c", "unwrap_or")),
            ("", Moves("s", "clone")),
        ],
        ..PROGRAM
    },
    Program {
        id: "self_method_ref_receiver",
        says: &[("", Borrows("v", Shared)), ("", Drops("v"))],
        denies: &[("", Moves("r", "into_iter")), ("", Moves("v", "into_iter"))],
        ..PROGRAM
    },
    Program {
        id: "self_method_user",
        says: &[("", Moves("v", "Vec::into_iter"))],
        denies: &[("", Drops("p")), ("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_after_move",
        says: &[("", Moves("s", "t")), ("", Drops("s₂")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_after_move_into_fn",
        says: &[("", Moves("s", "take")), ("", Drops("s₂"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_in_block",
        says: &[("", Gets("x₂")), ("", Scope("x₂"))],
        denies: &[("", Copies("len", ""))],
        ..PROGRAM
    },
    Program {
        id: "shadow_match_arm",
        says: &[("", Gets("n"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_matrix_closures",
        says: &[
            ("", Drops("s")), ("", Drops("c")), ("", Ends("m", Shared)), ("", Drops("m")),
            ("", Ends("b", Shared)), ("", Drops("b₂")), ("", NoDrop("f")),
        ],
        denies: &[
            ("", Drops("h₂")), ("", Copies("len", "")), ("", Moves("g", "t")), ("", Moves("g₂", "t")),
        ],
        ..PROGRAM
    },
    Program {
        id: "shadow_matrix_let",
        says: &[
            ("", Drops("a₂")), ("", Copies("x₂", "")), ("", Moves("m", "m₂")), ("", Drops("m₂")),
            ("", Gets("r₂")), ("", Ends("r", Shared)), ("", Drops("r")), ("", Drops("t")),
            ("", Moves("u", "u₂")), ("", Drops("u₂")), ("", Ends("q", Shared)), ("", Drops("q")),
            ("", Gets("q₂")), ("", Gets("k₂")), ("", Ends("h", Shared)), ("", Moves("c₂", "")),
            ("", Drops("c₃")), ("", Drops("d")), ("", Drops("d₂")), ("", Moves("e₂", "w.e")),
        ],
        denies: &[("", Copies("trim", "")), ("", Copies("len", "")), ("", Moves("c", "c"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_matrix_patterns",
        says: &[
            ("", Drops("s₂")), ("", Gets("x")), ("", Moves("ys", "")), ("", Drops("y")),
            ("", Moves("g", "f₂")), ("", Moves("f", "g₂")), ("", Drops("g₂")), ("", Drops("n₂")),
        ],
        denies: &[("", Moves("ys", "y₂")), ("", Moves("ys", "y"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_matrix_scopes",
        says: &[
            ("", Scope("a₂")), ("", NoDrop("a")), ("", Drops("b₂")), ("", Drops("b")),
            ("", Drops("l")), ("", Moves("s₂", "caller")), ("", Drops("v₂")),
            ("", Moves("param", "s₂")), ("", Drops("s₂")),
        ],
        denies: &[("", Copies("len", ""))],
        ..PROGRAM
    },
    Program {
        id: "shadow_rebind_chain",
        says: &[("", Moves("s", "s₂")), ("", Gets("s₃")), ("", Ends("s₂", Shared)), ("", Drops("s₂"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_shared_columns",
        says: &[("", Gets("s₃"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_sibling_blocks",
        says: &[("", Moves("s", "drop")), ("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "shadow_with_live_borrow",
        says: &[("", Gets("r")), ("", Ends("s", Shared)), ("", Drops("s")), ("", Drops("s₂"))],
        ..PROGRAM
    },
    Program {
        id: "shadowing_basic",
        says: &[("", Drops("s")), ("", Drops("s₂"))],
        ..PROGRAM
    },
    Program {
        id: "shapes/cr_n18_nested_enum",
        says: &[("", Gets("p"))],
        ..PROGRAM
    },
    Program {
        id: "shared_borrow_of_ref_var_925",
        says: &[
            ("", Gets("rr")), ("", Borrows("x", Shared)), ("", Gets("k")), ("", Borrows("m", Shared)),
            ("", Borrows("p", Shared)), ("", Gets("q")), ("", Gets("s")),
        ],
        ..PROGRAM
    },
    Program {
        id: "shared_coerced_reborrow_939",
        says: &[("", Gets("s")), ("", Borrows("gv", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "shared_column_let_new_binding",
        says: &[("", Gets("k")), ("", Gets("t.1")), ("", Gets("p.n"))],
        ..PROGRAM
    },
    Program {
        id: "shared_column_match_arm",
        says: &[
            ("", Gets("r")), ("", Borrows("a", Shared)), ("", Gets("p")), ("", Drops("s")),
            ("", Gets("w")),
        ],
        denies: &[("", NoUse("r")), ("", NoUse("p")), ("", NoUse("s")), ("", NoUse("w"))],
        ..PROGRAM
    },
    Program {
        id: "shared_column_scope_end",
        says: &[("", Drops("s")), ("", Drops("p")), ("", Drops("p.name")), ("", Scope("p.n"))],
        ..PROGRAM
    },
    Program {
        id: "shared_reborrow_cell_1655",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "shared_ref_holding_mut_loan_1122",
        says: &[
            ("", Gets("ra")), ("", Ends("b", Mutable)), ("", Gets("rb")), ("", Gets("x")),
            ("", Gets("hf.r")),
        ],
        ..PROGRAM
    },
    Program {
        id: "shared_ref_line_from_literal_1150",
        says: &[
            ("", Gets("r")), ("", Gets("q")), ("", Gets("w")), ("", Gets("h.r")), ("", Gets("t.0")),
            ("", Gets("k")),
        ],
        ..PROGRAM
    },
    Program {
        id: "skip_marker_let",
        says: &[("", Drops("s"))],
        denies: &[("", Drops("q"))],
        ..PROGRAM
    },
    Program {
        id: "slice_destructure",
        says: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "slice_elem_moves_1285",
        says: &[
            ("", Moves("pair", "c")), ("", Gone("pair")), ("", Drops("pair")), ("", Gone("three")),
            ("", Drops("opts")), ("", Moves("pair", "last")),
        ],
        ..PROGRAM
    },
    Program {
        id: "slice_pattern_arms_1144",
        says: &[
            ("", Moves("pair", "c")), ("", Gone("pair")), ("", Drops("pair")), ("", Drops("c")),
            ("", Moves("trio", "first")), ("", Moves("trio", "last")), ("", Drops("trio")),
            ("", Gone("duo")), ("", Drops("duo")), ("", Gone("three")), ("", Scope("three")),
            ("", Moves("duo", "d")), ("", Moves("three", "e")),
        ],
        denies: &[("", Drops("arr"))],
        ..PROGRAM
    },
    Program {
        id: "slice_patterns_all_elems_1302",
        says: &[("", Gone("arr")), ("", Gone("tri"))],
        ..PROGRAM
    },
    Program {
        id: "static_basic",
        says: &[("", Gets("s"))],
        ..PROGRAM
    },
    Program {
        id: "static_column",
        denies: &[("", Copies("PRIMES", "")), ("", Copies("ORIGIN", ""))],
        ..PROGRAM
    },
    Program {
        id: "static_mut_write",
        denies: &[("", Drops("v"))],
        ..PROGRAM
    },
    Program {
        id: "store_through_mut_ref_1124",
        says: &[
            ("", Borrows("b4", Shared)), ("", Borrows("b6", Shared)), ("", Ends("b6", Shared)),
            ("", Ends("b1", Shared)), ("", Ends("b2", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "store_through_ref_arrows_1353",
        says: &[("", Ends("b", Shared)), ("", Ends("d", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "stored_borrow_holder_copy_or_arm_997",
        denies: &[("", Borrows("but", Shared))],
        ..PROGRAM
    },
    Program {
        id: "stored_borrow_holder_moved_990",
        denies: &[("", Borrows("but", Shared))],
        ..PROGRAM
    },
    Program {
        id: "stored_ref_var_arg_960",
        says: &[("", Borrows("x", Shared)), ("", Borrows("m", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "stored_ref_var_push_973",
        says: &[("", Gets("refs")), ("", Gets("muts"))],
        ..PROGRAM
    },
    Program {
        id: "str_literal_ref",
        says: &[("", Gets("s"))],
        ..PROGRAM
    },
    Program {
        id: "string_add_in_fn",
        says: &[("", Moves("s", "")), ("", Drops("b"))],
        denies: &[("", Drops("a")), ("", Moves("b", ""))],
        ..PROGRAM
    },
    Program {
        id: "string_from_utf8_names_1631",
        says: &[("", Moves("bytes", "String::from_utf8"))],
        denies: &[("", Moves("bytes", "String::from"))],
        ..PROGRAM
    },
    Program {
        id: "string_len",
        says: &[("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "string_push_str",
        says: &[("", Borrows("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "string_resource_wording",
        says: &[("", Drops("s")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "struct_after_fn_hashes",
        says: &[("", Moves("s", "t")), ("", Drops("t"))],
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "struct_after_fn_panic",
        says: &[
            ("", Borrows("a", Shared)), ("", Borrows("b", Shared)), ("", Borrows("c", Shared)),
            ("", Ends("a", Shared)), ("", Ends("b", Shared)), ("", Borrows("d", Shared)),
        ],
        denies: &[("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "struct_copy_whole",
        says: &[("", Copies("p", ""))],
        ..PROGRAM
    },
    Program {
        id: "struct_destructure_let",
        says: &[
            ("", Moves("user.name", "name")), ("", Copies("user.age", "")), ("", Gone("user.name")),
            ("", Drops("user.email")), ("", Moves("pair.0", "left")), ("", Moves("pair.1", "right")),
        ],
        denies: &[("", Copies("user", "")), ("", Drops("pair.0")), ("", Drops("pair.1"))],
        ..PROGRAM
    },
    Program {
        id: "struct_destructure_match",
        says: &[
            ("", Moves("o.inner.x", "x")), ("", Copies("o.inner.y", "")), ("", Moves("o.tag", "tag")),
        ],
        denies: &[("", Copies("o", "")), ("", Drops("o.inner.x"))],
        ..PROGRAM
    },
    Program {
        id: "struct_field_init_shorthand",
        says: &[
            ("", Moves("email", "caller")), ("", Moves("username", "caller")), ("", Drops("u.email")),
            ("", Drops("u.username")),
        ],
        denies: &[("", Drops("email")), ("", Drops("username"))],
        ..PROGRAM
    },
    Program {
        id: "struct_impl",
        says: &[("", Borrows("r", Shared))],
        ..PROGRAM
    },
    Program {
        id: "struct_in_branch_field_scope_end",
        says: &[("", Scope("moved")), ("", Drops("fresh")), ("", Drops("fresh.s"))],
        ..PROGRAM
    },
    Program {
        id: "struct_lent_whole_to_call_1311",
        says: &[("", Borrows("c.n", Shared)), ("", Borrows("c.name", Shared))],
        denies: &[("", Borrows("c.n", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "struct_literal_mixed_borrows_pattern",
        says: &[("", Gets("w")), ("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "struct_literal_moves_1143",
        says: &[
            ("", Moves("a1", "")), ("", Moves("a2", "")), ("", Moves("a3", "")),
            ("", Moves("a5", "v5")), ("", Moves("name", "")), ("", Moves("a7", "")),
            ("", Moves("base.bio", "")), ("", Gone("base.bio")), ("", Drops("base.name")),
            ("", Moves("p8.name", "")), ("", Borrows("a9", Shared)), ("", Moves("a12", "")),
            ("", Moves("a13", "")), ("", Moves("s18", "caller")), ("", Moves("s19", "caller")),
            ("", Moves("s20", "caller")), ("", NoDrop("s20")), ("", Moves("s21", "caller")),
        ],
        denies: &[
            ("", StillUsable("p8.name")), ("", Drops("a11")), ("", Drops("s20")), ("", Drops("p8")),
            ("", Drops("p8.name")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_literal_moves_1173",
        says: &[
            ("", Moves("c", "ps")), ("", Moves("b4", "")), ("", Moves("e5", "")),
            ("", Moves("d", "caller")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_literal_ref_unused_1310",
        says: &[("", Ends("n", Shared)), ("", Drops("n")), ("", Gets("h.p"))],
        ..PROGRAM
    },
    Program {
        id: "struct_literal_same_line_arrows",
        says: &[("", Moves("t", "s.c")), ("", Drops("s.b"))],
        ..PROGRAM
    },
    Program {
        id: "struct_move_drop",
        says: &[("", Moves("c", "drop"))],
        denies: &[("", Drops("c.data"))],
        ..PROGRAM
    },
    Program {
        id: "struct_move_fn_param",
        says: &[("", Moves("c", "take")), ("", Drops("c.data"))],
        ..PROGRAM
    },
    Program {
        id: "struct_move_let",
        says: &[("", Moves("c", "d")), ("", Moves("c.data", "d.data")), ("", Drops("d.data"))],
        denies: &[("", Drops("c.data"))],
        ..PROGRAM
    },
    Program {
        id: "struct_nested_whole_move",
        says: &[
            ("", Moves("r", "s")), ("", Moves("r.a", "s.a")), ("", Moves("r.a.b", "s.a.b")),
            ("", Drops("s.a.b")),
        ],
        denies: &[("", Drops("r.a.b"))],
        ..PROGRAM
    },
    Program {
        id: "struct_partial_move_all",
        says: &[("", Scope("p.age"))],
        denies: &[("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "struct_partial_move_nested",
        says: &[
            ("", Gone("o.inner.x")), ("", Scope("o")), ("", Drops("o.inner.y")),
            ("", Gone("q.inner")), ("", Drops("q.z")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_partial_move_two",
        says: &[
            ("", Moves("p.name", "n")), ("", Copies("p.age", "")), ("", Drops("p.nick")),
            ("", Scope("p.age")), ("", Gone("p.name")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_parts_follow_moves_1154_1168",
        denies: &[
            ("", Drops("s2.name")), ("", Drops("s3.name")), ("", Drops("s4.name")),
            ("", NoUse("slot")), ("", Drops("q2.s")), ("", Drops("q3.s")), ("", Drops("q4.s")),
            ("", Drops("q5.s")), ("", Drops("q6.s")), ("", Drops("q7.s")), ("", Drops("s.name")),
            ("", Drops("s5.name")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_parts_moved_out_1157",
        says: &[("", Gone("p.a")), ("", Gone("u.0")), ("", Gone("o.inner.x")), ("", Gone("r.a"))],
        ..PROGRAM
    },
    Program {
        id: "struct_reassign_from_self_1508",
        says: &[
            ("", Drops("p")), ("", Drops("x")), ("", Drops("x.a")), ("", Drops("y.a")),
            ("", Drops("z")), ("", Drops("z.a")), ("", Drops("u")), ("", Drops("u.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_reassign_whole",
        says: &[("", Moves("c.data", "d.data"))],
        denies: &[("", Drops("c.data"))],
        ..PROGRAM
    },
    Program {
        id: "struct_ref_field_moved_1127",
        says: &[("", Ends("novel", Shared)), ("", Ends("book", Shared)), ("", Ends("text", Shared))],
        ..PROGRAM
    },
    Program {
        id: "struct_refilled_partial_drop_1577",
        says: &[("", Moves("p", ""))],
        ..PROGRAM
    },
    Program {
        id: "struct_return_whole",
        says: &[("", Moves("c", "caller")), ("", Moves("c.data", "caller")), ("", Drops("x.data"))],
        denies: &[("", Drops("c.data"))],
        ..PROGRAM
    },
    Program {
        id: "struct_update_ref_field_1126",
        says: &[("", Copies("t1.r", "")), ("", Moves("u1.r", ""))],
        ..PROGRAM
    },
    Program {
        id: "struct_update_return",
        says: &[
            ("", Moves("name", "caller")), ("", Moves("u.email", "caller")), ("", Drops("u.name")),
            ("", Drops("u2.email")),
        ],
        denies: &[("", Drops("name")), ("", Drops("u1.email"))],
        ..PROGRAM
    },
    Program {
        id: "struct_update_syntax",
        says: &[
            ("", Copies("user1.active", "")), ("", Drops("user1.email")),
            ("", Drops("user2.username")), ("", Scope("user2.active")), ("", Gone("user1.username")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_update_unbound",
        says: &[
            ("", Moves("p.name", "")), ("", Moves("p.tag", "")), ("", Moves("q.tag", "")),
            ("", Gone("q.tag")), ("", Drops("q.name")),
        ],
        denies: &[
            ("", Drops("p.name")), ("", Drops("p.tag")), ("", Drops("p")), ("", Moves("q.name", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "struct_variant_enum_907",
        says: &[("", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "sync_lock_resource",
        says: &[("", Gets("sh")), ("", Gets("sh.count"))],
        ..PROGRAM
    },
    Program {
        id: "take_and_return",
        says: &[("", Moves("s", "take_and_return")), ("", Moves("take_and_return", "s"))],
        ..PROGRAM
    },
    Program {
        id: "take_array_ref_arg",
        says: &[("", Borrows("s", Shared)), ("", Ends("s", Shared))],
        denies: &[("", Borrows("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "temporary_drop_if_while_for",
        denies: &[("", Moves("Some", "")), ("", Moves("make", ""))],
        ..PROGRAM
    },
    Program {
        id: "temporary_field_moved_out",
        says: &[("", Drops("t"))],
        denies: &[("", Moves("make_p", ""))],
        ..PROGRAM
    },
    Program {
        id: "temporary_let_else_update_matched_field",
        says: &[("", Drops("q.tag"))],
        denies: &[
            ("", Moves("make_r", "")), ("", Drops("P")), ("", Drops("O")), ("", Moves("res", "s")),
            ("", Moves("opt_pair", "b")), ("", Moves("make_o", "x")), ("", Moves("make_w", "c")),
            ("", Moves("pair", "d")), ("", Moves("trio", "e")),
        ],
        ..PROGRAM
    },
    Program {
        id: "temporary_moves_variable",
        says: &[("", Moves("t", "")), ("", Moves("u", "")), ("", Moves("b", ""))],
        denies: &[("", Drops("s")), ("", Drops("u")), ("", Drops("t")), ("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "temporary_scrutinee_partly_moved",
        says: &[("", Drops("u"))],
        denies: &[
            ("", Moves("pair", "a")), ("", Moves("make", "s")), ("", Moves("res", "u")),
            ("", Moves("res", "w")),
        ],
        ..PROGRAM
    },
    Program {
        id: "testBorrow",
        says: &[
            ("", Gets("num")), ("", Gets("result")), ("", Borrows("num", Shared)),
            ("", Borrows("result", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "testMove",
        says: &[("", Moves("s", "takes_and_drops"))],
        ..PROGRAM
    },
    Program {
        id: "testMutB",
        says: &[("", Ends("greeting", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "testNum",
        says: &[("", Gets("sum")), ("", Gets("difference"))],
        ..PROGRAM
    },
    Program {
        id: "testScope",
        says: &[("", Borrows("s1", Shared)), ("", Drops("s1"))],
        denies: &[("", Drops("s3")), ("", Copies("s3", ""))],
        ..PROGRAM
    },
    Program {
        id: "testShadow",
        says: &[("", Gets("x")), ("", Gets("x₂")), ("", Borrows("x₂", Shared)), ("", Copies("x", ""))],
        ..PROGRAM
    },
    Program {
        id: "testStaticB",
        says: &[("", Gets("my_str")), ("", Ends("my_string", Shared))],
        ..PROGRAM
    },
    Program {
        id: "trait_default_method_drawn",
        says: &[("", Gets("n")), ("", NoDrop("n"))],
        ..PROGRAM
    },
    Program {
        id: "triple_colon_source",
        says: &[("", Moves("s", "t"))],
        ..PROGRAM
    },
    Program {
        id: "try_block_drops_1656",
        says: &[("", Moves("outer", "drop"))],
        ..PROGRAM
    },
    Program {
        id: "try_in_tuple_scrutinee_arm",
        denies: &[("", Copies("r", "")), ("", Copies("w", ""))],
        ..PROGRAM
    },
    Program {
        id: "try_moves_operand",
        says: &[("", NoDrop("r")), ("", NoDrop("e"))],
        denies: &[("", Copies("r", "")), ("", Drops("r")), ("", Drops("e"))],
        ..PROGRAM
    },
    Program {
        id: "try_no_drop_glue_1137",
        says: &[("", Scope("y"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_create_copy",
        says: &[("", Copies("t.1", "")), ("", Drops("t.0")), ("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_destructure",
        says: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_destructure_assign",
        says: &[("", Moves("b", "a")), ("", Drops("b"))],
        denies: &[("", Copies("lhs", "")), ("", Moves("b", "lhs")), ("", Moves("lhs", "a"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_destructure_var",
        says: &[
            ("", Moves("t.0", "a")), ("", Drops("t.1")), ("", Gone("t.0")), ("", Moves("u.0", "x")),
            ("", Moves("u.2", "z")),
        ],
        ..PROGRAM
    },
    Program {
        id: "tuple_element_move",
        says: &[("", Moves("t.0", "first")), ("", Drops("t.1")), ("", Gone("t.0"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_field_assign",
        denies: &[("", Drops("s"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_field_read",
        says: &[("", Copies("t.0", ""))],
        ..PROGRAM
    },
    Program {
        id: "tuple_field_write",
        says: &[("", Moves("s", "t.0")), ("", Moves("w", "t.0")), ("", Drops("t.0"))],
        denies: &[("", Drops("s")), ("", Drops("w"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_call_temp_942",
        denies: &[("", NoDrop("later"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_drops",
        denies: &[
            ("", Drops("x")), ("", Drops("y")), ("", Drops("p")), ("", Drops("e")), ("", Drops("f")),
        ],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_exit_drops",
        says: &[("", Moves("m", ""))],
        denies: &[("", Drops("y")), ("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_field_bind_976",
        says: &[("", Drops("n"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_nested",
        says: &[("", Moves("c", "")), ("", Drops("z"))],
        denies: &[
            ("", Drops("b")), ("", Drops("c")), ("", Moves("a3", "z3")), ("", Drops("e")),
            ("", Drops("f")), ("", Drops("h")), ("", Drops("k")),
        ],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_part_columns",
        denies: &[
            ("", Drops("s4")), ("", Drops("u")), ("", Drops("u.0")), ("", Drops("u.1")),
            ("", Drops("v.1")), ("", Drops("w.b")), ("", Drops("m.1")), ("", Drops("m.0")),
        ],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_ref",
        denies: &[("", Borrows("x", Shared)), ("", Drops("x")), ("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_ref_1363",
        says: &[("", Moves("q", ""))],
        ..PROGRAM
    },
    Program {
        id: "tuple_scrutinee_var_field_977",
        says: &[
            ("", Gone("y.name")), ("", Drops("y.tag")), ("", Gone("p.0")), ("", Drops("p.1")),
            ("", Gone("q.name")), ("", Drops("q.tag")), ("", Gone("b.name")), ("", Drops("b.tag")),
        ],
        denies: &[("", Drops("x"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_self_swap_1138",
        says: &[("", Drops("t.0")), ("", Drops("t.1")), ("", Drops("p.a")), ("", Drops("v.0"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_struct_field",
        says: &[("", Copies("black.0", ""))],
        denies: &[("", Moves("Color", "black"))],
        ..PROGRAM
    },
    Program {
        id: "tuple_struct_ref_field_1197",
        says: &[
            ("", Gets("h.0")), ("", Borrows("x", Shared)), ("", Gets("p.0")),
            ("", Moves("name", "p.1")), ("", Gets("o.h.0")), ("", Moves("rm", "w.0")),
        ],
        denies: &[("", Moves("name", "p")), ("", Moves("rm", "w")), ("", Copies("r", ""))],
        ..PROGRAM
    },
    Program {
        id: "tuple_through_calls",
        says: &[("", Moves("s", "caller")), ("", Moves("m", "")), ("", Moves("t.0", "u.0"))],
        denies: &[("", Drops("s")), ("", Drops("m")), ("", NoDrop("u.0")), ("", NoDrop("p.0"))],
        ..PROGRAM
    },
    Program {
        id: "two_field_borrow_through_ref_1080",
        says: &[
            ("", Gets("self")), ("", Borrows("self.other", Mutable)), ("", Gets("r")),
            ("", Borrows("r.other", Mutable)), ("", Borrows("self.other", Shared)),
        ],
        ..PROGRAM
    },
    Program {
        id: "two_refs_same_line",
        says: &[("", Ends("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "two_refs_tuple",
        says: &[("", Ends("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "unary_operand_copies",
        says: &[
            ("", Copies("b", "")), ("", Moves("wave", "")), ("", Copies("x", "")),
            ("", Copies("p.y", "")), ("", Copies("*r", "")),
        ],
        denies: &[("", Drops("wave")), ("", Moves("x", "")), ("", Moves("b", ""))],
        ..PROGRAM
    },
    Program {
        id: "unbound_temporary",
        denies: &[("", Moves("make", ""))],
        ..PROGRAM
    },
    Program {
        id: "union_basic",
        says: &[("", Moves("u", "show"))],
        ..PROGRAM
    },
    Program {
        id: "union_manually_drop",
        denies: &[("", Drops("slot"))],
        ..PROGRAM
    },
    Program {
        id: "union_maybe_uninit_drops_1146",
        denies: &[
            ("", Drops("m")), ("", Drops("m2")), ("", Drops("w.u")), ("", Drops("mu")),
            ("", Drops("uu")),
        ],
        ..PROGRAM
    },
    Program {
        id: "union_whole_assign",
        denies: &[("", Drops("u"))],
        ..PROGRAM
    },
    Program {
        id: "unit_struct_box",
        denies: &[("", Moves("Marker", "m"))],
        ..PROGRAM
    },
    Program {
        id: "unreachable_after_loop_1935",
        denies: &[("", NoDrop("arr"))],
        ..PROGRAM
    },
    Program {
        id: "unreachable_let_else_1935",
        denies: &[("", Drops("p"))],
        ..PROGRAM
    },
    Program {
        id: "unreachable_loop_1935",
        denies: &[("", Drops("o")), ("", Drops("o2"))],
        ..PROGRAM
    },
    Program {
        id: "unreachable_scope_1935",
        denies: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "unsafe_raw_ptr",
        says: &[("", Gets("x"))],
        ..PROGRAM
    },
    Program {
        id: "var_named_like_fn",
        says: &[("", Gets("area")), ("", Scope("area"))],
        ..PROGRAM
    },
    Program {
        id: "var_named_like_method",
        says: &[("", Gets("len")), ("", Scope("len")), ("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "variablesMutability",
        says: &[("", Gets("x")), ("", Borrows("x", Shared))],
        ..PROGRAM
    },
    Program {
        id: "vec_for_mut_deref",
        says: &[("", Gets("i"))],
        ..PROGRAM
    },
    Program {
        id: "vec_macro",
        says: &[("", Drops("v"))],
        denies: &[("", Moves("v", ""))],
        ..PROGRAM
    },
    Program {
        id: "vec_macro_moves",
        says: &[
            ("", Moves("s", "v")), ("", Moves("t", "v")), ("", Moves("m", "")),
            ("", Moves("q", "caller")),
        ],
        denies: &[
            ("", Drops("s")), ("", Drops("t")), ("", Drops("w")), ("", Drops("m")), ("", Drops("q")),
            ("", Moves("w", "h")),
        ],
        ..PROGRAM
    },
    Program {
        id: "vec_slice",
        says: &[("", Gets("p")), ("", Ends("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "vfix1_closure_branch_local",
        says: &[("", Drops("s")), ("", Drops("u"))],
        denies: &[("", Drops("t"))],
        ..PROGRAM
    },
    Program {
        id: "vfix1_closure_branch_return",
        denies: &[("", Drops("b"))],
        ..PROGRAM
    },
    Program {
        id: "vfix1_closure_early_return",
        says: &[("", Drops("short"))],
        ..PROGRAM
    },
    Program {
        id: "vfix2_block_reborrow_base_dies",
        says: &[("", Scope("q"))],
        ..PROGRAM
    },
    Program {
        id: "vfix5_chain_operand_conditions",
        says: &[
            ("", On("c is true", &Moves("s", ""))), ("", On("c is true", &Moves("s", "consume"))),
            ("", On("c is true", &Gets("ok"))), ("", Gets("ok")),
            ("", On("c is false", &Moves("t", ""))), ("", On("c is false", &Moves("t", "consume"))),
            ("", On("c is true", &Borrows("v", Shared))),
            ("", On("n < 2 is true", &Borrows("v", Mutable))),
            ("", On("n > 0 is true", &Borrows("v", Shared))), ("", Sometimes(&Moves("s", ""))),
            ("", Sometimes(&Moves("s", "consume"))), ("", On("a is true", &Copies("b", ""))),
            ("", Moves("x", "")), ("", Moves("x", "consume")),
            ("", On("consume(x) is true", &Moves("y", ""))),
            ("", On("consume(x) is true", &Moves("y", "consume"))),
            ("", On("c is true", &Gets("temporary"))), ("", On("c is true", &Gets("made"))),
            ("", Gets("made")),
        ],
        ..PROGRAM
    },
    Program {
        id: "vfix6_exit_drop_after_short_circuit",
        says: &[("", Sometimes(&Moves("m", "")))],
        ..PROGRAM
    },
    Program {
        id: "vfix7_constant_dead_code_checked",
        says: &[("", Moves("s", "take")), ("", Scope("s"))],
        ..PROGRAM
    },
    Program {
        id: "vfix8_while_true_back_edge",
        says: &[("", Gets("s"))],
        ..PROGRAM
    },
    Program {
        id: "while_body",
        says: &[
            ("", Gets("n")), ("", Copies("n", "")), ("", Gets("_t")), ("", Borrows("s", Shared)),
            ("", Drops("s")),
        ],
        denies: &[("", Moves("n", "read"))],
        ..PROGRAM
    },
    Program {
        id: "while_let_binding_kinds",
        denies: &[
            ("", Moves("None", "o")), ("", Moves("x", "a")), ("", Moves("y", "b")),
            ("", Copies("o", "")),
        ],
        ..PROGRAM
    },
    Program {
        id: "while_let_body",
        says: &[("", Copies("x", "")), ("", Gets("_t")), ("", Drops("s"))],
        denies: &[("", Copies("Some", ""))],
        ..PROGRAM
    },
    Program {
        id: "while_let_in_branch",
        denies: &[("", NoUse("x"))],
        ..PROGRAM
    },
    Program {
        id: "while_let_pattern_annotation",
        says: &[
            ("", Drops("_s")), ("", Borrows("stack", Mutable)), ("", Moves("s", "consume")),
            ("", Drops("stack")),
        ],
        denies: &[("", Copies("pop", "")), ("", Copies("s", ""))],
        ..PROGRAM
    },
    Program {
        id: "whole_struct_borrow_fields_1130_1193",
        says: &[("", Borrows("p.name", Shared))],
        ..PROGRAM
    },
    Program {
        id: "write_through_element_ref",
        says: &[("", Gets("hs"))],
        denies: &[("", Moves("s", "*names"))],
        ..PROGRAM
    },
    Program {
        id: "write_through_mut_ref_to_ref_897",
        says: &[
            ("", Ends("words", Mutable)), ("", Ends("names", Mutable)), ("", Gets("refs")),
            ("", Ends("t", Shared)), ("", Ends("a", Shared)),
        ],
        ..PROGRAM
    },
];

fn corpus() -> Corpus {
    Corpus { name: "FIXTURES", folder: "", programs: FIXTURES.iter().collect() }
}

#[test]
fn fixtures_tables_are_well_formed() {
    let problems = corpus().table_problems();
    assert!(problems.is_empty(), "FIXTURES:\n  {}", problems.join("\n  "));
}

#[test]
fn fixtures() {
    corpus().check_figures();
}
