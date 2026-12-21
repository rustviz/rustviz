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
