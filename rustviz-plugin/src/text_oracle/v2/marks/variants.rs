//! A whole-enum Drop is not sufficient for the resource notch.
//! A known empty variant still has a scope end and a pointer target.
use super::*;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use verify::scope_exit::Contents;

pub(in super::super) fn owns_dot(
    n: Node<'_, '_>,
    body: u32,
    id: &PlaceId,
    columns: &Columns,
    point: Option<Location>,
    branch: Option<(u32, usize)>,
) -> Option<()> {
    let token = n.attribute("data-rv-mark")?;
    let handle = MarkHandle::parse(token)?;
    if handle.token() != token || n.attribute("data-rv-kind")? != "dot" {
        return None;
    }
    let MarkHandle::Dot {
        body: b,
        hash,
        at,
        leg,
        ..
    } = handle
    else {
        return None;
    };
    let (owner, ids) = columns.get(&hash)?;
    if *owner != body
        || b != body
        || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
        || ids.as_slice() != std::slice::from_ref(id)
        || at.as_slice() != point.as_slice()
        || leg.0.last().map(|(m, k)| (m.0, *k)) != branch
    {
        return None;
    }
    Some(())
}

pub(in super::super) fn terminal(
    n: Node<'_, '_>,
    body: u32,
    id: &PlaceId,
    columns: &Columns,
    site: Location,
) -> Option<()> {
    let token = n.attribute("data-rv-mark")?;
    let handle = MarkHandle::parse(token)?;
    if handle.token() != token
        || !n.has_tag_name("circle")
        || n.attribute("data-rv-kind")? != "dot"
        || !matches!(
            n.attribute("data-rv-event")?,
            "owner_go_out_of_scope" | "acquire owner_go_out_of_scope"
        )
    {
        return None;
    }
    let MarkHandle::Dot {
        body: b, hash, at, ..
    } = handle
    else {
        return None;
    };
    let (owner, ids) = columns.get(&hash)?;
    if *owner != body
        || b != body
        || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
        || ids.as_slice() != std::slice::from_ref(id)
        || !at.contains(&site)
    {
        return None;
    }
    Some(())
}

fn notch(nodes: &[Node<'_, '_>], group: usize) -> Option<usize> {
    let g = *nodes.get(group)?;
    let circle = *nodes.get(group + 1)?;
    let triangle = *nodes.get(group + 2)?;
    if !g.is_element()
        || g.tag_name().name() != "g"
        || circle.parent() != Some(g)
        || circle.tag_name().name() != "circle"
        || circle.attribute("r")? != "5"
        || triangle.parent() != Some(g)
        || triangle.tag_name().name() != "polygon"
        || triangle.attributes().len() != 2
        || triangle.attribute("style")?
            != "fill: var(--rv-drop-notch); stroke: none; pointer-events: none;"
    {
        return None;
    }
    let x = circle.attribute("cx")?.parse::<i64>().ok()?;
    let y = circle.attribute("cy")?.parse::<i64>().ok()?;
    (triangle.attribute("points")?
        == format!("{},{} {},{} {},{}", x - 3, y - 1, x + 3, y - 1, x, y + 3))
    .then_some(group + 2)
}

pub(super) enum Glyph {
    Plain(usize),
    Resource(usize, String),
}

