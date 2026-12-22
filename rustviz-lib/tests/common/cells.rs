//! The drawn strokes against the drawing model's per-path cell table
//! (`facts/draw_model/cells.rs`), as the plugin reports it under
//! `RV3_CONTRACT`: which disagreements a drawing convention explains.

use super::geometry::{dots_reached, line_at, parse, Geo, Reached};
use rustviz_lib::Rustviz;
use std::collections::{BTreeMap, BTreeSet};

/// One program's disagreements (program, function, place, kind, cause, row,
/// path, lane; tabs between), its inventory (places, paths, exit paths,
/// cells, live cells) and how often each convention explained one.
pub struct Report { pub lines: BTreeSet<String>, pub inventory: [usize; 5], pub accepted: BTreeMap<String, usize> }

/// On V1's pages, whose words `cell_convention` reads.
pub fn report(name: &str, rv: &Rustviz) -> Result<Report, String> {
    judge(name, rv.facts(), &rv.timeline_panel_string(), false)
}

/// On V2's pages: `drawn_convention` too.
pub fn report_v2(name: &str, rv: &Rustviz) -> Result<Report, String> {
    judge(name, rv.facts(), &rv.timeline_panel_string(), true)
}

pub fn judge(name: &str, facts: Option<&serde_json::Value>, timeline: &str, v2: bool) -> Result<Report, String> {
    let Some(reports) = facts.map(|f| &f["contract"]["cells"]).and_then(|c| c.as_array()) else {
        return Err(format!("{name}: the plugin gave no cell reports (RV3_CONTRACT)"));
    };
    let doc = roxmltree::Document::parse(timeline).expect("timeline svg parses");
    let geo = parse(&doc);
    let marks = if v2 { dots_reached(&geo) } else { Vec::new() };
    let mut lines = BTreeSet::new();
    let dots = timeline_dots(timeline);
    let mut inventory = [0usize; 5];
    let mut accepted: BTreeMap<String, usize> = BTreeMap::new();
    for r in reports {
        for (rule, n) in r["accepted"].as_object().into_iter().flatten() {
            *accepted.entry(rule.clone()).or_default() += n.as_u64().unwrap_or(0) as usize;
        }
        let (function, place) = (r["function"].as_str().unwrap_or(""), r["place"].as_str().unwrap_or(""));
        inventory[0] += 1;
        for (i, key) in ["paths", "exit_paths", "cells", "live_cells"].iter().enumerate() {
            inventory[i + 1] += r[*key].as_u64().unwrap_or(0) as usize;
        }
        for d in r["disagreements"].as_array().into_iter().flatten() {
            let (kind, cause) = (d["kind"].as_str().unwrap_or(""), d["cause"].as_str().unwrap_or(""));
            // chk1: a disagreement a named drawing convention explains
            // is counted under its name, not listed.
            if let Some(rule) = cell_convention(&dots, place, kind, cause, d["row"].as_u64().unwrap_or(0) as usize) {
                *accepted.entry(format!("chk1:{rule}")).or_default() += 1;
                continue;
            }
            let exits = || r["disagreements"].as_array().into_iter().flatten().filter(|o| o["kind"] == kind)
                .map(|o| o["path"].as_str().unwrap_or("")).collect::<BTreeSet<_>>().len();
            if let Some(rule) = v2.then(|| drawn_convention(&geo, &marks, place, kind, cause, d["row"].as_u64().unwrap_or(0) as usize, exits())).flatten() {
                *accepted.entry(format!("v2:{rule}")).or_default() += 1;
                continue;
            }
            lines.insert(format!("{name}\t{function}\t{place}\t{kind}\t{cause}\t{}\t{}\t{}",
                d["row"], d["path"].as_str().unwrap_or(""), d["lane"].as_str().unwrap_or("")));
        }
    }
    Ok(Report { lines, inventory, accepted })
}

