//! A guard restriction belongs to the attempted pattern. An auxiliary
//! dot on the common axis can instead land on an unrelated arm.
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use rustc_hir::{ExprKind, MatchSource, Node};

fn one<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let item = values.next()?;
    values.next().is_none().then_some(item)
}

// A filled stroke has a side on each side of the centre line. Check
// its actual coordinates before concluding that the axis is occupied.
fn touches(node: roxmltree::Node<'_, '_>, x: i64, y: i64) -> Option<()> {
    let mut points = node.attribute("points")?.split_whitespace().map(|pair| {
        let (a, b) = pair.split_once(',')?;
        Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))
    });
    let _ = points.next()??;
    let a = points.next()??;
    let b = points.next()??;
    let _ = points.next()??;
    (points.next().is_none() && a.1 == y as f64 && b.1 == y as f64 && a.0 + b.0 == 2.0 * x as f64)
        .then_some(())
}

pub(super) struct Target {
    pub hash: u64,
    pub dot: usize,
    pub end: usize,
    pub take: usize,
}

pub(super) fn target(
    tcx: TyCtxt<'_>,
    extra: &Extra<'_>,
    nodes: &[roxmltree::Node<'_, '_>],
    proofs: &[verify::Proven],
    start: &verify::Proven,
) -> Option<Target> {
    let which = start.execution.guard_attempt?;
    let Fact::Borrow {
        loan,
        usage: Some(BorrowUse::Guard { .. }),
        ..
    } = start.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(issue)) = start.domain().witness else {
        return None;
    };
    let item = extra.items.get(start.node().checked_sub(extra.first)?)?;
    let body = start.domain().body.def_index();
    if item.body != body
        || item.at != issue
        || loan.index.is_none()
        || start.capture().is_some()
        || which.branch.owner.def_id.local_def_index.as_u32() != body
        || proofs.iter().filter(|p| p.node() == start.node()).count() != 1
    {
        return None;
    }
    let Node::Expr(expr) = tcx.hir_node(which.branch) else {
        return None;
    };
    let ExprKind::Match(_, arms, MatchSource::Normal) = expr.kind else {
        return None;
    };
    let pat = arms.get(which.index)?;
    let guard = pat.guard?;
    let row = tcx.row_of(pat.pat.span).0;
    if pat.pat.span.from_expansion()
        || guard.span.from_expansion()
        || row != tcx.end_row_of(guard.span).0
        || extra.rows.get(&row) != Some(&(item.line, item.y))
    {
        return None;
    }
    // GuardCommit has already proved this exact view, true switch
    // successor, transfer and release. Require all of them at one dot.
    let branch = which.branch.local_id.as_u32();
    let (end, release, at) = one(proofs.iter().enumerate().filter_map(|(i, q)| {
        let Cue::GuardCommit {
            branch: b,
            arm,
            view,
            at,
        } = q.cue()?
        else {
            return None;
        };
        let Fact::End { loan: released, .. } = q.fact() else {
            return None;
        };
        (*b == branch
            && *arm == which.index
            && *view == issue
            && loan == released
            && q.domain().body == start.domain().body
            && q.arm().is_some())
        .then_some((i, q, *at))
    }))?;
    let dot = release.node();
    let take = one(proofs.iter().enumerate().filter_map(|(i, q)| {
        let Fact::PartTaken { part, .. } = q.fact() else {
            return None;
        };
        (q.node() == dot
            && q.cue() == release.cue()
            && q.arm() == release.arm()
            && q.domain().body == start.domain().body
            && part.id == loan.source.id
            && q.domain().witness == MarkWitness::Point(Cut::At(at)))
        .then_some(i)
    }))?;
    let MarkWitness::Edge(last, _) = release.domain().witness else {
        return None;
    };
    let node = nodes.get(dot)?;
    let MarkHandle::Dot {
        body: b,
        hash,
        leg,
        row: r,
        at: members,
        ..
    } = MarkHandle::parse(node.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let [(id, arm)] = leg.0.as_slice() else {
        return None;
    };
    if end >= take
        || b != body
        || r != row
        || id.0 != branch
        || *arm != which.index
        || ![issue, last, at].iter().all(|q| members.contains(q))
        || node.attribute("data-hash")?.parse::<u64>().ok() != Some(hash)
        // Other proofs can still be awaiting layout on the destination.
        // Require the exact site set and a unique issue of this loan.
        || members.len()!=3
        || proofs.iter().filter(|q| q.domain().body==start.domain().body &&
            matches!(q.fact(),Fact::Borrow{loan:other,..} if other.index==loan.index)).count()!=1
    {
        return None;
    }
    let header = one(nodes.iter().filter(|n| {
        n.attribute("data-rv-kind") == Some("header")
            && n.attribute("data-hash") == node.attribute("data-hash")
    }))?;
    let x = header.attribute("x")?.parse().ok()?;
    let at_axis = one(nodes.iter().filter_map(|n| {
        if !n.has_tag_name("polygon")
            || n.attribute("data-rv-kind") != Some("branch_line")
            || n.attribute("data-hash") != node.attribute("data-hash")
        {
            return None;
        }
        let MarkHandle::Stroke {
            body: b,
            hash: h,
            leg,
            end: e,
            inactive: Some(_),
            ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let [(id, k)] = leg.0.as_slice() else {
            return None;
        };
        if b != body || h != hash || id.0 != branch || e != row {
            return None;
        }
        touches(*n, x, item.y - 5)?;
        Some(*k)
    }))?;
    (at_axis != which.index && at_axis < arms.len()).then_some(Target {
        dot,
        hash,
        end,
        take,
    })
}
// A guard whose residual already has its own exit dot leaves the
// attempted pattern before the success move. Bind the existing
// restriction at that fork. Require the same loan on the two ends
// and the compiler's exact issue among the commit's member sites.
pub(super) fn residual_fork(
    proof: &verify::Proven,
    nodes: &[roxmltree::Node<'_, '_>],
    indices: &[usize],
) -> Option<usize> {
    let Fact::Borrow {
        loan,
        usage: Some(BorrowUse::Guard { .. }),
        ..
    } = proof.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(at)) = proof.domain().witness else {
        return None;
    };
    if proof.capture().is_some() || proof.expansion.is_some() {
        return None;
    }
    let which = proof.execution.guard_attempt?;
    let loan = loan.index?.to_string();
    let has_loan = |n: roxmltree::Node<'_, '_>| n.attribute("data-rv-loan") == Some(loan.as_str());
    let moved = one(indices.iter().filter_map(|&i| {
        let n = nodes[i];
        let MarkHandle::Dot {
            body, at: members, ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        (body == proof.domain().body.def_index()
            && members.contains(&at)
            && has_loan(n)
            && n.attribute("data-rv-event")?
                .split_whitespace()
                .any(|s| s == "move"))
        .then_some(n)
    }))?;
    let MarkHandle::Dot {
        leg,
        row,
        hash,
        body,
        ..
    } = MarkHandle::parse(moved.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let [(id, arm)] = leg.0.as_slice() else {
        return None;
    };
    if id.0 != which.branch.local_id.as_u32()
        || *arm != which.index
        || which.branch.owner.def_id.local_def_index.as_u32() != body
    {
        return None;
    }
    let same_place = |n: roxmltree::Node<'_, '_>| {
        let MarkHandle::Dot {
            leg,
            row: r,
            hash: h,
            body: b,
            ..
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        (r == row && h == hash && body == b).then_some(leg)
    };
    one(indices.iter().filter(|&&i| {
        let n = nodes[i];
        has_loan(n)
            && n.attribute("data-rv-event") == Some("static_reacquire owner_go_out_of_scope")
            && same_place(n).is_some_and(|other| other != leg)
    }))?;
    let y = moved.attribute("cy")?.parse::<i64>().ok()?;
    one(indices.iter().copied().filter(|&i| {
        let n = nodes[i];
        n.attribute("data-rv-event") == Some("branch")
            && same_place(n).as_ref() == Some(&leg)
            && n.attribute("cx") == moved.attribute("cx")
            && n.attribute("cy")
                .and_then(|q| q.parse::<i64>().ok())
                .is_some_and(|v| v < y)
    }))
}