// The outer instruction names the product or enum, even if the
// runtime drop ladder consists entirely of guarded field drops.
// Conversely, emptying a Box does not consume the Box itself.
fn decomposed(
    xml: &str,
    nodes: &[Node<'_, '_>],
    i: usize,
    group: &[&verify::Proven],
    columns: &Columns,
) -> Option<Glyph> {
    let n = *nodes.get(i)?;
    if n.attribute("data-rv-event")? != "owner_go_out_of_scope"
        || n.attribute("data-rv-kind")? != "dot"
    {
        return None;
    }
    let token = n.attribute("data-rv-mark")?;
    let h = MarkHandle::parse(token)?;
    if h.token() != token {
        return None;
    }
    let MarkHandle::Dot { hash, body, at, .. } = h else {
        return None;
    };
    let (owner, ids) = columns.get(&hash)?;
    if *owner != body || n.attribute("data-hash")?.parse::<u64>().ok()? != hash {
        return None;
    }
    let mut roots = group.iter().copied().filter(|p| {
        matches!(p.fact(),
        Fact::Drop{place,flag:false,temporary:false,..} if place.id.projection.is_empty())
    });
    let p = roots.next()?;
    // Split and field candidates can each carry the tag decision.
    // Require agreement of every copy as well as a single common site.
    if roots.any(|q| q.fact() != p.fact() || q.execution.variant_gate != p.execution.variant_gate) {
        return None;
    }
    let Fact::Drop {
        place,
        decision,
        exit,
        leg: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(drop)) = p.domain().witness else {
        return None;
    };
    if !ids.contains(&place.id) || !at.is_empty() && !at.contains(&drop) {
        return None;
    }
    let same_site = |q: &&verify::Proven| {
        q.domain().body.def_index() == body
            && matches!(q.domain().witness,MarkWitness::Point(Cut::At(t)) if t==drop)
            && matches!(q.fact(),Fact::Drop{place:other,exit:edge,leg:None,temporary:false,..}
            if other.id.local==place.id.local && exit==edge)
    };
    if !group.iter().all(same_site) {
        return None;
    }
    let site = match exit {
        Some((bb, j)) if !p.execution.drop_suffix.is_empty() => format!("{drop:?}^bb{bb}[{j}]"),
        None if at.contains(&drop) => format!("{drop:?}"),
        _ => return None,
    };
    let mut root = false;
    for e in n.attribute("data-rv-effect")?.split_whitespace() {
        let (point, local) = e.strip_prefix("Drop@")?.split_once('/')?;
        if point != site {
            return None;
        }
        if local == format!("{:?}", place.id.local) {
            if root {
                return None;
            }
            root = true;
        }
    }
    if !root {
        return None;
    }
    match decision {
        DropDecision::ConditionalFields { .. }
            if group.len() == 1
                && p.execution.aggregate_drop != Some(true)
                && !p.execution.parts.is_empty()
                && p.execution.parts.iter().all(|q| {
                    q.place.local == place.id.local
                        && q.guard.is_some()
                        && matches!(q.action, PartAction::DropIfSet | PartAction::Skip)
                }) =>
        {
            notch(nodes, i).map(Glyph::Plain)
        }
        DropDecision::Variant { variant }
            if p.execution.variant_gate == Some(false)
                && group.iter().any(|q| q.fact() != p.fact())
                && group.iter().all(|q| {
                    q.fact() == p.fact()
                        || matches!(q.fact(),
                Fact::Drop{decision:DropDecision::Variant{variant:v},flag:true,place:field,..}
                if v==variant && field.id==variant.field && q.execution.definite_drop.is_none())
                }) =>
        {
            notch(nodes, i).map(Glyph::Plain)
        }
        DropDecision::BoxDestructor
            if group.iter().all(|q| {
                matches!(
                    q.fact(),
                    Fact::Drop {
                        decision: DropDecision::BoxDestructor | DropDecision::Pointee { .. },
                        ..
                    }
                )
            }) =>
        {
            Some(Glyph::Resource(i, resource(xml, n)?))
        }
        _ => None,
    }
}

pub(super) fn resource(xml: &str, n: Node<'_, '_>) -> Option<String> {
    if n.tag_name().name() != "circle"
        || n.attribute("r")? != "5"
        || n.has_children()
        || !n.attribute("data-rv-event")?.split_whitespace().any(|e| {
            matches!(
                e,
                "owner_go_out_of_scope"
                    | "exit_path_drop"
                    | "static_reacquire"
                    | "write_through_ref"
                    | "owner_drop_at_reassign"
                    | "acquire"
            )
        })
    {
        return None;
    }
    let x = n.attribute("cx")?.parse::<i64>().ok()?;
    let y = n.attribute("cy")?.parse::<i64>().ok()?;
    // Reuse all layout and hit attributes on the existing target.
    // Both children are decoration and carry no identity of their own.
    let mut group = String::from("<g");
    for a in n
        .attributes()
        .filter(|a| !matches!(a.name(), "cx" | "cy" | "r"))
    {
        group.push(' ');
        group.push_str(xml.get(a.range())?);
    }
    write!(group,r#"><circle cx="{x}" cy="{y}" r="5"/><polygon points="{},{} {},{} {},{}" style="fill: var(--rv-drop-notch); stroke: none; pointer-events: none;"/></g>"#,x-3,y-1,x+3,y-1,x,y+3).ok()?;
    Some(group)
}

// A flag on the containing product is not a definite destructor.
// Check the actual lowered step, including a retained member of an
// opened product or the allocation left behind after moving *b.
fn decision(p: &verify::Proven) -> Option<bool> {
    let Fact::Drop { flag, decision, .. } = p.fact() else {
        return None;
    };
    if p.execution.empty_drop {
        return None;
    }
    if let Some(sure) = p.execution.aggregate_drop {
        return Some(sure);
    }
    if p.execution.concrete_part {
        return Some(true);
    }
    if p.execution.retained_slice.is_some() {
        return Some(true);
    }
    match decision {
        DropDecision::Pointee { .. } => Some(!*flag),
        DropDecision::Variant { .. } => Some(false),
        DropDecision::Direct if *flag => Some(p.execution.definite_drop.is_some()),
        DropDecision::Direct => Some(true),
        DropDecision::BoxDestructor if !*flag => Some(true),
        DropDecision::Partial { .. }
        | DropDecision::Fields { .. }
        | DropDecision::ConditionalFields { .. }
            if !p.execution.parts.is_empty() =>
        {
            Some(
                p.execution
                    .parts
                    .iter()
                    .any(|e| e.action == PartAction::Drop),
            )
        }
        DropDecision::Runtime {
            how: Lowering::Whole | Lowering::Allocation,
            cleanup: None,
            ..
        } if !*flag => Some(true),
        DropDecision::Runtime {
            how: Lowering::Flag | Lowering::ConditionalAllocation,
            cleanup: None,
            ..
        } if *flag => Some(false),
        _ => None,
    }
}

// An intermediate product can have a separate exit mark without a
// separate MIR Drop. Permit a child proof to contribute to its parent
// only on that very exit. The check in selected still requires evidence
// for every represented departure, including a second ? on the row.
fn residual_members<'a>(
    nodes: &[Node<'_, '_>],
    columns: &Columns,
    drops: &mut BTreeMap<usize, Vec<&'a verify::Proven>>,
) {
    let mut parents = Vec::new();
    for (i, &n) in nodes.iter().enumerate() {
        if n.attribute("data-rv-v2-exit-spur") != Some("1")
            || !n.attribute("data-rv-event").is_some_and(|s| {
                s.split_whitespace().any(|e| e == "exit_path_move")
            })
        {
            continue;
        }
        let Some(MarkHandle::Dot { hash, body, row, leg, .. }) =
            n.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            continue;
        };
        let Some((b, ids)) = columns.get(&hash) else { continue };
        let [root] = ids.as_slice() else { continue };
        if *b == body {
            parents.push((i, body, row, leg, root));
        }
    }
    if parents.is_empty() {
        return;
    }
    let mut add = Vec::new();
    for (&i, group) in drops.iter() {
        let n = nodes[i];
        // A child that only moves out there is no drop of the parent's.
        if n.attribute("data-rv-v2-exit-spur") != Some("1")
            || !n.attribute("data-rv-event").is_some_and(|s| {
                s.split_whitespace().any(|e| e == "exit_path_drop")
            })
        {
            continue;
        }
        let Some(MarkHandle::Dot { hash, body, row, leg, .. }) =
            n.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            continue;
        };
        let Some((b, ids)) = columns.get(&hash) else { continue };
        for &p in group {
            let Fact::Drop { place, temporary: false, exit: Some(_), .. } = p.fact() else {
                continue;
            };
            if *b != body || !ids.contains(&place.id)
                || n.attribute("data-hash").and_then(|x| x.parse::<u64>().ok()) != Some(hash)
            {
                continue;
            }
            for (target, owner, line, path, root) in &parents {
                if i != *target && body == *owner && row == *line && &leg == path
                    && **root != place.id && root.contains(&place.id)
                {
                    add.push((*target, p));
                }
            }
        }
    }
    for (i,p) in add {
        drops.entry(i).or_default().push(p);
    }
}