/// chk1: a timeline's dots as (column label, line, events, plain text).
pub fn timeline_dots(timeline: &str) -> Vec<(String, usize, Vec<String>, String)> {
    let doc = roxmltree::Document::parse(timeline).expect("timeline svg parses");
    doc.descendants().filter(|n| n.attribute("data-rv-kind") == Some("dot")).map(|n| {
        let text = n.attribute("data-tooltip-text").unwrap_or("");
        let mut plain = String::new();
        let mut in_tag = false;
        for c in text.chars() {
            match c { '<' => in_tag = true, '>' if in_tag => in_tag = false, _ if !in_tag => plain.push(c), _ => {} }
        }
        (n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")).unwrap_or("").to_owned(),
         n.attribute("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0),
         n.attribute("data-rv-event").unwrap_or("").split_whitespace().map(str::to_owned).collect(),
         plain)
    }).collect()
}

/// chk1 (coordinator decision 12-11): drawing conventions the cell check
/// accepts, read from the drawn dots of the disagreement's place, each with
/// why the drawing is right. Counted in the summary as `chk1:<name>`.
pub const CELL_CONVENTIONS: &[(&str, &str)] = &[
    ("temporary_nothing_left", "a scrutinee or let-chain temporary whose arm moved out everything that needs dropping: its line ends at the move, whose dot says nothing that needs dropping is left (as `fields_all_moved` for a struct; #2029)"),
    ("exit_drops_nothing", "an exit that drops nothing (a Copy part, a moved-out payload) is stated on its dot and not forked off the line (geo7a2)"),
    ("moved_out_scope_end", "the scope end of a value moved out earlier is a dot with no line: nothing is held, and the dot says nothing is dropped"),
    ("value_made_and_moved_on_row", "a value made and moved (or dropped) on one row of its path, a `break` value or an exit, is that row's marks"),
    ("break_moves_into_loop_value", "a `break` that moves the value into the loop's value ends its line on the break row"),
    ("loop_latch_stroke", "the loop-back latch says the value is still held (or may have none) where the loop goes back to its start, on a row whose cells hold no value of that path"),
    ("moved_before_nested_loop_head", "a value moved before a nested loop's head has no line until the head's maybe-no-value dot"),
];

/// The `CELL_CONVENTIONS` rule that explains one disagreement, if any.
pub fn cell_convention(dots: &[(String, usize, Vec<String>, String)], place: &str, kind: &str, cause: &str, row: usize) -> Option<&'static str> {
    let here: Vec<&(String, usize, Vec<String>, String)> = dots.iter().filter(|d| d.0 == place && d.1 == row).collect();
    let says = |words: &[&str]| here.iter().any(|d| words.iter().any(|w| d.3.contains(w)));
    let drops = says(&["Its resource is dropped", "resource is dropped here", "is dropped here", "any initialized"]);
    // (The place's last move at or before the row, with no new value made since.)
    let last_move = dots.iter().filter(|d| d.0 == place && d.1 <= row && d.2.iter().any(|e| e == "move")).max_by_key(|d| d.1);
    let fresh_since = |line: usize| dots.iter().any(|d| d.0 == place && line < d.1 && d.1 < row && d.2.iter().any(|e| e == "acquire"));
    match (kind, cause) {
        ("cell-without-stroke", "C") if last_move.is_some_and(|m| m.3.contains("nothing that needs dropping is left") && !fresh_since(m.1)) => Some("temporary_nothing_left"),
        ("exit-end-on-going-lane", "A") if !drops => Some("exit_drops_nothing"),
        ("cell-without-stroke" | "exit-end-off-lane", "A" | "B") if !drops
            && says(&["No resource is dropped", "Nothing is dropped", "no payload remains to drop", "nothing is left in it to drop"]) => Some("moved_out_scope_end"),
        ("cell-without-stroke" | "exit-end-off-lane", "A") if says(&["is initialized with it when the loop ends"])
            || here.iter().any(|d| d.2.iter().any(|e| e == "acquire") && d.2.iter().any(|e| e == "exit_path_drop" || e == "owner_go_out_of_scope")) => Some("value_made_and_moved_on_row"),
        ("stroke-without-cell", "A") if says(&["moved into the loop's value"]) => Some("break_moves_into_loop_value"),
        ("stroke-without-cell", "B") if says(&["where the loop goes back to its start", "the loop starts without one"]) => Some("loop_latch_stroke"),
        ("cell-without-stroke", "L") if dots.iter().filter(|d| d.0 == place && d.1 < row).max_by_key(|d| d.1).is_some_and(|d| d.2.iter().any(|e| e == "move")) => Some("moved_before_nested_loop_head"),
        _ => None,
    }
}

/// V2's drawing conventions, read from what is drawn, each with why the
/// drawing is right. Counted as `v2:<name>`.
pub const DRAWN_CONVENTIONS: &[(&str, &str)] = &[
    ("behind_ended_reference", "a place seen through a reference (`r.name`) is not in use after the reference's own line ended: its line ends too"),
    ("unused_parameter", "a caller's reference the function never uses keeps its line to the end of the function, whose dot says so"),
    ("staged_value", "a value a `break` or a block hands to a `let` is a dot with a dashed line down to the row where the `let` completes"),
    ("one_row_value", "a value made and gone on one row of its path is that row's mark"),
    ("exit_on_its_stub", "an exit's end is a mark at the end of a stub of its own, which nothing goes on from"),
    ("exit_stated_above", "an exit's end is stated at the exit itself, on a mark of its own above the scope's closing row"),
    ("emptied_temporary", "a temporary whose matched arm moved it out ends its line at the move; what other arms still drop has its line"),
    ("loop_latch_stroke", "the last mark of a drawn pass, where the value is still held as the loop goes back"),
];

