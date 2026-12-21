//! Remove only a trailing chain of bare latch pieces on an axis
//! proven dead at its last scope-end dot. Keep all pointer targets.
use super::*;
use crate::facts::table::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

fn number(n: Node<'_, '_>, key: &str) -> Option<f64> {
    n.attribute(key)?
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
}

fn tail(
    p: &verify::Proven,
    hash: u64,
    nodes: &[Node<'_, '_>],
    occupied: &BTreeSet<usize>,
    rows: &Rows,
) -> Option<Vec<usize>> {
    let dot = *nodes.get(p.node())?;
    let token = dot.attribute("data-rv-mark")?;
    let MarkHandle::Dot {
        body,
        hash: axis,
        row,
        leg,
        ..
    } = MarkHandle::parse(token)?
    else {
        return None;
    };
    let left = rows.get(&row)?.0;
    if body != p.domain().body.def_index()
        || axis != hash
        || !leg.0.is_empty()
        || dot.attribute("data-rv-kind")? != "dot"
        || dot.attribute("data-rv-line")?.parse::<usize>().ok()? != left
        || !dot
            .attribute("data-rv-event")?
            .split_whitespace()
            .any(|e| e == "owner_go_out_of_scope")
        || !matches!(p.fact(), Fact::StorageEnd { .. })
    {
        return None;
    }
    let key = hash.to_string();
    let x = number(dot, "cx")?;
    let y = number(dot, "cy")?;
    let mut pieces = BTreeMap::new();
    for (i, &n) in nodes.iter().enumerate() {
        if n.attribute("data-hash") != Some(key.as_str()) || i == p.node() {
            continue;
        }
        let kind = n.attribute("data-rv-kind");
        if kind == Some("dot")
            && number(n, "cy")? >= y
            && n.attribute("data-rv-event") != Some("loop_end")
        {
            return None;
        }
        if !matches!(kind, Some("branch_line" | "line")) {
            continue;
        }
        let first = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        if first < left {
            continue;
        }
        if occupied.contains(&i)
            || kind != Some("line")
            || !n.has_tag_name("line")
            || n.has_attribute("transform")
            || n.first_element_child().is_some()
            || n.attribute("data-rv-rule")? != "latch"
            || n.attribute("data-rv-state")? != "full_privilege"
            || number(n, "x1")? != x
            || number(n, "x2")? != x
        {
            return None;
        }
        let stamp = n.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(stamp)?;
        if handle.token() != stamp {
            return None;
        }
        let MarkHandle::Stroke {
            body: b,
            hash: h,
            row: start,
            end,
            leg,
            state: Some(s),
            inactive: None,
        } = handle
        else {
            return None;
        };
        let z = rows.get(&end)?.0;
        if b != body
            || h != hash
            || first != rows.get(&start)?.0
            || z <= first
            || !leg.0.is_empty()
            || s.init != Init::Own
            || s.partial
            || s.mutable
            || s.shared
            || s.reserved
            || s.reference_live.is_some()
            || n.attribute("data-rv-line-end")?.parse::<usize>().ok()? != z
            || pieces.insert(first, (i, z)).is_some()
        {
            return None;
        }
    }
    let (mut row, mut at) = (left, y);
    let mut remove = vec![];
    for (start, (i, end)) in pieces {
        let n = nodes[i];
        if row != start || number(n, "y1")? != at || number(n, "y2")? <= at {
            return None;
        }
        at = number(n, "y2")?;
        row = end;
        remove.push(i);
    }
    Some(remove)
}

pub(super) fn retired(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    rows: &Rows,
) -> BTreeSet<usize> {
    let mut ids = BTreeSet::new();
    let mut occupied = None;
    for p in proofs {
        let Some(hash) = p.execution.retired_column else {
            continue;
        };
        let Some(at) = p.execution.jump_origin else {
            continue;
        };
        let Fact::StorageEnd { place, .. } = p.fact() else {
            continue;
        };
        if !proofs.iter().any(|q| {
            q.node() == p.node()
                && q.domain().body == p.domain().body
                && q.domain().witness == MarkWitness::Point(Cut::At(at))
                && matches!(q.fact(), Fact::Consumed{source,..} if source.id==place.id)
        }) {
            continue;
        }
        let targets = occupied.get_or_insert_with(|| proofs.iter().map(|q| q.node()).collect());
        if let Some(indices) = tail(p, hash, nodes, targets, rows) {
            ids.extend(indices);
        }
    }
    ids
}

