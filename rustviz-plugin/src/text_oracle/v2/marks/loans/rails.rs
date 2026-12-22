//! The same paths must remain selectable after changing the brush.
//! Keep each bevel and side target in its original position and order.
use super::*;

// The two visible rails can continue to a jump bar. The hit
// polygon ends one round cap short so the bar remains reachable.
pub(super) fn meets_stop(
    ribbon: &Ribbon,
    n: Node<'_, '_>,
    sides: &[Node<'_, '_>],
    nodes: &[Node<'_, '_>],
) -> Option<()> {
    let MarkHandle::Stroke { body, hash, .. } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let ((x, _), (u, v)) = ribbon.center;
    let end = n.attribute("data-rv-line-end")?;
    let y = v + 2.5;
    let [(a, b), (c, d)] = ribbon.sides;
    if x != u
        || b.1 != v
        || d.1 != v
        || line(sides[0])? != (a, (b.0, y))
        || line(sides[1])? != (c, (d.0, y))
    {
        return None;
    }
    let expected = MarkHandle::Stop { body, hash }.token();
    let mut bars = nodes.iter().filter(|z| {
        z.has_tag_name("line")
            && z.attribute("data-rv-kind") == Some("stop_bar")
            && z.attribute("data-rv-mark") == Some(&expected)
            && !z.has_attribute("data-rv-part")
            && z.attribute("data-rv-line") == Some(end)
            && !z.has_attribute("transform")
    });
    let coord = |bar: Node<'_, '_>, key| bar.attribute(key)?.parse::<f64>().ok();
    bars.find(|&&bar| {
        coord(bar, "x1") == Some(x - 6.)
            && coord(bar, "x2") == Some(x + 6.)
            && coord(bar, "y1") == Some(y)
            && coord(bar, "y2") == Some(y)
    })
    .map(|_| ())
}