fn selected(
    xml: &str,
    nodes: &[Node<'_, '_>],
    i: usize,
    group: &[&verify::Proven],
    columns: &Columns,
) -> Option<Glyph> {
    let n = *nodes.get(i)?;
    let token = n.attribute("data-rv-mark")?;
    let handle = MarkHandle::parse(token)?;
    if handle.token() != token || n.attribute("data-rv-kind")? != "dot" {
        return None;
    }
    let MarkHandle::Dot {
        body,
        hash,
        leg,
        at,
        ..
    } = handle
    else {
        return None;
    };
    let (owner, ids) = columns.get(&hash)?;
    if *owner != body || n.attribute("data-hash")?.parse::<u64>().ok()? != hash {
        return None;
    }
    let events = n.attribute("data-rv-event")?;
    let scope = events
        .split_whitespace()
        .any(|e| e == "owner_go_out_of_scope");
    let spur = n.attribute("data-rv-v2-exit-spur") == Some("1")
        && events.split_whitespace().any(|e| e == "exit_path_drop");
    let exit_only = events == "exit_path_drop" || spur
        || !leg.0.is_empty() && events.split_whitespace().any(|e| e == "exit_path_drop");
    let replacement = events
        .split_whitespace()
        .any(|e| matches!(e, "owner_drop_at_reassign" | "acquire"))
        && !events.split_whitespace().any(|e| {
            matches!(
                e,
                "owner_go_out_of_scope" | "exit_path_drop" | "temporary_drop"
            )
        });
    if !scope && !exit_only && !replacement {
        return None;
    }
    // A separate exit endpoint is not itself evidence for a destructor.
    // A move on another exit can consume the entire owner instead.
    if spur && events.split_whitespace().any(|e| e == "exit_path_move")
        && events.split_whitespace().any(|e| e == "exit_path_scope_end") {
        return None;
    }
    let mut covered = BTreeSet::new();
    let mut each = BTreeMap::new();
    let mut flag = false;
    for p in group {
        let Fact::Drop {
            place,
            flag: guarded,
            decision: kind,
            temporary,
            exit,
            ..
        } = p.fact()
        else {
            return None;
        };
        if spur && exit.is_none() {
            // Replacing a value on the continuing path explains no
            // exit, even if both events have the same source row.
            continue;
        }
        let MarkWitness::Point(Cut::At(site)) = p.domain().witness else {
            return None;
        };
        if p.domain().body.def_index() != body || !ids.iter().any(|id| id.contains(&place.id)) {
            return None;
        }
        let point = match exit {
            Some((b, j)) if !p.execution.drop_suffix.is_empty() => format!("{site:?}^bb{b}[{j}]"),
            None if at.contains(&site) => format!("{site:?}"),
            None if replacement
                && matches!(kind,DropDecision::Replacement{replacement:next}
                if at.iter().any(|t|&format!("{t:?}")==next)) =>
            {
                format!("{site:?}")
            }
            _ => return None,
        };
        if !n.attribute("data-rv-effect")?.split_whitespace().any(|e| {
            e.strip_prefix(if *temporary { "TempDrop@" } else { "Drop@" })
                .and_then(|s| s.split_once('/'))
                .is_some_and(|(q, _)| q == point)
        }) {
            return None;
        }
        if spur {
            covered.insert(point);
            if p.execution.empty_drop && ids.contains(&place.id) {
                each.entry(*exit).or_insert((false, false));
                flag = true;
                continue;
            }
        }
        // A known variant with no resource is handled separately.
        if matches!(
            p.execution.scope_contents.as_deref(),
            Some(Contents::Unit(_) | Contents::Plain(_))
        ) {
            return None;
        }
        let uncertain = p.execution.open_input
            || matches!(
                kind,
                DropDecision::ConditionalFields { .. }
                    | DropDecision::Runtime {
                        how: Lowering::Discriminant,
                        ..
                    }
            ) && matches!(
                &p.execution.dispatch,
                Some(TagDispatch::Selected { known: None, .. })
            ) && p.execution.aggregate_drop != Some(true)
                && p.execution.retained_slice.is_none();
        flag |= *guarded || p.execution.aggregate_drop == Some(false) || uncertain;
        let sure = !uncertain && decision(p)?;
        let value = each.entry(*exit).or_insert((false, false));
        value.0 |= sure;
        if spur {
            // includes an initialized field or Box destructor proved
            // even when its parent has other fields behind drop flags
            value.1 |= sure;
        }
        value.1 |= sure
            && !guarded
            && matches!(kind, DropDecision::Direct)
            && !place.id.projection.is_empty()
            && ids.contains(&place.id)
            && p.execution.concrete_part
            && (scope || exit_only && events == "exit_path_drop" && exit.is_some());
        value.1 |=
            sure && p.execution.concrete_part && matches!(kind, DropDecision::Replacement { .. });
        value.1 |= sure
            && matches!(
                kind,
                DropDecision::Partial { .. }
                    | DropDecision::Fields { .. }
                    | DropDecision::ConditionalFields { .. }
                    | DropDecision::BoxDestructor
                    | DropDecision::Runtime { .. }
            );
    }
    if spur {
        // The same MIR drop may be reached from distinct residuals.
        // A flag on any exit prevents a universal claim unless a
        // different part on that very exit is definitely dropped.
        if flag && each.values().any(|&(sure, _)| !sure) {
            return notch(nodes, i).map(Glyph::Plain);
        }
        if each.is_empty() || !n.attribute("data-rv-effect")?.split_whitespace()
            .filter_map(|s| s.strip_prefix("Drop@").or_else(|| s.strip_prefix("TempDrop@")))
            .filter_map(|s| s.split_once('/').map(|p| p.0))
            .filter(|p| p.contains('^'))
            .all(|p| covered.contains(p))
        {
            return None;
        }
    }
    if flag && each.values().all(|&(sure, _)| !sure) {
        return notch(nodes, i).map(Glyph::Plain);
    }
    // A transfer or acquisition on the common prefix can select
    // several outcomes. An exit-only drop must have its own lane.
    if each.values().all(|&(_, known)| known)
        && (scope
            || spur
            || !leg.0.is_empty()
            || replacement
                && (!flag
                    || group.iter().any(|p| {
                        matches!(
                            p.fact(),
                            Fact::Drop {
                                decision: DropDecision::BoxDestructor,
                                flag: false,
                                ..
                            }
                        )
                    })))
    {
        return Some(Glyph::Resource(i, resource(xml, n)?));
    }
    None
}

