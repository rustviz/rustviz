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
    let parents = std::mem::take(&mut alternatives.parents);
    let side_hits = std::mem::take(&mut alternatives.side_hits);
    alternatives.staged(nodes,registered,rows);
    let mut edits = alternatives.changes();
    edits.extend(hops);
    edits.extend(committed::changes(nodes, proofs, registered, rows));
    edits.extend(invalidation::changes(nodes, proofs, rows, registered));
    edits.extend(proofs.iter().filter_map(|p|separate_return(nodes,p)));
    let mut children = BTreeMap::new();
    for i in 0..nodes.len() {
        if !removed.contains(&i) {
            if let Some(change) = loans::exit_pair(nodes,proofs,i) {
                children.extend(change.children);
                edits.extend(change.edits);
            }
        }
    }
    for i in side_hits {
        let n = *nodes.get(i).ok_or("absent partial side")?;
        edits.extend(loans::dashed_side(xml, n).ok_or("invalid partial side")?);
        children.insert(i, 2);
    }
    for glyph in variants::scopes(xml, nodes, proofs, registered) {
        match glyph {
            variants::Glyph::Plain(i) => { removed.insert(i); }
            variants::Glyph::Resource(i,group) => {
                if let Some(edit) = offset_index_call(nodes, proofs, i) {
                    edits.push(edit);
                }
                edits.push((nodes[i].range(),group));
                children.insert(i,2);
            }
        }
    }
    if edits.is_empty()
        && mutable.is_empty()
        && parents.is_empty()
        && fields.is_empty()
        && removed.is_empty()
        && !proofs.iter().any(|p| {
            p.execution.owner_after_call.is_some()
                || p.execution.connector_loan.is_some()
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
    for p in proofs.iter().filter(|p| loans::changeable(p)) {
        if done.insert(p.node()) {
            let change = loans::entry_field(p, nodes, &by_id, registered, rows)
                .ok_or("invalid entry field")?;
            children.extend(change.children);
            edits.extend(change.edits);
        }
    }
    for (index, field) in fields {
        if done.insert(index) {
            let n = *nodes.get(index).ok_or("absent writable field")?;
            if n.attribute("data-rv-id") != Some(&field.mark) || field.cuts.is_empty() {
                return Err("invalid writable field target");
            }
            let change = loans::field_rails(index, field.body, &field.place, nodes, &by_id, registered, rows)
                .ok_or("invalid writable field")?;
            children.extend(change.children);
            edits.extend(change.edits);
        }
    }
    for p in proofs
        .iter()
        .filter(|q| q.execution.connector_loan.is_some())
    {
        if done.insert(p.node()) {
            if let Some(change) = loans::replacement(p, nodes, &by_id, &mut ids, registered, rows) {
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
            if let Some(change) = loans::exclusive_rail(index, nodes, &by_id, restored) {
                children.extend(change.children);
                edits.extend(change.edits);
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
