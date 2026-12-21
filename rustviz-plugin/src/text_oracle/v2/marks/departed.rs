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
