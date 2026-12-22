//! Whether a rendered program's two panels are well formed: valid SVG,
//! every mark hoverable, coloured and on the canvas, every tooltip on what
//! it describes. `corpus.rs` runs these on V1 pages and pins single
//! fixtures with the helpers; `drawing.rs` runs them over every fixture on
//! the pages users get (V2).

use super::svg::{attr, is_arrow_shaft, rv_problems, xml_error};
use std::collections::BTreeMap;

/// Every problem of one page: (kind, what and where). One entry per mark,
/// so a page with two faults of a kind has two.
pub fn findings(code: &str, timeline: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let panels = [("code", code), ("timeline", timeline)];
    for (panel, svg) in panels {
        if !svg.trim_start().starts_with("<svg") {
            out.push(("not-svg", format!("{panel} panel starts with {:?}", svg.chars().take(40).collect::<String>())));
        }
        if let Some(e) = xml_error(svg) {
            // (The remaining checks need a document.)
            out.push(("bad-xml", format!("{panel} panel (#1049): {e}")));
        }
    }
    if !out.is_empty() {
        return out;
    }
    if !timeline.contains("tooltip-trigger") {
        out.push(("no-annotations", "the timeline has no tooltip-trigger element".into()));
    }
    for chunk in timeline.split("data-tooltip-text=\"").skip(1) {
        let tip = chunk.split('"').next().unwrap_or("");
        // "Anonymous resource" is the plugin's internal name for a value
        // with no place of its own (#547).
        if tip.contains("Anonymous") {
            out.push(("internal-name", format!("tooltip {tip:?}")));
        }
        // An empty one shows an empty box on hover (#919: a join dot's).
        if tip.trim().is_empty() {
            out.push(("empty-tooltip", "an empty data-tooltip-text".into()));
        }
    }
    // Marks that say nothing: the plugin takes every text off a panel it
    // can't check. (The code panel has marks that need no text.)
    let marks = timeline.matches("data-rv-kind=\"").count() - timeline.matches("data-rv-kind=\"header\"").count();
    if marks > 0 && !timeline.contains("data-tooltip-text=\"") {
        out.push(("marks-without-texts", format!("the timeline has {marks} marks and not one text")));
    }
    let mut add = |kind: &'static str, found: Vec<String>| out.extend(found.into_iter().map(|f| (kind, f)));
    // Every hover target has a unique, structured `data-rv-id` (the ids
    // telemetry names hovered elements by; docs/element-ids.md).
    for (panel, svg) in panels {
        add("rv-attributes", rv_problems(svg).into_iter().map(|p| format!("{panel}: {p}")).collect());
    }
    // A reference bound and ended on one dot has no span to bracket:
    // drawn, its bracket was a 15 px stub off the dot (#1611).
    add("flat-bracket", flat_brackets(timeline));
    add("arrow-across-dot", arrows_crossing_dots(timeline));
    add("stacked-segments", stacked_segments(timeline));
    add("dots-on-one-point", shared_dot_points(timeline));
    add("arrow-tail-in-dot", arrow_tails_on_dots(timeline));
    for (panel, svg) in panels {
        let named = |v: Vec<String>| v.into_iter().map(|p| format!("{panel}: {p}")).collect::<Vec<_>>();
        add("no-colour", hashes_without_colour(svg).iter().map(|h| format!("{panel}: data-hash {h} has no fill and stroke rule")).collect());
        add("unthemed-colour", named(palette_problems(svg)));
        add("off-canvas", named(off_canvas_ys(svg)));
    }
    add("negative-size", negative_sizes(timeline));
    add("underline-off-arm", arm_underline_off_its_lines(code, timeline));
    add("hover-polygon", hover_polygons_off_their_segment(timeline));
    out
}

/// SVG rejects negative `width` / `height` (browsers log a console error
/// and skip the element). The timeline used to draw empty struct boxes
/// with width="-80" (#192).
pub fn negative_sizes(timeline: &str) -> Vec<String> {
    ["width=\"-", "height=\"-"].iter().flat_map(|a| timeline.match_indices(a)).map(|(i, _)| {
        let start = timeline[..i].rfind('<').unwrap_or(0);
        let end = timeline[i..].find('>').map_or(timeline.len(), |e| i + e + 1);
        timeline[start..end].to_owned()
    }).collect()
}

