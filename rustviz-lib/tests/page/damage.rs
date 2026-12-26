//! Does each rule notice what it is for? A damage breaks a good page the way
//! a bug would: a triangle is lost, an arrow lands on the next column, a line
//! goes on after a move. It changes only what the page says (its panels, or
//! its list of marks), never what rustc says. The rule has to find something
//! new on every page that a damage applies to.

use super::arrows::{held, variable, AT_DOT};
use super::list::{Kind, Shows};
use super::read::{far, Arrow, Brush, Dot, Stroke, Triangle, Xy};
use super::rustc::Act;
use super::shape::near;
use super::values::{loop_reads, owns, soon, ways, Has, Track};
use super::{check, each, Program, Render, Row, Rule};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Damage {
    pub rule: &'static str,
    /// What is broken, in the words of a bug report.
    pub what: &'static str,
    /// Each place on the page that can have it, as what does it there. (Only a
    /// few are carried out, one at a time: a page can be megabytes.)
    pub hurt: for<'a> fn(&'a Program) -> Vec<Hurt<'a>>,
}

type Hurt<'a> = Box<dyn Fn(&mut Render) + 'a>;

/// Programs that have between them all that is drawn.
pub const PROGRAMS: &[&str] = &[
    "book/c6_10_match_guard", "for_break_borrow_end", "learner/box_list_push_back", "learner/box_tree_contains", "learner/generics_cage_release",
    "learner/lets_else_tuple_moves_in_loop", "learner/match_ref_binding", "learner/methods_mut_call_before_condition", "learner/moves_array_of_structs",
    "learner/moves_field_on_early_return", "learner/moves_tuple_struct_flip", "learner/option_as_mut_kept", "learner/question_from_str",
    "learner/jumps_break_block_value", "learner/lets_else_if_two_moves", "learner/moves_flush_buffer", "learner/lets_else_if_moves_second",
    "learner/question_leaves_loop_keeps_log", "learner/question_tries_backup", "learner/slices_pattern_swap_ends", "learner/y15", "learner/y36",
    "let_else_nested_exit_1500", "let_else_nested_part_899", "literal_elem_binding_1281", "one_line_diverging_arm_1295", "or_pattern_different_places",
    "or_pattern_let_reassign_holds", "rtfix1_rt33_early_return_inside_loop_partial_move", "rv3_1935_return_before_join", "rv3_segment_qualifiers",
    "self_field_reassign_1411", "struct_update_ref_field_1126", "try_partial_move_1184", "tuple_scrutinee_nested", "txfix4_unwind_drops",
    "break_loop_keeps_loan", "rv3_value_origins", "if_exit_borrow_end",
    "scope_drop_review", "box_payload_whole_move_898", "p4_arm_review",
    "arrow_tracks_1300", "break_join_boundaries_1966", "iflet_tuple_pattern", "fnonce_call_value_tail_1526",
];

/// (More places than this on one page tell nothing new.)
const PLACES: usize = 3;

// --- Changing a page -------------------------------------------------------

fn hurt<'a>(how: impl Fn(&mut Render) + 'a) -> Hurt<'a> { Box::new(how) }

/// Changes the element with this id.
fn edit(svg: &mut String, id: &str, how: impl Fn(&str) -> String) {
    let range = {
        let doc = roxmltree::Document::parse(svg).expect("read before");
        let n = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id)).unwrap_or_else(|| panic!("no element {id}"));
        n.range()
    };
    let new = how(&svg[range.clone()]);
    svg.replace_range(range, &new);
}

fn cut(svg: &mut String, id: &str) { edit(svg, id, |_| String::new()) }

/// The nth tick, with its own triangle even when other ticks
/// intervene between the stroke and the tip in the document.
fn edit_tick(svg: &mut String, n: usize, end: Option<&super::read::Tick>, how: impl Fn(&str) -> String) {
    let range = {
        let doc = roxmltree::Document::parse(svg).expect("read before");
        match end {
            Some(tick)=>doc.descendants().find(|&el|super::read::tick_end(tick,el)).expect("a triangle"),
            None=>doc.descendants().filter(|el|el.has_tag_name("path") && el.attribute("class")==Some("tick")).nth(n).expect("a tick"),
        }.range()
    };
    let new = how(&svg[range.clone()]);
    svg.replace_range(range, &new);
}

fn attribute(element: &str, name: &str, how: impl Fn(&str) -> String) -> String {
    let key = format!(" {name}=\"");
    let mut out = String::new();
    let mut rest = element;
    while let Some(i) = rest.find(&key) {
        let (from, value) = rest.split_at(i + key.len());
        let end = value.find('"').expect("a value ends");
        out += from;
        out += &how(&value[..end]);
        rest = &value[end..];
    }
    out + rest
}

fn numbers(s: &str) -> Vec<f64> { s.split([',', ' ']).filter(|s| !s.is_empty()).map(|s| s.parse().expect("a number")).collect() }

/// The element, moved.
fn moved(element: &str, by: Xy) -> String {
    let add = |d: f64| move |v: &str| v.parse::<f64>().map_or_else(|_| v.to_owned(), |v| (v + d).to_string());
    let mut e = element.to_owned();
    for (name, d) in [("cx", by.0), ("x", by.0), ("cy", by.1), ("y", by.1)] { e = attribute(&e, name, add(d)); }
    e = attribute(&e, "points", |v| written(&numbers(v).chunks(2).map(|c| (c[0] + by.0, c[1] + by.1)).collect::<Vec<_>>()));
    attribute(&e, "d", |v| {
        let mut out = String::new();
        let mut rest = v;
        while let Some(c) = rest.chars().next() {
            let end = rest[1..].find(|c: char| c.is_ascii_alphabetic()).map_or(rest.len(), |i| i + 1);
            let mut n = numbers(&rest[1..end]);
            let long = n.len();
            match c { 'M' | 'L' | 'A' => { n[long - 2] += by.0; n[long - 1] += by.1; } 'H' => n[0] += by.0, 'V' => n[0] += by.1, _ => {} }
            out += &format!("{c} {} ", n.iter().map(f64::to_string).collect::<Vec<_>>().join(" "));
            rest = &rest[end..];
        }
        out
    })
}

fn written(points: &[Xy]) -> String { points.iter().map(|p| format!("{},{}", p.0, p.1)).collect::<Vec<_>>().join(" ") }

fn shift(svg: &mut String, id: &str, by: Xy) { edit(svg, id, |e| moved(e, by)); }

/// Shift both the `<g data-rv-kind="bracket">` and its preceding visible `<path class="mutref|staticref">`.
fn shift_bracket(svg: &mut String, id: &str, by: Xy) {
    let ranges = {
        let doc = roxmltree::Document::parse(svg).expect("read before");
        let n = doc.descendants().find(|n| n.attribute("data-rv-id") == Some(id)).unwrap_or_else(|| panic!("no element {id}"));
        let prev = n.prev_sibling_element().filter(|p| p.has_tag_name("path") && matches!(p.attribute("class"), Some("mutref" | "staticref"))).map(|p| p.range());
        (prev, n.range())
    };
    let g_new = moved(&svg[ranges.1.clone()], by);
    svg.replace_range(ranges.1, &g_new);
    if let Some(pr) = ranges.0 {
        let p_new = moved(&svg[pr.clone()], by);
        svg.replace_range(pr, &p_new);
    }
}

/// A second one of the element, moved, with a name of its own.
fn copy(svg: &mut String, id: &str, by: Xy) { edit(svg, id, |e| format!("{e}{}", moved(e, by).replacen(&format!("data-rv-id=\"{}\"", escaped(id)), &format!("data-rv-id=\"{}#9\"", escaped(id)), 1))); }