// The notch means that every arrival at the dot drops a resource. A scope
// end proved on a path without any destructor of the owner is an arrival
// that drops nothing. The same words that say so leave the dot plain, on the
// owner's column and on the columns of its fields.
fn bare_arrivals(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    columns: &Columns,
) -> BTreeSet<usize> {
    let handle = |n: &Node<'_, '_>| match n.attribute("data-rv-mark").and_then(MarkHandle::parse) {
        Some(MarkHandle::Dot { body, hash, leg, row, .. })
            if n.attribute("data-rv-v2-exit-spur") != Some("1")
                && n.attribute("data-rv-event").is_some_and(|e| {
                    e.split_whitespace().any(|e| e == "owner_go_out_of_scope")
                }) => Some((body, hash, leg, row)),
        _ => None,
    };
    let mut ends = Vec::new();
    for p in proofs.iter().filter(|p| p.execution.undropped && !p.execution.leaves_early()) {
        let Fact::StorageEnd { place, .. } = p.fact() else { continue };
        let Some((body, hash, leg, row)) = nodes.get(p.node()).and_then(handle) else { continue };
        if p.domain().body.def_index() == body
            && columns.get(&hash).is_some_and(|(b, ids)| *b == body && ids.contains(&place.id))
        {
            ends.push((body, leg, row, place.id.local));
        }
    }
    if ends.is_empty() {
        return BTreeSet::new();
    }
    nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let (body, hash, leg, row) = handle(n)?;
            let (b, ids) = columns.get(&hash)?;
            ends.iter()
                .any(|(owner, l, r, local)| {
                    *owner == body && *b == body && *l == leg && *r == row
                        && !ids.is_empty() && ids.iter().all(|id| id.local == *local)
                })
                .then_some(i)
        })
        .collect()
}