pub(in super::super) fn exclusive_rail(
    index: usize,
    nodes: &[Node<'_, '_>],
    by_id: &BTreeMap<&str, usize>,
    restored: Option<i64>,
    ended: Option<i64>,
    lent: Option<(i64, i64)>,
) -> Option<Change> {
    let n = *nodes.get(index)?;
    let token = n.attribute("data-rv-mark")?;
    let MarkHandle::Stroke { hash, .. } = MarkHandle::parse(token)? else {
        return None;
    };
    if n.has_tag_name("g") {
        if restored.is_some() { return None; }
        let [a, b] = joined_sides(n, hash)?;
        let (_, _, ribbon) = ribbon_nodes(n, hash)?;
        return solid_group(index, hash, a, b, &ribbon, ended, lent);
    }
    let ribbon = Ribbon::from_polygon(n)?;
    let id = n.attribute("data-rv-id")?;
    if n.attribute("data-hash")?.parse::<u64>().ok()? != hash {
        return None;
    }
    let mut edits = Vec::new();
    let mut joints = 0;
    let mut sides = Vec::new();
    for part in ["side1", "side2", "bevel1", "bevel2"] {
        let joint = part.starts_with("bevel");
        let Some(&i) = by_id.get(format!("{id}/{part}").as_str()) else {
            if joint {
                continue;
            }
            return None;
        };
        let piece = nodes[i];
        line(piece)?;
        if !joint {
            sides.push(piece);
        }
        if piece.attribute("data-rv-part")? != part
            || !joint && piece.attribute("data-rv-mark")? != token
            || !joint && piece.attribute("data-rv-leg") != n.attribute("data-rv-leg")
            || [
                "data-hash",
                "data-rv-kind",
                "data-rv-state",
                "data-rv-var",
                "data-rv-line",
                "data-rv-line-end",
            ]
            .iter()
            .any(|&k| piece.attribute(k) != n.attribute(k))
        {
            return None;
        }
        let class = piece.attribute_node("class")?;
        let style = piece.attribute_node("style")?;
        if class.value() != "hollow tooltip-trigger" || style.value() != "stroke-dasharray: none;" {
            return None;
        }
        joints += usize::from(joint);
        edits.push((class.range(), r#"class="tooltip-trigger""#.to_owned()));
        edits.push((style.range(),r#"style="stroke-dasharray: none;stroke:transparent;stroke-width:1.5px;pointer-events:stroke""#.to_owned()));
    }
    if joints == 1 || sides.len() != 2 {
        return None;
    }
    if !ribbon.aligned(sides[0], sides[1]) {
        meets_stop(&ribbon, n, &sides, nodes)?;
    }
    if let Some(rows) = lent {
        let (brush, count) = lent_part(hash, &ribbon, rows)?;
        let end = n.range().end;
        edits.push((end..end, brush));
        return Some(Change { edits, children: vec![(index, count)] });
    }
    let ((x, y), (u, v)) = ribbon.center;
    let mut brush = String::new();
    let mut children = 1;
    let start = if let Some(cut) = restored {
        let cut = cut as f64;
        if x != u || !(y < cut && cut < v) {
            return None;
        }
        for ((a, b), (c, _)) in ribbon.sides {
            write!(brush,r#"<line data-hash="{hash}" class="hollow" x1="{a}" y1="{b}" x2="{c}" y2="{cut}" style="stroke-dasharray: none;pointer-events:none"/>"#).ok()?;
            children += 1;
        }
        cut
    } else {
        y
    };
    if restored.is_some() && ended.is_some() {
        return None;
    }
    let dash = ending(&ribbon, ended)?;
    write!(brush,r#"<line data-hash="{hash}" class="solid" x1="{x}" y1="{start}" x2="{u}" y2="{v}" style="stroke-dasharray: {dash};stroke-linecap:round;pointer-events:none"/>"#).ok()?;
    let end = n.range().end;
    edits.push((end..end, brush));
    Some(Change {
        edits,
        children: vec![(index, children)],
    })
}

/// A dashed lane whose place can be changed has an owner's dashes, down its
/// middle. One that is lent mutably has the dots of a loan. What was drawn
/// before stays as the target.
pub(in super::super) fn grey_rail(index: usize, nodes: &[Node<'_, '_>], by_id: &BTreeMap<&str, usize>, lent: bool) -> Option<Change> {
    let n = *nodes.get(index)?;
    let token = n.attribute("data-rv-mark")?;
    let MarkHandle::Stroke { hash, .. } = MarkHandle::parse(token)? else {
        return None;
    };
    let ribbon = Ribbon::from_polygon(n)?;
    let id = n.attribute("data-rv-id")?;
    let part = |name: &str| by_id.get(format!("{id}/{name}").as_str()).map(|&i| nodes[i]);
    // An owner's lane is one line, and has its dashes already.
    let (pieces, width) = match part("line") {
        Some(line) => (vec![line], 5.),
        None => {
            let mut pieces = vec![part("side1")?, part("side2")?];
            pieces.extend(["bevel1", "bevel2"].into_iter().filter_map(part));
            (pieces, 1.5)
        }
    };
    if !lent && pieces.len() == 1 {
        return None;
    }
    let mut edits = Vec::new();
    for piece in pieces {
        let class = piece.attribute_node("class")?;
        let style = piece.attribute_node("style")?;
        if !piece.has_tag_name("line") || piece.attribute("data-rv-state") != n.attribute("data-rv-state")
            || style.value() != "stroke-dasharray: 4 4;"
        {
            return None;
        }
        let (listens, hits) = match class.value() {
            "hollow tooltip-trigger" | "solid tooltip-trigger" => ("tooltip-trigger", "stroke"),
            "hollow" | "solid" => ("", "none"),
            _ => return None,
        };
        edits.push((class.range(), format!(r#"class="{listens}""#)));
        edits.push((style.range(), format!(r#"style="stroke-dasharray: none;stroke:transparent;stroke-width:{width}px;pointer-events:{hits}""#)));
    }
    let ((x, y), (u, v)) = ribbon.center;
    // A bend of thick dashes has a round joint. Dots have none.
    let joint = |n: &&Node<'_, '_>| {
        let at = |key| n.attribute(key).and_then(number);
        n.has_tag_name("line") && !n.has_attribute("data-rv-id") && n.attribute("class") == Some("solid")
            && n.attribute("data-hash").and_then(|h| h.parse().ok()) == Some(hash)
            && [at("x1"), at("x2")] == [Some(x); 2] && [at("y1"), at("y2")] == [Some(y); 2]
    };
    if let Some(joint) = nodes.iter().filter(|_| lent).find(joint) {
        edits.push((joint.attribute_node("style")?.range(), r#"style="stroke: none; pointer-events: none;""#.to_owned()));
    }
    let (look, dash) = if lent { ("lent", "") } else { ("solid", "stroke-dasharray: 4 4;") };
    let end = n.range().end;
    edits.push((end..end, format!(
        r#"<line data-hash="{hash}" class="{look}" x1="{x}" y1="{y}" x2="{u}" y2="{v}" style="{dash}pointer-events:none"/>"#
    )));
    Some(Change { edits, children: vec![(index, 1)] })
}

/// A way out of this rail, painted beside it with two bare lines. Up to the
/// exit's move the value is as writable there as on the rail: `break rc;`
/// could follow `rc.push('x')`. Give the edits, and the line that goes.
pub(in super::super) fn way_out(
    index: usize,
    nodes: &[Node<'_, '_>],
    restored: Option<i64>,
) -> Option<(Vec<Edit>, Vec<usize>)> {
    let n = *nodes.get(index)?;
    let hash = n.attribute("data-hash").or_else(|| {
        n.children().find(|t| t.is_element())?.attribute("data-hash")
    })?;
    let ribbon = if n.has_tag_name("g") {
        ribbon_nodes(n, hash.parse().ok()?)?.2
    } else {
        Ribbon::from_polygon(n)?
    };
    let ((x, top), (u, bottom)) = ribbon.center;
    if x != u {
        return None;
    }
    let top = restored.map_or(top, |cut| cut as f64);
    let near = |a: f64, b: f64| (a - b).abs() < 0.11;
    let bare = |t: Node<'_, '_>| {
        t.has_tag_name("line")
            && t.attribute("data-rv-exit-stub") == Some("true")
            && t.attribute("data-hash") == Some(hash)
            && t.attribute("class") == Some("hollow")
            && !t.has_attribute("data-rv-id")
            && t.attribute("style").is_some_and(|s| s.contains("stroke-dasharray: none;"))
    };
    let middle = |a: Point, b: Point| ((a.0 + b.0) / 2., (a.1 + b.1) / 2.);
    // The two lines as one, from `from` to `to`.
    let filled = |i: usize| {
        let (a, b) = (*nodes.get(i)?, *nodes.get(i + 1)?);
        if !bare(a) || !bare(b) || a.parent() != b.parent() {
            return None;
        }
        let ((p, q), (r, s)) = (line(a)?, line(b)?);
        if !near(q.0 - p.0, s.0 - r.0)
            || !near(q.1 - p.1, s.1 - r.1)
            || !near((r.0 - p.0).hypot(r.1 - p.1), 3.5)
        {
            return None;
        }
        let (from, to) = (middle(p, r), middle(q, s));
        let mut edits = vec![(a.attribute_node("class")?.range(), r#"class="solid""#.to_owned())];
        for (key, value) in [("x1", from.0), ("y1", from.1), ("x2", to.0), ("y2", to.1)] {
            edits.push((a.attribute_node(key)?.range(), format!(r#"{key}="{value}""#)));
        }
        edits.push((b.range(), String::new()));
        Some((edits, from, to))
    };
    (0..nodes.len()).find_map(|i| {
        let (mut edits, from, to) = filled(i)?;
        if !near(from.0, x) || from.1 <= top || from.1 > bottom {
            return None;
        }
        let mut gone = vec![i + 1];
        // (A way over to the other lane of a fork is drawn in two halves.)
        if let Some((more, ..)) = filled(i + 2).filter(|(_, next, _)| near(next.0, to.0) && near(next.1, to.1)) {
            edits.extend(more);
            gone.push(i + 3);
        }
        Some((edits, gone))
    })
}
