//! The drawing checks on the pages users get (V2 text, the default).
//!
//! `corpus.rs` pins V1 wording, so its binary renders V1 for every test
//! in it, and its corpus-wide drawing checks never saw a V2 page. V2 draws
//! nearly the same lines but adds marks and moves some. This binary runs
//! the same rules (`common/invariants.rs`, `common/geometry.rs`,
//! `common/well_formed.rs`) over every fixture on V2.
//!
//! What is wrong today is listed in `drawing_known.tsv`, one line per
//! flaw: check, program, kind, mark, cause. A flaw that isn't listed fails
//! the test, and so does a listed one that is gone (take it off the list).
//!
//! The marks a rule is about are read from the page alone, but for the cell
//! table (`cells`), which the plugin records from rustc. What needs rustc's
//! whole control flow is `drawing_routes.rs`.
//!
//! `RV_INVARIANTS_ONLY=a,b` checks only the programs whose name starts
//! with a prefix. `DRAWING_FINDINGS=<file>` writes every finding as a
//! row, listed or not; `DRAWING_PAGES=<dir>` saves the pages. (Not `RV_…`:
//! those are part of the render cache's key.)

mod common;

use common::fixtures::{drawing_snippets, read_corpus};
use common::{cells, geometry, invariants, known, lone_dots, well_formed, workers};
use rustviz_lib::Rustviz;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};
use std::{env, fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Finding { check: &'static str, program: String, kind: String, mark: String, message: String }

fn plugin_env() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        env::set_var("RV_RUNNER", "local");
        // (As `corpus.rs`: the facts and the contract's records change
        // nothing drawn, and with them both binaries share cached renders.)
        env::set_var("RV3_FACTS", "1");
        env::set_var("RV3_CONTRACT", "1");
        env::set_var("RV3_TOOLTIP_V2", "1");
        common::use_render_cache();
    });
}

/// The mark a message is about: the first element id in it, or the whole
/// message where it names none.
fn mark_of(message: &str) -> String {
    let id = message.split("data-rv-id=\"").nth(1).and_then(|r| r.split('"').next())
        .or_else(|| message.split(|c: char| c.is_whitespace() || c == '"')
            .find(|t| t.contains("@L") || t.starts_with("hdr:")).map(|t| t.trim_end_matches(':')));
    // An element's parts (`/side1`) are one mark.
    id.map_or_else(|| message.chars().take(80).collect(), |id| id.split('/').next().unwrap_or(id).to_owned())
}

fn check_page(program: &str) -> Result<Vec<Finding>, String> {
    let src = read_corpus(program);
    let rv = Rustviz::new(&src).map_err(|e| format!("{program}: {e}"))?;
    let (code, timeline) = (rv.code_panel_string(), rv.timeline_panel_string());
    if let Some(dir) = env::var_os("DRAWING_PAGES") {
        let base = Path::new(&dir).join(program);
        fs::create_dir_all(base.parent().unwrap()).unwrap();
        fs::write(format!("{}.code.svg", base.display()), &code).unwrap();
        fs::write(format!("{}.svg", base.display()), &timeline).unwrap();
    }
    let row = |check| move |(kind, message): (&'static str, String)| Finding {
        check, program: program.to_owned(), kind: kind.to_owned(), mark: mark_of(&message), message };
    let mut out: Vec<Finding> = well_formed::findings(&code, &timeline).into_iter().map(row("well-formed")).collect();
    // (Some texts missing: the plugin says so beside the figure.)
    out.extend(rv.warnings().iter().filter(|w| w.contains("isn't complete")).map(|w| ("texts-withheld", w.clone())).map(row("well-formed")));
    if !out.iter().any(|f| f.kind == "bad-xml") {
        out.extend(invariants::check(&invariants::parse(&timeline), &src).into_iter().map(row("invariants")));
        out.extend(row_plans(&timeline, &out).into_iter().map(row("row-plans")));
        out.extend(lone_dots::findings(&timeline).into_iter().map(row("lone-dots")));
        out.extend(cells::report_v2(program, &rv)?.lines.iter().map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            Finding { check: "cells", program: program.to_owned(), kind: f[3].to_owned(),
                mark: format!("{} in {} line {} path {} lane {} cause {}", f[2], f[1], f[5], f[6], f[7], f[4]), message: line.replace('\t', " ") }
        }));
    }
    Ok(out)
}

