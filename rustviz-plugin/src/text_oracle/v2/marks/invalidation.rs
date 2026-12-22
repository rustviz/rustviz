//! A holder can stay initialized after Rust would reject a use of it.
//! Keep its verified explanation and the original hit target, changing
//! just the stroke at the conflict proven by the loan replay.
use super::*;
use roxmltree::Node;
use std::ops::Range;

/// Whole for `prefix`, then dashed to the end. SVG repeats the
/// *entire* array. Extend the unavailable part to the endpoint so the
/// solid prefix never repeats mid-stroke.
pub(super) fn dashes(prefix: f64, length: f64) -> Option<String> {
    let pairs = ((length - prefix) / 8.0).ceil() as usize;
    (pairs < 65536).then(|| format!("{prefix} 4{}", " 4 4".repeat(pairs)))
}

fn pattern(line: Node<'_, '_>, cut: f64) -> Option<String> {
    let point = |key| {
        line.attribute(key)?
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
    };
    let (x1, y1, x2, y2) = (point("x1")?, point("y1")?, point("x2")?, point("y2")?);
    if cut <= y1.min(y2) {
        return Some("4 4".into());
    }
    if cut >= y2 || y2 <= y1 {
        return None;
    }
    let length = (x2 - x1).hypot(y2 - y1);
    dashes(length * (cut - y1) / (y2 - y1), length)
}

/// The height from which on each stroke's place can't be used any more.
pub(super) fn cuts(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    rows: &Rows,
    registered: &Columns,
) -> BTreeMap<usize, i64> {
    let mut cuts = BTreeMap::new();
    for p in proofs {
        let Some(conflict) = &p.execution.holder_conflict else {
            continue;
        };
        let Some(&(_, base)) = rows.values().find(|(row, _)| *row == conflict.past.map_or(conflict.row, |(row, _)| row)) else {
            continue;
        };
        let y = base - 5;
        cuts.entry(p.node())
            .and_modify(|old: &mut i64| *old = (*old).min(y))
            .or_insert(y);
    }
    if !cuts.is_empty() {
        departures(nodes, proofs, registered, &mut cuts);
    }
    cuts
}

pub(super) fn changes(
    nodes: &[Node<'_, '_>],
    cuts: BTreeMap<usize, i64>,
) -> Vec<(Range<usize>, String)> {
    if cuts.is_empty() {
        return Vec::new();
    }
    let by_id = nodes
        .iter()
        .filter_map(|&n| Some((n.attribute("data-rv-id")?, n)))
        .collect::<BTreeMap<_, _>>();
    let mut changes = Vec::new();
    for (i, cut) in cuts {
        let Some(&target) = nodes.get(i) else {
            continue;
        };
        let strokes: Vec<_> = match target.tag_name().name() {
            "line" => vec![target],
            "g" => target
                .children()
                .filter(|n| n.has_tag_name("line"))
                .collect(),
            "polygon" if target.attribute("data-rv-kind") == Some("branch_line") => {
                let Some(id) = target.attribute("data-rv-id") else {
                    continue;
                };
                ["line", "side1", "side2"]
                    .iter()
                    .filter_map(|part| by_id.get(format!("{id}/{part}").as_str()).copied())
                    .collect()
            }
            _ => continue,
        };
        for stroke in strokes {
            let Some(style) = stroke.attribute_node("style") else {
                continue;
            };
            let Some(dash) = pattern(stroke, cut as f64) else {
                continue;
            };
            if style.value().contains("stroke-dasharray: none;") {
                let paint = style.value().replace(
                    "stroke-dasharray: none;",
                    &format!("stroke-dasharray: {dash};"),
                );
                changes.push((style.range(), format!(r#"style="{paint}""#)));
            }
        }
    }
    changes
}

/// A split at an early return can leave one bare final shoulder and
/// another piece of the same observed span. Match the actual parent
/// leg and destination drop site. A sibling with the same name, row,
/// or set of fallback observations is insufficient.
fn departures(
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    registered: &Columns,
    cuts: &mut BTreeMap<usize, i64>,
) {
    let exits: Vec<_> = nodes
        .iter()
        .filter(|n| n.attribute("data-rv-event") == Some("exit_path_drop"))
        .collect();
    if exits.is_empty() {
        return;
    }
    let stubs: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            n.has_tag_name("line")
                && n.attribute("data-rv-exit-stub") == Some("true")
                && n.attribute("data-rv-incoming") == Some("true")
                && n.attribute("data-rv-state") == Some("full_privilege")
        })
        .collect();
    for prior in proofs {
        let Some(conflict) = prior.execution.holder_conflict.as_deref() else {
            continue;
        };
        let Some(n) = nodes.get(prior.node()) else {
            continue;
        };
        let (Some(end), Some(leg)) = (n.attribute("data-rv-line-end"), n.attribute("data-rv-leg"))
        else {
            continue;
        };
        let Fact::Access { place, .. } = prior.fact() else {
            continue;
        };
        let Some(&cut) = cuts.get(&prior.node()) else {
            continue;
        };
        if conflict.reassigned || !end.parse::<usize>().is_ok_and(|row| row > conflict.row) {
            continue;
        }
        for &(i, stub) in &stubs {
            if stub.attribute("data-rv-line") != Some(end) {
                continue;
            }
            let Some(path) = stub.attribute("data-rv-leg") else {
                continue;
            };
            if path.rsplit_once('/').map_or("", |(parent, _)| parent) != leg {
                continue;
            }
            let Some(key) = stub.attribute("data-hash") else {
                continue;
            };
            let Some((owner, columns)) = key
                .parse::<u64>()
                .ok()
                .and_then(|hash| registered.get(&hash))
            else {
                continue;
            };
            if *owner != prior.domain().body.def_index()
                || columns.as_slice() != std::slice::from_ref(&place.id)
            {
                continue;
            }
            let Some(to) = stub.attribute("data-rv-to-site") else {
                continue;
            };
            if !exits.iter().any(|drop| {
                drop.attribute("data-hash") == Some(key)
                    && drop.attribute("data-rv-line") == Some(end)
                    && drop
                        .attribute("data-rv-site")
                        .is_some_and(|sites| sites.split_whitespace().any(|s| s == to))
            }) {
                continue;
            }
            cuts.insert(i, cut);
            // The other half is eligible only if this very observation,
            // on the same leg, is split at the take-off row. Do not walk
            // a join into a new lifetime of the binding.
            if leg.is_empty() {
                continue;
            }
            for next in proofs {
                let Some(q) = nodes.get(next.node()) else {
                    continue;
                };
                if q.attribute("data-rv-kind") == Some("branch_line")
                    && q.attribute("data-rv-state") == Some("full_privilege")
                    && q.attribute("data-rv-line") == Some(end)
                    && ["data-rv-leg", "data-rv-from-site", "data-rv-to-site"]
                        .iter()
                        .all(|&k| n.attribute(k).is_some() && q.attribute(k) == n.attribute(k))
                    && prior.domain().body == next.domain().body
                    && prior.domain().witness == next.domain().witness
                    && matches!(next.fact(),Fact::Access{access:Access::StoredValue|Access::Initialized,place:p,..}if p.id==place.id)
                {
                    cuts.entry(next.node()).or_insert(cut);
                }
            }
        }
    }
}
