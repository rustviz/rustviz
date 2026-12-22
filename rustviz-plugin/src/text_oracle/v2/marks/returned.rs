//! Paint the owner on the normal side of a proved method return.
//! Keep the enclosing pointer target, its polygon, both source-row
//! endpoints, column and all other marks. Only the two rails of this
//! target become a single stroke. Neither rail may carry a proof.
use super::*;
use crate::facts::table::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use std::ops::Range;

type Edit = (Range<usize>, String);

// A verified indexed replacement can add the notch after the model
// painter placed the call. Offset it beside the notch for that
// same loan. The residual, if any, has a separate drop and call site.
fn offset_index_call(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    i: usize,
) -> Option<Edit> {
    let dot = *nodes.get(i)?;
    if !dot.attribute("data-rv-event")?.split_whitespace().any(|v| v == "write_through_ref") {
        return None;
    }
    let MarkHandle::Dot { body, at, hash, .. } = MarkHandle::parse(dot.attribute("data-rv-mark")?)? else {
        return None;
    };
    let loan_index = dot.attribute("data-rv-loan")?.parse::<usize>().ok()?;
    let mut calls = proofs.iter().filter_map(|p| {
        let Fact::Borrow { loan, .. } = p.fact() else { return None };
        if p.domain().body.def_index() != body || loan.kind != LoanKind::Mutable
            || loan.index != Some(loan_index) || !at.iter().any(|q| format!("{q:?}") == loan.issue) {
            return None;
        }
        let n = *nodes.get(p.node())?;
        let MarkHandle::Arrow {body: b,..} = MarkHandle::parse(n.attribute("data-rv-mark")?)? else { return None };
        if b != body || !n.has_tag_name("use") || n.attribute("data-rv-kind")? != "call"
            || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
            || n.attribute("data-rv-line")? != dot.attribute("data-rv-line")?
            || n.attribute("data-rv-loan")? != dot.attribute("data-rv-loan")?
            || n.attribute("x")? != dot.attribute("cx")? || n.attribute("y")? != dot.attribute("cy")?
        {
            return None;
        }
        let x = n.attribute_node("x")?;
        let right = x.value().parse::<i64>().ok()?.checked_add(12)?;
        Some((x.range(), format!(r#"x="{right}""#)))
    });
    let edit = calls.next()?;
    calls.next().is_none().then_some(edit)
}

// The binder may have collected an early return and a fallthrough
// under one lexical scope. Once the compiler has proved distinct
// drops, leave the early one on its own exit dot only.
fn separate_return(nodes:&[Node<'_, '_>],p:&verify::Proven)->Option<Edit>{
    let early=p.execution.stale_drop?;
    let Fact::Drop{place,exit:None,leg:None,..}=p.fact() else{return None};
    let MarkWitness::Point(Cut::At(at))=p.domain().witness else{return None};
    let n=*nodes.get(p.node())?;
    if !n.has_tag_name("g") || n.attribute("data-rv-event")?!="owner_go_out_of_scope" {return None}
    let effect=n.attribute_node("data-rv-effect")?;
    let current=format!("Drop@{at:?}/{:?}",place.id.local);
    let mut found=false;
    for word in effect.value().split_whitespace(){
        if word==current {continue}
        if found || !word.starts_with(&format!("Drop@{early:?}/")) {return None}
        found=true;
    }
    (found && effect.value().split_whitespace().filter(|&s|s==current).count()==1)
        .then(|| (effect.range(),format!(r#"data-rv-effect="{current}""#)))
}
fn number(n: Node<'_, '_>, attr: &str) -> Option<f64> {
    n.attribute(attr)?
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
}

fn replacement(
    p: &verify::Proven,
    n: Node<'_, '_>,
    registered: &Columns,
    rows: &Rows,
) -> Option<(Vec<Edit>, String)> {
    let Fact::Access {
        place,
        access:
            Access::Contact {
                target,
                mutable: true,
                via: None,
                ..
            },
        ..
    } = p.fact()
    else {
        return None;
    };
    let state = n.attribute_node("data-rv-state")?;
    let mark = n.attribute_node("data-rv-mark")?;
    let id = n.attribute_node("data-rv-id")?;
    let mut handle = MarkHandle::parse(mark.value())?;
    if handle.token() != mark.value()
        || state.value() != "partial_privilege"
        || n.tag_name().name() != "g"
        || n.attribute("data-rv-kind") != Some("line")
        || n.has_attribute("transform")
        || target != place
        || p.execution.completed_method.is_none()
    {
        return None;
    }
    let MarkHandle::Stroke {
        body,
        hash,
        state: Some(permission),
        inactive: None,
        leg,
        row,
        end,
    } = &mut handle
    else {
        return None;
    };
    let (owner, places) = registered.get(hash)?;
    let left = rows.get(row)?.0;
    let right = rows.get(end)?.0;
    let key = n.attribute("data-rv-var")?;
    let shown = n.attribute("data-rv-label").unwrap_or(key);
    if *body != p.domain().body.def_index()
        || body != owner
        || left >= right
        || n.attribute("data-rv-line")?.parse::<usize>().ok()? != left
        || n.attribute("data-rv-line-end")?.parse::<usize>().ok()? != right
        || shown != place.name
        || !places.contains(&place.id)
        || !leg.0.is_empty()
        || permission.init != Init::Own
        || permission.partial
        || permission.mutable
        || permission.shared
        || !permission.reserved
        || permission.reference_live.is_some()
    {
        return None;
    }
    permission.reserved = false;
    let hash = hash.to_string();
    let mut children = n.children().filter(|t| t.is_element());
    let (a, b, hit) = (children.next()?, children.next()?, children.next()?);
    if children.next().is_some()
        || hit.tag_name().name() != "polygon"
        || [a, b, hit].iter().any(|t| {
            t.has_attribute("transform")
                || t.has_attribute("data-rv-id")
                || t.has_attribute("data-tooltip-text")
                || t.attribute("data-hash") != Some(hash.as_str())
                || t.first_element_child().is_some()
        })
    {
        return None;
    }
    let style = a.attribute("style")?;
    if !style
        .split(';')
        .any(|s| s.trim() == "stroke-dasharray: none")
        || [a, b].iter().any(|&t| {
            t.tag_name().name() != "line"
                || t.attribute("class") != Some("hollow")
                || t.attribute("style") != Some(style)
                || t.attribute("x1") != t.attribute("x2")
                || t.attribute("y1") != a.attribute("y1")
                || t.attribute("y2") != a.attribute("y2")
        })
    {
        return None;
    }
    let (x1, x2) = (number(a, "x1")?, number(b, "x1")?);
    let (y1, y2) = (number(a, "y1")?, number(a, "y2")?);
    let vertices = hit
        .attribute("points")?
        .split_whitespace()
        .map(|point| {
            let (x, y) = point.split_once(',')?;
            Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
        })
        .collect::<Option<Vec<_>>>()?;
    if x2 - x1 != 3.5
        || y2 <= y1
        || vertices != [(x1, y1), (x1, y2), (x2, y2), (x2, y1)]
        || !hit
            .attribute("style")?
            .split(';')
            .any(|s| s.trim() == "pointer-events:fill")
    {
        return None;
    }
    let x = (x1 + x2) / 2.0;
    let solid = format!(
        r#"<line data-hash="{hash}" class="solid" x1="{x}" y1="{y1}" x2="{x}" y2="{y2}" style="{}"/>"#,
        escape(style)
    );
    let (stem, suffix) = id.value().rsplit_once(":line:partial_privilege")?;
    if stem != format!("{key}@L{left}-{right}")
        || (!suffix.is_empty() && suffix.strip_prefix('#')?.parse::<usize>().ok()? < 2)
    {
        return None;
    }
    let updated = format!("{stem}:line:full_privilege{suffix}");
    let tasks = vec![
        (state.range(), r#"data-rv-state="full_privilege""#.into()),
        (
            mark.range(),
            format!(r#"data-rv-mark="{}""#, escape(&handle.token())),
        ),
        (id.range(), format!(r#"data-rv-id="{}""#, escape(&updated))),
        (a.range(), solid),
        (b.range(), String::new()),
    ];
    Some((tasks, updated))
}

pub(super) fn owners(
    xml: &mut String,
    nodes: &[Node<'_, '_>],
    proofs: &mut [verify::Proven],
    registered: &Columns,
    rows: &Rows,
    mut alternatives: alternatives::Paint,
    hops: Vec<(Range<usize>, String)>,
) -> Result<(), &'static str> {
    let mut removed = departed::retired(nodes, proofs, rows);
    removed.append(&mut alternatives.empty_forks);
    let groups = departed::orphaned(nodes, proofs, registered, rows);
    removed.extend(groups.iter().copied());
    // Every layout certificate uses offsets in the same original XML.
    // Sort all edits together and reject overlaps before reindexing.
    let fields = std::mem::take(&mut alternatives.fields);
    let mutable = std::mem::take(&mut alternatives.mutable);
    let grey = std::mem::take(&mut alternatives.grey);
    let parents = std::mem::take(&mut alternatives.parents);
    let side_hits = std::mem::take(&mut alternatives.side_hits);
    let mut resources = std::mem::take(&mut alternatives.unwind_owners);
    resources.append(&mut alternatives.freed_boxes);
    alternatives.staged(nodes,registered,rows);
    let mut edits = alternatives.changes();
    edits.extend(hops);
    edits.extend(committed::changes(nodes, proofs, registered, rows));
    let mut unusable = invalidation::cuts(nodes, proofs, rows, registered);
    // A field that can be changed up to there is one line: solid, then
    // dashed. Without such an end, a line that starts writable and
    // doesn't stay so keeps the style of its rest.
    let fields = fields
        .into_iter()
        .filter_map(|(index, field)| match unusable.get(&index) {
            Some(&y) => {
                let line = rows.values().find(|(_, base)| base - 5 == y)?.0;
                (field.until.is_none_or(|row| row == line)).then(|| {
                    unusable.remove(&index);
                    (index, field, Some(y))
                })
            }
            None => field.until.is_none().then_some((index, field, None)),
        })
        .collect::<Vec<_>>();
    edits.extend(invalidation::changes(nodes, unusable));
    edits.extend(proofs.iter().filter_map(|p|separate_return(nodes,p)));
    call_slots(nodes, &mut edits);
    let mut children = BTreeMap::new();
    for i in 0..nodes.len() {
        if !removed.contains(&i) {
            if let Some(change) = loans::exit_pair(nodes,proofs,i) {
                children.extend(change.children);
                edits.extend(change.edits);
            }
        }
    }
    for i in resources {
        if !removed.contains(&i) {
            if let Some(group) = variants::resource(xml, nodes[i]) {
                edits.push((nodes[i].range(),group));
                children.insert(i,2);
            }
        }
    }
    for i in side_hits {
        let n = *nodes.get(i).ok_or("absent partial side")?;
        edits.extend(loans::dashed_side(xml, n).ok_or("invalid partial side")?);
        children.insert(i, 2);
    }
    let mut separate = BTreeMap::new();
    if xml.contains("data-rv-v2-exit-junction=") {
        for (i, n) in nodes.iter().enumerate() {
            if n.has_attribute("data-rv-v2-exit-junction") {
                separate.insert(i, n.has_tag_name("g"));
            }
        }
    }
    for glyph in variants::scopes(xml, nodes, proofs, registered) {
        match glyph {
            variants::Glyph::Plain(i) => {
                if let Some(flag) = i.checked_sub(2).and_then(|id| separate.get_mut(&id)) {
                    *flag = false;
                } else {
                    removed.insert(i);
                }
            }
            variants::Glyph::Resource(i, group) => {
                if let Some(flag) = separate.get_mut(&i) {
                    *flag = true;
                    continue;
                }
                if let Some(edit) = offset_index_call(nodes, proofs, i) {
                    edits.push(edit);
                }
                edits.push((nodes[i].range(), group));
                children.insert(i, 2);
            }
        }
    }
    for (i, notched) in separate {
        let (group, count) =
            junction(xml, nodes[i], notched).ok_or("invalid common exit junction")?;
        edits.push((nodes[i].range(), group));
        children.insert(i, count);
    }
    if edits.is_empty()
        && mutable.is_empty()
        && grey.is_empty()
        && parents.is_empty()
        && fields.is_empty()
        && removed.is_empty()
        && !proofs.iter().any(|p| {
            p.execution.owner_after_call.is_some()
                || p.execution.connector_loan.is_some()
                || p.execution.field_borrows.is_some()
                || loans::changeable(p)
        })
    {
        return Ok(());
    }
    let mut ids: BTreeSet<_> = nodes
        .iter()
        .filter_map(|n| n.attribute("data-rv-id").map(str::to_owned))
        .collect();
    edits.extend(removed.iter().map(|&i| (nodes[i].range(), String::new())));
    // A grouped bare line has two sides and a polygon. Removing
    // the group's XML removes its children in the same edit. All
    // four element indices leave the proof numbering together.
    for i in groups {
        removed.extend(i + 1..i + 4);
    }
    for q in proofs
        .iter()
        .filter(|q| q.execution.owner_after_call.is_some())
    {
        let i = q.node();
        let n = *nodes.get(i).ok_or("absent returned owner")?;
        let (changes, id) =
            replacement(q, n, registered, rows).ok_or("invalid returned owner layout")?;
        if !ids.insert(id)
            || !removed.insert(i + 2)
            || nodes.get(i + 2).map(|v| v.range()) != Some(changes[4].0.clone())
        {
            return Err("ambiguous returned stroke");
        }
        edits.extend(changes);
    }
    let by_id = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| n.attribute("data-rv-id").map(|v| (v, i)))
        .collect::<BTreeMap<_, _>>();
    let mut done = BTreeSet::new();
    let mut solid = Vec::new();
    for p in proofs.iter().filter(|p| loans::changeable(p)) {
        if done.insert(p.node()) {
            let change = loans::entry_field(p, nodes, &by_id, registered, rows)
                .ok_or("invalid entry field")?;
            solid.push((p.node(), None));
            children.extend(change.children);
            edits.extend(change.edits);
        }
    }
    for (index, field, ended) in fields {
        if done.insert(index) {
            let n = *nodes.get(index).ok_or("absent writable field")?;
            if n.attribute("data-rv-id") != Some(&field.mark) || field.cuts.is_empty() {
                return Err("invalid writable field target");
            }
            let change = loans::field_rails(index, field.body, &field.place, nodes, &by_id, registered, rows, ended)
                .ok_or("invalid writable field")?;
            solid.push((index, None));
            children.extend(change.children);
            edits.extend(change.edits);
        }
    }
    for p in proofs
        .iter()
        .filter(|q| q.execution.connector_loan.is_some())
    {
        if done.insert(p.node()) {
            if let Some(change) = loans::replacement(p, proofs, nodes, &by_id, &mut ids, registered, rows) {
                children.extend(change.children);
                edits.extend(change.edits);
            } else if p.execution.field_borrows.is_some() {
                // A joint of two pieces. Paint this one, and leave its handle.
                done.remove(&p.node());
            }
        }
    }
    for p in proofs.iter() {
        let Some(borrows) = &p.execution.field_borrows else {
            continue;
        };
        let height = |row| rows.values().find(|(r, _)| *r == row).map_or(0, |&(_, y)| y - 5);
        let part = borrows.part.map_or((0, i64::from(i32::MAX)), |(from, to)| (height(from), height(to)));
        let i = p.node();
        if part.0 < part.1 && !removed.contains(&i) && done.insert(i) {
            if let Some(change) = loans::exclusive_rail(i, nodes, &by_id, None, None, Some(part))
                .or_else(|| loans::lent_lane(i, nodes, &by_id, part))
            {
                children.extend(change.children);
                edits.extend(change.edits);
            }
        }
    }
    for index in parents {
        if !removed.contains(&index) && done.insert(index) {
            if let Some(change) = loans::owner_rail(index,nodes,&by_id) {
                children.extend(change.children);
                edits.extend(change.edits);
            }
        }
    }
    for (index, restored) in mutable {
        if !removed.contains(&index) && done.insert(index) {
            if let Some(change) = loans::exclusive_rail(index, nodes, &by_id, restored, None, None) {
                solid.push((index, restored));
                children.extend(change.children);
                edits.extend(change.edits);
            }
        }
    }
    for (index, lent) in grey {
        if !removed.contains(&index) && done.insert(index) {
            if let Some(change) = loans::grey_rail(index, nodes, &by_id, lent) {
                children.extend(change.children);
                edits.extend(change.edits);
            }
        }
    }
    if xml.contains("data-rv-exit-stub=") {
        for (index, restored) in solid {
            if let Some((change, gone)) = loans::way_out(index, nodes, restored) {
                if gone.iter().all(|&g| removed.insert(g)) {
                    edits.extend(change);
                }
            }
        }
    }
    let mut last = xml.len();
    edits.sort_by_key(|(r, _)| r.start);
    for (range, new) in edits.into_iter().rev() {
        if range.end > last {
            return Err("overlapping owner layout");
        }
        last = range.start;
        xml.replace_range(range, &new);
    }
    // The visual index (data-rv-id and pointer order) doesn't count
    // the two child rails. Proof node indices count all elements,
    // including the children and the marks appended after the panel.
    let removed = removed.into_iter().collect::<Vec<_>>();
    for q in proofs {
        let i = q.node();
        if i == usize::MAX {
            continue;
        }
        let count = removed
            .binary_search(&i)
            .err()
            .ok_or("proof attached to a removed line")?;
        let inserted = children.range(..i).map(|(_, n)| *n).sum::<usize>();
        q.placed(i - count + inserted);
    }
    Ok(())
}

// Both circles are children of one existing registered listener. Preserve
// the reach of that listener at the original site even when variants has
// promoted a circle to a resource or demoted a resource to a plain exit.
fn junction(xml: &str, n: Node<'_, '_>, notched: bool) -> Option<(String, usize)> {
    use std::fmt::Write;
    let (x, y) = n.attribute("data-rv-v2-exit-junction")?.split_once(':')?;
    let (x, y) = (x.parse::<i64>().ok()?, y.parse::<i64>().ok()?);
    let axis = if n.has_tag_name("circle") {
        n
    } else {
        n.first_element_child()?
    };
    if !axis.has_tag_name("circle")
        || axis.attribute("r")? != "5"
        || n.attribute("data-rv-kind")? != "dot"
        || n.attribute("data-rv-v2-exit-spur")? != "1"
    {
        return None;
    }
    let a = axis.attribute("cx")?.parse::<i64>().ok()?;
    let b = axis.attribute("cy")?.parse::<i64>().ok()?;
    let mut group = String::from("<g");
    for attr in n
        .attributes()
        .filter(|v| !matches!(v.name(), "cx" | "cy" | "r"))
    {
        group.push(' ');
        group.push_str(xml.get(attr.range())?);
    }
    write!(
        group,
        r#"><circle cx="{a}" cy="{b}" r="5"/><circle cx="{x}" cy="{y}" r="5"/>"#
    )
    .ok()?;
    if notched {
        write!(group,r#"<polygon points="{},{} {},{} {},{}" style="fill: var(--rv-drop-notch); stroke: none; pointer-events: none;"/>"#,x-3,y-1,x+3,y-1,x,y+3).ok()?;
    }
    group.push_str("</g>");
    let added =
        (2 + usize::from(notched)).checked_sub(n.children().filter(|c| c.is_element()).count())?;
    Some((group, added))
}

// The raised call above a return arrow can cover the whole usable
// middle of a short restriction. Keep the call with its own endpoint
// while giving the borrowed interval a pointer target of its own.
fn call_slots(nodes: &[Node<'_, '_>], edits: &mut Vec<Edit>) {
    let calls: Vec<_> = nodes
        .iter()
        .copied()
        .filter(|v| {
            v.has_tag_name("use")
                && v.attribute("data-rv-kind") == Some("call")
                && v.attribute("data-rv-event") == Some("pass_by_static_reference")
        })
        .collect();
    let mut lanes = std::collections::BTreeSet::new();
    if !calls.is_empty() {
        for v in nodes {
            if v.attribute("data-rv-state") != Some("revoked_privilege") {
                continue;
            }
            for line in v.children().filter(|n| n.has_tag_name("line")) {
                let (Some(x), Some(y), Some(t)) =
                    (number(line, "x1"), number(line, "y1"), number(line, "y2"))
                else {
                    continue;
                };
                if Some(x) == number(line, "x2") && t - y == 30. {
                    lanes.insert((line.attribute("data-hash"), x as i64, t as i64));
                }
            }
        }
    }
    let mut shift = |v: Node<'_, '_>, name: &str, target: i64| {
        if let Some(attr) = v.attribute_node(name) {
            edits.push((attr.range(), format!(r#"{name}="{target}""#)));
        }
    };
    for &call in &calls {
        let (Some(x), Some(y)) = (number(call, "x"), number(call, "y")) else {
            continue;
        };
        let h = call.attribute("data-hash");
        if h.is_none() || x < 26. || call.attribute("pointer-events").is_some() {
            continue;
        }
        let covers = lanes.contains(&(h, x as i64, y as i64 + 14));
        let adjacent = calls.iter().any(|&other| {
            other.attribute("data-hash") == h
                && other.attribute("pointer-events") == Some("visibleStroke")
                && number(other, "x") == Some(x)
                && number(other, "y") == Some(y - 16.)
        });
        if !covers && !adjacent {
            continue;
        }
        let at_end = nodes.iter().any(|v| {
            v.has_tag_name("circle")
                && v.attribute("data-hash") == h
                && number(*v, "cx") == Some(x)
                && number(*v, "cy") == Some(y + 14.)
                && v.attribute("data-rv-event").is_some_and(|e| {
                    e.split_whitespace()
                        .any(|s| matches!(s, "mutable_reacquire" | "static_reacquire"))
                })
        });
        let fork = nodes.iter().any(|&v| {
            v.has_tag_name("circle")
                && v.attribute("data-hash") == h
                && number(v, "cx") == Some(x)
                && number(v, "cy") == Some(y + 14.)
                && v.attribute("data-rv-event")
                    .is_some_and(|v| v.split_whitespace().any(|e| e == "branch"))
        });
        if at_end {
            // At a fork, leave the outgoing shoulder below the icon.
            shift(call, "x", x as i64 - 14);
            shift(call, "y", y as i64 + if fork { 4 } else { 14 });
        }
    }
}

// A second stand-alone call between two gutter calls can be squeezed
// against the left edge of the viewBox. Use the empty slot just inside
// the gutter only when both neighbours are independent function labels.
pub(super) fn gutter_slots(
    nodes: &[Node<'_, '_>],
    edits: &mut Vec<Edit>,
    occupied: &std::collections::BTreeSet<(i64, i64)>,
) {
    let logos: Vec<_> = nodes
        .iter()
        .copied()
        .filter(|n| {
            n.has_tag_name("text")
                && n.attribute("data-rv-kind") == Some("fn")
                && n.attribute("data-rv-event") == Some("call")
                && n.attribute("data-rv-to") == Some("")
        })
        .collect();
    for &v in &logos {
        let (Some(x), Some(y)) = (number(v, "x"), number(v, "y")) else {
            continue;
        };
        if x >= 6.
            || ![-15., 15.].iter().all(|dy| {
                logos
                    .iter()
                    .any(|n| number(*n, "x") == Some(x + 12.) && number(*n, "y") == Some(y + dy))
            })
        {
            continue;
        }
        let room = nodes.iter().all(|&n| {
            let (Some(u), Some(w)) = (number(n, "x"), number(n, "y")) else {
                return true;
            };
            (u - (x + 32.)).abs() >= 18. || (w - y).abs() >= 20.
        });
        if room {
            // The italic glyph slopes right at the cap. Its lower
            // right side needs less space beside the next label.
            let position = [x as i64 + 32, x as i64 + 30].into_iter().find(|&u| {
                occupied.iter().all(|&(a, b)| {
                    let (dx, dy) = (a - u, b - y as i64);
                    dx.abs() >= 18 || dy.abs() >= 20 || dx >= 5 && dy >= 10
                })
            });
            if let (Some(pos), Some(attr)) = (position, v.attribute_node("x")) {
                edits.push((attr.range(), format!(r#"x="{pos}""#)));
            }
        }
    }
}