/// The arm and trunk row plans' stroke ends that touch no mark. An end the
/// invariants already report is one flaw, not two.
fn row_plans(timeline: &str, reported: &[Finding]) -> Vec<(&'static str, String)> {
    let doc = roxmltree::Document::parse(timeline).unwrap();
    let geo = geometry::parse(&doc);
    [("trunk", geo.check_trunk(None)), ("arm", geo.check_arms(None))].into_iter().flat_map(|(which, checks)| {
        let kind = if which == "trunk" { "trunk-end-touches-nothing" } else { "arm-end-touches-nothing" };
        checks.connectivity.into_iter().filter(|end| !reported.iter()
            .any(|f| f.kind.ends_with("s-nowhere") && f.message.starts_with(&format!("{end}:"))))
            .map(|end| (kind, end)).collect::<Vec<_>>()
    }).collect()
}

/// Every finding of all checks, computed once for the whole binary. A
/// page is dropped as soon as it is checked.
fn findings() -> &'static (Vec<String>, Vec<Finding>, Vec<String>) {
    static ALL: OnceLock<(Vec<String>, Vec<Finding>, Vec<String>)> = OnceLock::new();
    ALL.get_or_init(|| {
        plugin_env();
        let names = drawing_snippets();
        let next = AtomicUsize::new(0);
        let done = Mutex::new((Vec::new(), Vec::new()));
        workers::run(names.len(), || loop {
            let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
            let checked = std::panic::catch_unwind(|| check_page(name)).unwrap_or_else(|_| Err(format!("{name}: a check panicked")));
            let mut done = done.lock().unwrap();
            match checked {
                Ok(f) => done.0.extend(f),
                Err(e) => done.1.push(e),
            }
        });
        let (mut found, mut failed) = done.into_inner().unwrap();
        found.sort();
        failed.sort();
        if let Some(path) = env::var_os("DRAWING_FINDINGS") {
            let clean = |s: &str| s.replace(['\t', '\n'], " ");
            let rows: String = found.iter().map(|f| format!("{}\t{}\t{}\t{}\t{}\n",
                f.check, f.kind, f.program, clean(&f.mark), clean(&f.message))).collect();
            fs::write(path, format!("check\tkind\tprogram\tmark\tmessage\n{rows}")).unwrap();
        }
        (names, found, failed)
    })
}

/// The findings of one check against `drawing_known.tsv`.
fn compare(check: &str) {
    let (names, found, failed) = findings();
    assert!(failed.is_empty(), "programs the plugin failed on: {failed:#?}");
    let rows: Vec<known::Row> = found.iter().filter(|f| f.check == check).map(|f| known::Row {
        program: f.program.clone(), kind: f.kind.clone(), mark: f.mark.replace(['\t', '\n'], " "), message: f.message.clone() }).collect();
    known::compare(check, names, &rows);
}

#[test]
fn drawing_invariants_hold_on_v2() { compare("invariants"); }

#[test]
fn drawings_are_well_formed_on_v2() { compare("well-formed"); }

#[test]
fn every_stroke_end_touches_a_mark_on_v2() { compare("row-plans"); }

#[test]
fn every_dot_is_on_a_line_on_v2() { compare("lone-dots"); }

#[test]
fn lanes_agree_with_the_cell_table_on_v2() { compare("cells"); }

// ─── Damage by hand ─────────────────────────────────────────────────
// V2 draws marks V1 doesn't, and the rules were taught each. A rule that
// takes a new mark for good must still see a broken one: each test below
// takes a page the rule accepts, breaks that one mark, and expects the
// finding back.

/// One program's panels, as rendered.
fn page(program: &str) -> (String, String) {
    plugin_env();
    let rv = Rustviz::new(&read_corpus(program)).unwrap_or_else(|e| panic!("{program}: {e}"));
    (rv.code_panel_string(), rv.timeline_panel_string())
}

