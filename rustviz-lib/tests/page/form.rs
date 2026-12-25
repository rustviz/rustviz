//! Is the page whole, and does each mark stand and look as the page's own
//! list of marks says? The rules that ask rustc read the list; this is what
//! ties it to what is painted.

use super::list::{Kind, Shows};
use super::read::{far, Brush, Xy};
use super::{found, Found, Program, Rule};
use crate::common::{svg, well_formed};

pub const RULES: &[Rule] = &[
    Rule { name: "id-wrong", says: "an element has no id, a wrong one or another's, or lacks what its kind needs (docs/element-ids.md)", look: id_wrong },
    Rule { name: "same-head", says: "two columns of a function have the same name at their head", look: same_head },
    Rule { name: "colour-missing", says: "a column's number has no colour", look: colour_missing },
    Rule { name: "colour-fixed", says: "a colour that a theme can't change", look: |p| panels(p, |s| well_formed::palette_problems(s)) },
    Rule { name: "size-negative", says: "a browser doesn't draw an element of a size below nothing", look: |p| panels(p, sizes_negative) },
    Rule { name: "texts-withheld", says: "the plugin took all texts off a panel", look: texts_withheld },
    Rule { name: "inner-name", says: "a text says a name only the compiler or RustViz knows", look: inner_name },
    Rule { name: "mark-unlisted", says: "an element is not in the page's own list of marks", look: mark_unlisted },
    Rule { name: "mark-omitted", says: "a listed mark (arrow, sign, dot, line, bracket, or header) is missing from the painted timeline", look: mark_omitted },
    Rule { name: "state-misdrawn", says: "a line doesn't look like what the list of marks says of it", look: state_misdrawn },
    Rule { name: "wrong-height", says: "a dot or a line's end isn't at the height of its row", look: wrong_height },
    Rule { name: "row-misnumbered", says: "a dot or a line is on another row than the list of marks says", look: row_misnumbered },
    Rule { name: "arrow-elsewhere", says: "an arrow doesn't start or end at the column the list of marks says", look: arrow_elsewhere },
];

/// (A message that names no element is its own mark.)
fn panels(p: &Program, look: impl Fn(&str) -> Vec<String>) -> Vec<Found> {
    [("code", &p.render.code), ("timeline", &p.render.timeline)].into_iter()
        .flat_map(|(panel, svg)| look(svg).into_iter().map(move |m| found(m.chars().take(80).collect::<String>(), format!("{panel}: {m}")))).collect()
}

/// (A dot where ways part or meet tells no event, if the list has none.)
fn id_wrong(p: &Program) -> Vec<Found> {
    let mut out = panels(p, svg::rv_problems);
    out.extend(p.page.dots.iter().filter(|d| d.said.events.is_empty() && p.mark(&d.said.id).is_some_and(|m| m.has_events)).map(|d| found(&d.said.id, "a dot that doesn't name its event")));
    out
}

fn same_head(p: &Program) -> Vec<Found> {
    let mut of = std::collections::BTreeMap::<_, u32>::new();
    for (_, c, b) in p.columns() { *of.entry((b.id, &c.label)).or_default() += 1; }
    of.into_iter().filter(|(_, n)| *n > 1).map(|((_, l), n)| found(l.clone(), format!("{n} times"))).collect()
}

fn sizes_negative(svg: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(svg).expect("read before");
    doc.descendants().flat_map(|n| ["width", "height", "r"].into_iter().filter(move |a| n.attribute(*a).is_some_and(|v| v.starts_with('-')))
        .map(move |a| format!("<{}> {a}={}", n.tag_name().name(), n.attribute(a).unwrap()))).collect()
}

fn colour_missing(p: &Program) -> Vec<Found> { panels(p, |s| well_formed::hashes_without_colour(s).iter().map(|h| format!("number {h}")).collect()) }

/// (Named by its cause, which the warning gives in brackets.)
fn texts_withheld(p: &Program) -> Vec<Found> {
    p.render.warnings.iter().filter(|w| w.contains("isn't complete"))
        .map(|w| found(w.split_once('(').and_then(|(_, w)| w.split_once("). ")).map_or("no cause", |x| x.0), w.clone())).collect()
}

/// ("Anonymous resource": a value with no place of its own, #547.)
fn inner_name(p: &Program) -> Vec<Found> { super::texts::speaks(p).filter(|(s, _)| s.text.contains("Anonymous")).map(|(s, _)| found(&s.id, s.text.clone())).collect() }

fn mark_unlisted(p: &Program) -> Vec<Found> {
    super::texts::speaks(p).filter(|(s, kind)| p.mark(&s.id).is_none_or(|m| match *kind {
        "line" => m.kind != Kind::Line || m.shows.is_none(), "arrow" => m.kind != Kind::Arrow, "bracket" => m.kind != Kind::Bracket,
        "header" => m.kind != Kind::Header, "sign" => !matches!(m.kind, Kind::Call | Kind::Function), _ => m.kind != Kind::Dot,
    })).map(|(s, kind)| found(&s.id, format!("a {kind}: {:?}", p.mark(&s.id).map(|m| m.kind)))).collect()
}