// A parent records a surviving array slice even if the array column
// itself only carries a guarded element or has no caption at all.
// Use that proof only at the identical drop, on the same branch.
fn slice_columns(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    columns: &Columns,
) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    for proof in proofs {
        let Fact::Drop {
            place,
            temporary: false,
            ..
        } = proof.fact()
        else {
            continue;
        };
        let Some(parent) = nodes.get(proof.node()) else {
            continue;
        };
        let Some(MarkHandle::Dot {
            body,
            hash,
            leg,
            row,
            at,
            ..
        }) = parent.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            continue;
        };
        if !place.id.projection.is_empty()
            || proof.domain().body.def_index() != body
            || !columns
                .get(&hash)
                .is_some_and(|(b, ids)| *b == body && ids.contains(&place.id))
        {
            continue;
        }
        let Some(effects) = parent.attribute("data-rv-effect") else {
            continue;
        };
        let MarkWitness::Point(Cut::At(drop)) = proof.domain().witness else {
            continue;
        };
        let site = match proof.fact() {
            Fact::Drop {
                exit: Some((b, j)), ..
            } if !proof.execution.drop_suffix.is_empty() && !leg.0.is_empty() => {
                format!("{drop:?}^bb{b}[{j}]")
            }
            Fact::Drop { exit: None, .. } if at.contains(&drop) => format!("{drop:?}"),
            _ => continue,
        };
        if !effects
            .split_whitespace()
            .any(|e| e == format!("Drop@{site}/{:?}", place.id.local))
        {
            continue;
        }
        for part in proof
            .execution
            .parts
            .iter()
            .chain(proof.execution.retained_slice.iter())
        {
            if part.action != PartAction::Drop
                || part.guard.is_some()
                || !matches!(
                    part.place.projection.last(),
                    Some(crate::facts::EndProjection::Subslice { .. })
                )
            {
                continue;
            }
            let mut array = part.place.clone();
            array.projection.pop();
            if array.projection.is_empty() || !place.id.contains(&array) {
                continue;
            }
            for (i, n) in nodes.iter().enumerate() {
                if !n.attribute("data-rv-event").is_some_and(|ev| {
                    ev.split_whitespace()
                        .any(|s| matches!(s, "owner_go_out_of_scope" | "owner_drop_at_reassign"))
                }) || !n.attribute("data-rv-effect").is_some_and(|e| {
                    e.split_whitespace()
                        .any(|v| v == format!("Drop@{site}/{:?}", place.id.local))
                }) {
                    continue;
                }
                let Some(MarkHandle::Dot {
                    body: b,
                    hash: h,
                    leg: ref l,
                    row: r,
                    at: ref a,
                    ..
                }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse)
                else {
                    continue;
                };
                if b == body
                    && l == &leg
                    && r == row
                    && (a == &at || a.contains(&drop) && at.contains(&drop))
                    && n.attribute("data-hash").and_then(|x| x.parse::<u64>().ok()) == Some(h)
                    && columns
                        .get(&h)
                        .is_some_and(|(owner, ids)| *owner == body && ids.contains(&array))
                {
                    out.insert(i);
                }
            }
        }
    }
    out
}