fn escaped(id: &str) -> String { id.replace('&', "&amp;").replace('<', "&lt;") }

/// The mark in the page's list that the element draws.
fn mark<'a>(r: &'a mut Render, id: &str) -> &'a mut Value {
    let marks = &mut r.marks;
    let i = marks["elements"].as_array().unwrap().iter().find(|e| e[0] == id).unwrap()[1].as_u64().unwrap() as usize;
    &mut marks["list"][i]
}

/// Claim a drop at the same instruction, leaving the MIR alone.
fn invent_drop(m: &mut Value) {
    if m.get("reason").is_none() {
        m["events"][0]["role"] = json!("Drop");
        return;
    }
    let column = &m["on"]["Column"];
    let of = json!({"text": column["label"], "place": column["places"][0]});
    let first = m["reason"]["parts"].as_array_mut().unwrap().iter_mut()
        .flat_map(|part| part[1]["causes"].as_array_mut().unwrap())
        .find_map(|c| c["data"].get_mut("Event")).expect("the dot's event");
    first["what"] = json!({"Destruction": {"Old": {
        "frequency": "Always", "noun": "String", "of": of
    }}});
}

/// The line looks otherwise, on the page and in the list.
fn drawn_as(r: &mut Render, s: &Stroke, shows: &str) {
    mark(r, &s.said.id)["state"]["shows"] = json!(shows);
    let class = match shows { "Partly" => "part", "All" => "solid", _ => "hollow" };
    edit(&mut r.timeline, &s.said.id, |e| {
        let e = ["hollow", "solid", "part", "lent"].iter().fold(e.to_owned(), |e, c| e.replace(&format!("class=\"{c}\""), &format!("class=\"{class}\"")));
        let e = e.replace("stroke-dasharray: 4 4;", "");
        if shows == "NoValue" { e.replace("style=\"fill: none;", "style=\"fill: none; stroke-dasharray: 4 4;") } else { e }
    });
}

// --- Finding a place for it ------------------------------------------------

fn lane(s: &Stroke) -> bool { s.points.iter().all(|p| p.0 == s.first().0) }

fn ends_at(p: &Program, d: &Dot) -> (usize, usize) {
    let own = || p.page.strokes.iter().filter(|s| s.said.hash == d.said.hash);
    (own().filter(|s| near(s.last(), d.at)).count(), own().filter(|s| near(s.first(), d.at)).count())
}

/// Every mutation below edits the element of a mark. Both circles
/// of a combined explanation point to that same element. Either can
/// witness a geometric condition, but edit or remove the element once.
fn dots<'a>(p: &'a Program, fits: impl Fn(&Dot) -> bool, how: impl Fn(&mut Render, &Dot) + Copy + 'a) -> Vec<Hurt<'a>> {
    p.page.dot_marks().filter_map(|group| group.iter().find(|d| fits(d))).map(|d| hurt(move |r| how(r, d))).collect()
}

fn lines<'a>(p: &'a Program, fits: impl Fn(&Stroke) -> bool, how: impl Fn(&mut Render, &Stroke) + Copy + 'a) -> Vec<Hurt<'a>> {
    p.page.strokes.iter().filter(|s| fits(s)).map(|s| hurt(move |r| how(r, s))).collect()
}

fn arrows<'a>(p: &'a Program, fits: impl Fn(&Arrow) -> bool, how: impl Fn(&mut Render, &Arrow) + Copy + 'a) -> Vec<Hurt<'a>> {
    p.page.arrows.iter().filter(|a| fits(a)).map(|a| hurt(move |r| how(r, a))).collect()
}

fn ends(a: &Arrow) -> Vec<Xy> { std::iter::once(a.tail()).chain(a.tips.iter().copied()).collect() }

/// An arrow that goes through `points` first. (Its shaft is a polyline or a path.)
fn via(e: &str, points: &[Xy]) -> String {
    if !e.contains(" d=\"M ") { return e.replacen(" points=\"", &format!(" points=\"{} ", written(points)), 1) }
    let steps: String = points.iter().map(|(x, y)| format!("{x} {y} L ")).collect();
    e.replacen(" d=\"M ", &format!(" d=\"M {steps}"), 1)
}

fn caller(a: &Arrow) -> bool { a.said.id.contains("caller") }

/// A long level piece of the shaft, with its middle.
fn long_piece(a: &Arrow) -> Option<Xy> { a.shaft.iter().filter(|s| s.0.1 == s.1.1 && far(s.0, s.1) > 50.0).map(|s| ((s.0.0 + s.1.0) / 2.0, s.0.1)).next() }

/// Lines of owners, not pale, by what rustc says of them.
fn states<'a>(p: &'a Program, shows: &[Shows], fits: impl Fn(&BTreeSet<Has>) -> bool, to: &'static str) -> Vec<Hurt<'a>> {
    p.columns().filter(|(_, c, b)| owns(c, b)).flat_map(|(hash, c, body)| {
        let track = Track::of(p, c, body);
        p.lines(hash).into_iter().filter(|(s, m)| !s.said.pale && !s.waits && m.shows.is_some_and(|x| shows.contains(&x))
            && m.rows.is_some_and(|r| !soon(p, hash, r)) && fits(&ways(&track, m))).map(|(s, _)| hurt(move |r| drawn_as(r, s, to))).collect::<Vec<_>>()
    }).collect()
}

/// Takes away every arrow and call sign that is at the variable on the dot's row.
fn unsay<'a>(p: &'a Program, events: &[&str]) -> Vec<Hurt<'a>> {
    let (page, told) = (&p.page, super::arrows::told(p));
    let named = |hash: u64| { let (body, local) = variable(p, hash); p.body(body).is_some_and(|b| b.is_named(local)) };
    dots(p, |d| !d.said.pale && named(d.said.hash) && events.iter().any(|e| d.said.is(e)) && told.contains(&(d.said.line, variable(p, d.said.hash))) && super::arrows::would_miss(p, d, events), |r, d| {
        let family: Vec<&Dot> = page.dots.iter().filter(|o| o.said.line == d.said.line && variable(p, o.said.hash) == variable(p, d.said.hash)).collect();
        let gone = page.arrows.iter().filter(|a| ends(a).iter().any(|e| family.iter().any(|o| far(o.at, *e) < AT_DOT + 1.0))).map(|a| &a.said.id)
            .chain(page.signs.iter().filter(|s| !s.beside && family.iter().any(|o| o.said.hash == s.said.hash && o.said.line == s.said.line)).map(|s| &s.said.id));
        for id in gone { cut(&mut r.timeline, id); }
    })
}

/// Interactive lines have the hit target last. An expression interior
/// can have only an ink polyline. Exercise both, and the targets alone.
fn last_polyline(e: &str, how: impl Fn(&str) -> String) -> String { let at = e.rfind("<polyline").expect("a line"); format!("{}{}", &e[..at], how(&e[at..])) }

fn edit_touch(e: &str, how: impl Fn(&str) -> String) -> String {
    last_polyline(e, |last| {
        assert!(last.contains("stroke: transparent"));
        how(last)
    })
}

fn hollow(s: &Stroke) -> bool { matches!(s.brushes[0], Brush::Hollow | Brush::Unusable) }

