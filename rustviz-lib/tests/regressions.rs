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
    pub mod p03;
    pub mod p04;
    pub mod p05;
    pub mod p06;
    pub mod p07;
    pub mod p08;
}

use common::figures::{Corpus, Program};

const TABLES: &[&[Program]] = &[
    regressions::let_chains::PROGRAMS,
    regressions::p01::PROGRAMS,
    regressions::p02::PROGRAMS,
    regressions::p03::PROGRAMS,
    regressions::p04::PROGRAMS,
    regressions::p05::PROGRAMS,
    regressions::p06::PROGRAMS,
    regressions::p07::PROGRAMS,
    regressions::p08::PROGRAMS,
];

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

/// Controls for the facts about where a dot stands: a notched dot is judged
/// by its circle, not by the edge of the notch.
#[test]
fn a_dots_place_is_its_circles_centre() {
    use common::figures::{panel_shows, Line};
    let panel = |notched_x: u32| {
        let dot = |line: u32, x: u32, y: u32, notch: &str| format!(
            r#"<g data-rv-id="v@L{line}:dot" data-rv-kind="dot" data-rv-var="v" data-rv-line="{line}"><circle cx="{x}" cy="{y}" r="5"/>{notch}</g>"#);
        let notch = format!(r#"<polygon points="{},99 {},99 {notched_x},103" style="fill: var(--rv-drop-notch);"/>"#, notched_x - 3, notched_x + 3);
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg"><line data-rv-id="v@L1-2:line" data-rv-kind="line" data-rv-var="v" data-rv-line="1" data-rv-line-end="2" data-rv-state="full_privilege" x1="50" x2="50" y1="60" y2="100"/>{}{}</svg>"#,
            dot(1, 50, 60, ""), dot(2, notched_x, 100, &notch))
    };
    let (on_its_line, loose) = (panel(50), panel(60));
    for svg in [&on_its_line, &loose] {
        assert!(panel_shows(Line::Notch("v", 2), svg) && panel_shows(Line::NoLooseDot("v", 1), svg));
    }
    assert!(panel_shows(Line::NoLooseDot("v", 2), &on_its_line) && panel_shows(Line::SameLane("v", 1, 2), &on_its_line));
    assert!(!panel_shows(Line::NoLooseDot("v", 2), &loose) && !panel_shows(Line::SameLane("v", 1, 2), &loose));
    // A notch reaches 3 px to each side: a dot 3 px off its line is loose too.
    assert!(!panel_shows(Line::NoLooseDot("v", 2), &panel(53)) && !panel_shows(Line::NoLooseDot("v", 2), &panel(47)));
}