// A temporary can be empty on a bypass or after a match took its
// payload. The flag of one field cannot stand for the entire tuple.
fn conditional_temporary(n: Node<'_, '_>, p: &verify::Proven) -> Option<()> {
    let Fact::Drop {
        temporary: true,
        place,
        flag,
        exit: None,
        decision,
        ..
    } = p.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(site)) = p.domain().witness else {
        return None;
    };
    let token = n.attribute("data-rv-mark")?;
    let handle = MarkHandle::parse(token)?;
    if handle.token() != token {
        return None;
    }
    let MarkHandle::Dot { body, hash, at, .. } = handle else {
        return None;
    };
    if body != p.domain().body.def_index()
        || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
        || !place.id.projection.is_empty()
        || !at.contains(&site)
        || n.attribute("data-rv-kind")? != "dot"
        || !n
            .attribute("data-rv-effect")?
            .split_whitespace()
            .any(|v| v == format!("TempDrop@{site:?}/{:?}", place.id.local))
    {
        return None;
    }
    let events = n.attribute("data-rv-event")?;
    if !events.split_whitespace().any(|v| v == "temporary_drop") {
        return None;
    }
    let maybe = match decision {
        DropDecision::Direct => p.execution.empty_temporary.is_some()
            || p.execution.empty_break && p.execution.while_exit
                && events.split_whitespace().any(|e| e == "branch_join")
            || *flag && p.execution.definite_drop.is_none(),
        DropDecision::ConditionalFields { .. } => p.execution.aggregate_drop == Some(false),
        DropDecision::Runtime {
            how: Lowering::Discriminant,
            ..
        } => {
            matches!(&p.execution.dispatch,Some(TagDispatch::All{arms,..}) if arms.iter().any(|a|a.drop.is_none()))
        }
        DropDecision::Variant { .. } => p.execution.variant_gate == Some(true),
        DropDecision::Runtime {
            how: Lowering::ConditionalParts,
            ..
        } => *flag || p.cue().is_none() && events.split_whitespace().any(|e| e == "branch_join"),
        _ => false,
    };
    // A whole temporary can be dropped on the other arm from the
    // payload take sharing this dot. A definite partial drop, including
    // a retained subslice, already proves destruction of a sibling.
    let alternative = matches!(decision,
        DropDecision::Direct | DropDecision::Runtime { how: Lowering::ConditionalParts, .. });
    (maybe
        || alternative && events == "acquire move temporary_drop"
            && ["Init@", "Move@"].iter().all(|kind| {
                n.attribute("data-rv-effect").is_some_and(|e| {
                    e.split_whitespace().any(|s| {
                        s.starts_with(kind) && s.ends_with(&format!("/{:?}", place.id.local))
                    })
                })
            }))
    .then_some(())
}

// The notch describes the common mark. Two destructions of different
// temporaries can have the same arm label. Require different values of
// one discriminant, the very same slot, and both actual Drop sites.
fn temporary_alternatives(
    n: Node<'_, '_>,
    empty: &verify::Proven,
    other: &verify::Proven,
) -> Option<()> {
    let tag = empty.execution.empty_temporary.as_deref()?;
    conditional_temporary(n, empty)?;
    let Fact::Drop { place, .. } = empty.fact() else { return None; };
    let Fact::Drop {
        place: second, temporary:true, exit:None, decision:DropDecision::Direct, ..
    } = other.fact() else {return None};
    let (split, empty_leg) = empty.arm()?;
    let (again, other_leg) = other.arm()?;
    let (left,right) = match (empty.cue()?, other.cue()?) {
        // The loop's back edge may require one more decision (for
        // example, skipping a break). Its first test must still be the
        // sibling of the empty exit, on this exact temporary.
        (l @ Cue::Enum { .. }, Cue::All(b))
            if empty.execution.while_exit && other.execution.pass_heading.is_some()
                && n.attribute("data-rv-event")?.split_whitespace().any(|s|s=="branch_join") => {
            let [(x,y,r), (u,v,_)] = b.as_slice() else {return None};
            if split == again || *x != format!("{split:?}") || *y == format!("{empty_leg:?}")
                || *u != format!("{again:?}") || *v != format!("{other_leg:?}") {return None}
            (l, r)
        }
        _ if split != again || empty_leg == other_leg => return None,
        (Cue::All(a), Cue::All(b)) => {
            let ((x,y,l), prior) = a.split_last()?;
            let ((u,v,r), before) = b.split_last()?;
            if prior != before || x != u || *x != format!("{split:?}")
                || *y != format!("{empty_leg:?}") || *v != format!("{other_leg:?}") {return None}
            (l,r)
        }
        (a,b) => (a,b),
    };
    let Cue::Enum {source, def, choice:Choice::Variant(name), value, ..} = left else {return None};
    let Cue::Enum {source: test, def: read, choice:Choice::Variant(opposite), value: v, ..} = right else {return None};
    let MarkWitness::Point(Cut::At(a)) = empty.domain().witness else {return None};
    let MarkWitness::Point(Cut::At(b)) = other.domain().witness else {return None};
    if name != tag || opposite == name || v == value || def != read || source != test
        || a == b || *source != place.id || place.id != second.id
        || empty.domain().body != other.domain().body {
        return None;
    }
    let MarkHandle::Dot {at, ..} = MarkHandle::parse(n.attribute("data-rv-mark")?)? else {return None};
    let effects = n.attribute("data-rv-effect")?.split_whitespace().collect::<BTreeSet<_>>();
    (at.contains(&b) && effects.len() == 2
        && effects.contains(format!("TempDrop@{b:?}/{:?}", second.id.local).as_str())).then_some(())
}