/// `svg` with every element `pick` takes replaced by `change` of its text
/// (its descendants with it). Something must be picked and changed.
fn edit(svg: &str, pick: impl Fn(&roxmltree::Node) -> bool, change: impl Fn(&str) -> String) -> String {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let mut ranges: Vec<std::ops::Range<usize>> = doc.descendants().filter(|n| n.is_element() && pick(n)).map(|n| n.range()).collect();
    ranges.sort_by_key(|r| r.start);
    ranges.dedup_by(|r, kept| r.end <= kept.end);
    assert!(!ranges.is_empty(), "nothing to damage");
    let mut out = svg.to_owned();
    for r in ranges.into_iter().rev() {
        let new = change(&svg[r.clone()]);
        assert_ne!(new, svg[r.clone()], "the damage changes nothing");
        out.replace_range(r, &new);
    }
    out
}

fn id(want: &'static str) -> impl Fn(&roxmltree::Node) -> bool {
    move |n| n.attribute("data-rv-id").is_some_and(|i| i.split('/').next() == Some(want))
}

/// Every value of the attribute `name` in `text`, changed.
fn attribute(text: &str, name: &str, change: impl Fn(&str) -> String) -> String {
    let key = format!(" {name}=\"");
    let mut parts = text.split(key.as_str());
    let mut out = parts.next().unwrap_or("").to_owned();
    for part in parts {
        let (value, rest) = part.split_once('"').unwrap();
        out.push_str(&format!("{key}{}\"{rest}", change(value)));
    }
    out
}

/// The coordinates `names` of an element moved by `by`.
fn moved(names: &'static [&'static str], by: f64) -> impl Fn(&str) -> String {
    move |text| names.iter().fold(text.to_owned(), |t, name| attribute(&t, name, |v| (v.parse::<f64>().unwrap() + by).to_string()))
}

fn renamed(name: &'static str, from: &'static str, to: &'static str) -> impl Fn(&str) -> String {
    move |text| attribute(text, name, |v| v.replace(from, to))
}

fn kinds(program: &str, code: &str, timeline: &str) -> BTreeSet<&'static str> {
    well_formed::findings(code, timeline).into_iter()
        .chain(invariants::check(&invariants::parse(timeline), &read_corpus(program)))
        .chain(row_plans(timeline, &[])).chain(lone_dots::findings(timeline)).map(|(kind, _)| kind).collect()
}

/// `program`'s page has no `kind`; damaged, it has.
#[track_caller]
fn breaks(program: &str, kind: &str, damage: impl Fn(&str) -> String) {
    let (code, timeline) = page(program);
    let before = kinds(program, &code, &timeline);
    assert!(!before.contains(kind), "{program} has {kind} undamaged");
    let after = kinds(program, &code, &damage(&timeline));
    assert!(after.contains(kind), "{program}: the damage isn't found as {kind}, only {after:?}");
}

/// The paint inside the element `want`: its `<line>`s.
fn paint_of(want: &'static str) -> impl Fn(&roxmltree::Node) -> bool {
    move |n| n.has_tag_name("line") && n.ancestors().skip(1).any(|p| id(want)(&p))
}

#[test]
fn a_page_whose_marks_say_nothing_is_found() {
    let texts = |n: &roxmltree::Node| n.has_attribute("data-tooltip-text");
    breaks("box_contents_move", "marks-without-texts", |s| {
        let ranges: Vec<_> = roxmltree::Document::parse(s).unwrap().descendants().filter(texts)
            .map(|n| n.attribute_node("data-tooltip-text").unwrap().range()).collect();
        let mut out = s.to_owned();
        for r in ranges.into_iter().rev() { out.replace_range(r, ""); }
        out
    });
}

/// What the row plans' "past-stop", "dead-reference" and "dot-gap" asked of
/// metadata the plugin no longer writes, asked of the drawing itself.
#[test]
fn a_line_past_its_stop_or_with_a_piece_missing_is_found() {
    let paint = |want: &'static str| move |n: &roxmltree::Node| n.has_tag_name("line") && n.ancestors().any(|p| id(want)(&p));
    // The line of a String moved into a call, drawn on: a row further, and
    // to the dot of its scope end.
    let text = "text@L4-7:line:full_privilege";
    breaks("trunk_move_row_plan_1966", "line-ends-nowhere", |s| edit(s, paint(text), moved(&["y2"], 30.0)));
    breaks("trunk_move_row_plan_1966", "line-after-column-ends", |s| edit(s, paint(text), moved(&["y2"], 120.0)));
    // A reference's, past its last use.
    let y = "y@L10-11:line:full_privilege";
    breaks("nll_two_borrows", "line-ends-nowhere", |s| edit(s, paint(y), moved(&["y2"], 30.0)));
    breaks("nll_two_borrows", "reference-after-its-borrow", |s| edit(s, paint(y), moved(&["y2"], 120.0)));
    // No line between two dots of x.
    breaks("nll_two_borrows", "event-on-dead-column", |s| edit(s, id("x@L11-12:line:full_privilege"), |_| String::new()));
}