// A break ends storage here. On the only continuing path the
// binding has already been moved, with no later assignment. The
// verifier supplies the first row of that continuation. Reject
// groups with their own hit target or any independent child mark.
fn orphan(
    dot: &verify::Proven,
    nodes: &[Node<'_, '_>],
    registered: &Columns,
    occupied: &BTreeSet<usize>,
    rows: &Rows,
) -> Option<usize> {
    let (first, last) = dot.execution.empty_after_break?;
    let n = *nodes.get(dot.node())?;
    let Fact::StorageEnd { place, .. } = dot.fact() else {
        return None;
    };
    let MarkHandle::Dot {
        body,
        hash,
        row,
        leg,
        ..
    } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let (owner, slots) = registered.get(&hash)?;
    let &(from, y1) = rows.get(&first)?;
    let &(to, y2) = rows.get(&last)?;
    if !leg.0.is_empty()
        || body != *owner
        || body != dot.domain().body.def_index()
        || slots.as_slice() != std::slice::from_ref(&place.id)
        || row != first
        || from >= to
        || y1 >= y2
        || n.attribute("data-rv-kind")? != "dot"
        || n.attribute("data-rv-event")? != "exit_path_scope_end"
        || n.attribute("data-rv-line")?.parse::<usize>().ok()? != from
    {
        return None;
    }
    let x = number(n, "cx")?;
    let y = number(n, "cy")?;
    let mut found = None;
    for (i, &group) in nodes.iter().enumerate() {
        if group.attribute("data-rv-kind") != Some("line") {
            continue;
        }
        let token = group.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(token)?;
        let MarkHandle::Stroke {
            body: b,
            hash: h,
            row: r,
            end,
            ref leg,
            state: Some(ref state),
            inactive: None,
        } = handle
        else {
            continue;
        };
        if h != hash || b != body || r != first || end != last {
            continue;
        }
        if !leg.0.is_empty()
            || handle.token() != token
            || state.init != Init::Own
            || state.partial
            || state.shared
            || state.mutable
            || state.reserved
            || state.reference_live.is_some()
            || group.attribute("data-rv-rule")? != "observed"
            || group.attribute("data-rv-state")? != "full_privilege"
            || group.attribute("data-rv-line")?.parse::<usize>().ok()? != from
            || group.attribute("data-rv-line-end")?.parse::<usize>().ok()? != to
            || group.attribute("data-rv-var") != n.attribute("data-rv-var")
            // The old drawing can still have a trigger on the group.
            // Only actual V2 witnesses give it a caption after replay.
            || !matches!(group.attribute("class")?, "" | "tooltip-trigger")
            || group.has_attribute("data-rv-proofs")
            || group.has_attribute("data-rv-jump")
            || (i..i + 4).any(|j| occupied.contains(&j))
        {
            return None;
        }
        let [a, b] = loans::sides(group, h)?;
        let children = group
            .descendants()
            .filter(|m| m.is_element())
            .collect::<Vec<_>>();
        if children.as_slice() != nodes.get(i..i + 4)?
            || children.iter().skip(1).any(|m| {
                m.has_attribute("data-tooltip-text")
                    || m.has_attribute("data-tooltip-brief")
                    || m.has_attribute("data-rv-proofs")
                    || m.attribute("class")
                        .is_some_and(|c| c.contains("tooltip-trigger"))
            })
            || (number(a, "x1")? + number(b, "x1")?) / 2.0 != x
            || [a, b].into_iter().any(|rail| {
                number(rail, "y1") != Some(y)
                    || number(rail, "y2") != Some(y + (y2 - y1) as f64)
                    || number(rail, "x1") != number(rail, "x2")
            })
            || found.replace(i).is_some()
        {
            return None;
        }
    }
    found
}

pub(super) fn orphaned(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    registered: &Columns,
    rows: &Rows,
) -> BTreeSet<usize> {
    let mut occupied = None;
    let mut remove = BTreeSet::new();
    for dot in proofs
        .iter()
        .filter(|q| q.execution.empty_after_break.is_some())
    {
        let targets = occupied.get_or_insert_with(|| proofs.iter().map(|q| q.node()).collect());
        if let Some(index) = orphan(dot, nodes, registered, targets, rows) {
            remove.insert(index);
        }
    }
    remove
}
