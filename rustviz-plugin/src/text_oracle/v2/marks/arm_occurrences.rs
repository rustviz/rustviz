//! Keep supplemental events on their own arm when its line has left
//! the column axis. Every statement sharing a dot must agree. Placement
//! consumes proven occurrences. A transfer preceding a break can use
//! the same earlier-assignment explanation as a regular exit dot.
mod assigned;
mod hop;
mod staged;
use super::*;
use crate::facts::draw_model::{BranchId, Leg};
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use rustc_utils::BodyExt;

pub(super) struct Dot<'a> {
    pub offset: usize,
    pub node: usize,
    pub body: u32,
    pub hash: Option<&'a str>,
    pub x: String,
    pub y: i64,
}

type Point = (i64, i64);

// Each hover quadrilateral is the actual strip between the two sides.
// A diagonal and a split shoulder are not a vertical arm at this cut.
fn vertical(n: roxmltree::Node<'_, '_>) -> Option<(i64, i64, i64)> {
    let mut vs = n.attribute("points")?.split_whitespace().map(|pair| {
        let (x, y) = pair.split_once(',')?;
        Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))
    });
    let (a, b, c, d) = (vs.next()??, vs.next()??, vs.next()??, vs.next()??);
    let x = (a.0 + d.0) / 2.;
    (vs.next().is_none()
        && a.0 == b.0
        && c.0 == d.0
        && a.1 == d.1
        && b.1 == c.1
        && a.1 < b.1
        && x.fract() == 0.
        && a.1.fract() == 0.
        && b.1.fract() == 0.)
        .then_some((x as i64, a.1 as i64, b.1 as i64))
}

// A staged initializer has a dashed waiting line. The renderer puts
// the exact leg on the line itself, or on the <g> holding the sides
// and the hit strip of a hollow line. The child carries the column hash.
fn strip<'a, 'b>(
    n: roxmltree::Node<'a, 'b>,
) -> Option<(roxmltree::Node<'a, 'b>, (i64, i64, i64))> {
    Some(if n.has_tag_name("polygon") {
        (n.parent_element()?, vertical(n)?)
    } else if n.has_tag_name("line") {
        let integer = |key| {
            let v = n.attribute(key)?.parse::<f64>().ok()?;
            (v.fract() == 0.).then_some(v as i64)
        };
        let x = integer("x1")?;
        if integer("x2")? != x {
            return None;
        }
        (n, (x, integer("y1")?, integer("y2")?))
    } else {
        return None;
    })
}