fn is_stub(n: &roxmltree::Node) -> bool { n.attribute("data-rv-exit-stub").is_some() }

#[test]
fn an_arm_part_drawn_as_a_group_is_still_read_as_its_paint() {
    // x lent out: a `<g>` with the tooltip, a hit area and the paint.
    let lent = "x@L9:branch_line:partial_privilege";
    // Paint that stops short of its dot, with the hit area where it was.
    breaks("borrow_end_join_one_branch", "line-ends-nowhere", |s| edit(s, paint_of(lent), moved(&["y2"], -9.0)));
    breaks("borrow_end_join_one_branch", "line-starts-nowhere", |s| edit(s, paint_of(lent), moved(&["y1"], 9.0)));
    // No paint at all: nothing reaches the arm's dot.
    breaks("borrow_end_join_one_branch", "event-on-dead-column", |s| edit(s, paint_of(lent), |_| String::new()));
}

#[test]
fn a_stroke_without_an_id_must_start_and_end_at_a_mark() {
    breaks("nested_sibling_exit_1876", "line-ends-nowhere", |s| edit(s, is_stub, moved(&["x2", "y2"], 12.0)));
    breaks("nested_sibling_exit_1876", "line-starts-nowhere", |s| edit(s, is_stub, moved(&["x1"], 12.0)));
    // It is what reaches the exit's dot.
    breaks("nested_sibling_exit_1876", "event-on-dead-column", |s| edit(s, is_stub, |_| String::new()));
}

#[test]
fn a_jumps_stroke_is_checked_as_any_other() {
    let way = "value@L7-11:line:full_privilege#3";
    breaks("dead_else_1873", "line-ends-nowhere", |s| edit(s, paint_of(way), moved(&["y2"], -9.0)));
}

#[test]
fn a_guards_way_back_must_touch_the_dot() {
    // Its end is inside the dot's circle, not at its centre.
    let way = "opt@L3-4:branch_line:full_privilege#4";
    let strokes = |n: &roxmltree::Node| n.has_tag_name("line") && id(way)(n);
    breaks("match_guard_reads_binding", "line-ends-nowhere", |s| edit(s, strokes, moved(&["x2"], -6.0)));
    breaks("match_guard_reads_binding", "line-ends-nowhere", |s| edit(s, strokes, moved(&["y1", "y2"], 4.0)));
    // And it is what reaches the dot where the guard's loan ends.
    let gray = |n: &roxmltree::Node| n.has_tag_name("line") && id("o@L7-8:branch_line:full_privilege_gray#2")(n);
    breaks("crfix2_guard_payload_len", "event-on-dead-column", |s| edit(s, gray, moved(&["x2"], -12.0)));
    breaks("crfix2_guard_payload_len", "event-on-dead-column", |s| edit(s, gray, |_| String::new()));
    // So does one that hops over the next arm's lane; not one without its hop.
    let hop = |n: &roxmltree::Node| {
        let at = |a| n.attribute(a).and_then(|v| v.parse::<f64>().ok()).unwrap_or(f64::MAX);
        n.has_tag_name("line") && n.attribute("data-hash") == Some("4") && (290.0..305.0).contains(&at("y1").min(at("y2")))
            && (at("x1") - at("x2")).hypot(at("y1") - at("y2")) < 6.0
    };
    breaks("learner/match_guard_struct_partly_moved", "event-on-dead-column", |s| edit(s, hop, |_| String::new()));
}

