//! A whole-enum Drop is not sufficient for the resource notch.
//! A known empty variant still has a scope end and a pointer target.
use super::*;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use verify::scope_exit::Contents;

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

fn resource(xml: &str, n: Node<'_, '_>) -> Option<String> {
    if n.tag_name().name() != "circle"
        || n.attribute("r")? != "5"
        || n.has_children()
        || !n
            .attribute("data-rv-event")?
            .split_whitespace()
            .any(|e| e == "owner_go_out_of_scope")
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

pub(super) fn scopes(
    xml: &str,
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    columns: &Columns,
) -> Vec<Glyph> {
    // Index every drop on the target first. Never remove a notch for
    // the empty alternative of a dot that also drops a resource.
    let mut drops = BTreeMap::<usize, Vec<_>>::new();
    for p in proofs {
        if matches!(p.fact(), Fact::Drop { .. }) {
            drops.entry(p.node()).or_default().push(p);
        }
    }
    drops
        .into_iter()
        .filter_map(|(i, group)| {
            if let Some(glyph) = decomposed(xml, nodes, i, &group, columns) {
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
        })
        .collect()
}
