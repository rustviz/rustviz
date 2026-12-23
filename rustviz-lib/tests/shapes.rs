//! The shapes corpus (`rustviz-plugin/tests/shapes/*.rs`): Book-style
//! programs, one program shape each, that the other folders lacked when a
//! review found false text or a crash in them (crtri, ver13, ver13b).
//!
//! Each program starts with two comment lines: `// shape: <class>: <what>.`
//! and `// Found by <review> (<probe>)[; class <ids>].`
//!
//! What a review found stands here as a fact (`common/facts.rs`); a fact
//! without a mark is asked of the whole page. That every page draws and is
//! well-formed is `pages.rs`' business.
//!
//! The render-time budget for the long programs is `render_budget.rs`, a
//! separate test binary so nothing else renders while it measures.

mod common;

use common::facts::{Fact::*, How::*};
use common::figures::{Corpus, Program, PROGRAM};

const SHAPES: &[Program] = &[
    Program {
        id: "cr_n17_slice_rest",
        says: &[("", Gets("z"))],
        ..PROGRAM
    },
    Program {
        id: "cr_n17b_slice_letelse",
        says: &[("", Gets("p")), ("", Gets("q"))],
        ..PROGRAM
    },
    Program {
        id: "cr_p01_strlit_arm",
        says: &[("", NoUse("s")), ("", Moves("s", "t"))],
        ..PROGRAM
    },
    Program {
        id: "cr_p06_async",
        says: &[("", Gets("f"))],
        ..PROGRAM
    },
    Program {
        id: "cr_p09_user_macro",
        says: &[("", NoUse("s"))],
        ..PROGRAM
    },
    Program {
        id: "cr_p13_unsafe",
        says: &[("", Gets("q")), ("", Borrows("*q", Shared))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_assert",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_assert_eq",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_debug_assert",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_expect",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_index",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_panic",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f3_unwrap",
        denies: &[("moved@L6:dot", Scope("moved"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_f4_guard_reference",
        says: &[("", Borrows("*writable", Mutable)), ("", Ends("*writable", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p07_generic_closure_field",
        says: &[("", Moves("task.run", "callback"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p21_scan_state",
        denies: &[("prefix@L11:dot", Scope("prefix")), ("counts@L11:dot", Scope("counts"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p23_vec_splice",
        denies: &[("replacement@L11:dot", Scope("replacement")), ("removed@L11:dot", Scope("removed")), ("old@L11:dot", Scope("old"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p28_ref_map",
        says: &[("", Borrows("writable", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p30_weak_try_unwrap",
        denies: &[("strong@L9:dot", Scope("strong"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p42_option_insert_ref",
        denies: &[("fresh@L9:dot", Scope("fresh"))],
        ..PROGRAM
    },
    Program {
        id: "cxrt1_p43_get_or_insert_capture",
        denies: &[("fallback@L9:dot", Scope("fallback")), ("builder@L9:dot", Scope("builder"))],
        ..PROGRAM
    },
    Program {
        id: "s0_short_circuit_operand",
        says: &[("", On("c is true", &Moves("s", "consume"))), ("", MayDrop("s"))],
        ..PROGRAM
    },
    Program {
        id: "str8_closure_defined_above_call",
        says: &[("", Ends("s", Shared)), ("", Ends("s", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "str8_loop_repoint_bottom_read_top",
        says: &[("", Gets("r"))],
        ..PROGRAM
    },
    Program {
        id: "str8_match_arm_after_continuation",
        says: &[("", Borrows("*r", Mutable))],
        ..PROGRAM
    },
    Program {
        id: "v13_s01_cons_build_loop",
        says: &[("", Gets("cur"))],
        ..PROGRAM
    },
    Program {
        id: "v13_s03_shadow_reuse_call",
        says: &[("", Borrows("s₃", Shared))],
        ..PROGRAM
    },
    Program {
        id: "v13_s04_shadow_ref_then_value",
        says: &[("", Borrows("name₃", Shared))],
        ..PROGRAM
    },
    Program {
        id: "v13_s05_twophase_vec",
        says: &[("", Borrows("v", Shared))],
        ..PROGRAM
    },
    Program {
        id: "v13_s06_twophase_string",
        says: &[("", Ends("s", Shared)), ("", Borrows("s", Shared))],
        ..PROGRAM
    },
    Program {
        id: "v13_s08_labeled_continue_local",
        says: &[("", Scope("x")), ("", Drops("label"))],
        ..PROGRAM
    },
    Program {
        id: "v13_s22_shadow_in_loop_call",
        says: &[("", Borrows("s₂", Shared))],
        ..PROGRAM
    },
    Program {
        id: "v13_s40_two_phase_hashmap",
        says: &[("", Borrows("m", Shared))],
        ..PROGRAM
    },
    Program {
        id: "v13_s41_guard_moves_then_fallback",
        says: &[("", Moves("data.0", "v"))],
        ..PROGRAM
    },
    Program {
        id: "v13_s43_closure_q_returns_local",
        says: &[("", Sometimes(&Drops("out"))), ("", Sometimes(&Scope("out")))],
        ..PROGRAM
    },
    Program {
        id: "v13b_d2_vec_of_mut_refs",
        says: &[("", Gets("**r")), ("", Borrows("b", Mutable))],
        ..PROGRAM
    },
];

fn corpus() -> Corpus { Corpus { name: "SHAPES", folder: "shapes", programs: SHAPES.iter().collect() } }

#[test]
fn shapes() { corpus().check_figures(); }

/// Every program says what shape it is and which review found it, and every
/// entry names a program.
#[test]
fn shapes_are_documented_and_listed_right() {
    let c = corpus();
    for name in c.files() {
        let src = common::fixtures::read_corpus(&format!("shapes/{name}"));
        let mut lines = src.lines();
        let (l1, l2) = (lines.next().unwrap_or(""), lines.next().unwrap_or(""));
        assert!(l1.starts_with("// shape: ") && l2.starts_with("// Found by "),
            "{name}: the first two lines must be `// shape: <class>: <what>.` and `// Found by <review> (<probe>).`");
    }
    let problems = c.table_problems();
    assert!(problems.is_empty(), "SHAPES:\n  {}", problems.join("\n  "));
}