#[test]
fn a_guards_mark_needs_both_its_circles() {
    // The second one, below the test, is the move's: its line and its
    // arrow start there.
    let second = |n: &roxmltree::Node| n.has_tag_name("circle") && n.attribute("cy") == Some("167")
        && n.ancestors().skip(1).any(|p| p.attribute("data-rv-kind") == Some("dot"));
    breaks("match_guard_reads_binding", "line-starts-nowhere", |s| {
        // (The stroke from the test down to it ends there too.)
        let between = |n: &roxmltree::Node| is_stub(n) && n.attribute("data-hash") == Some("1") && n.attribute("y2") == Some("167");
        edit(&edit(s, second, |_| String::new()), between, |_| String::new())
    });
}

#[test]
fn an_arrow_may_start_at_its_marks_second_circle_but_not_run_through_it() {
    let shaft = |n: &roxmltree::Node| n.has_tag_name("polyline") && n.ancestors().any(|p| id("opt>t@L4:arrow:move")(&p));
    breaks("match_guard_reads_binding", "shaft-through-mark", |s| edit(s, shaft, renamed("points", "75.25 167 ", "40 167 ")));
    // A bend back over the circle.
    breaks("match_guard_reads_binding", "shaft-through-mark", |s| edit(s, shaft, renamed("points", "75.25 167 ", "75.25 167 100 167 40 167 100 167 ")));
}

#[test]
fn an_exits_slant_must_lead_to_a_mark_of_its_own() {
    // `s = maybe()?;`: a slant from the line that goes on, to the exit's dot.
    let program = "try_reassign_1151";
    let exit = |n: &roxmltree::Node| n.attribute("data-rv-kind") == Some("dot")
        && n.descendants().any(|c| c.attribute("cx") == Some("70") && c.attribute("cy") == Some("645"));
    breaks(program, "line-ends-nowhere", |s| edit(s, exit, |_| String::new()));
    // Off the line it should leave.
    let slant = |n: &roxmltree::Node| n.has_tag_name("line") && id("s@L20:branch_line:full_privilege")(n);
    breaks(program, "line-starts-nowhere", |s| edit(s, slant, moved(&["x1"], -8.0)));
    // An arm that goes on from there: then the slant belongs on a fork dot.
    breaks(program, "line-starts-nowhere", |s| s.replace("</svg>",
        "<line data-hash=\"5\" class=\"solid\" x1=\"70\" y1=\"645\" x2=\"70\" y2=\"669\"/></svg>"));
}

#[test]
fn a_whole_move_still_ends_the_line() {
    let dot = "t@L8:dot:move";
    // The slot says the whole tuple moved, but the line goes on.
    breaks("tuple_element_move", "line-after-column-ends", |s| edit(s, id(dot), renamed("data-rv-effect", "/_1.0", "/_1")));
    // The slot says a part, but the line after says nothing is missing.
    breaks("tuple_element_move", "line-after-column-ends", |s| edit(s, id("t@L8-10:line:full_privilege"),
        |t| attribute(t, "data-tooltip-text", |_| "t owns its (String, String).".into())));
    // What the line says must be about this very name.
    breaks("tuple_element_move", "line-after-column-ends", |s| edit(s, id("t@L8-10:line:full_privilege"),
        renamed("data-tooltip-text", "use t as", "use tt as")));
}

#[test]
fn a_second_move_needs_a_part_that_is_left() {
    // `let [a, _] = arr; let [_, b] = arr;`
    let program = "slice_patterns_all_elems_1302";
    breaks(program, "event-on-dead-column", |s| edit(s, id("arr@L9:dot:move"), renamed("data-rv-effect", "/_1[0]", "/_1")));
    breaks(program, "event-on-dead-column", |s| edit(s, id("arr@L10:dot:move"), renamed("data-rv-effect", "/_1[1]", "/_1")));
    breaks(program, "event-on-dead-column", |s| edit(s, id("arr@L9-10:line:full_privilege_uninit"),
        |t| attribute(t, "data-tooltip-text", |_| "arr was moved out.".into())));
}

#[test]
fn a_drop_after_a_whole_move_is_still_found() {
    let line = "b@L5-6:line:full_privilege_uninit";
    breaks("box_contents_move", "drop-without-value", |s| edit(s, id(line),
        |t| attribute(t, "data-tooltip-text", |_| "b was moved out. You can’t read it.".into())));
    breaks("box_contents_move", "drop-without-value", |s| edit(s, id(line), |_| String::new()));
    // A dashed line without words stands for the move on its dot.
    let program = "known_bugs/1699_try_projected_place";
    breaks(program, "drop-without-value", |s| edit(s, id("moved@L7:dot:move+branch"), renamed("data-rv-effect", "/(*_2)", "/_2")));
}

