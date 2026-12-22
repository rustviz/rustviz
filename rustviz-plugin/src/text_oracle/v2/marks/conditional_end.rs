//! A release after an initializer's alternatives meet can have the
//! span of the entire initializer. Use the existing join, never the
//! earlier split above creation of the temporary.
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_hir::def_id::LocalDefId;

fn target(
    tcx: TyCtxt<'_>,
    bodies: &BTreeMap<u32, LocalDefId>,
    p: &verify::Proven,
    nodes: &[Node<'_, '_>],
    registered: &Columns,
) -> Option<(usize, bool)> {
    let Fact::End {
        possible: Some(split),
        loan,
        secondary: None,
        operand: None,
        returning: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    let n = *nodes.get(p.node())?;
    if n.attribute("data-rv-event")? != "branch"
        || p.capture().is_some()
        || p.arm().is_some()
        || !n.has_tag_name("circle")
    {
        return None;
    }
    let MarkHandle::Dot {
        body,
        hash,
        row,
        leg,
        at,
        ..
    } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let MarkWitness::Edge(last, next) = p.domain().witness else {
        return None;
    };
    if !leg.0.is_empty()
        || !at.is_empty()
        || body != p.domain().body.def_index()
        || next != last.successor_within_block()
        || split.join != format!("{:?}", last.block.start_location())
    {
        return None;
    }
    let local = loan.source.id.local;
    let def = *bodies.get(&body)?;
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, def);
    let (&issue, bd) = bwf.borrow_set.location_map().get_index(loan.index?)?;
    let span = bwf.body.source_info(issue).span.source_callsite();
    if bd.borrowed_place().local != local
        || loan.source.id.projection.is_empty()
        || !registered.get(&hash).is_some_and(|(b, ids)| {
            *b == body
                && !ids.is_empty()
                && ids
                    .iter()
                    .all(|id| id.local == local && id.projection.is_empty())
        })
        || tcx.row_of(span).0 <= row
    {
        return None;
    }
    let owner = tcx.local_def_id_to_hir_id(def).owner;
    let mut joins = tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|v| {
        let rustc_hir::Node::Expr(e) = v.node else {
            return None;
        };
        let rustc_hir::ExprKind::If(_, yes, Some(no)) = e.kind else {
            return None;
        };
        if tcx.row_of(e.span).0 != row || !(yes.span.contains(span) || no.span.contains(span)) {
            return None;
        }
        Some(tcx.end_row_of(e.span).0)
    });
    let end = joins.next()?;
    if joins.next().is_some() || end <= tcx.end_row_of(span).0 {
        return None;
    }
    let mut candidates = nodes.iter().enumerate().filter_map(|(i, z)| {
        if z.attribute("data-rv-event")? != "branch_join"
            || z.attribute("cx")? != n.attribute("cx")?
            || z.attribute("data-hash")? != n.attribute("data-hash")?
        {
            return None;
        }
        let MarkHandle::Dot {
            body: b,
            hash: h,
            row: r,
            leg: g,
            at,
            ..
        } = MarkHandle::parse(z.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        (b == body && h == hash && r == end && g == leg && at.is_empty()).then_some(i)
    });
    let dest = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    let isolated = !nodes.iter().any(|z| {
        let Some(MarkHandle::Stroke {
            body: b,
            hash: h,
            row: a,
            end: e,
            ..
        }) = z.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            return false;
        };
        b == body && h == hash && a <= row && row <= e
    });
    Some((dest, isolated))
}

pub(super) fn place(
    tcx: TyCtxt<'_>,
    bodies: &BTreeMap<u32, LocalDefId>,
    nodes: &[Node<'_, '_>],
    proofs: &mut [verify::Proven],
    registered: &Columns,
    retire: &mut BTreeSet<usize>,
) {
    for i in 0..proofs.len() {
        let old = proofs[i].node();
        let Some((dest, isolated)) = target(tcx, bodies, &proofs[i], nodes, registered) else {
            continue;
        };
        if proofs.iter().any(|p| p.node() == dest) {
            continue;
        }
        proofs[i].placed(dest);
        if isolated
            && !proofs.iter().any(|p| p.node() == old)
            && !nodes[old].has_attribute("data-rv-effect")
        {
            retire.insert(old);
        }
    }
}
