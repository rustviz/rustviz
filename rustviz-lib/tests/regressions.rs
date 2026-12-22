//! Regressions: programs RustViz once drew or explained wrongly.
//!
//! Each entry keeps the point of an old test of `corpus.rs` (which expects
//! the wording that `RV3_TOOLTIP_V2=0` selects), stated on the figure and
//! the texts users get. The tables stand in `regressions/`, one file per
//! batch; their form, and what a `known_wrong` is, are described in
//! `common/figures.rs` and `rustviz-plugin/tests/learner/README.md`. The
//! programs are those of `rustviz-plugin/tests/`, named by path without `.rs`.
//!
//! Environment:
//!   * `RV_REGRESSIONS_ONLY=1580_,1581_` checks the programs whose id starts
//!     with one of the prefixes.
//!   * `RV_REGRESSIONS_DUMP=<dir>` writes `<dir>/<id>.txt` with every mark,
//!     its state and its texts, and the panel as `<id>.svg` (`/` in an id is
//!     written `__`).
//!
//! `regressions/README.md` says how to move a batch of old tests here, and
//! which scripts help.
//!
//! Like `corpus.rs`, this runs the *installed* plugin (`cargo rv-plugin`).

mod common;
mod regressions {
    pub mod let_chains;
    pub mod p01;
    pub mod p02;
}

use common::figures::{Corpus, Program};

const TABLES: &[&[Program]] = &[regressions::p01::PROGRAMS, regressions::p02::PROGRAMS, regressions::let_chains::PROGRAMS];

fn corpus() -> Corpus {
    Corpus { name: "REGRESSIONS", folder: "", programs: TABLES.iter().copied().flatten().collect() }
}

#[test]
fn regression_tables_are_well_formed() {
    let problems = corpus().table_problems();
    assert!(problems.is_empty(), "regression tables:\n  {}", problems.join("\n  "));
}

#[test]
fn regressions() {
    corpus().check_figures();
}

/// `RV_REGRESSIONS_PROGRAMS=a,b RV_REGRESSIONS_DUMP=<dir>` writes the marks
/// of programs that need not be in a table yet.
#[test]
#[ignore = "a tool: writes files, checks nothing"]
fn dump_programs() {
    corpus().dump_figures();
}