#[test]
fn only_the_marks_that_end_a_column_may_be_its_last() {
    breaks("static_basic", "column-ends-without-scope-end", |s| edit(s,
        |n| n.attribute("data-rv-event") == Some("static_init"), renamed("data-rv-event", "static_init", "acquire")));
    // A scope end summed up below the line needs the line's own end above.
    breaks("if_else_both_return", "column-ends-without-scope-end", |s| edit(s,
        |n| n.attribute("data-rv-var") == Some("q") && n.attribute("data-rv-event") == Some("move owner_go_out_of_scope"),
        renamed("data-rv-event", "move owner_go_out_of_scope", "duplicate")));
}

#[test]
fn only_the_outputs_own_logos_may_point_at_nothing() {
    breaks("return_static_ref", "rv-attributes", |s| edit(s,
        |n| n.attribute("data-rv-var") == Some("↩") && n.attribute("data-rv-kind") == Some("fn"), renamed("data-rv-var", "↩", "f")));
    breaks("return_static_ref", "rv-attributes", |s| edit(s,
        |n| n.attribute("data-rv-var") == Some("↩") && n.attribute("data-rv-kind") == Some("fn"), renamed("data-rv-event", "output", "copy")));
}

#[test]
fn an_arms_underline_is_checked_on_what_can_be_hovered() {
    let arm = "x@L9-11:branch_line:full_privilege";
    let trigger = |n: &roxmltree::Node| id(arm)(n) && n.has_attribute("data-underline-y");
    // It reaches over the lines before the arm.
    breaks("borrow_end_join_one_branch", "underline-off-arm", |s| edit(s, trigger, renamed("data-underline-y", "315 ", "235 ")));
    // Or on past its end.
    breaks("borrow_end_join_one_branch", "underline-off-arm", |s| edit(s, trigger, renamed("data-underline-y", " 355", " 395")));
    // A slant, also one drawn as a `<g>`, underlines nothing.
    breaks("borrow_end_join_one_branch", "underline-off-arm", |s| edit(s, |n| id("x@L9:branch_line:partial_privilege")(n) && n.has_tag_name("g"),
        |t| t.replace(" data-underline=\"none\"", " data-underline-y=\"315 355\"")));
}

#[test]
fn a_hover_area_must_lie_on_its_own_strokes() {
    // The strokes have no words here, only their area has.
    let program = "param_range_loop_may_skip";
    let area = |n: &roxmltree::Node| n.has_tag_name("polygon") && id("s@L6-7:branch_line:full_privilege")(n);
    breaks(program, "hover-polygon", |s| edit(s, area, |t| attribute(t, "points", |v| v.split(' ').map(|p| {
        let (x, y) = p.split_once(',').unwrap();
        format!("{},{y}", x.parse::<f64>().unwrap() + 12.0)
    }).collect::<Vec<_>>().join(" "))));
    // The same where a stroke is a `<g>`.
    let area_of_groups = |n: &roxmltree::Node| n.has_tag_name("polygon") && id("(temporary)@b3_p0@L10-12:branch_line:full_privilege_uninit#2")(n);
    breaks("edition2024/tuple_let_chain_971", "hover-polygon", |s| edit(s, area_of_groups, renamed("points", "388.25,", "408.25,")));
    // And where the strokes do have words, they are the area's.
    let words = |n: &roxmltree::Node| n.has_tag_name("line") && id("s@L6-7:branch_line:full_privilege")(n)
        && !n.attribute("data-rv-part").is_some_and(|p| p.starts_with("bevel"));
    breaks(program, "hover-polygon", |s| edit(s, words, |t| t.replacen("<line ", "<line data-tooltip-text=\"s was moved out.\" ", 1)));
}

#[test]
fn a_tail_is_hidden_only_under_a_dot_drawn_after_it() {
    let (_, timeline) = page("match_guard_reads_binding");
    let arrow = id("opt>t@L4:arrow:move");
    let doc = roxmltree::Document::parse(&timeline).unwrap();
    // (The shaft starts at the disk's edge. Start it at the centre again.)
    let whole = &timeline[doc.descendants().find(|n| arrow(n)).unwrap().range()];
    let text = renamed("points", "75.25 167 ", "70 167 ")(whole);
    breaks("match_guard_reads_binding", "arrow-tail-in-dot", |s| {
        let without = edit(s, &arrow, |_| String::new());
        let end = without.rfind("</svg>").unwrap();
        format!("{}{text}{}", &without[..end], &without[end..])
    });
}

