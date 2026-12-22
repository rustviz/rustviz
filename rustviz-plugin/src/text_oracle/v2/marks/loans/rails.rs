//! The same paths must remain selectable after changing the brush.
//! Keep each bevel and side target in its original position and order.
use super::*;

// The two visible rails can continue to a jump bar. The hit
// polygon ends one round cap short so the bar remains reachable.
fn meets_stop(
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
        return solid_group(index, hash, a, b, &ribbon);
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
    write!(brush,r#"<line data-hash="{hash}" class="solid" x1="{x}" y1="{start}" x2="{u}" y2="{v}" style="stroke-dasharray: none;stroke-linecap:round;pointer-events:none"/>"#).ok()?;
    let end = n.range().end;
    edits.push((end..end, brush));
    Some(Change {
        edits,
        children: vec![(index, children)],
    })
}