pub(super) fn scopes(
    xml: &str,
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    columns: &Columns,
) -> Vec<Glyph> {
    // Index every drop on the target first. The empty alternative alone
    // removes no notch: the dot may also carry another resource's drop.
    // An arrival of this owner that drops nothing does (`bare`).
    // A branch-dependent destruction needs the two actual alternatives.
    let mut drops = BTreeMap::<usize, Vec<_>>::new();
    for p in proofs {
        if matches!(
            p.fact(),
            Fact::Drop { .. }
                | Fact::IndirectWrite {
                    via: WriteRoute::ReplacedElement { .. },
                    ..
                }
        ) {
            drops.entry(p.node()).or_default().push(p);
        }
    }
    let arrays = slice_columns(nodes, proofs, columns);
    // Component-only captions are attached later. Use registered
    // typed places and the same arm, row, occurrence and drop effect
    // as the verified parent. No matching by spelling or coordinates.
    let mut conditional_fields = BTreeSet::new();
    let mut full_fields = BTreeSet::new();
    for p in proofs {
        let Fact::Drop {
            place,
            exit: None,
            leg: None,
            temporary: false,
            ..
        } = p.fact()
        else {
            continue;
        };
        if !place.id.projection.is_empty() {
            continue;
        }
        let uncertain = match &p.execution.dispatch {
            Some(TagDispatch::Selected {
                root, known: None, ..
            }) if !root.id.projection.is_empty() && place.id.contains(&root.id) => Some(&root.id),
            _ => None,
        };
        let partial = p.execution.aggregate_drop == Some(false) && !p.execution.parts.is_empty();
        if uncertain.is_none() && p.execution.terminal_fields.is_empty() && !partial {
            continue;
        }
        let MarkWitness::Point(Cut::At(site)) = p.domain().witness else {
            continue;
        };
        let Some(parent) = nodes.get(p.node()) else {
            continue;
        };
        let Some(MarkHandle::Dot {
            body,
            hash,
            at,
            leg,
            row,
            ..
        }) = parent.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            continue;
        };
        if body != p.domain().body.def_index()
            || !at.contains(&site)
            || !columns
                .get(&hash)
                .is_some_and(|(b, ids)| *b == body && ids.contains(&place.id))
        {
            continue;
        }
        let Some(effects) = parent.attribute("data-rv-effect") else {
            continue;
        };
        if !effects
            .split_whitespace()
            .any(|s| s == format!("Drop@{site:?}/{:?}", place.id.local))
        {
            continue;
        }
        for (i, n) in nodes.iter().enumerate() {
            // Parent and field can differ by a source-side move.
            // All drop effects must still agree, including the site.
            if !n.attribute("data-rv-effect").is_some_and(|e| {
                e.split_whitespace()
                    .filter(|v| v.starts_with("Drop@"))
                    .eq(effects
                        .split_whitespace()
                        .filter(|v| v.starts_with("Drop@")))
            }) || drops.contains_key(&i)
                || !matches!(
                    n.attribute("data-rv-event"),
                    Some("owner_go_out_of_scope" | "acquire owner_go_out_of_scope")
                )
            {
                continue;
            }
            let Some(token) = n.attribute("data-rv-mark") else {
                continue;
            };
            let Some(MarkHandle::Dot {
                body: b,
                hash: h,
                at: ref a,
                leg: ref l,
                row: r,
                ..
            }) = MarkHandle::parse(token)
            else {
                continue;
            };
            if b != body
                || a != &at
                || l != &leg
                || r != row
                || n.attribute("data-hash").and_then(|s| s.parse::<u64>().ok()) != Some(h)
            {
                continue;
            }
            let Some((b, ids)) = columns.get(&h) else {
                continue;
            };
            let [id] = ids.as_slice() else { continue };
            if *b != body || id.projection.is_empty() || !place.id.contains(id) {
                continue;
            }
            if Some(id) == uncertain
                || partial && p.execution.parts.iter().any(|q| id.contains(&q.place))
            {
                conditional_fields.insert(i);
            } else if p.execution.terminal_fields.contains(id)
                && terminal(*n, body, id, columns, site).is_some()
            {
                full_fields.insert(i);
            }
        }
    }
    for &i in &full_fields {
        drops.entry(i).or_default();
    }
    for &i in &conditional_fields {
        drops.entry(i).or_default();
    }
    for p in proofs
        .iter()
        .filter(|p| p.execution.terminal_drop.is_some())
    {
        drops.entry(p.node()).or_default().push(p);
    }
    for &i in &arrays {
        drops.entry(i).or_default();
    }
    residual_members(nodes, columns, &mut drops);
    let bare = bare_arrivals(nodes, proofs, columns);
    drops.retain(|i, _| !bare.contains(i));
    let plain: Vec<Glyph> = bare.iter().filter_map(|&i| notch(nodes, i).map(Glyph::Plain)).collect();
    plain
        .into_iter()
        .chain(drops
        .into_iter()
        .filter_map(|(i, group)| {
            if group.is_empty() && conditional_fields.contains(&i){return notch(nodes,i).map(Glyph::Plain)}
            if let [p, q] = group.as_slice() {
                let n = *nodes.get(i)?;
                if temporary_alternatives(n, p, q).is_some() || temporary_alternatives(n, q, p).is_some() {
                    return notch(nodes,i).map(Glyph::Plain);
                }
            }
            if let [p]=group.as_slice(){
                let n=*nodes.get(i)?;
                // The referent write is reserved in verification and
                // attached only when the final column is selected.
                if let Fact::ReferentWrite { target, .. } = p.fact() {
                    if p.execution.terminal_drop.is_none()
                        || n.attribute("data-rv-event")? != "write_through_ref"
                        || n.attribute("data-rv-label").or_else(||n.attribute("data-rv-var"))? != target.name
                        || n.attribute("data-rv-origin")? != "lender_write"
                        || !n.has_tag_name("circle")
                    { return None }
                    owns_dot(n, p.domain().body.def_index(), &target.id, columns, None, None)?;
                    return Some(Glyph::Resource(i, resource(xml,n)?));
                }
                if conditional_temporary(n,p).is_some(){return notch(nodes,i).map(Glyph::Plain)}
                // A loan end is an edge witness. Validate the incoming
                // occurrence instead of attempting to read a point.
                if let (Fact::End { loan, .. }, MarkWitness::Edge(at, _)) =
                    (p.fact(), &p.domain().witness)
                {
                    if p.execution.terminal_drop.is_some()
                        && n.attribute("data-rv-event")? == "static_reacquire"
                        && n.attribute("data-rv-effect")?.starts_with(&format!("BorrowEnd@{at:?}~"))
                        && n.attribute("data-rv-var")? == loan.source.name
                    {
                        return Some(Glyph::Resource(i, resource(xml, n)?));
                    }
                    return None;
                }
                if let Some(MarkHandle::Dot{body,hash,leg,at,..})=n.attribute("data-rv-mark").and_then(MarkHandle::parse){
                    let (owner,ids)=columns.get(&hash)?;
                    if body!=*owner || body!=p.domain().body.def_index() ||
                        n.attribute("data-hash")?.parse::<u64>().ok()?!=hash {return None}
                    let MarkWitness::Point(Cut::At(site))=p.domain().witness else{return None};
                    match p.fact(){
                        Fact::IndirectWrite{anchor,via:WriteRoute::ReplacedElement{..},..} if at.contains(&site) && ids.contains(&anchor.id) =>
                            return Some(Glyph::Resource(i,resource(xml,n)?)),
                        Fact::Drop{place,decision:DropDecision::Replacement{..},..}
                            if matches!(&p.execution.prior_variant,Some(verify::PriorVariant::Empty{..}))
                                && at.contains(&site) && ids.contains(&place.id) =>
                            return notch(nodes,i).map(Glyph::Plain),
                        Fact::Drop{place,exit:Some(_),temporary:false,..}
                            if n.attribute("data-rv-v2-exit-spur") != Some("1") && leg.0.is_empty()
                            && !p.execution.drop_suffix.is_empty() && ids.contains(&place.id)
                            && n.attribute("data-rv-event")==Some("acquire exit_path_drop") &&
                            proofs.iter().any(|q|q.node()==i && q.arm()!=p.arm() && matches!(q.fact(),Fact::Store{dest,..} if dest.id==place.id)
                                && matches!(q.domain().witness,MarkWitness::Point(Cut::At(init)) if at.contains(&init)))=>
                            return notch(nodes,i).map(Glyph::Plain),
                        _=>()
                    }
                }
            }
            if arrays.contains(&i) || full_fields.contains(&i) || group.iter().any(|p|p.execution.terminal_drop.is_some()){
                return Some(Glyph::Resource(i, resource(xml, *nodes.get(i)?)?));
            }
            if let Some(glyph) = decomposed(xml, nodes, i, &group, columns) {
                return Some(glyph);
            }
            if let Some(glyph) = selected(xml, nodes, i, &group, columns) {
                return Some(glyph);
            }
            let [p] = group.as_slice() else { return None };
            let Fact::Drop {
                place,
                temporary: false,
                decision: DropDecision::Direct,
                ..
            } = p.fact()
            else {
                return None;
            };
            let n = *nodes.get(i)?;
            let MarkWitness::Point(Cut::At(drop)) = p.domain().witness else {
                return None;
            };
            let MarkHandle::Dot { hash, body, at, .. } =
                MarkHandle::parse(n.attribute("data-rv-mark")?)?
            else {
                return None;
            };
            let (owner, ids) = columns.get(&hash)?;
            if body != p.domain().body.def_index()
                || *owner != body
                || !ids.contains(&place.id)
                || n.attribute("data-rv-kind")? != "dot"
                || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
                || !at.is_empty() && !at.contains(&drop)
            {
                return None;
            }
            let mut effects = n
                .attribute("data-rv-effect")?
                .split_whitespace()
                .filter_map(|v| v.strip_prefix("Drop@"));
            let (where_, local) = effects.next()?.split_once('/')?;
            if effects.next().is_some()
                || where_.split('^').next()? != format!("{drop:?}")
                || local != format!("{:?}", place.id.local)
            {
                return None;
            }
            match p.execution.scope_contents.as_deref() {
                Some(Contents::Unit(_) | Contents::Plain(_)) => notch(nodes, i).map(Glyph::Plain),
                None | Some(Contents::Custom)
                    if at.contains(&drop)
                        && matches!(
                            p.fact(),
                            Fact::Drop {
                                flag: false,
                                scope_resource: Some(true),
                                exit: None,
                                leg: None,
                                ..
                            }
                        ) =>
                {
                    Some(Glyph::Resource(i, resource(xml, n)?))
                }
                _ => None,
            }
        }))
        .collect()
}
