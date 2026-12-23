//! Whether a rendered program's two panels are well formed: valid SVG,
//! every mark hoverable, coloured and on the canvas. `drawing.rs` runs these
//! over every program.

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
    }
    // One that tells of an event, without a word about it.
    for tag in timeline.split('<').filter(|t| t.contains("data-tooltip-text=\"\"") && t.contains("data-rv-event=\"")) {
        out.push(("empty-tooltip", attr(tag, "data-rv-id").unwrap_or("?").to_owned()));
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
    add("dots-on-one-point", shared_dot_points(timeline));
    add("arrow-tail-in-dot", arrow_tails_on_dots(timeline));
    for (panel, svg) in panels {
        let named = |v: Vec<String>| v.into_iter().map(|p| format!("{panel}: {p}")).collect::<Vec<_>>();
        add("no-colour", hashes_without_colour(svg).iter().map(|h| format!("{panel}: data-hash {h} has no fill and stroke rule")).collect());
        add("unthemed-colour", named(palette_problems(svg)));
        add("off-canvas", named(off_canvas_ys(svg)));
    }
    add("negative-size", negative_sizes(timeline));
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
