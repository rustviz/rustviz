//! Preserve the original target. Only a pair of rails with no hit
//! behaviour describes a partial parent with readable fields.
use super::*;

// A hollow branch has three listeners. Its polygon does not cover
// the outer halves of the two thin lines. Preserve the whole 1.5 px
// target on each side, even between the newly painted dashes.
pub(in super::super) fn dashed_side(xml: &str, n: Node<'_, '_>) -> Option<[Edit; 2]> {
    let ((x, y), (u, v)) = line(n)?;
    let r = n.range();
    if n.attribute("class")? != "hollow tooltip-trigger"
        || !matches!(n.attribute("data-rv-part")?, "side1" | "side2")
        || !xml.get(r.clone())?.starts_with("<line ")
        || !xml.get(r.clone())?.ends_with("/>")
    {
        return None;
    }
    // Keep the listener, provenance and coordinates on the group.
    // Both children inherit its stroke width. Neither adds a listener.
    let parts = format!(
        r#"><line x1="{x}" y1="{y}" x2="{u}" y2="{v}" style="stroke-dasharray: 4 4;pointer-events:none"/><path d="M {x} {y} L {u} {v}" style="fill:none;stroke:transparent;stroke-dasharray:none;pointer-events:stroke"/></g>"#
    );
    Some([
        (r.start..r.start + 5, "<g".into()),
        (r.end - 2..r.end, parts),
    ])
}

pub(in super::super) fn owner_rail(
    index: usize,
    nodes: &[Node<'_, '_>],
    by_id: &BTreeMap<&str, usize>,
) -> Option<Change> {
    let n = nodes[index];
    let token = n.attribute("data-rv-mark")?;
    let MarkHandle::Stroke { hash, .. } = MarkHandle::parse(token)? else {
        return None;
    };
    let (target, rail) = if n.has_tag_name("polygon") {
        let id = n.attribute("data-rv-id")?;
        let &q = by_id.get(format!("{id}/line").as_str())?;
        let v = nodes[q];
        let ribbon = Ribbon::from_polygon(n)?;
        if v.attribute("data-rv-part")? != "line"
            || v.attribute("data-rv-mark")? != token
            || [
                "data-hash",
                "data-rv-leg",
                "data-rv-line",
                "data-rv-line-end",
                "data-rv-var",
                "data-rv-kind",
                "data-rv-state",
            ]
            .iter()
            .any(|&a| v.attribute(a) != n.attribute(a))
            || line(v)? != ribbon.center
        {
            return None;
        }
        (q, ribbon)
    } else {
        let ((x, y), (u, v)) = if n.attribute("data-rv-state")==Some("full_privilege_uninit")
            && n.has_tag_name("line") && !n.has_attribute("transform") &&
            n.attribute("style")==Some("opacity: 1.0; stroke-dasharray: 4 4;") {
            let read=|k| number(n.attribute(k)?);
            ((read("x1")?,read("y1")?),(read("x2")?,read("y2")?))
        }else{line(n)?};
        if x != u || v <= y || n.attribute("data-rv-kind")? != "line" {
            return None;
        }
        (
            index,
            Ribbon {
                center: ((x, y), (u, v)),
                sides: [
                    ((x - 1.75, y), (u - 1.75, v)),
                    ((x + 1.75, y), (u + 1.75, v)),
                ],
            },
        )
    };
    let mark = nodes[target];
    let class = mark.attribute_node("class")?;
    let style = mark.attribute_node("style")?;
    let (new_class, new_style) = match class.value() {
        "solid tooltip-trigger" => (
            r#"class="tooltip-trigger""#,
            r#"style="stroke-dasharray: none;stroke:transparent;stroke-width:5px;pointer-events:stroke""#,
        ),
        "solid" if target == index && !mark.has_attribute("data-tooltip-text")
            && !mark.has_attribute("data-tooltip-brief") => (
            r#"class="""#,
            r#"style="stroke-dasharray: none;stroke:transparent;pointer-events:none""#,
        ),
        _ => return None,
    };
    if !mark.has_tag_name("line")
        || mark.attribute("data-hash")?.parse::<u64>().ok()? != hash
        || !matches!(
            style.value(),
            "stroke-dasharray: none;" | "opacity: 1.0; stroke-dasharray: none;"
            | "opacity: 1.0; stroke-dasharray: 4 4;"
        )
    {
        return None;
    }
    let mut brush = String::new();
    for ((x, y), (u, v)) in rail.sides {
        write!(brush,r#"<line data-hash="{hash}" class="hollow" x1="{x}" y1="{y}" x2="{u}" y2="{v}" style="stroke-dasharray: none;stroke-linecap:round;pointer-events:none"/>"#).ok()?;
    }
    let end = mark.range().end;
    Some(Change{edits:vec![
        (class.range(),new_class.into()),
        (style.range(),new_style.into()),
        (end..end,brush)
    ],children:vec![(target,2)]})
}
