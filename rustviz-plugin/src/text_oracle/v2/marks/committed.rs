//! A guard may jump before it commits a field binding and then break
//! on success. The verified transfer and drop are on the exit. The
//! initial layout may still anchor their arrow at the loop cleanup.
//! Only move the existing shaft if both displayed endpoints agree.
use super::*;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use std::ops::Range;
type Edit = (Range<usize>, String);

fn one<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.next().is_none().then_some(first)
}
// Replay may present the same certificate more than once.
fn agreed<T: PartialEq>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.all(|v| v == first).then_some(first)
}
fn number(n: Node<'_, '_>, key: &str) -> Option<f64> {
    n.attribute(key)?
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}
fn xy(n: Node<'_, '_>) -> Option<(f64, f64)> {
    let dot = one(n.descendants().filter(|e| e.has_tag_name("circle")))?;
    Some((number(dot, "cx")?, number(dot, "cy")?))
}

struct Commit<'a> {
    src: usize,
    dst: usize,
    arrow: usize,
    owner: &'a PlaceId,
    binding: &'a PlaceId,
    body: u32,
    branch: u32,
    arm: usize,
    at: Location,
    drop: Location,
}

// GuardCommit already proves the successful switch edge, the
// matching view and the immediate break. Require the very same
// commit on source, receipt and drop, and the move on that edge.
fn transfer<'a>(
    start: &'a verify::Proven,
    nodes: &[Node<'_, '_>],
    p: &'a [verify::Proven],
) -> Option<Commit<'a>> {
    let Cue::GuardCommit {
        branch, arm, at, ..
    } = *start.cue()?
    else {
        return None;
    };
    let Fact::Store {
        dest,
        stored: Some(s),
        ..
    } = start.fact()
    else {
        return None;
    };
    let dst = *nodes.get(start.node())?;
    if dst.attribute("data-rv-event")? != "exit_path_drop"
        || s.read != at
        || start.domain().witness != MarkWitness::Point(Cut::At(at))
    {
        return None;
    }
    let body = &start.domain().body;
    let edge = start.arm()?;
    let same = |q: &&verify::Proven| {
        &q.domain().body == body && q.arm() == Some(edge) && q.cue() == start.cue()
    };
    let drop = agreed(p.iter().filter(same).filter_map(|q| {
        let Fact::Drop { place, .. } = q.fact() else {
            return None;
        };
        let MarkWitness::Point(Cut::At(d)) = q.domain().witness else {
            return None;
        };
        (q.node() == start.node() && place.id == dest.id).then_some(d)
    }))?;
    let (end, owner) = agreed(p.iter().filter(same).filter_map(|q| {
        let Fact::PartTaken { part, place, .. } = q.fact() else {
            return None;
        };
        (part.id == s.input && q.domain().witness == MarkWitness::Point(Cut::AfterNormal(at)))
            .then_some((q.node(), &place.id))
    }))?;
    p.iter().filter(same).find(|q| {
        q.node() == end && matches!(q.fact(), Fact::End { loan, .. } if loan.source.id == s.input)
    })?;
    p.iter().filter(same).find(|q| {
        q.node() == end && matches!(q.fact(), Fact::NoPayload { subject, .. } if subject == owner)
    })?;

    let arrow = agreed(p.iter().filter_map(|q| {
        let Fact::Move {
            source,
            to: Destination::Place(d),
            ..
        } = q.fact()
        else {
            return None;
        };
        (&q.domain().body == body
            && q.arm() == Some(edge)
            && q.domain().witness == start.domain().witness
            && source.id == s.input
            && d.id == dest.id)
            .then_some(q.node())
    }))?;
    Some(Commit {
        src: end,
        dst: start.node(),
        arrow,
        branch,
        arm,
        at,
        drop,
        owner,
        binding: &dest.id,
        body: body.def_index(),
    })
}