fn waiting(n: roxmltree::Node<'_, '_>) -> Option<(Leg, i64, i64, i64)> {
    let (group, (x, a, b)) = strip(n)?;
    if group.attribute("data-rv-prep") != Some("true")
        || group.attribute("data-rv-state") != Some("full_privilege_uninit")
        || group.attribute("data-rv-kind") != Some("line")
        || a >= b
    {
        return None;
    }
    let path = group
        .attribute("data-rv-leg")?
        .split('/')
        .map(|part| {
            let (id, index) = part.split_once('.')?;
            Some((BranchId(id.parse().ok()?), index.parse().ok()?))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((Leg(path), x, a, b))
}

fn target(
    tcx: TyCtxt<'_>,
    facts: &BodyFacts,
    nodes: &[roxmltree::Node<'_, '_>],
    p: &verify::Proven,
    dot: &Dot<'_>,
    occupied: &BTreeSet<Point>,
) -> Option<(Point, Leg)> {
    if p.domain().body.def_index() != dot.body
        || p.capture().is_some()
        || !matches!(
            p.fact(),
            Fact::End { .. }
                | Fact::Borrow { .. }
                | Fact::Consumed { .. }
                | Fact::Handoff { .. }
                | Fact::ReferentWrite { .. }
                | Fact::Result { .. }
                | Fact::StorageEnd {
                    initialized: Some(false),
                    ..
                }
        )
    {
        return None;
    }
    let at = match p.domain().witness {
        MarkWitness::Point(c) => c.at(),
        MarkWitness::Edge(a, _) => a,
        _ => return None,
    };
    let h = dot.hash?;
    let header: i64 = dot.x.parse().ok()?;
    let mut relevant = Vec::new();
    // The lanes that run in the column's own axis on this row.
    let mut central = Vec::new();
    let preparation = matches!(
        p.fact(),
        Fact::Handoff { .. } | Fact::Result { .. } | Fact::StorageEnd { .. }
    );
    for n in nodes {
        if n.attribute("data-hash") != Some(h) {
            continue;
        }
        if preparation {
            if let Some((leg, x, a, b)) = waiting(*n) {
                if a <= dot.y && dot.y <= b {
                    if (x - header).abs() < 5 {
                        central.push(leg);
                    } else {
                        relevant.push((leg, x, a, b));
                    }
                }
            }
        }
        if !n.has_tag_name("polygon") || n.attribute("data-rv-kind") != Some("branch_line") {
            continue;
        }
        let Some((x, a, b)) = vertical(*n) else {
            continue;
        };
        if dot.y < a || dot.y > b {
            continue;
        }
        // A grey lane is a path that does not run these rows. It has no
        // marks here, on the column's axis as little as beside it.
        if n.attribute("data-rv-state").is_some_and(|s| s.ends_with("_gray")) {
            continue;
        }
        let Some(MarkHandle::Stroke {
            body,
            hash,
            leg,
            inactive: None,
            ..
        }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            if (x - header).abs() < 5 {
                return None;
            }
            continue;
        };
        if (x - header).abs() < 5 {
            central.push(leg);
            continue;
        }
        if body != dot.body || Some(hash) != h.parse::<u64>().ok() {
            continue;
        }
        relevant.push((leg, x, a, b));
    }
    if relevant.is_empty() {
        return None;
    }
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
    let mir = &bwf.body;
    let mut scope = crate::facts::location_arms(tcx, mir, facts, at);
    let attempt = p.execution.guard_attempt.or_else(|| {
        crate::facts::guarded_arm_attempt(tcx, mir.location_to_hir_id(at), mir.source_info(at).span)
    });
    scope.extend(attempt);
    if let Fact::StorageEnd { .. } = p.fact() {
        // A terminating arm may have its StorageDead on the enclosing
        // brace. Its receipt identifies the predecessor that exits.
        let (a, b) = p.arm()?;
        scope.extend(facts.entered(a, Some(b)));
        scope.extend(
            facts
                .required_arms(mir)
                .remove(&at.block)
                .unwrap_or_default(),
        );
    }
    // A lane in the axis keeps the mark there, unless it is another arm of
    // a branch this event is in.
    let elsewhere = |leg: &Leg| {
        leg.0.last().is_some_and(|&(key, which)| {
            let mut own = scope.iter().filter(|arm| {
                arm.branch.owner.def_id.local_def_index.as_u32() == dot.body && arm.branch.local_id.as_u32() == key.0
            });
            let first = own.next();
            first.is_some_and(|arm| arm.index != which) && own.all(|arm| arm.index != which)
        })
    };
    if !central.iter().all(elsewhere) {
        return None;
    }
    let free = |x: i64, y: i64| {
        occupied
            .iter()
            .all(|&(u, v)| (u - x).abs() >= 12 || (v - y).abs() >= 12)
    };
    let mut choice = None;
    for (leg, x, a, b) in relevant {
        let &(key, which) = leg.0.last()?;
        let selected = |arm: &crate::facts::SourceArm| {
            arm.branch.owner.def_id.local_def_index.as_u32() == dot.body
                && arm.branch.local_id.as_u32() == key.0
                && arm.index == which
        };
        if !scope.iter().any(selected) {
            continue;
        }
        let y = if free(x, dot.y) {
            dot.y
        } else if attempt.as_ref().is_some_and(selected)
            && b == dot.y
            && a <= dot.y - 12
            && free(x, dot.y - 12)
            && occupied.contains(&(x, dot.y))
        {
            // Keep a guard's restriction above its existing commit or
            // release on the attempted pattern's incoming vertical.
            // A call symbol at the release reaches farther than the dot.
            // Use the extra space only on this same incoming segment.
            let call = nodes.iter().any(|n| {
                n.has_tag_name("use")
                    && n.attribute("data-rv-kind") == Some("call")
                    && n.attribute("data-hash") == dot.hash
                    && n.attribute("x").and_then(|v| v.parse().ok()) == Some(x)
                    && n.attribute("y").and_then(|v| v.parse().ok()) == Some(dot.y)
            });
            if call && a <= dot.y - 14 && free(x, dot.y - 14) {
                dot.y - 14
            } else {
                dot.y - 12
            }
        } else {
            continue;
        };
        let pick = ((x, y), leg);
        if choice.as_ref().is_some_and(|other| *other != pick) {
            return None;
        }
        choice = Some(pick);
    }
    choice
}

// What a closure's code does to a variable it captured is told on that
// variable's column, on rows where the variable's own line may have ended.
// The closure is written in one arm of the body around it: its dots stand on
// the lane that arm's other marks are drawn on.
fn captured(
    tcx: TyCtxt<'_>,
    facts: &CrateFacts,
    nodes: &[roxmltree::Node<'_, '_>],
    p: &verify::Proven,
    dot: &Dot<'_>,
    occupied: &BTreeSet<Point>,
) -> Option<(Point, Leg)> {
    use rustc_middle::mir::{AggregateKind, Rvalue, StatementKind};
    if p.capture()?.outer != dot.body {
        return None;
    }
    let find = |index: u32| facts.bodies.iter().find(|b| b.def_id.index.as_u32() == index);
    let outer = find(dot.body)?;
    let mut closure = find(p.domain().body.def_index())?.def_id.expect_local();
    while tcx.opt_local_parent(closure)? != outer.def_id.expect_local() {
        closure = tcx.local_parent(closure);
    }
    let mir = &crate::portable::get_body_with_borrowck_facts(tcx, outer.def_id.expect_local()).body;
    let at = mir.basic_blocks.iter_enumerated().find_map(|(block, data)| {
        let statement_index = data.statements.iter().position(|s| {
            matches!(&s.kind, StatementKind::Assign(a) if matches!(&a.1, Rvalue::Aggregate(kind, _)
                if matches!(**kind, AggregateKind::Closure(id, _) if id == closure.to_def_id())))
        })?;
        Some(Location { block, statement_index })
    })?;
    let scope = crate::facts::location_arms(tcx, mir, outer, at);
    let within = |leg: &Leg| leg.0.iter().all(|&(key, which)| scope.iter().any(|arm| {
        arm.branch.owner.def_id.local_def_index.as_u32() == dot.body
            && arm.branch.local_id.as_u32() == key.0
            && arm.index == which
    }));
    let h = dot.hash?;
    let lanes: BTreeSet<(usize, i64, Leg)> = nodes.iter()
        .filter(|n| n.attribute("data-hash") == Some(h) && n.attribute("data-rv-kind") == Some("dot"))
        .filter_map(|n| {
            let Some(MarkHandle::Dot { leg, .. }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse) else {
                return None;
            };
            (!leg.0.is_empty() && within(&leg)).then_some(())?;
            Some((leg.0.len(), n.attribute("cx")?.parse().ok()?, leg))
        }).collect();
    let (depth, x, leg) = lanes.last()?.clone();
    let alone = lanes.iter().filter(|(d, ..)| *d == depth).count() == 1;
    let free = occupied.iter().all(|&(u, v)| (u - x).abs() >= 12 || (v - dot.y).abs() >= 12);
    (alone && free).then_some(((x, dot.y), leg))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn place(
    dots: &[Dot<'_>],
    new: &mut String,
    tcx: TyCtxt<'_>,
    facts: &CrateFacts,
    nodes: &[roxmltree::Node<'_, '_>],
    proofs: &mut [verify::Proven],
    mut occupied: BTreeSet<Point>,
    rows: &Rows,
) -> Vec<(std::ops::Range<usize>, String)> {
    let mut moved = Vec::new();
    let mut edits = Vec::new();
    for d in dots {
        if let Ok(x) = d.x.parse() {
            occupied.insert((x, d.y));
        }
    }
    // Insert the positions after all decisions about which sentences
    // share a mark. Keep the original DOM order and node indices.
    for d in dots.iter().rev() {
        let choose = || {
            let f = facts
                .bodies
                .iter()
                .find(|b| b.def_id.index.as_u32() == d.body)?;
            let mut ps = proofs.iter().filter(|p| p.node() == d.node);
            let point = target(tcx, f, nodes, ps.next()?, d, &occupied)?;
            ps.all(|p| target(tcx, f, nodes, p, d, &occupied).as_ref() == Some(&point))
                .then_some(point)
        };
        // The arm is part of the placement. A consumer must be able to
        // distinguish this restriction from one on the common axis.
        let choice = choose().or_else(|| {
            let body = facts.bodies.iter().find(|b| b.def_id.index.as_u32() == d.body)?;
            let found = assigned::placement(d, tcx, body, nodes, proofs, rows, &occupied)?;
            new.push_str(&found.extension);
            found.apply(proofs);
            new.insert_str(d.offset, &found.tags);
            edits.extend(found.edits);
            Some((found.point, found.leg))
        });
        let choice = choice.or_else(|| {
            let body = facts.bodies.iter().find(|b| b.def_id.index.as_u32() == d.body)?;
            let (point, leg, rails) = staged::exit(d, tcx, body, nodes, proofs, &occupied)?;
            new.push_str(&rails);
            Some((point, leg))
        });
        let choice = choice.or_else(|| {
            let mut ps = proofs.iter().filter(|p| p.node() == d.node);
            let point = captured(tcx, facts, nodes, ps.next()?, d, &occupied)?;
            ps.all(|p| captured(tcx, facts, nodes, p, d, &occupied).as_ref() == Some(&point)).then_some(point)
        });
        let attributes = if let Some(((x, y), leg)) = choice {
            moved.push((x, y));
            occupied.insert((x, y));
            format!(r#"cx="{x}" cy="{y}" data-rv-leg="{leg}" "#)
        } else {
            format!(r#"cx="{}" cy="{}" "#, d.x, d.y)
        };
        new.insert_str(d.offset, &attributes);
    }
    staged::inputs(nodes,new);
    edits.extend(hop::changes(nodes, &moved, &occupied));
    edits
}

pub(super) struct Joint {
    pub node: usize,
    pub hash: u64,
    pub end: usize,
}

// In a nested chain the outer lane can already be carrying an earlier
// call. Put a slice reborrow immediately after the exact loan that supplies
// this call, before its success end. Neither a name nor a shared row is
// evidence that two calls use the same loan.
pub(super) fn reborrow(
    tcx: TyCtxt<'_>,
    facts: &CrateFacts,
    nodes: &[roxmltree::Node<'_, '_>],
    proofs: &[verify::Proven],
    registered: &Columns,
    position: usize,
) -> Option<Joint> {
    use rustc_middle::mir::{Rvalue, StatementKind};
    let p = &proofs[position];
    let Fact::Relay {
        mode: RelayMode::Lent { kind, deref: true },
        passed,
        argument: 1,
        ..
    } = p.fact()
    else {
        return None;
    };
    if p.capture().is_some() || p.node() < nodes.len() || p.arm().is_none() || p.cue().is_none() {
        return None;
    }
    let MarkWitness::Edge(call, _) = p.domain().witness else {
        return None;
    };
    if p.route().first() != Some(&call) {
        return None;
    }
    let mut matches = proofs.iter().enumerate().filter_map(|(index, q)| {
        let Fact::Borrow {
            loan,
            to: Some(Destination::Call { argument: 1, .. }),
            ..
        } = q.fact()
        else {
            return None;
        };
        if q.domain().body != p.domain().body
            || q.cue() != p.cue()
            || q.arm() != p.arm()
            || q.capture().is_some()
            || q.delivery() != Some(call)
            || loan.index.is_none()
            || &loan.kind != kind
        {
            return None;
        }
        let MarkWitness::Point(Cut::At(issue)) = q.domain().witness else {
            return None;
        };
        (issue.block == call.block && issue.statement_index + 1 == call.statement_index)
            .then_some((index, q.node(), loan, issue))
    });
    let (start, node, loan, issue) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let n = nodes.get(node)?;
    let MarkHandle::Dot {
        body,
        hash,
        leg,
        at,
        ..
    } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let (owner, places) = registered.get(&hash)?;
    if body != p.domain().body.def_index()
        || *owner != body
        || !places.contains(&loan.source.id)
        || !at.contains(&issue)
        || leg.0.len() < 2
        || !n.has_tag_name("circle")
    {
        return None;
    }
    let f = facts
        .bodies
        .iter()
        .find(|f| f.def_id.index.as_u32() == body)?;
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, f.def_id.expect_local());
    let mir = &bwf.body;
    let StatementKind::Assign(assign) =
        &mir[issue.block].statements.get(issue.statement_index)?.kind
    else {
        return None;
    };
    let (dest, Rvalue::Ref(_, _, src)) = &**assign else {
        return None;
    };
    // The temporary on the issuing side is the dereference input.
    // The relay's passed place is the argument of the final method,
    // after the slice reborrow. Check the two distinct MIR operands.
    let receiver = |at: Location| {
        let block = &mir[at.block];
        if at.statement_index != block.statements.len() {
            return None;
        }
        let rustc_middle::mir::TerminatorKind::Call { args, .. } = &block.terminator().kind else {
            return None;
        };
        args.first()?.node.place()
    };
    if receiver(call)? != *dest
        || PlaceId::new(tcx, receiver(p.delivery()?)?) != *passed
        || PlaceId::new(tcx, *src) != loan.source.id
    {
        return None;
    }
    let arms = crate::facts::location_arms(tcx, mir, f, issue);
    if arms.is_empty()
        || arms != crate::facts::location_arms(tcx, mir, f, call)
        || !leg.0[..leg.0.len() - 1].iter().all(|(key, i)| {
            arms.iter()
                .any(|arm| arm.branch.local_id.as_u32() == key.0 && arm.index == *i)
        })
    {
        return None;
    }
    let mut rest = proofs
        .iter()
        .enumerate()
        .skip(start + 1)
        .filter(|(_, r)| r.node() == node);
    let (end, r) = rest.next()?;
    if rest.next().is_some()
        || end >= position
        || !matches!(r.fact(),Fact::End{loan:l,..} if l==loan)
    {
        return None;
    }
    Some(Joint { node, hash, end })
}