/// Edit just one visible rail. Leave the pointer target and the other
/// side of a hollow stroke intact.
fn rail(e: &str, first: bool, change: impl Fn(&str) -> String) -> String {
    let doc = roxmltree::Document::parse(e).unwrap();
    let mut rails = doc.descendants().filter(|n| n.has_tag_name("polyline") && n.has_attribute("data-hash"));
    let range = if first { rails.next() } else { rails.last() }.unwrap().range();
    let mut out = e.to_owned();
    out.replace_range(range.clone(), &change(&e[range]));
    out
}

fn blank(e: &str) -> String { attribute(e, "data-tooltip-text", |_| String::new()) }

/// The column is called so, wherever the list of marks names it.
fn call(v: &mut Value, hash: u64, label: &str) {
    if v.pointer("/Column/hash").and_then(Value::as_u64) == Some(hash) { v["Column"]["label"] = json!(label); }
    match v { Value::Array(a) => a.iter_mut().for_each(|v| call(v, hash, label)), Value::Object(o) => o.values_mut().for_each(|v| call(v, hash, label)), _ => {} }
}

pub const DAMAGES: &[Damage] = &[
    // The page as a whole.
    Damage { rule: "same-head", what: "a column has another's name", hurt: |p| {
        let of: Vec<_> = p.columns().collect();
        of.windows(2).filter(|w| w[0].2.id == w[1].2.id).map(|w| {
            let [(a, x, _), (b, y, _)] = *w else { unreachable!() };
            if x.label != y.label {
                return hurt(move |r| call(&mut r.marks, a, &y.label));
            }
            // Repeated headings already fail this rule. Copying one to
            // the other would leave the page unchanged. Give the pair
            // a fresh common name so it must cause a new finding too.
            let mut label = x.label.clone();
            while of.iter().any(|(_, c, _)| c.label == label) { label.push('′'); }
            hurt(move |r| { call(&mut r.marks, a, &label); call(&mut r.marks, b, &label); })
        }).collect()
    } },
    Damage { rule: "id-wrong", what: "two marks of one id", hurt: |p| p.page.dot_marks().zip(p.page.dot_marks().skip(1))
        .map(|(a,b)| hurt(move |r| edit(&mut r.timeline, &a[0].said.id, |e| attribute(e, "data-rv-id", |_| escaped(&b[0].said.id))))).collect() },
    Damage { rule: "id-wrong", what: "a dot that tells something doesn't name its event", hurt: |p| dots(p, |d| p.mark(&d.said.id).is_some_and(|m| m.has_events),
        |r, d| edit(&mut r.timeline, &d.said.id, |e| e.replace(" data-rv-event=", " data-rv-events="))) },
    Damage { rule: "colour-missing", what: "a column has a number without a colour", hurt: |p| p.page.headers.iter().map(|h| hurt(move |r| edit(&mut r.timeline, &h.said.id, |e| attribute(e, "data-hash", |_| "999".into())))).collect() },
    Damage { rule: "colour-fixed", what: "a dot is always red", hurt: |p| dots(p, |_| true, |r, d| edit(&mut r.timeline, &d.said.id, |e| e.replacen(" data-hash=", " fill=\"#ff0000\" data-hash=", 1))) },
    Damage { rule: "size-negative", what: "a dot of a size below nothing", hurt: |p| dots(p, |_| true, |r, d| edit(&mut r.timeline, &d.said.id, |e| e.replace(" r=\"5\"", " r=\"-5\"").replace(" r=\"6\"", " r=\"-6\""))) },
    Damage { rule: "texts-withheld", what: "the texts of the code panel couldn't be checked", hurt: |_| vec![hurt(move |r| r.warnings.push("This figure isn't complete: the explanations are missing (code panel: could not check 1 mark). Please".into()))] },
    Damage { rule: "inner-name", what: "a text says `Anonymous resource`", hurt: |p| dots(p, |_| true, |r, d| edit(&mut r.timeline, &d.said.id, |e| attribute(e, "data-tooltip-text", |t| format!("{t} Anonymous resource")))) },
    Damage { rule: "mark-unlisted", what: "a dot, a line or an arrow is drawn that no list has", hurt: |p| p.page.dots.iter().take(1).map(|d| &d.said).chain(p.page.strokes.iter().take(1).map(|s| &s.said)).chain(p.page.arrows.iter().take(1).map(|a| &a.said))
        .map(|s| hurt(move |r| copy(&mut r.timeline, &s.id, (0.0, 0.0)))).collect() },
    Damage { rule: "mark-omitted", what: "an arrow is omitted from the painted timeline", hurt: |p| p.page.arrows.iter().map(|a| hurt(move |r| cut(&mut r.timeline, &a.said.id))).collect() },
    Damage { rule: "mark-omitted", what: "a function call sign is omitted from the painted timeline", hurt: |p| p.page.signs.iter().filter(|s| s.beside).map(|s| hurt(move |r| cut(&mut r.timeline, &s.said.id))).collect() },
    Damage { rule: "state-misdrawn", what: "a line of a value that is there is dashed as if it couldn't be used", hurt: |p| lines(p, |s| p.mark(&s.said.id).is_some_and(|m| m.shows == Some(Shows::Held)),
        |r, s| { let mut other = r.clone(); drawn_as(&mut other, s, "NoValue"); r.timeline = other.timeline; }) },
    Damage { rule: "state-misdrawn", what: "a line of a value that is gone looks alive", hurt: |p| lines(p, |s| p.mark(&s.said.id).is_some_and(|m| m.shows == Some(Shows::Nothing)),
        |r, s| { let mut other = r.clone(); drawn_as(&mut other, s, "All"); r.timeline = other.timeline; }) },
    Damage { rule: "wrong-height", what: "a dot is drawn half a row too low", hurt: |p| dots(p, |_| true, |r, d| shift(&mut r.timeline, &d.said.id, (0.0, 15.0))) },
    Damage { rule: "wrong-height", what: "a line is drawn one row too low", hurt: |p| lines(p, |_| true, |r, s| shift(&mut r.timeline, &s.said.id, (0.0, 30.0))) },
    Damage { rule: "row-misnumbered", what: "a dot is on the row after the one it is listed on", hurt: |p| dots(p, |d| p.mark(&d.said.id).is_some_and(|m| m.rows.is_some()), |r, d| {
        let rows = mark(r, &d.said.id)["rows"].clone(); mark(r, &d.said.id)["rows"] = json!([rows[0].as_u64().unwrap() + 1, rows[1].as_u64().unwrap() + 1]); }) },
    Damage { rule: "arrow-elsewhere", what: "an arrow is drawn the wrong way round", hurt: |p| arrows(p, |a| p.mark(&a.said.id).is_some_and(|m| m.on.is_some() && m.to.is_some() && m.on != m.to && !caller(a)), |r, a| {
        let m = mark(r, &a.said.id); let on = m["on"].take(); m["on"] = m["to"].take(); m["to"] = on; }) },
    // Shapes.
    Damage { rule: "unknown-shape", what: "a hollow stroke loses a rail", hurt: |p| lines(p, hollow,
        |r, s| edit(&mut r.timeline, &s.said.id, |e| rail(e, true, |_| String::new()))) },
    Damage { rule: "unknown-shape", what: "the sides of a hollow stroke lie too far apart", hurt: |p| lines(p, hollow,
        |r, s| edit(&mut r.timeline, &s.said.id, |e| rail(e, true, |v| moved(v, (9., 0.))))) },
    Damage { rule: "unknown-shape", what: "an incoming leg belongs to another variable", hurt: |p| lines(p, |s| !s.inlets.is_empty(),
        |r, s| edit(&mut r.timeline, &s.said.id, |e| rail(e, true, |v| attribute(v, "data-hash", |_| (s.said.hash + 1).to_string())))) },
    Damage { rule: "unknown-shape", what: "the last pen on a waiting line loses its dashes", hurt: |p| lines(p, |s| s.brushes.len() > 1,
        |r, s| edit(&mut r.timeline, &s.said.id, |e| rail(e, false, |v| v.replace("stroke-dasharray: 9 5;", "")))) },
    Damage { rule: "unknown-shape", what: "a line in a style of its own", hurt: |p| lines(p, |_| true, |r, s| edit(&mut r.timeline, &s.said.id, |e| attribute(e, "class", |c| if c == "tooltip-trigger" { c.into() } else { "dotted".into() }))) },
    Damage { rule: "unknown-shape", what: "a dot is a square", hurt: |p| dots(p, |_| true, |r, d| edit(&mut r.timeline, &d.said.id, |e| e.replace("<circle", "<rect"))) },
    Damage { rule: "unknown-shape", what: "a dot is moved by a transform", hurt: |p| dots(p, |_| true, |r, d| edit(&mut r.timeline, &d.said.id, |e| e.replacen(" data-hash=", " transform=\"translate(9)\" data-hash=", 1))) },
    Damage { rule: "line-loose", what: "the dot at a line's end is missing", hurt: |p| dots(p, |d| matches!(ends_at(p, d), (1, 0) | (0, 1)), |r, d| cut(&mut r.timeline, &d.said.id)) },
    Damage { rule: "fork-without-dot", what: "the dot where a line parts is missing", hurt: |p| dots(p, |d| ends_at(p, d).1 > 1, |r, d| cut(&mut r.timeline, &d.said.id)) },
    Damage { rule: "fork-without-dot", what: "the dot where lines meet is missing", hurt: |p| dots(p, |d| ends_at(p, d).0 > 1, |r, d| cut(&mut r.timeline, &d.said.id)) },
    Damage { rule: "lines-on-one-another", what: "a line is on the column beside its own", hurt: |p| {
        let s = &p.page.strokes;
        s.iter().filter_map(|a| s.iter().find(|b| b.said.hash != a.said.hash && lane(a) && lane(b) && a.last().1.min(b.last().1) - a.first().1.max(b.first().1) >= 30.0).map(|b| (a, b)))
            .map(|(a, b)| hurt(move |r| shift(&mut r.timeline, &a.said.id, (b.first().0 - a.first().0, 0.0)))).collect()
    } },
    Damage { rule: "dots-on-one-spot", what: "a dot is drawn twice", hurt: |p| dots(p, |_| true, |r, d| copy(&mut r.timeline, &d.said.id, (0.0, 0.0))) },
    Damage { rule: "tick-loose", what: "a tick is half a row too low", hurt: |p| (0..p.page.ticks.len()).map(|i| hurt(move |r| edit_tick(&mut r.timeline, i, None, |e| moved(e, (0.0, 15.0))))).collect() },
    Damage { rule: "bracket-loose", what: "a bracket ends between two rows", hurt: |p| p.page.brackets.iter().map(|b| hurt(move |r| shift_bracket(&mut r.timeline, &b.said.id, (0.0, 15.0)))).collect() },
    Damage { rule: "pointer-misses", what: "a pointer path leaves out a leg at a join", hurt: |p| lines(p, |s| !s.inlets.is_empty() && !s.touch.is_empty(),
        |r, s| edit(&mut r.timeline, &s.said.id, |e| edit_touch(e, |t| attribute(t, "points", |_| written(&s.points))))) },
    Damage { rule: "pointer-misses", what: "a pointer path cuts a corner", hurt: |p| lines(p, |s| !s.touch.is_empty()
        && s.points.iter().any(|&q| super::read::off(q, (s.first(), s.last())) > 2.0),
        |r, s| edit(&mut r.timeline, &s.said.id, |e| edit_touch(e, |t| attribute(t, "points", |_| written(&[s.first(), s.last()]))))) },
    Damage { rule: "pointer-misses", what: "the last polyline is displaced", hurt: |p| lines(p, |_| true, |r, s| edit(&mut r.timeline, &s.said.id, |e| last_polyline(e, |t| moved(t, (6.0, 0.0))))) },
    Damage { rule: "pointer-misses", what: "the last polyline is lost", hurt: |p| lines(p, |_| true, |r, s| edit(&mut r.timeline, &s.said.id, |e| last_polyline(e, |_| "</g>".into()))) },
    Damage { rule: "pointer-misses", what: "the pointer finds a line beside where it is", hurt: |p| lines(p, |s| !s.touch.is_empty(), |r, s| edit(&mut r.timeline, &s.said.id, |e| edit_touch(e, |t| moved(t, (6.0, 0.0))))) },
    Damage { rule: "pointer-misses", what: "the pointer finds nothing", hurt: |p| lines(p, |s| !s.touch.is_empty(), |r, s| edit(&mut r.timeline, &s.said.id, |e| edit_touch(e, |_| "</g>".into()))) },
    Damage { rule: "off-the-page", what: "the figure is too narrow", hurt: |p| p.page.dots.iter().map(|d| d.at.0).max_by(f64::total_cmp).into_iter()
        .map(|x| hurt(move |r| r.timeline = r.timeline.replacen(&format!("width=\"{}px\"", p.page.width), &format!("width=\"{x}px\""), 1))).collect() },
    // Arrows, call signs, names, ticks.
    Damage { rule: "arrow-end-loose", what: "an arrow is drawn between two rows", hurt: |p| arrows(p, |a| !caller(a) && ends(a).iter().any(|e| !held(&p.page, (e.0, e.1 + 15.0))), |r, a| shift(&mut r.timeline, &a.said.id, (0.0, 15.0))) },
    Damage { rule: "arrow-through-dot", what: "a dot is in the way of an arrow", hurt: |p| p.page.arrows.iter().filter_map(|a| Some((long_piece(a)?, p.page.dots.last()?)))
        .map(|(m, d)| hurt(move |r| shift(&mut r.timeline, &d.said.id, (m.0 - d.at.0, m.1 - d.at.1)))).collect() },
    Damage { rule: "arrow-over-sign", what: "a call sign is in the way of an arrow", hurt: |p| p.page.arrows.iter().filter_map(|a| Some((long_piece(a)?, p.page.signs.last()?)))
        .map(|(m, s)| hurt(move |r| shift(&mut r.timeline, &s.said.id, (m.0 - s.area.middle().0, m.1 - s.area.middle().1)))).collect() },
    Damage { rule: "arrow-along-line", what: "an arrow is laid along a line", hurt: |p| {
        let to: Vec<&Stroke> = p.page.strokes.iter().filter(|s| lane(s)).collect();
        p.page.arrows.iter().filter(|a| a.arches.is_empty()).zip(to).map(|(a, s)| hurt(move |r| edit(&mut r.timeline, &a.said.id, |e| via(e, &s.points)))).collect()
    } },
    Damage { rule: "arrow-steep-at-dot", what: "an arrow leaves its dot at 10° along its own column line", hurt: |p| {
        p.page.arrows.iter().filter(|a| a.arches.is_empty() && !caller(a)).filter_map(|a| {
            let tail = a.tail();
            let d = p.page.dots.iter().find(|d| far(d.at, tail) <= AT_DOT)?;
            let s = p.page.strokes.iter().find(|s| lane(s) && s.points.iter().any(|&q| far(q, d.at) < 4.0) && (s.last().1 - d.at.1).abs() >= 25.0)?;
            let dir = if s.last().1 > d.at.1 + 20.0 { 1.0 } else { -1.0 };
            let tip = *a.tips.first()?;
            Some(hurt(move |r| edit(&mut r.timeline, &a.said.id, |e| via(e, &[tail, (tail.0 + 4.0, tail.1 + dir * 24.0), tip]))))
        }).collect()
    } },
    Damage { rule: "arrows-too-close", what: "two parallel shafts run 7 px apart (less than one shaft width of background)", hurt: |p| {
        arrows(p, |a| long_piece(a).is_some(), |r, a| {
            let s = a.shaft.iter().max_by(|x, y| far(x.0, x.1).total_cmp(&far(y.0, y.1))).unwrap();
            let shift = if (s.0.1 - s.1.1).abs() < (s.0.0 - s.1.0).abs() { (0.0, 7.0) } else { (7.0, 0.0) };
            copy(&mut r.timeline, &a.said.id, shift);
        })
    } },
    Damage { rule: "arrow-heads-overlap", what: "two arrowheads pile onto one dot from nearly the same direction", hurt: |p| {
        arrows(p, |a| !a.heads.is_empty(), |r, a| copy(&mut r.timeline, &a.said.id, (0.0, 1.5)))
    } },
    Damage { rule: "arrow-too-close-to-mark", what: "a call sign stands only 3.5 px from an arrow shaft", hurt: |p| {
        p.page.arrows.iter().filter_map(|a| {
            let m = long_piece(a)?;
            let s = p.page.signs.iter().find(|s| s.beside && ends(a).iter().all(|e| far(*e, s.area.middle()) > 20.0))?;
            let dy = (s.area.bottom - s.area.top) / 2.0 + 3.5;
            Some(hurt(move |r| shift(&mut r.timeline, &s.said.id, (m.0 - s.area.middle().0, m.1 + dy - s.area.middle().1))))
        }).collect()
    } },
    Damage { rule: "arrow-too-close-to-mark", what: "a column header stands only 3.5 px from an arrow shaft", hurt: |p| {
        p.page.arrows.iter().filter_map(|a| {
            let m = long_piece(a)?;
            let h = p.page.headers.last()?;
            let dy = (h.area.bottom - h.area.top) / 2.0 + 3.5;
            Some(hurt(move |r| shift(&mut r.timeline, &h.said.id, (m.0 - h.area.middle().0, m.1 - dy - h.area.middle().1))))
        }).collect()
    } },
    Damage { rule: "arrow-bend-on-shaft", what: "an arrow bends right on another arrow's shaft", hurt: |p| {
        p.page.arrows.iter().filter_map(|a| {
            let m = long_piece(a)?;
            let b = p.page.arrows.iter().find(|b| b.said.id != a.said.id && b.arches.is_empty() && !b.tips.is_empty())?;
            let tail = b.tail();
            Some(hurt(move |r| edit(&mut r.timeline, &b.said.id, |e| via(e, &[tail, m]))))
        }).collect()
    } },
    Damage { rule: "arrow-bend-on-shaft", what: "an arrow crosses another shaft at a shallow 10° angle", hurt: |p| {
        p.page.arrows.iter().filter_map(|a| {
            let s = a.shaft.iter().copied().find(|&(p0, p1)| far(p0, p1) > 40.0 && (p0.1 - p1.1).abs() < 1.0)?;
            let mid = ((s.0.0 + s.1.0) / 2.0, (s.0.1 + s.1.1) / 2.0);
            let b = p.page.arrows.iter().find(|b| b.said.id != a.said.id && b.arches.is_empty() && !b.tips.is_empty())?;
            let (p0, p1) = ((mid.0 - 25.0, mid.1 - 4.4), (mid.0 + 25.0, mid.1 + 4.4));
            Some(hurt(move |r| edit(&mut r.timeline, &b.said.id, |e| via(e, &[p0, p1]))))
        }).collect()
    } },
    Damage { rule: "arrow-over-head", what: "an arrow's shaft runs straight across another arrow's head", hurt: |p| {
        p.page.arrows.iter().filter_map(|a| {
            let h = *a.heads.first()?;
            let hc = ((h[0].0 + h[1].0 + h[2].0) / 3.0, (h[0].1 + h[1].1 + h[2].1) / 3.0);
            let b = p.page.arrows.iter().find(|b| b.said.id != a.said.id && b.arches.is_empty() && !b.tips.is_empty())?;
            Some(hurt(move |r| edit(&mut r.timeline, &b.said.id, |e| via(e, &[(hc.0, hc.1 - 20.0), (hc.0, hc.1 + 20.0)]))))
        }).collect()
    } },
    Damage { rule: "arrow-over-head", what: "two arrowheads touch within 0.5 px of each other", hurt: |p| {
        arrows(p, |a| !a.heads.is_empty(), |r, a| {
            let h = a.heads[0];
            let dy = (h[0].1 - h[2].1).abs().max(h[0].0 - h[2].0).abs().max(12.0);
            let sh = if (h[0].1 - h[2].1).abs() >= (h[0].0 - h[2].0).abs() { (0.0, dy + 0.5) } else { (dy + 0.5, 0.0) };
            copy(&mut r.timeline, &a.said.id, sh);
        })
    } },
    Damage { rule: "arrow-backtracks", what: "an arrow makes a pointless right-then-left hook mid-flight", hurt: |p| {
        arrows(p, |a| a.arches.is_empty() && !caller(a) && a.tips.first().is_some_and(|&t| far(a.tail(), t) >= 24.0 && (t.0 - a.tail().0).abs() >= 10.0), |r, a| {
            let (tail, tip) = (a.tail(), a.tips[0]);
            let mid_x = (tail.0 + tip.0) * 0.5;
            let mid_y = (tail.1 + tip.1) * 0.5;
            let s = (tip.0 - tail.0).signum();
            edit(&mut r.timeline, &a.said.id, |e| via(e, &[tail, (mid_x + s * 18.0, tail.1), (mid_x + s * 18.0, mid_y), (mid_x - s * 12.0, mid_y)]));
        })
    } },
    Damage { rule: "arrow-short-end-piece", what: "an arrow bends 1 px behind its arrowhead base", hurt: |p| {
        arrows(p, |a| a.arches.is_empty() && !caller(a) && a.heads.first().is_some() && a.shaft.last().is_some_and(|s| far(s.0, s.1) >= 12.0), |r, a| {
            let h = a.heads[0];
            let base = ((h[0].0 + h[2].0) * 0.5, (h[0].1 + h[2].1) * 0.5);
            let s = a.shaft.last().unwrap();
            let l = far(s.0, s.1);
            let ux = (s.1.0 - s.0.0) / l;
            let uy = (s.1.1 - s.0.1) / l;
            let bend = (base.0 - ux * 1.2, base.1 - uy * 1.2);
            let pre = (bend.0 - uy * 18.0, bend.1 + ux * 18.0);
            edit(&mut r.timeline, &a.said.id, |e| {
                let d_new = format!("M {} {} L {} {} L {} {} L {} {}", a.tail().0, a.tail().1, pre.0, pre.1, bend.0, bend.1, base.0, base.1);
                if e.contains(" d=\"") { attribute(e, "d", |_| d_new.clone()) }
                else { attribute(e, "points", |_| written(&[a.tail(), pre, bend, base])) }
            });
        })
    } },
    Damage { rule: "arrow-tour", what: "an arrow detours past an outside column and back", hurt: |p| {
        let mut cols: Vec<f64> = p.page.headers.iter().map(|h| h.area.middle().0).collect();
        cols.sort_by(f64::total_cmp);
        cols.dedup_by(|a, b| (*a - *b).abs() < 2.0);
        let max_c = cols.last().copied().unwrap_or(0.0);
        arrows(p, |a| a.arches.is_empty() && !caller(a) && a.tips.first().is_some_and(|&t| a.tail().0.max(t.0) + 20.0 < max_c), move |r, a| {
            let tail = a.tail();
            let tour_x = max_c + 100.0;
            edit(&mut r.timeline, &a.said.id, |e| via(e, &[tail, (tour_x, tail.1), (tour_x, tail.1 + 15.0)]));
        })
    } },
    Damage { rule: "arrow-in-later-row", what: "an arrow bends down over the next row", hurt: |p| {
        let next = |a: &Arrow| p.page.rows.iter().find(|(r, y)| **y > a.tail().1.max(a.tips.first().map_or(0.0, |t| t.1)) + 20.0 && !p.text(**r).is_empty()).map(|(_, y)| *y);
        arrows(p, |a| a.arches.is_empty() && next(a).is_some(), move |r, a| {
            let ((x, y), down) = (a.tail(), next(a).unwrap());
            edit(&mut r.timeline, &a.said.id, |e| via(e, &[(x, y), (x, down)]));
        })
    } },
    Damage { rule: "arrows-on-one-shaft", what: "an arrow is drawn twice", hurt: |p| arrows(p, |a| long_piece(a).is_some(), |r, a| copy(&mut r.timeline, &a.said.id, (0.0, 0.0))) },
    Damage { rule: "arrows-read-as-one", what: "an arrow starts right behind another's head", hurt: |p| {
        let straight = |a: &Arrow| if let ([s], [tip]) = (&a.shaft[..], &a.tips[..]) { (!caller(a) && s.0.1 == s.1.1).then_some((s.0, *tip)) } else { None };
        let on = |(tail, tip): (Xy, Xy)| (tip.0 + 4.0 * (tip.0 - tail.0).signum(), tip.1);
        arrows(p, |a| straight(a).is_some(), move |r, a| {
            let (tail, next) = (a.tail(), on(straight(a).unwrap()));
            for g in p.page.dot_marks().filter(|g| g.iter().any(|d| far(d.at, next) < 20.0)) { cut(&mut r.timeline, &g[0].said.id); }
            for s in p.page.signs.iter().filter(|s| s.area.off((next, next)) < 20.0) { cut(&mut r.timeline, &s.said.id); }
            copy(&mut r.timeline, &a.said.id, (next.0 - tail.0, 0.0));
        })
    } },
    Damage { rule: "tick-in-the-way", what: "a call sign stands where a tick ends", hurt: |p| p.page.ticks.iter().filter_map(|t| Some((t, p.page.signs.iter().find(|s| s.beside)?)))
        .map(|(t, s)| hurt(move |r| shift(&mut r.timeline, &s.said.id, (t.to.0 - s.area.middle().0, t.to.1 - s.area.middle().1)))).collect() },
    Damage { rule: "tick-in-the-way", what: "a tick is on the side of its dot that an arrow uses", hurt: |p| {
        let page = &p.page;
        page.ticks.iter().enumerate().filter_map(|(i, t)| {
            let side = |x: f64| (x - t.from.0).signum();
            let used = page.arrows.iter().filter(|a| ends(a).iter().any(|e| far(*e, t.from) < AT_DOT)).any(|a| a.shaft.iter().any(|s| (s.0.1 - s.1.1).abs() < 0.1 && (s.0.1 - t.from.1).abs() < 0.1 && side((s.0.0 + s.1.0) / 2.0) != side(t.to.0)));
            used.then(|| hurt(move |r| edit_tick(&mut r.timeline, i, None, |e| attribute(e, "d", |_| format!("M {} {} L {} {}", t.from.0, t.from.1, 2.0 * t.from.0 - t.to.0, t.to.1)))))
        }).collect()
    } },
    Damage { rule: "sign-covered", what: "a call sign beside a column is on its dot", hurt: |p| p.page.signs.iter().filter(|s| s.beside).filter_map(|s| Some((s, p.page.dots.iter().find(|d| d.said.line == s.said.line)?)))
        .map(|(s, d)| hurt(move |r| shift(&mut r.timeline, &s.said.id, (d.at.0 - s.area.middle().0, d.at.1 - s.area.middle().1)))).collect() },
    Damage { rule: "sign-covered", what: "a raised call sign sits only 0.5 px clear of its dot", hurt: |p| p.page.signs.iter().filter(|s| !s.beside).filter_map(|s| {
        let d = p.page.dots.iter().find(|d| (d.at.0 - s.area.middle().0).abs() < 2.0 && (d.at.1 - s.area.middle().1).abs() < 22.0)?;
        Some((s, d))
    }).map(|(s, d)| hurt(move |r| {
        // Keep half a pixel between the bottom of the sign and the
        // rim of the dot. Some old drawings are crowded already.
        let radius = if d.triangle == super::read::Triangle::Hollow { 6.0 } else { 5.0 };
        let dy = d.at.1 - radius - 0.5 - s.area.bottom;
        let dy = if dy.abs() < 0.05 { dy + 0.25 } else { dy };
        shift(&mut r.timeline, &s.said.id, (0.0, dy))
    })).collect() },
    Damage { rule: "sign-covered", what: "two call signs are on one spot", hurt: |p| p.page.signs.iter().map(|s| hurt(move |r| copy(&mut r.timeline, &s.said.id, (0.0, 0.0)))).collect() },
    Damage { rule: "names-overlap", what: "two columns are too close for their names", hurt: |p| p.page.headers.windows(2).filter(|h| h[0].area.top == h[1].area.top)
        .map(|h| hurt(move |r| shift(&mut r.timeline, &h[1].said.id, (h[0].area.right - h[1].area.left - 3.0, 0.0)))).collect() },
    Damage { rule: "move-unsaid", what: "the arrow of a move is missing", hurt: |p| unsay(p, &["move"]) },
    Damage { rule: "borrow-unsaid", what: "the arrow or the call sign of a loan is missing", hurt: |p| unsay(p, &["borrow", "static_borrow", "mutable_borrow"]) },
    // Texts.
    Damage { rule: "mark-without-text", what: "a line has lost its text", hurt: |p| lines(p, |s| !s.said.text.is_empty(), |r, s| edit(&mut r.timeline, &s.said.id, blank)) },
    Damage { rule: "mark-without-text", what: "a dot has lost its text", hurt: |p| dots(p, |d| !d.said.text.is_empty() && p.mark(&d.said.id).is_some_and(|m| m.has_events) && !super::texts::only_an_end(p, &d.said), |r, d| edit(&mut r.timeline, &d.said.id, blank)) },
    Damage { rule: "mark-without-text", what: "an arrow has lost its text", hurt: |p| arrows(p, |a| !a.said.text.is_empty(), |r, a| edit(&mut r.timeline, &a.said.id, blank)) },
    // What a line says of its value.
    Damage { rule: "gone-looks-alive", what: "a line goes on as if a value weren't moved or dropped", hurt: |p| states(p, &[Shows::Nothing], |w| !w.is_empty() && w.iter().all(|h| *h <= Has::Emptied), "All") },
    Damage { rule: "value-looks-gone", what: "a line looks as if the value were gone", hurt: |p| states(p, &[Shows::Held], |w| w.iter().eq([&Has::All]), "NoValue") },
    Damage { rule: "partly-wrong", what: "a line looks as if a part were gone", hurt: |p| states(p, &[Shows::Held], |w| w.iter().eq([&Has::All]), "Partly") },
    Damage { rule: "partly-wrong", what: "a line doesn't show that a part is gone", hurt: |p| states(p, &[Shows::Partly, Shows::Nothing], |w| w.contains(&Has::Part) && !w.contains(&Has::All), "All") },
    Damage { rule: "value-not-drawn", what: "a column is empty", hurt: |p| p.columns().filter(|(h, c, b)| owns(c, b) && c.places.iter().any(|x| b.is_named(x.local)) && p.lines(*h).iter().any(|(_, m)| m.shows == Some(Shows::Held) && m.rows.is_some_and(|r| r.1 > r.0 + 1)))
        .map(|(h, ..)| hurt(move |r| for s in p.page.actions().map(|g| &g.said).chain(p.page.strokes.iter().map(|s| &s.said)).filter(|s| s.hash == h) { cut(&mut r.timeline, &s.id) })).collect() },
    Damage { rule: "goes-unsaid", what: "the tick is missing where a way ends that had the value", hurt: |p| p.page.ticks.iter().enumerate().filter(|(_, t)| t.triangle != Triangle::None && super::events::finds(p, t))
        .map(|(i, tick)| hurt(move |r| { edit_tick(&mut r.timeline, i, Some(tick), |_| String::new()); edit_tick(&mut r.timeline, i, None, |_| String::new()); })).collect() },
    Damage { rule: "loop-line-short", what: "a line ends inside a loop whose next pass reads the value", hurt: |p| loop_reads(p).into_iter().map(|(hash, end)| hurt(move |r| {
        let on = |m: &super::list::Mark| m.rows.is_some_and(|x| (x.0..=x.1).contains(&end));
        for (s, _) in p.lines(hash).iter().filter(|(_, m)| on(m)) { cut(&mut r.timeline, &s.said.id); }
        for d in p.page.actions().filter(|d| d.said.hash == hash && d.said.line == end) { cut(&mut r.timeline, &d.said.id); }
    })).collect() },
    // Events.
    Damage { rule: "event-without-dot", what: "the dot of a move, a loan or a write is missing", hurt: |p| {
        // (Of a statement of several rows, a dot on any of them tells it.)
        let alone = |d: &Dot, rows: BTreeSet<usize>| !p.page.dots.iter().any(|o| o.said.hash == d.said.hash && o.said.id != d.said.id && rows.contains(&o.said.line));
        dots(p, |d| p.columns().find(|(h, ..)| *h == d.said.hash).zip(p.mark(&d.said.id)).is_some_and(|((_, c, b), m)| m.events.iter().any(|e| b.line(e.at).is_some() && alone(d, b.may_stand_on(e.at))
            && b.does(e.at).any(|x| matches!(x.act, Act::Move | Act::Borrow | Act::Write) && c.places.iter().any(|y| x.place.meets(y))))), |r, d| cut(&mut r.timeline, &d.said.id))
    } },
    Damage { rule: "dot-without-event", what: "a dot says that something is dropped, and nothing is", hurt: |p| dots(p, |d| p.mark(&d.said.id).is_some_and(|m| m.events.first().is_some_and(|e| {
        ["Move", "Borrow", "Init"].contains(&e.role.as_str()) && m.body.and_then(|b| p.body(b)).is_some_and(|b| !b.does(e.at).any(|x| matches!(x.act, Act::Drop | Act::Dead))) })),
        |r, d| invent_drop(mark(r, &d.said.id))) },
    Damage { rule: "dot-on-another-row", what: "a dot is three rows too low", hurt: |p| dots(p, |d| p.mark(&d.said.id).is_some_and(|m| m.events.iter().any(|e| ["Move", "Borrow"].contains(&e.role.as_str()))
        && m.events.iter().all(|e| m.body.and_then(|b| p.body(b)).is_some_and(|b| !b.may_stand_on(e.at).contains(&(d.said.line + 3))))), |r, d| mark(r, &d.said.id)["rows"] = json!([d.said.line + 3, d.said.line + 3])) },
    Damage { rule: "triangle-false", what: "a triangle where a value is only lent or made", hurt: |p| dots(p, |d| d.triangle == Triangle::None && !["}", "panic", "exit", "return", "?"].iter().any(|w| p.text(d.said.line).contains(w))
        && p.mark(&d.said.id).is_some_and(|m| m.on.is_some_and(|h| p.columns().any(|(x, ..)| x == h)) && !m.events.is_empty() && m.events.iter().all(|e| e.role == "Borrow" || e.role == "Init" && e.to.is_none())
            && m.body.and_then(|b| p.body(b)).is_some_and(|b| !b.instructions().any(|l| b.may_stand_on(l).contains(&d.said.line) && b.does(l).any(|x| x.act == Act::Drop)))),
        |r, d| edit(&mut r.timeline, &d.said.id, |e| format!("<g {}><circle cx=\"{x}\" cy=\"{y}\" r=\"5\"/><polygon points=\"{},{} {},{} {x},{}\"/></g>", e.split_once(" data-hash").map(|(_, a)| format!("data-hash{}", a.trim_end_matches("/>"))).unwrap(),
            d.at.0 - 3.0, d.at.1 - 1.0, d.at.0 + 3.0, d.at.1 - 1.0, d.at.1 + 3.0, x = d.at.0, y = d.at.1))) },
    Damage { rule: "triangle-missing", what: "the triangle of a drop is missing", hurt: |p|
        // (Not what a panic's way out drops, which no rule follows, nor where
        // the value can only be a `None`, which has nothing to drop.)
        dots(p, |d| d.triangle == Triangle::Filled && p.columns().find(|(h, ..)| *h == d.said.hash).zip(p.mark(&d.said.id)).is_some_and(|((_, c, b), m)|
            m.events.iter().any(|e| e.role == "Drop" && b.runs(e.at) && !c.places.iter().any(|x| b.is_empty(x, e.at) || b.may_be_empty(x, e.at)))), |r, d| edit(&mut r.timeline, &d.said.id, |e| { let (a, b) = (e.find("<polygon").unwrap(), e.rfind("</g>").unwrap()); format!("{}{}", &e[..a], &e[b..]) })) },
    Damage { rule: "triangle-too-sure", what: "a hollow triangle is filled", hurt: |p| { let unsure = super::events::unsure(p);
        dots(p, |d| d.triangle == Triangle::Hollow && unsure.contains(&d.said.id), |r, d| edit(&mut r.timeline, &d.said.id, |e| e.replace("fill: none; stroke: var(--rv-drop-notch)", "fill: var(--rv-drop-notch); stroke: none"))) } },
    Damage { rule: "maybe-unsaid", what: "a hollow triangle is missing", hurt: |p| { let unsure = super::events::unsure(p);
        dots(p, |d| d.triangle == Triangle::Hollow && unsure.contains(&d.said.id), |r, d| edit(&mut r.timeline, &d.said.id, |e| { let (a, b) = (e.find("<polygon").unwrap(), e.rfind("</g>").unwrap()); format!("{}{}", &e[..a], &e[b..]) })) } },
    Damage { rule: "arms-on-one-line", what: "the dots of two arms stand on one lane", hurt: |p| super::events::excluding(p).into_iter().filter(|(up, low)| (up.at.0 - low.at.0).abs() > 1.0 && super::events::joined(p, up, low))
        .map(|(up, low)| hurt(move |r| edit(&mut r.timeline, &low.said.id, |e| e.replacen(&format!("cx=\"{}\"", low.at.0), &format!("cx=\"{}\"", up.at.0), 1)))).collect() },
    Damage { rule: "arrival-unsaid", what: "an arrow leads to another column than the value", hurt: |p| {
        let named = |h: u64| { let (body, local) = variable(p, h); p.body(body).is_some_and(|b| b.is_named(local)) };
        let (arrivals, told) = (super::events::arrivals(p), super::arrows::told(p));
        let only = |m: &super::list::Mark| m.on.zip(m.to).is_some_and(|e| named(e.0) && named(e.1) && arrivals.iter().any(|x| x.arrows == [e]
            // (Where the arrow leaves from another row, the lender's dot says nothing at all then: `borrow-unsaid`.)
            && p.list.columns[&x.from].body.and_then(|b| p.body(b)).and_then(|b| b.line(x.at)).is_some_and(|r| told.contains(&(r, variable(p, x.from))))));
        let twice = |m: &super::list::Mark| { let ends = |o: &super::list::Mark| (o.on.map(|h| variable(p, h)), o.to.map(|h| variable(p, h))); p.page.arrows.iter().filter(|a| p.mark(&a.said.id).is_some_and(|o| ends(o) == ends(m))).count() > 1 };
        let other = |m: &super::list::Mark| p.render.marks["list"].as_array().unwrap().iter().filter(|x| x["kind"] == "Header")
            .find(|x| x["on"]["Column"]["hash"].as_u64().is_some_and(|h| [m.on.unwrap(), m.to.unwrap()].iter().all(|o| variable(p, h) != variable(p, *o)))).map(|x| x["on"].clone());
        arrows(p, |a| p.mark(&a.said.id).is_some_and(|m| m.kind == Kind::Arrow && only(m) && !twice(m) && other(m).is_some()), move |r, a| {
            mark(r, &a.said.id)["to"] = other(p.mark(&a.said.id).unwrap()).unwrap();
        })
    } },
    // Ways.
    Damage { rule: "way-broken", what: "a piece in the middle of a line is missing", hurt: |p| p.columns().filter(|(_, c, b)| owns(c, b)).flat_map(|(h, ..)| {
        let own = p.lines(h);
        let alone = |s: &Stroke| own.iter().filter(|(o, _)| near(o.last(), s.first())).count() == 1 && own.iter().filter(|(o, _)| near(o.first(), s.last())).count() == 1
            && own.iter().filter(|(o, _)| near(o.first(), s.first())).count() == 1 && own.iter().filter(|(o, _)| near(o.last(), s.last())).count() == 1;
        let held = |s: Xy, end: fn(&Stroke) -> Xy| own.iter().any(|(o, m)| near(end(o), s) && !o.said.pale && m.shows == Some(Shows::Held));
        own.iter().filter(|(s, m)| alone(s) && !s.said.pale && m.shows == Some(Shows::Held) && held(s.first(), Stroke::last) && held(s.last(), Stroke::first)).map(|&(s, _)| hurt(move |r| cut(&mut r.timeline, &s.said.id))).collect::<Vec<_>>()
    }).collect() },
    Damage { rule: "way-impossible", what: "the end of one way hangs on another's line", hurt: |p| p.columns().flat_map(|(h, _, body)| {
        let own = p.lines(h);
        let last = |s: &Stroke| !own.iter().any(|(o, _)| near(o.first(), s.last()));
        own.iter().filter(|(a, _)| last(a) && !a.said.pale).filter_map(|&(a, m)| {
            let &(b, _) = own.iter().find(|(b, n)| b.first().1 > a.last().1 && !b.said.pale && super::ways::goes(body, m, n) == Some(false))?;
            Some(hurt(move |r| edit(&mut r.timeline, &a.said.id, |e| attribute(e, "points", |v| { let mut v: Vec<Xy> = numbers(v).chunks(2).map(|c| (c[0], c[1])).collect(); v.push(b.first()); written(&v) }))))
        }).collect::<Vec<_>>()
    }).collect() },
];

