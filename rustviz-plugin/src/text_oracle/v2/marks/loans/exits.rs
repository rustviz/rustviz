//! A partial parent's final turn must agree with the approach and the
//! destruction at its far end. A missing field may be conditional.
use super::*;

pub(in super::super) fn exit_pair(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    index: usize,
) -> Option<Change> {
    let n = nodes[index];
    if !n.has_tag_name("line")
        || !matches!(n.attribute("class")?, "solid" | "solid tooltip-trigger")
        || n.attribute("data-rv-kind")? != "branch_line"
        || n.attribute("data-rv-part")? != "line"
        || n.attribute("data-rv-state")? != "full_privilege"
        || n.attribute("data-rv-incoming")? != "true"
        || n.has_attribute("data-rv-line-end")
        || proofs.iter().any(|p| p.node() == index)
        || n.has_attribute("transform")
    {
        return None;
    }
    let hash = n.attribute("data-hash")?.parse::<u64>().ok()?;
    let lane = n.attribute("data-rv-leg")?;
    let site = n.attribute("data-rv-to-site")?;
    let row = n.attribute("data-rv-line")?;
    let mut ends = proofs.iter().filter_map(|p| {
        let Fact::Drop {
            place,
            exit: Some(_),
            decision,
            temporary: false,
            ..
        } = p.fact()
        else {
            return None;
        };
        let dot = *nodes.get(p.node())?;
        if !place.id.projection.is_empty()
            || dot.attribute("data-rv-line")? != row
            || dot.attribute("data-rv-kind")? != "dot"
            || dot.attribute("data-rv-var")? != n.attribute("data-rv-var")?
            || !dot
                .attribute("data-rv-site")?
                .split_whitespace()
                .any(|s| s == site)
        {
            return None;
        }
        let MarkHandle::Dot {
            hash: h, leg, body, ..
        } = MarkHandle::parse(dot.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        (body == p.domain().body.def_index() && h == hash && leg.to_string() == lane)
            .then_some((place, decision, body))
    });
    let (place, decision, body) = ends.next()?;
    if ends.next().is_some() {
        return None;
    }
    // An exit-path drop by itself doesn't establish access through
    // the parent. Require an ordinary readable sibling, proved on
    // the incoming interval, distinct from the skipped/guarded field.
    if !proofs.iter().any(|proof| {
        let Fact::Access {
            place: parent,
            access,
            ..
        } = proof.fact()
        else {
            return false;
        };
        let Some(input) = nodes.get(proof.node()) else {
            return false;
        };
        if parent.id != place.id
            || proof.domain().body.def_index() != body
            || input.attribute("data-rv-line-end") != Some(row)
            || input.attribute("data-rv-kind") != Some("line")
            || input.attribute("data-rv-var") != n.attribute("data-rv-var")
        {
            return false;
        }
        match (access, decision) {
            (
                Access::Partial {
                    missing,
                    readable: Some(ok),
                },
                DropDecision::Partial { parts },
            ) => parts.moved && missing.id == parts.skipped.id && ok.id == parts.retained.id,
            (
                Access::PartMoved {
                    missing: Some(missing),
                    readable: Some(ok),
                },
                DropDecision::ConditionalFields { field_flag },
            ) => &missing.id == field_flag && ok.id != missing.id,
            _ => false,
        }
    }) {
        return None;
    }
    let (a, b) = line(n)?;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if dx == 0. || dy <= 0. {
        return None;
    }
    let radius = 1.75 / dx.hypot(dy);
    let side = |s: f64| ((a.0 - dy * s, a.1 + dx * s), (b.0 - dy * s, b.1 + dx * s));
    let brush = Ribbon {
        center: (a, b),
        sides: [side(radius), side(-radius)],
    }
    .paint(hash, true)?;
    let end = n.range().end;
    Some(Change {
        edits: vec![
            (
                n.attribute_node("class")?.range(),
                format!(
                    "class=\"{}\"",
                    n.attribute("class")?.strip_prefix("solid")?.trim()
                ),
            ),
            (
                n.attribute_node("style")?.range(),
                r#"style="stroke-dasharray: none;stroke:transparent;pointer-events:none""#.into(),
            ),
            (end..end, brush),
        ],
        children: vec![(index, 2)],
    })
}