/// Property (l): every timeline mark in the page's list of marks must appear in the painted timeline
/// with the same id and kind (exact multiset match, catching any omitted arrow, call sign, dot, line,
/// bracket, header or closure frame).
fn mark_omitted(p: &Program) -> Vec<Found> {
    let doc = roxmltree::Document::parse(&p.render.timeline).expect("read before");
    let mut painted = std::collections::BTreeMap::<(&str, Kind), usize>::new();
    for n in doc.descendants() {
        let Some(id) = n.attribute("data-rv-id") else { continue };
        let kind = match n.attribute("data-rv-kind") {
            Some("arrow") => Kind::Arrow,
            Some("fn") => Kind::Function,
            Some("call") => Kind::Call,
            Some("dot") => Kind::Dot,
            Some("line" | "branch_line") => Kind::Line,
            Some("bracket") => Kind::Bracket,
            Some("header") => Kind::Header,
            Some("closure_frame") => Kind::Frame,
            _ => continue,
        };
        *painted.entry((id, kind)).or_default() += 1;
    }
    let mut listed = std::collections::BTreeMap::<(&str, Kind), usize>::new();
    for (id, &idx) in &p.list.of {
        let m = &p.list.marks[idx];
        if m.kind == Kind::Other { continue; }
        *listed.entry((id.as_str(), m.kind)).or_default() += 1;
    }
    let mut out = Vec::new();
    for ((id, kind), want) in listed {
        let got = painted.get(&(id, kind)).copied().unwrap_or(0);
        if got != want {
            out.push(found(id, format!("listed {kind:?} count differs on painted timeline ({got} drawn, {want} listed)")));
        }
    }
    out
}

fn state_misdrawn(p: &Program) -> Vec<Found> {
    p.page.strokes.iter().filter_map(|s| {
        let m = p.mark(&s.said.id)?;
        let shows = m.shows?;
        s.brushes.iter().find_map(|&brush| {
            let fits = match shows {
                // (Hollow: it can't be changed.)
                Shows::Held => matches!(brush, Brush::Solid | Brush::Hollow), Shows::ReadOnly => brush == Brush::Hollow, Shows::Lent => brush == Brush::Lent,
                Shows::Partly => brush == Brush::Part, Shows::Nothing | Shows::Refused | Shows::CountedGone | Shows::TakenOut => brush == Brush::Unusable,
            };
            // (Only a line that is whole otherwise can say by its dashes that it waits.)
            let waits = !matches!(brush, Brush::Solid | Brush::Hollow) || s.waits == m.waits;
            (!fits || !waits).then(|| found(&s.said.id, format!("{:?}{}, drawn {:?}{}", m.shows, if m.waits { ", waits" } else { "" }, brush, if s.waits { ", waits" } else { "" })))
        })
    }).collect()
}

fn wrong_height(p: &Program) -> Vec<Found> {
    // (The middle of a double line that turns is up to 1.7 px off its corner.)
    let off = |row: usize, at: Xy| p.page.rows.get(&row).is_none_or(|y| (y - at.1).abs() > 2.0);
    let dots = p.page.dots.iter().filter(|d| off(d.said.shown.0, d.at)).map(|d| found(&d.said.id, format!("at {:?}, not row {}", d.at, d.said.shown.0)));
    let lines = p.page.strokes.iter().filter(|s| off(s.said.shown.0, s.first()) || off(s.said.shown.1, s.last()))
        .map(|s| found(&s.said.id, format!("from {:?} to {:?}, not rows {:?}", s.first(), s.last(), s.said.shown)));
    dots.chain(lines).collect()
}

/// (With hidden lines the page numbers its rows otherwise than the source: the
/// list has each code line's row there.)
fn row_misnumbered(p: &Program) -> Vec<Found> {
    let source = |shown: usize| p.mark(&format!("code:L{shown}")).and_then(|m| m.rows).map(|r| r.0);
    p.page.dots.iter().map(|d| &d.said).chain(p.page.strokes.iter().map(|s| &s.said)).filter_map(|s| {
        let rows = p.mark(&s.id)?.rows?;
        let here = (source(s.shown.0)?, source(s.shown.1)?);
        (here != rows).then(|| found(&s.id, format!("on rows {here:?}, listed on {rows:?}")))
    }).collect()
}

fn arrow_elsewhere(p: &Program) -> Vec<Found> {
    let at = |hash: u64, e: Xy| p.page.dots.iter().any(|d| d.said.hash == hash && far(d.at, e) <= super::arrows::AT_DOT + 0.5);
    p.page.arrows.iter().flat_map(|a| {
        // (Where nothing is at all, `arrow-end-loose` says so.)
        let held = |e: Xy| super::arrows::held(&p.page, e);
        let Some(m) = p.mark(&a.said.id) else { return Vec::new() };
        let from = m.on.filter(|h| held(a.tail()) && !at(*h, a.tail())).map(|h| format!("its tail at {:?}, not {}", a.tail(), super::shape::column(p, h)));
        let to = m.to.filter(|h| a.tips.iter().any(|t| held(*t)) && !a.tips.iter().any(|t| at(*h, *t))).map(|h| format!("its tip at {:?}, not {}", a.tips, super::shape::column(p, h)));
        from.into_iter().chain(to).map(|m| found(&a.said.id, m)).collect()
    }).collect()
}