/// The element that a damage changed first, for a message.
fn place(good: &Render, hurt: &Render) -> String {
    if good.timeline == hurt.timeline {
        let list = |r: &Render| r.marks["list"].as_array().cloned().unwrap_or_default();
        let i = list(good).iter().zip(&list(hurt)).position(|(a, b)| a != b);
        return good.marks["elements"].as_array().into_iter().flatten().find(|e| e[1].as_u64().map(|n| n as usize) == i).map_or("?".into(), |e| e[0].to_string())
    }
    let at = good.timeline.bytes().zip(hurt.timeline.bytes()).take_while(|(a, b)| a == b).count();
    let from = good.timeline.as_bytes()[..=at].iter().rposition(|b| *b == b'<').unwrap_or(0);
    let tag = &good.timeline[from..][..good.timeline[from..].find('>').unwrap_or(0)];
    if tag.contains("class=\"tick\"") { return tag.to_owned() }
    // (Inside an element: the one it belongs to.)
    let id = tag.split_once("data-rv-id=\"").or_else(|| good.timeline[..from].rsplit_once("data-rv-id=\""));
    id.and_then(|(_, id)| id.split('"').next()).unwrap_or("?").to_owned()
}

/// Each rule has a damage, and notices each of its damages wherever it applies.
pub fn all_noticed(rules: &[Rule]) {
    let names: BTreeSet<&str> = rules.iter().map(|r| r.name).collect();
    let ours: Vec<&Damage> = DAMAGES.iter().filter(|d| names.contains(d.rule)).collect();
    let without: Vec<&&str> = names.iter().filter(|n| !ours.iter().any(|d| d.rule == **n)).collect();
    assert!(without.is_empty(), "rules without a damage: {without:?}");
    // (Damage, applied how often, on how many programs, and where it wasn't noticed.)
    let seen = each(PROGRAMS, |name| {
        let p = Program::of(name).unwrap();
        ours.iter().map(|d| {
            let rule = [Rule { ..*rules.iter().find(|r| r.name == d.rule).unwrap() }];
            let before: BTreeSet<Row> = check(&p, &rule).into_iter().collect();
            // (Spread over the page.)
            let places = (d.hurt)(&p);
            let step = places.len().div_ceil(PLACES).max(1);
            let hurt: Vec<_> = places.iter().enumerate().step_by(step).collect();
            let missed = hurt.iter().filter(|(_, how)| {
                let mut r = p.render.clone();
                how(&mut r);
                assert!(r != p.render, "{name}: {} changes nothing", d.what);
                let q = p.with(r).unwrap_or_else(|e| panic!("{}: {e}", d.what));
                check(&q, &rule).iter().all(|f| before.contains(f))
            }).map(|(_, how)| { let mut r = p.render.clone(); how(&mut r); format!("{name} {}", place(&p.render, &r)) }).collect::<Vec<_>>();
            (hurt.len(), missed)
        }).collect::<Vec<_>>()
    });
    let mut out = Vec::new();
    for (i, d) in ours.iter().enumerate() {
        let on = seen.iter().filter(|s| s[i].0 > 0).count();
        let times: usize = seen.iter().map(|s| s[i].0).sum();
        let missed: Vec<&String> = seen.iter().flat_map(|s| &s[i].1).collect();
        eprintln!("{:22} {times:3} times on {on:2} programs  {}", d.rule, d.what);
        if on < 3 { out.push(format!("{}: {}: applies to {on} programs only", d.rule, d.what)); }
        if !missed.is_empty() { out.push(format!("{} doesn't notice {} of {times}: {}: {missed:#?}", d.rule, missed.len(), d.what)); }
    }
    super::memory();
    assert!(out.is_empty(), "{}", out.join("\n"));
}