/// #388: hovering a branch column shows the tooltip of the segment
/// under the mouse. The transparent hover `<polygon>`s sit on top of
/// the column's `<line>`s, so they're what the mouse hits; each must
/// cover lines (one segment's: one centreline, or a hollow strip's two
/// sides) whose tooltip is its own. One polygon used to span a whole
/// run of segments and show the first one's text over all of them.
/// Returns each polygon that breaks that. Bevel lines (the short
/// connectors at a hollow strip's corners) are ignored.
pub fn hover_polygons_off_their_segment(timeline_svg: &str) -> Vec<String> {
    // Is `p` inside the polygon `poly` or within 2px of its edge? A
    // hollow strip's two sides lie on its hover polygon's edges.
    fn on(p: (f64, f64), poly: &[(f64, f64)]) -> bool {
        let mut inside = false;
        let mut near = false;
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let ((xi, yi), (xj, yj)) = (poly[i], poly[j]);
            if (yi > p.1) != (yj > p.1) && p.0 < (xj - xi) * (p.1 - yi) / (yj - yi) + xi {
                inside = !inside;
            }
            // Distance from `p` to the edge (i, j).
            let (dx, dy) = (xj - xi, yj - yi);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 { (((p.0 - xi) * dx + (p.1 - yi) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            if (p.0 - (xi + t * dx)).hypot(p.1 - (yi + t * dy)) <= 2.0 {
                near = true;
            }
            j = i;
        }
        inside || near
    }
    // A tooltip without its markup (`&lt;span …&gt;s&lt;/span&gt; is …`).
    let short = |s: &str| {
        let mut text = String::new();
        let mut rest = s;
        while let Some(i) = rest.find('<') {
            text.push_str(&rest[..i]);
            rest = rest[i..].find('>').map_or("", |j| &rest[i + j + 1..]);
        }
        text.push_str(rest);
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let mut out = Vec::new();
    let doc = roxmltree::Document::parse(timeline_svg).expect("well-formed timeline SVG");
    for group in doc.descendants().filter(|n| n.attribute("class") == Some("branch-group")) {
        // (midpoint, tooltip, endpoints) of each hoverable line longer than
        // a bevel. (V2 paints some strokes with lines of their own, without
        // a tooltip, inside or beside the element that has it: a `<g>`'s
        // tooltip is its lines'; a line with none can't be hovered.)
        let all_lines: Vec<((f64, f64), &str, [i64; 4])> = group.descendants().filter(|n| n.has_tag_name("line")).filter_map(|line| {
            let n = |a: &str| line.attribute(a).and_then(|v| v.parse::<f64>().ok());
            let (x1, y1, x2, y2) = (n("x1")?, n("y1")?, n("x2")?, n("y2")?);
            if (x2 - x1).hypot(y2 - y1) < 4.0 { return None; }
            // Endpoints in a direction-free order, to 0.1px.
            let q = |v: f64| (v * 10.0).round() as i64;
            let (p, r) = ((q(x1), q(y1)), (q(x2), q(y2)));
            let (p, r) = if p <= r { (p, r) } else { (r, p) };
            let tip = line.attribute("data-tooltip-text").or_else(|| line.parent()?.attribute("data-tooltip-text"))?;
            Some((((x1 + x2) / 2.0, (y1 + y2) / 2.0), tip, [p.0, p.1, r.0, r.1]))
        }).collect();
        // Two segments with different tooltips drawn on exactly the same
        // spot can't be told apart by position (the old padding of an
        // `if let` arm's struct-field columns, `if_let_struct_fields_unused`,
        // draws "has no value yet" and "holds a copyable value" over the
        // same rows). Leave them out: no polygon can be right about them.
        let stacked = |i: usize| all_lines.iter().enumerate()
            .any(|(j, l)| j != i && l.2 == all_lines[i].2 && l.1 != all_lines[i].1);
        let lines: Vec<((f64, f64), &str)> = all_lines.iter().enumerate()
            .filter(|(i, _)| !stacked(*i))
            .map(|(_, l)| (l.0, l.1))
            .collect();
        let stacked_mids: Vec<(f64, f64)> = all_lines.iter().enumerate()
            .filter(|(i, _)| stacked(*i))
            .map(|(_, l)| l.0)
            .collect();
        for tag in group.descendants().filter(|n| n.has_tag_name("polygon")) {
            let Some(title) = tag.attribute("data-tooltip-text") else { continue };
            let poly: Vec<(f64, f64)> = tag.attribute("points").unwrap_or("")
                .split_whitespace()
                .filter_map(|p| {
                    let (x, y) = p.split_once(',')?;
                    Some((x.parse().ok()?, y.parse().ok()?))
                })
                .collect();
            if poly.len() < 3 { continue; }
            let covered: Vec<&str> = lines.iter()
                .filter(|(m, _)| on(*m, &poly))
                .map(|(_, t)| *t)
                .collect();
            if covered.is_empty() && stacked_mids.iter().any(|m| on(*m, &poly)) {
                continue;
            }
            // (V2 leaves out a line's tooltip where it can't prove the
            // words: then nothing contradicts the polygon, but it must still
            // lie on its own segment's lines.)
            // (A stroke is a `<line>`, or a `<g>` with the id and the paint.)
            let own = |line: &roxmltree::Node| line.has_tag_name("line")
                && line.ancestors().find(|n| n.has_attribute("data-rv-id")).is_some_and(|n| n.attribute("data-tooltip-text").is_none()
                    && n.attribute("data-rv-id").and_then(|i| i.split_once('/')).is_some_and(|(id, part)|
                        Some(id) == tag.attribute("data-rv-id") && !part.starts_with("bevel")));
            let on_own = covered.is_empty() && {
                let mut lines = group.descendants().filter(own).peekable();
                lines.peek().is_some() && lines.all(|l| {
                    let n = |a: &str| l.attribute(a).and_then(|v| v.parse::<f64>().ok()).unwrap_or(f64::NAN);
                    on(((n("x1") + n("x2")) / 2.0, (n("y1") + n("y2")) / 2.0), &poly)
                })
            };
            if on_own { continue; }
            if covered.is_empty() || covered.iter().any(|t| *t != title) {
                out.push(format!(
                    "{} polygon {:?} over lines {:?}",
                    tag.attribute("data-rv-id").unwrap_or("(no id)"),
                    short(title),
                    covered.iter().map(|t| short(t)).collect::<Vec<_>>()
                ));
            }
        }
    }
    out
}

/// #369: hovering an arm of an `if`/`else` or `match` underlines only
/// that arm's own lines. Its column is also drawn beside the other
/// arms' code (dashed), and the diagonals from the split and to the
/// join pass those lines; none of that may underline them. Each arm's
/// `<g class="branch-group">` names the code panel rows of its first and
/// last line in `data-arm-rows`. This returns every `<line>` and hover
/// `<polygon>` in one whose `data-underline-y` straddles those rows (it
/// is on them or off them, #626) and doesn't opt out of underlining (`data-underline="none"`), and
/// every diagonal that doesn't opt out. An arm whose group names no rows
/// must underline only rows its own strokes run beside.
pub fn arm_underline_off_its_lines(code_svg: &str, timeline_svg: &str) -> Vec<String> {
    // Row number -> y the timeline draws it at: the k-th
    // `<text class="code" .. y="Y">` of the code panel, drawn at Y - 5.
    let row_y: Vec<f64> = code_svg
        .split("<text class=\"code\"")
        .skip(1)
        .filter_map(|chunk| attr(&chunk[..chunk.find('>').unwrap_or(chunk.len())], "y"))
        .filter_map(|y| y.parse::<f64>().ok())
        .map(|y| y - 5.0)
        .collect();
    let y_of = |row: &usize| row.checked_sub(1).and_then(|i| row_y.get(i));
    const TOL: f64 = 2.0;
    let mut out = Vec::new();
    let doc = roxmltree::Document::parse(timeline_svg).expect("well-formed timeline SVG");
    for group in doc.descendants().filter(|n| n.attribute("class") == Some("branch-group")) {
        let rows: Vec<usize> = group.attribute("data-arm-rows")
            .map(|r| r.split(' ').filter_map(|n| n.parse().ok()).collect())
            .unwrap_or_default();
        let own = rows.first().and_then(y_of).zip(rows.get(1).and_then(y_of));
        for n in group.descendants().filter(|n| n.is_element()) {
            // (`helpers.js` underlines from the element that has the
            // tooltip, a `tooltip-trigger`; the lines V2 paints beside or
            // inside one listen to nothing.)
            if !n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == "tooltip-trigger")) {
                continue;
            }
            // (A `<g>` runs as the lines in it do.)
            let drawn = n.descendants().find(|l| l.has_tag_name("line")).unwrap_or(n);
            let at = |a: &str| drawn.attribute(a).and_then(|v| v.parse::<f64>().ok());
            let diagonal = matches!((at("x1"), at("x2")), (Some(x1), Some(x2)) if (x1 - x2).abs() > 0.01)
                && drawn.attribute("y1") != drawn.attribute("y2");
            let what = || format!("{} ({})", n.attribute("data-rv-id").unwrap_or("(no id)"), n.attribute("data-underline-y").unwrap_or("no range"));
            let Some((first, last)) = own else {
                // An arm with no lines of its own (an implicit `else`):
                // its column is dashed beside the other arms' code, which
                // it may underline (#626); only its diagonals must opt out.
                if diagonal && n.attribute("data-underline") != Some("none") {
                    out.push(format!("{}: a diagonal of an arm without lines of its own", what()));
                }
                // (The page doesn't name the arm's rows any more, 74f4d9dd. A
                // stroke still underlines only rows it runs beside: 5px more
                // reach the last row's underline.)
                let range: Vec<f64> = n.attribute("data-underline-y")
                    .map(|r| r.split(' ').filter_map(|v| v.parse().ok()).collect()).unwrap_or_default();
                let mut ys: Vec<f64> = n.descendants().filter(|l| l.has_tag_name("line"))
                    .flat_map(|l| [l.attribute("y1"), l.attribute("y2")]).flatten().filter_map(|v| v.parse().ok()).collect();
                ys.extend(n.attribute("points").unwrap_or("").split_whitespace().filter_map(|p| p.split_once(',')?.1.parse::<f64>().ok()));
                ys.sort_by(f64::total_cmp);
                if let ([a, b], [top, .., bottom]) = (&range[..], &ys[..]) {
                    if a.min(*b) < top - TOL || a.max(*b) > bottom + 5.0 + TOL {
                        out.push(format!("{}: beside its rows (y {top}..{bottom})", what()));
                    }
                }
                continue;
            };
            let range: Vec<f64> = n.attribute("data-underline-y")
                .map(|r| r.split(' ').filter_map(|v| v.parse().ok()).collect())
                .unwrap_or_default();
            // A range is on the arm's own lines (its solid stretch) or
            // entirely off them (a dashed stretch beside another
            // arm's code, #626), never both.
            let ok = match range[..] {
                [a, b] => {
                    let (lo, hi) = (a.min(b), a.max(b));
                    let within = *first - TOL <= lo && hi <= *last + 5.0 + TOL;
                    let off = hi < *first - TOL || lo > *last + TOL;
                    !diagonal && (within || off)
                }
                _ => n.attribute("data-underline") == Some("none"),
            };
            if !ok {
                out.push(format!("{}: arm on rows {}-{} (y {first}..{last}){}", what(), rows[0], rows[1],
                    if diagonal { ", a diagonal" } else { "" }));
            }
        }
    }
    out
}

/// Vertical state-line pieces of a timeline panel that lie over the same
/// rows of the same column but carry different tooltips, as
/// `(column hash, x, from y, to y, tooltip A, tooltip B)`. Only the top
/// one can be hovered, so a column drawn like that says two things about
/// one row (#486: a pattern-bound field's column drew "has no value yet"
/// and "holds a copyable value" over the same rows).
pub fn stacked_segments(svg: &str) -> Vec<String> {
    let mut by_column: BTreeMap<(String, String), Vec<(f64, f64, String)>> = BTreeMap::new();
    for (i, _) in svg.match_indices(" data-tooltip-text=\"") {
        let start = match svg[..i].rfind('<') {
            Some(s) => s,
            None => continue,
        };
        let tag_end = start + svg[start..].find('>').unwrap_or(svg.len() - start);
        let tag = &svg[start..tag_end];
        let tip = match attr(tag, "data-tooltip-text") {
            Some(t) => t.to_owned(),
            None => continue,
        };
        let lines: Vec<&str> = if tag.starts_with("<line ") {
            vec![tag]
        } else if tag.starts_with("<g ") {
            let body = &svg[start..start + svg[start..].find("</g>").unwrap_or(svg.len() - start)];
            start_tags(body, "line")
        } else {
            continue;
        };
        for l in lines {
            let (x1, x2) = (attr(l, "x1"), attr(l, "x2"));
            if x1.is_none() || x1 != x2 {
                continue;
            }
            let ys: Option<(f64, f64)> = attr(l, "y1").zip(attr(l, "y2"))
                .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
            if let (Some((a, b)), Some(h)) = (ys, attr(l, "data-hash")) {
                by_column.entry((h.to_owned(), x1.unwrap().to_owned()))
                    .or_default()
                    .push((a.min(b), a.max(b), tip.clone()));
            }
        }
    }
    let mut out = Vec::new();
    for ((hash, x), segs) in by_column {
        for (i, a) in segs.iter().enumerate() {
            for b in &segs[i + 1..] {
                if a.2 != b.2 && a.1.min(b.1) - a.0.max(b.0) > 0.5 {
                    out.push(format!("hash {} x={}: y {}..{} {:?} / y {}..{} {:?}", hash, x, a.0, a.1, a.2, b.0, b.1, b.2));
                }
            }
        }
    }
    out
}

/// Every hash (from 1 up) that the panel's elements use, as
/// `data-hash="N"` or a function name's `hash="N"` (the hover script
/// copies it into `data-hash`), whose `[data-hash="N"]` rule in the
/// panel's stylesheet is missing or lacks a `fill` or `stroke`. A
/// column without one draws its state lines with no stroke (#279).
/// Hash 0 is the code panel's function-name colour and is fill-only.
pub fn hashes_without_colour(svg: &str) -> Vec<u64> {
    let (style, body) = match svg.find("]]>") {
        Some(i) => (&svg[..i], &svg[i..]),
        None => return vec![u64::MAX],
    };
    let mut used: Vec<u64> = body
        .split("hash=\"")
        .skip(1)
        .filter_map(|r| r.split('"').next()?.parse().ok())
        .filter(|&h| h > 0)
        .collect();
    used.sort();
    used.dedup();
    used.into_iter()
        .filter(|h| {
            let sel = format!("[data-hash=\"{}\"]", h);
            match style.find(&sel) {
                Some(i) => {
                    let rule = &style[i + sel.len()..];
                    let rule = &rule[..rule.find('}').unwrap_or(rule.len())];
                    !(rule.contains("fill:") && rule.contains("stroke:"))
                }
                None => true,
            }
        })
        .collect()
}

/// The mdBook themes every panel carries a palette for.
pub const THEMES: [&str; 5] = ["light", "rust", "coal", "navy", "ayu"];

/// Colours in a panel that a theme can't change, and gaps in its
/// palettes. Every colour must be a `--rv-*` custom property, declared
/// once per theme (`[data-rv-theme="coal"] { --rv-bg: ...; ... }`, plus
/// the default on `:root` and the system-dark fallback), so a theme
/// recolours the whole panel. Literal colours may appear only in those
/// declarations; elsewhere, in the stylesheet's rules or in an
/// element's `fill`/`stroke`/`color` attribute or inline style, only
/// `var(--rv-*)`, `none`, `transparent`, `inherit` and `currentColor`
/// are allowed. Returns one line per problem.
pub fn palette_problems(svg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (Some(open), Some(close)) = (svg.find("<![CDATA["), svg.find("]]>")) else {
        return vec!["no stylesheet".into()];
    };
    // Comments cite issues as `#626`; they aren't colours.
    let mut style = String::new();
    let mut rest = &svg[open + 9..close];
    while let Some(i) = rest.find("/*") {
        style.push_str(&rest[..i]);
        rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
    }
    style.push_str(rest);
    let body = &svg[close..];

    // Palette blocks: selector -> declared property names.
    let block = |sel: &str| -> Option<Vec<String>> {
        let i = style.find(sel)? + sel.len();
        let b = &style[i..i + style[i..].find('}')?];
        Some(b.split(';').filter_map(|d| {
            let (k, _) = d.split_once(':')?;
            let k = k.trim();
            k.starts_with("--rv-").then(|| k.to_string())
        }).collect())
    };
    // The default palette is light's, on `:root` too.
    let Some(default) = block(":root,\n    [data-rv-theme=\"light\"] {") else {
        return vec!["no default palette on :root".into()];
    };
    if default.len() < 20 {
        out.push(format!("default palette declares only {:?}", default));
    }
    let mut blocks = vec![(
        "system-dark fallback".to_string(),
        block("@media (prefers-color-scheme: dark) {\n        :root:not([data-rv-theme]) {"),
    )];
    for t in THEMES {
        blocks.push((t.to_string(), block(&format!("[data-rv-theme=\"{t}\"] {{"))));
    }
    for (name, props) in blocks {
        match props {
            None => out.push(format!("no palette for {name}")),
            Some(p) if p != default => out.push(format!("{name} declares {:?}, not {:?}", p, default)),
            _ => {}
        }
    }
    // Every property read is declared (in the stylesheet or an inline
    // style; code text may well say `var(`).
    let inline: Vec<&str> = body
        .split('<')
        .skip(1)
        .filter_map(|t| attr(&t[..t.find('>').unwrap_or(t.len())], "style"))
        .collect();
    for text in std::iter::once(style.as_str()).chain(inline) {
        for used in text.split("var(").skip(1) {
            let name = used.split(|c| c == ')' || c == ',').next().unwrap_or("");
            if !default.iter().any(|d| d == name) {
                out.push(format!("var({name}) is not in the palette"));
            }
        }
    }

    let allowed = |v: &str| {
        let v = v.trim().trim_end_matches("!important").trim();
        v.starts_with("var(--rv-") || ["none", "transparent", "inherit", "currentColor"].contains(&v)
    };
    // Stylesheet rules: drop the palette declarations, then every
    // colour property must read the palette.
    for decl in style.split(|c| c == ';' || c == '{' || c == '}') {
        let Some((k, v)) = decl.split_once(':') else { continue };
        let k = k.trim().rsplit('\n').next().unwrap_or("").trim();
        if k.starts_with("--rv-") {
            continue;
        }
        if ["fill", "stroke", "color", "background", "background-color", "stop-color", "flood-color"]
            .contains(&k)
            && !allowed(v)
        {
            out.push(format!("stylesheet: {k}:{v}"));
        }
    }
    // Elements: colour attributes and inline styles.
    for tag in body.split('<').skip(1) {
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        for k in ["fill", "stroke", "color", "stop-color", "flood-color"] {
            if let Some(v) = attr(tag, k) {
                if !allowed(v) {
                    out.push(format!("<{}: {k}=\"{v}\"", tag.split(' ').next().unwrap_or("")));
                }
            }
        }
        if let Some(st) = attr(tag, "style") {
            for d in st.split(';') {
                let Some((k, v)) = d.split_once(':') else { continue };
                let k = k.trim();
                if ["fill", "stroke", "color", "background", "background-color"].contains(&k) && !allowed(v) {
                    out.push(format!("<{}: style {k}:{v}", tag.split(' ').next().unwrap_or("")));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Every y coordinate (`y`, `y1`, `y2`, `cy`, and the y half of each
/// `points` pair) that lies outside `0..=height` of the panel's root
/// `<svg height="..">`. Elements out there are never visible: a
/// macro-expansion span once put match-arm drops at y=4375 in a
/// 370px panel.
pub fn off_canvas_ys(svg: &str) -> Vec<String> {
    let num = |v: &str| v.trim_end_matches("px").parse::<f64>().ok();
    let root = &svg[..svg.find('>').unwrap_or(svg.len())];
    let height = match root
        .split("height=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .and_then(num)
    {
        Some(h) => h,
        None => return vec!["<svg> has no height".to_string()],
    };
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(eq) = rest.find("=\"") {
        let attr_start = rest[..eq]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .map_or(0, |i| i + 1);
        let attr = &rest[attr_start..eq];
        let after = &rest[eq + 2..];
        let end = after.find('"').unwrap_or(after.len());
        let value = &after[..end];
        let ys: Vec<f64> = match attr {
            "y" | "y1" | "y2" | "cy" => num(value).into_iter().collect(),
            "points" => value
                .split(|c: char| c == ' ' || c == ',')
                .filter(|t| !t.is_empty())
                .filter_map(num)
                .skip(1)
                .step_by(2)
                .collect(),
            _ => Vec::new(),
        };
        for y in ys {
            if !(0.0..=height).contains(&y) {
                out.push(format!("{}={} (height {})", attr, y, height));
            }
        }
        rest = &after[end.min(after.len())..];
    }
    out
}

/// The `data-rv-id`s of reference brackets (`M x y l dx dy v V l -dx
/// dy`) whose vertical run `V` is zero or less (#1611).
pub fn flat_brackets(svg: &str) -> Vec<String> {
    // (By `data-rv-kind`: the id is cut short for long names.)
    start_tags(svg, "path").into_iter()
        .filter(|t| t.contains("data-rv-kind=\"bracket\""))
        .filter(|t| t.split(" d=\"").nth(1).and_then(|d| d.split(" v ").nth(1))
            .and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<f64>().ok())
            .is_some_and(|v| v <= 0.0))
        .map(|t| t.split("data-rv-id=\"").nth(1).and_then(|i| i.split('"').next()).unwrap_or(t).to_owned())
        .collect()
}

/// Start tags of every `<kind ...>` element in `svg`.
pub fn start_tags<'a>(svg: &'a str, kind: &str) -> Vec<&'a str> {
    let open = format!("<{} ", kind);
    svg.match_indices(&open)
        .map(|(i, _)| &svg[i..i + svg[i..].find('>').unwrap_or(svg.len() - i)])
        .collect()
}

/// Centres of the event dots in a timeline panel (every `<circle>`;
/// drop dots are a circle plus a triangle).
pub fn dot_centres(svg: &str) -> Vec<(f64, f64)> {
    start_tags(svg, "circle")
        .into_iter()
        .filter_map(|t| Some((attr(t, "cx")?.parse().ok()?, attr(t, "cy")?.parse().ok()?)))
        .collect()
}

/// Straight horizontal arrows (gray two-point `<polyline>` shafts) that
/// run through the centre of an event dot strictly between their two
/// ends. Arrows are drawn after dots, so such an arrow covers the dot
/// and steals its hover: the dot's tooltip can't be read (#252).
pub fn arrows_crossing_dots(svg: &str) -> Vec<String> {
    let dots = dot_centres(svg);
    let mut out = Vec::new();
    for t in start_tags(svg, "polyline") {
        if !is_arrow_shaft(t) {
            continue;
        }
        let pts: Vec<f64> = attr(t, "points")
            .unwrap_or("")
            .split(|c: char| c == ' ' || c == ',')
            .filter_map(|v| v.parse().ok())
            .collect();
        if pts.len() != 4 || pts[1] != pts[3] {
            continue;
        }
        let (lo, hi, y) = (pts[0].min(pts[2]), pts[0].max(pts[2]), pts[1]);
        for &(cx, cy) in &dots {
            if cy == y && lo < cx && cx < hi {
                out.push(format!("arrow {}..{} at y={} crosses dot at x={}", lo, hi, y, cx));
            }
        }
    }
    out
}

/// First point of every gray arrow shaft (`<polyline>` or hop `<path>`).
/// Shafts are written source first, so this is the arrow's tail; with it,
/// where in the document the shaft is.
pub fn arrow_tails(svg: &str) -> Vec<(usize, f64, f64)> {
    let shafts = |kind, points| start_tags(svg, kind).into_iter().filter(|t| is_arrow_shaft(t))
        .filter_map(move |t| Some((t.as_ptr() as usize, attr(t, points)?)));
    shafts("polyline", "points").chain(shafts("path", "d"))
        .filter_map(|(drawn, pts)| {
            let mut v = pts.trim_start_matches('M')
                .split(|c: char| c == ' ' || c == ',')
                .filter(|t| !t.is_empty())
                .map(|t| t.parse::<f64>());
            Some((drawn, v.next()?.ok()?, v.next()?.ok()?))
        })
        .collect()
}

/// Arrow tails that start inside an event dot (closer than its 5px
/// radius to the centre). Arrows are drawn after dots, so such a tail
/// covers the middle of the dot and hovering there shows the arrow's
/// tooltip instead of the dot's (#269).
/// (V2 paints a guard's second circle after the arrows: a dot drawn over
/// the tail is whole and hides nothing.)
pub fn arrow_tails_on_dots(svg: &str) -> Vec<String> {
    // (`start_tags` slices `svg`: a tag's place in it is the drawing order.)
    let place = |t: &str| t.as_ptr() as usize;
    let dots: Vec<(usize, f64, f64)> = start_tags(svg, "circle").into_iter()
        .filter_map(|t| Some((place(t), attr(t, "cx")?.parse().ok()?, attr(t, "cy")?.parse().ok()?))).collect();
    let mut out = Vec::new();
    for (drawn, x, y) in arrow_tails(svg) {
        for &(_, cx, cy) in dots.iter().filter(|(dot, ..)| *dot < drawn) {
            if (x - cx).hypot(y - cy) < 5.0 - 1e-9 {
                out.push(format!("tail ({}, {}) inside dot at ({}, {})", x, y, cx, cy));
            }
        }
    }
    out
}

/// Points where more than one hoverable dot is drawn (a `<circle>` or
/// call icon `<use>` with a tooltip, or a tooltip `<g>` around a
/// circle). Only the top one can be hovered, so the others' tooltips
/// can't be read (#309).
pub fn shared_dot_points(svg: &str) -> Vec<String> {
    let mut seen: BTreeMap<(String, String), usize> = BTreeMap::new();
    // (Single, D42.1: a call's icon drawn over the centre of its event dot
    // is hovered only on its glyph (`pointer-events="visibleStroke"`), so
    // the rest of the dot is still the dot's: both tooltips can be read.)
    let mut logos: BTreeMap<(String, String), usize> = BTreeMap::new();
    for (i, _) in svg.match_indices(" data-tooltip-text=\"") {
        let start = match svg[..i].rfind('<') {
            Some(s) => s,
            None => continue,
        };
        let tag = &svg[start..start + svg[start..].find('>').unwrap_or(svg.len() - start)];
        let centre = if tag.starts_with("<circle ") {
            attr(tag, "cx").zip(attr(tag, "cy"))
        } else if tag.starts_with("<use ") {
            attr(tag, "x").zip(attr(tag, "y"))
        } else if tag.starts_with("<g ") {
            let body = &svg[start..start + svg[start..].find("</g>").unwrap_or(svg.len() - start)];
            start_tags(body, "circle").first().and_then(|c| attr(c, "cx").zip(attr(c, "cy")))
        } else {
            None
        };
        if let Some((x, y)) = centre {
            *seen.entry((x.to_string(), y.to_string())).or_default() += 1;
            if tag.starts_with("<use ") && tag.contains("data-rv-kind=\"call\"")
                && tag.contains("pointer-events=\"visibleStroke\"") {
                *logos.entry((x.to_string(), y.to_string())).or_default() += 1;
            }
        }
    }
    seen.into_iter()
        .filter(|(point, n)| *n > 1 && !(logos.get(point).is_some_and(|l| n - l == 1)))
        .map(|((x, y), n)| format!("{} dots at ({}, {})", n, x, y))
        .collect()
}