#[test]
fn a_stroke_drawn_twice_hangs_as_one() {
    // The second copy is no mark the first one could end at.
    let line = "x@L12-13:line:full_privilege";
    for kind in ["line-ends-nowhere", "trunk-end-touches-nothing"] {
        breaks("borrow_end_join_one_branch", kind, |s| edit(s, |n| id(line)(n) && n.has_tag_name("line"), |t| {
            let short = attribute(t, "y2", |_| "440".into());
            format!("{short}{short}")
        }));
    }
}

#[test]
fn a_stroke_in_two_pieces_has_no_gap() {
    // Held, then lent from a row in between, as checkpoint 90 draws it.
    let program = "borrow_end_join_one_branch";
    let pieces = |from: f64| move |s: &str| edit(s, id("x@L8-9:line:partial_privilege"), |t| {
        let (open, rest) = t.split_once('>').unwrap();
        let hit = &rest[rest.find("<polygon").unwrap()..];
        format!("{open}><line data-hash=\"1\" class=\"solid\" x1=\"95\" y1=\"275\" x2=\"95\" y2=\"290\"/>\
            <line data-hash=\"1\" class=\"lent\" x1=\"95\" y1=\"{from}\" x2=\"95\" y2=\"305\"/>{hit}")
    });
    let (code, timeline) = page(program);
    let whole = kinds(program, &code, &pieces(290.0)(&timeline));
    assert!(!whole.iter().any(|k| k.ends_with("-nowhere")), "{whole:?}");
    breaks(program, "line-starts-nowhere", pieces(296.0));
}

#[test]
fn an_arms_stroke_must_reach_its_marks_too() {
    let lent = "x@L9:branch_line:partial_privilege";
    breaks("borrow_end_join_one_branch", "arm-end-touches-nothing", |s| edit(s, paint_of(lent), moved(&["y2"], -9.0)));
}

/// The one dot that starts to lack a line.
#[track_caller]
fn loses_its_line(program: &str, dot: &str, damage: impl Fn(&str) -> String) {
    let (_, timeline) = page(program);
    let of = |svg: &str| lone_dots::findings(svg).into_iter().any(|(_, m)| m.starts_with(&format!("{dot} at ")));
    assert!(!of(&timeline), "{program}: {dot} is found undamaged");
    assert!(of(&damage(&timeline)), "{program}: {dot} is not found");
}

#[test]
fn a_dot_needs_a_line_or_an_empty_column() {
    let event = |from, to| renamed("data-rv-event", from, to);
    // No line at all to a use, or one beside it.
    let held = "d8.a@L12:dot:static_lend+static_reacquire+static_die";
    loses_its_line("alias_d_later", held, |s| edit(s, id("d8.a@L10-12:line:partial_privilege"), |_| String::new()));
    loses_its_line("alias_d_later", held, |s| edit(s, paint_of("d8.a@L10-12:line:partial_privilege"), moved(&["x1", "x2"], 9.0)));
    // An owner's scope end stands alone only after the value went away.
    loses_its_line("anonymous_copy_source", "c@L13:dot:owner_go_out_of_scope", |s| edit(s, id("c@L5:dot:move"), event("move", "duplicate")));
    // One that got a new value since holds something again.
    loses_its_line("anonymous_copy_source", "c@L13:dot:owner_go_out_of_scope", |s| edit(s, id("c@L5:dot:move"), |t|
        format!("{t}{}", moved(&["cy"], 30.0)(t).replace("data-rv-event=\"move\"", "data-rv-event=\"acquire\"").replace("data-rv-line=\"5\"", "data-rv-line=\"6\""))));
    // A reference stored unused is made and gone on its row.
    loses_its_line("basic_while", "c@L3:dot:acquire+static_borrow+static_die", |s| edit(s, id("c@L3:dot:acquire+static_borrow+static_die"),
        |t| attribute(&event(" static_die", "")(t), "data-tooltip-text", |_| "c now holds an immutable reference.".into())));
    // A place behind a reference ends with it, one of an owner doesn't.
    loses_its_line("method_through_struct_ref_1216", "r.name@L10:dot:owner_go_out_of_scope",
        |s| edit(s, id("r@L10:dot:ref_go_out_of_scope"), event("ref_go", "owner_go")));
}