// Retain the arrowhead extent and the old endpoint clearances.
// Bent shafts and any intervening dot require separate routing.
fn move_arrow(
    arrow: Node<'_, '_>,
    nodes: &[Node<'_, '_>],
    (old_x, old_y): (f64, f64),
    (x, sy): (f64, f64),
    dx: f64,
) -> Option<Vec<Edit>> {
    let shaft = one(arrow.children().filter(|n| n.has_tag_name("polyline")))?;
    let head = one(arrow.children().filter(|n| n.has_tag_name("polygon")))?;
    let path = shaft.attribute_node("points")?;
    let tip = head.attribute_node("points")?;
    let coords = |s: &str| {
        s.split([',', ' '])
            .filter(|a| !a.is_empty())
            .map(|a| a.parse::<f64>().ok())
            .collect::<Option<Vec<_>>>()
    };
    let [a, ya, c, yc] = coords(path.value())?[..] else {
        return None;
    };
    let [u, v, t, w, h, k] = coords(tip.value())?[..] else {
        return None;
    };
    if ya != old_y
        || yc != old_y
        || w != old_y
        || u != c
        || h != c
        || v >= w
        || k <= w
        || !(old_x < a && a < c && c < t && t < dx && x + (a - old_x) < c)
    {
        return None;
    }
    // A 5px dot and half the width of a 5px shaft with its outline.
    if nodes
        .iter()
        .filter(|n| n.has_tag_name("circle"))
        .filter_map(|&n| xy(n))
        .any(|(u, v)| u > x && u < dx && (v - sy).abs() < 9.0)
    {
        return None;
    }
    Some(vec![
        (
            path.range(),
            format!(r#"points="{} {sy} {c} {sy} ""#, x + (a - old_x)),
        ),
        (
            tip.range(),
            format!(
                r#"points="{u},{} {t},{sy} {h},{}""#,
                sy + (v - w),
                sy + (k - w)
            ),
        ),
    ])
}

fn connection(
    nodes: &[Node<'_, '_>],
    b: u32,
    hash: u64,
    leg: &crate::facts::draw_model::Leg,
    row: usize,
    (x, sy): (f64, f64),
) -> Option<String> {
    // The last shared rail reaches the successful release. Continue
    // its paint only. Its existing pointer strip and cuts do not move.
    let side = |part: &str| {
        one(nodes.iter().filter_map(|&n| {
            if !n.has_tag_name("line") || n.attribute("data-rv-part")? != part {
                return None;
            }
            let MarkHandle::Stroke {
                body,
                hash: h,
                leg: l,
                end: e,
                state: Some(state),
                inactive: None,
                ..
            } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
            else {
                return None;
            };
            let y = number(n, "y2")?;
            let axis = number(n, "x2")?;
            (body == b
                && h == hash
                && &l == leg
                && state.shared
                && e + 1 == row
                && y < sy
                && number(n, "x1")? == axis
                && n.attribute("data-rv-state")? == "partial_privilege")
                .then_some((axis, y))
        }))
    };
    let (l, low) = side("side1")?;
    let (r, high) = side("side2")?;
    if low != high
        || l + r != 2. * x
        || l == r
        || nodes
            .iter()
            .filter(|n| n.has_tag_name("circle"))
            .filter_map(|&n| xy(n))
            .any(|(u, v)| u == x && low <= v && v < sy)
    {
        return None;
    }
    // Two subpaths of the existing shared stroke occupy the
    // vacated element. No new event, pointer or node index.
    Some(format!(
        r#"<path data-hash="{hash}" class="hollow" d="M {l} {low} V {sy} M {r} {low} V {sy}" style="pointer-events: none; fill: none; stroke-dasharray: none;"/>"#
    ))
}

fn place(
    step: Commit<'_>,
    nodes: &[Node<'_, '_>],
    p: &[verify::Proven],
    columns: &Columns,
    rows: &Rows,
) -> Option<Vec<Edit>> {
    let arrow = *nodes.get(step.arrow)?;
    let dst = *nodes.get(step.dst)?;
    let src = *nodes.get(step.src)?;
    let MarkHandle::Dot {
        body: b,
        hash,
        leg,
        row,
        ..
    } = MarkHandle::parse(src.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let MarkHandle::Dot {
        body: b2,
        hash: other,
        row: r,
        ..
    } = MarkHandle::parse(dst.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let (line, y) = *rows.get(&row)?;
    let (x, sy) = xy(src)?;
    let (dx, dy) = xy(dst)?;
    if b != step.body
        || columns.get(&hash)?.0 != b
        || !columns.get(&hash)?.1.contains(step.owner)
        || columns.get(&other)?.0 != b
        || !columns.get(&other)?.1.contains(step.binding)
        || src.attribute("data-hash")?.parse::<u64>().ok()? != hash
        || dst.attribute("data-hash")?.parse::<u64>().ok()? != other
        || b2 != b
        || r != row
        || hash == other
        || sy != dy
        || sy != (y - 5) as f64
        || leg.0.last().map(|(key, i)| (key.0, *i)) != Some((step.branch, step.arm))
        || src.attribute("data-rv-event")? != "exit_path_scope_end"
        || arrow.attribute("data-rv-kind")? != "arrow"
        || arrow.attribute("data-rv-event")? != "move"
        || arrow.attribute("data-rv-line")?.parse::<usize>().ok()? != line
    {
        return None;
    }
    // A second, uncaptioned receipt at the cleanup has exactly
    // the move and the drop already proved on the destination.
    let (duplicate, tail, old_y) = one(nodes.iter().enumerate().filter_map(|(i, &n)| {
        if !n.has_tag_name("circle")
            || n.attribute("data-rv-event")? != "acquire owner_go_out_of_scope"
        {
            return None;
        }
        let MarkHandle::Dot {
            body,
            hash: h,
            leg,
            row: r,
            at: events,
            ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let (tx, ty) = xy(n)?;
        (body == b
            && h == other
            && n.attribute("data-hash")?.parse::<u64>().ok()? == other
            && leg.0.is_empty()
            && r > row
            && tx == dx
            && ty > dy
            && events.len() == 2
            && events.contains(&step.at)
            && events.contains(&step.drop)
            && !p.iter().any(|q| q.node() == i))
        .then_some((i, r, ty))
    }))?;
    let old_x = one(nodes.iter().filter_map(|&n| {
        let MarkHandle::Dot {
            body,
            hash: h,
            leg,
            row: r,
            at: events,
            ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let (tx, ty) = xy(n)?;
        (body == b
            && h == hash
            && r == tail
            && ty == old_y
            && leg.0.is_empty()
            && events.contains(&step.at))
        .then_some(tx)
    }))?;
    let mut edits = move_arrow(arrow, nodes, (old_x, old_y), (x, sy), dx)?;
    let paint = connection(nodes, b, hash, &leg, row, (x, sy))?;
    edits.push((nodes[duplicate].range(), paint));
    // Keep every original site, event and model handle on the one
    // receipt for this exact binding and drop.
    for key in [
        "data-rv-effect",
        "data-rv-site",
        "data-rv-origin",
        "data-rv-mark",
    ] {
        let old = dst.attribute_node(key)?;
        let mut value = old.value().split_whitespace().collect::<Vec<_>>();
        for token in nodes[duplicate].attribute(key)?.split_whitespace() {
            if !value.contains(&token) {
                value.push(token);
            }
        }
        edits.push((
            old.range(),
            format!(r#"{key}="{}""#, escape(&value.join(" "))),
        ));
    }
    Some(edits)
}

pub(super) fn changes(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    columns: &Columns,
    rows: &Rows,
) -> Vec<Edit> {
    let mut seen = BTreeSet::new();
    proofs
        .iter()
        .filter_map(|p| transfer(p, nodes, proofs))
        .filter(|step| seen.insert((step.src, step.dst, step.arrow)))
        .filter_map(|step| place(step, nodes, proofs, columns, rows))
        .flatten()
        .collect()
}