const EXIT: &[&str] = &["exit_path_drop", "exit_path_scope_end", "exit_path_move"];
const USE: &[&str] = &["static_lend", "mutable_lend", "duplicate", "move", "static_reacquire", "mutable_reacquire", "static_die", "mutable_die"];
const DROP: &[&str] = &["temporary_drop", "tuple_temp_drop", "owner_go_out_of_scope", "exit_path_drop"];

/// The `DRAWN_CONVENTIONS` rule that explains one disagreement, if any.
/// `exits`: how many paths of the place disagree in this way.
fn drawn_convention(geo: &Geo, dots: &[Reached], place: &str, kind: &str, cause: &str, row: usize, exits: usize) -> Option<&'static str> {
    let line = |d: &Reached| d.line.parse::<usize>().unwrap_or(0);
    let has = |d: &Reached, events: &[&str]| d.events.iter().any(|e| events.contains(&e.as_str()));
    let of = |place: &str| dots.iter().filter(|d| d.label == place).collect::<Vec<_>>();
    // (One name can have a column in several functions: the one whose marks
    // stand around the row.)
    let column = |place: &str| {
        let all = of(place);
        let hash = all.iter().filter(|d| line(d) <= row).max_by_key(|d| line(d))?.hash.clone();
        Some(all.into_iter().filter(|d| d.hash == hash).collect::<Vec<_>>())
    };
    let own = column(place)?;
    let here = || own.iter().filter(|d| line(d) == row);
    match kind {
        "cell-without-stroke" => {
            if let Some((root, _)) = place.split_once('.') {
                // (The height of the row: its first mark, or the next row's.)
                let y = |r: &dyn Fn(usize) -> bool| dots.iter().filter(|d| r(line(d))).map(|d| d.at.1).min_by(f64::total_cmp);
                let y = y(&|l| l == row).or_else(|| y(&|l| l > row));
                if let (Some(root), Some(y)) = (column(root), y) {
                    let above = root.iter().any(|d| line(d) < row && d.by_line);
                    if above && root.iter().any(|d| has(d, &["ref_go_out_of_scope"])) && !line_at(geo, &root[0].hash, y) {
                        return Some("behind_ended_reference");
                    }
                }
            }
            // (Read by name: the value's own column may start only here.)
            if of(place).iter().any(|d| line(d) == row && has(d, &["staged_init"]) && d.by_line && d.goes_on) { return Some("staged_value") }
            // (And where the `let` completes, on the loop's closing row.)
            if cause == "B" && own.iter().any(|d| line(d) < row && has(d, &["staged_init"]))
                && here().any(|d| has(d, &["acquire"]) && d.by_line && d.goes_on) { return Some("staged_value") }
            if matches!(cause, "A" | "C") && here().any(|d| has(d, &["acquire"]) && (has(d, EXIT) || has(d, DROP))) { return Some("one_row_value") }
            // (An arm of one row that moves the value away: the line ends there.)
            if cause == "A" && here().any(|d| has(d, &["move"]) && d.by_line && !d.goes_on) { return Some("one_row_value") }
            let last_move = own.iter().filter(|d| line(d) < row).max_by_key(|d| line(d))
                .is_some_and(|d| has(d, &["move"]));
            if cause == "C" && last_move && own.iter().filter(|d| line(d) >= row && has(d, DROP)).all(|d| d.by_line) { return Some("emptied_temporary") }
            None
        }
        "stroke-without-cell" => {
            if here().any(|d| has(d, &["loop_end"]) && d.by_line) { return Some("loop_latch_stroke") }
            let start = own.iter().filter(|d| has(d, &["init_ref_param"]) && line(d) <= row).map(|d| line(d)).max()?;
            let end = own.iter().filter(|d| line(d) >= row && d.tip.contains("without using the caller’s reference")).map(|d| line(d)).min()?;
            (!own.iter().any(|d| (start..=end).contains(&line(d)) && has(d, USE))).then_some("unused_parameter")
        }
        "exit-end-off-lane" | "exit-end-on-going-lane" => {
            if here().any(|d| has(d, EXIT) && d.by_line && !d.goes_on) { return Some("exit_on_its_stub") }
            if kind == "exit-end-on-going-lane" { return None }
            if here().any(|d| has(d, &["acquire"]) && has(d, DROP)) { return Some("one_row_value") }
            let stated = own.iter().filter(|d| line(d) < row && has(d, EXIT) && d.by_line && !d.goes_on).count();
            (matches!(cause, "A" | "B") && stated >= exits).then_some("exit_stated_above")
        }
        _ => None,
    }
}