/// `program`'s lanes agree with the cell table at `place`; damaged, they don't.
#[track_caller]
fn disagrees(program: &str, place: &str, kind: &str, damage: impl Fn(&str) -> String) {
    plugin_env();
    let rv = Rustviz::new(&read_corpus(program)).unwrap_or_else(|e| panic!("{program}: {e}"));
    let found = |svg: &str| cells::judge(program, rv.facts(), svg, true).unwrap().lines.iter()
        .any(|l| { let f: Vec<&str> = l.split('\t').collect(); f[2] == place && f[3] == kind });
    let timeline = rv.timeline_panel_string();
    assert!(!found(&timeline), "{program}: {place} disagrees undamaged");
    assert!(found(&damage(&timeline)), "{program}: the damage at {place} isn't found as {kind}");
}

#[test]
fn a_lane_the_cell_table_lacks_needs_its_convention() {
    let event = |from, to| renamed("data-rv-event", from, to);
    let tip = |to: &'static str| move |t: &str| attribute(t, "data-tooltip-text", |_| to.into());
    // The place ends with its reference: not while the reference goes on.
    disagrees("method_through_struct_ref_1216", "r.age", "cell-without-stroke", |s| s.replace("</svg>",
        "<line data-hash=\"8\" class=\"solid\" x1=\"300\" y1=\"305\" x2=\"300\" y2=\"365\"/></svg>"));
    // A caller's reference on to the end: only if nothing uses it, and said.
    let program = "fn_ret_ref_unrelated_arg";
    disagrees(program, "_y", "stroke-without-cell", |s| edit(s, id("_y@L3:dot:ref_go_out_of_scope"), tip("_y goes out of scope.")));
    disagrees(program, "_y", "stroke-without-cell", |s| edit(s, id("_y@L1:dot:init_ref_param"), event("init_ref_param", "init_ref_param static_lend")));
    // A `break`'s value on its way to the `let`: a dot with its dashed line.
    let staged = "r@L8:dot:staged_init";
    disagrees("shapes/cr_p03_labeled", "r", "cell-without-stroke", |s| edit(s, id(staged), event("staged_init", "note")));
    disagrees("shapes/cr_p03_labeled", "r", "cell-without-stroke", |s| edit(s, id("r@L8-11:line:full_privilege_uninit"), |_| String::new()));
    // A temporary moved out in its arm: the move must be drawn.
    disagrees("rv3_issues/1674_tuple_scrutinee_moves_whole", "(temporary)", "cell-without-stroke",
        |s| edit(s, id("(temporary)@L2:dot:move"), event("move", "static_lend")));
    // A value of one row: its mark says it is made and dropped there.
    disagrees("rv3_issues/1774_vec_macro_diverging_element", "(temporary)", "exit-end-off-lane",
        |s| edit(s, id("(temporary)@L4:dot:acquire+owner_go_out_of_scope"), event("owner_go_out_of_scope", "static_lend")));
    // An exit's end stated above the closing row: on a lane, as an exit.
    let (program, exit) = ("rv3_issues/1743_return_if_rebox", "q@L5:dot:exit_path_move+exit_path_drop+exit_path_scope_end+branch_join");
    disagrees(program, "q", "exit-end-off-lane", |s| edit(s, id(exit), event("exit_path", "x")));
    disagrees(program, "q", "exit-end-off-lane", |s| edit(s, id("q@L4-5:branch_line:full_privilege#2"), |_| String::new()));
    // The last mark of a loop's drawn pass.
    disagrees("loop_break_ref_lender", "rc", "stroke-without-cell", |s| edit(s, id("rc@L31:dot:loop_end"), event("loop_end", "branch_join")));
    // An exit's own stub: a lane that goes on is no stub.
    disagrees("tuple_scrutinee_exit_drops", "(temporary)", "exit-end-on-going-lane", |s| s.replace("exit_path_drop", "static_lend"));
}
