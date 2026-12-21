//! A call and the move which follows it may be folded into a common
//! join even though that arm breaks before the join. Reunite the loan
//! and the transfer on their proved dot, beside the earlier exit.
use super::*;
use crate::row_space::RowOf;
use roxmltree::Node;

pub(super) struct Placement {
    pub point: Point,
    pub leg: Leg,
    pub tags: String,
    pub edits: Vec<(std::ops::Range<usize>, String)>,
    pub extension: String,
    issue: usize,
    end: usize,
    handoff: usize,
    consumed: usize,
    movement: usize,
    receipt: usize,
    stored: usize,
    scope: usize,
    prior: (usize, String),
}

impl Placement {
    pub fn apply(&self, proofs: &mut [verify::Proven]) {
        let at = proofs[self.issue].node();
        let exit = proofs[self.scope].node();
        proofs[self.end].placed(at);
        proofs[self.handoff].placed(at);
        proofs[self.movement].placed(exit);
        proofs[self.movement].note_prior_transfer(self.prior.clone());
        // Only order the proofs belonging to the source, the receipt
        // and the exit. Preserve the order of every unrelated proof.
        let mut slots = [self.issue, self.end, self.consumed, self.handoff];
        let mut dest = slots;
        dest.sort_unstable();
        for (i, &position) in dest.iter().enumerate() {
            let from = slots[i];
            proofs.swap(from, position);
            for x in &mut slots[i + 1..] {
                if *x == position {
                    *x = from;
                }
            }
        }
        if self.scope < self.movement {
            proofs.swap(self.scope, self.movement);
        }
        if self.stored < self.receipt {
            proofs.swap(self.stored, self.receipt);
        }
    }
}

fn one<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let v = it.next()?;
    it.next().is_none().then_some(v)
}
fn coord(n: Node<'_, '_>, key: &str) -> Option<i64> {
    n.attribute(key)?.parse().ok()
}

pub(super) fn placement(
    d: &Dot<'_>,
    tcx: TyCtxt<'_>,
    facts: &BodyFacts,
    nodes: &[Node<'_, '_>],
    proofs: &[verify::Proven],
    rows: &Rows,
    occupied: &BTreeSet<Point>,
) -> Option<Placement> {
    let mut same_dot = proofs
        .iter()
        .enumerate()
        .filter(|(_, p)| p.node() == d.node);
    let (a, p) = same_dot.next()?;
    let (b, _) = same_dot.next()?;
    if same_dot.next().is_some() {
        return None;
    }
    let (issue, consumed) = if matches!(p.fact(), Fact::Borrow { .. }) {
        (a, b)
    } else {
        (b, a)
    };
    let take = &proofs[consumed];
    let borrow = &proofs[issue];
    let Fact::Consumed {
        source,
        replaced: false,
        mutable: false,
        ..
    } = take.fact()
    else {
        return None;
    };
    let Fact::Borrow {
        loan,
        to: Some(Destination::Call { .. }),
        ..
    } = borrow.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(read)) = take.domain().witness else {
        return None;
    };
    if loan.kind != LoanKind::Shared
        || !source.id.contains(&loan.source.id)
        || !source.id.projection.is_empty()
        || take.domain().body.def_index() != d.body
    {
        return None;
    }
    let edge = take.arm()?;
    let same = |r: &verify::Proven| {
        r.domain().body == take.domain().body
            && r.arm() == Some(edge)
            && r.cue() == take.cue()
            && r.capture().is_none()
            && r.expansion.is_none()
    };
    if take.cue().is_none() || !same(borrow) || !same(take) {
        return None;
    }
    let (end, release) = one(proofs
        .iter()
        .enumerate()
        .filter(|(_, r)| same(r) && matches!(r.fact(), Fact::End { loan: l, .. } if l == loan)))?;
    let MarkWitness::Edge(call, after) = release.domain().witness else {
        return None;
    };
    let [start, used] = borrow.route() else {
        return None;
    };
    if after.block != read.block || after.statement_index > read.statement_index {
        return None;
    }
    let joint = release.node();
    let on_joint = |r: &verify::Proven| {
        r.node() == joint && same(r) && r.domain().witness == take.domain().witness
    };
    let (movement, mv) = one(proofs.iter().enumerate().filter(|(_, r)| {
        on_joint(r)
            && matches!(r.fact(), Fact::Move {
            source: from, to: Destination::Unspecified, ..
        } if from.id == source.id)
    }))?;
    let (handoff, transfer) = one(proofs
        .iter()
        .enumerate()
        .filter(|(_, r)| on_joint(r) && matches!(r.fact(), Fact::Handoff { .. })))?;
    let [r, store] = transfer.route() else {
        return None;
    };
    let Fact::Handoff { delivery: link } = transfer.fact() else {
        return None;
    };
    let Recipient::Binding { dest, .. } = &link.destination else {
        return None;
    };
    let (scope, dead) = one(proofs.iter().enumerate().filter(|(_, r)| {
        same(r)
            && r.execution.jump_origin.is_some()
            && matches!(r.fact(), Fact::StorageEnd { place, .. } if place.id == source.id)
    }))?;
    let jump = dead.execution.jump_origin?;
    let MarkWitness::Point(Cut::At(stop)) = dead.domain().witness else {
        return None;
    };
    if *r != read
        || link.read != read
        || !link.source_side
        || link.mode != Pass::Move
        || link.input.as_ref() != Some(&source.id)
        || !dest.id.projection.is_empty()
        || proofs.iter().filter(|r| r.node() == joint).count() != 3
        || proofs.iter().filter(|r| r.node() == dead.node()).count() != 1
    {
        return None;
    }
    // On this assignment the destination is empty. Its exact refill
    // proof rules out a live replacement destructor before the receipt.
    let (stored, write) = one(proofs.iter().enumerate().filter(|(_, p)| {
        same(p)
            && p.domain().witness == MarkWitness::Point(Cut::At(*store))
            && p.execution.refill.as_ref().is_some_and(|r| r.2 == dest.id)
            && matches!(p.fact(), Fact::Store { dest: x, .. } if x.id == dest.id)
    }))?;
    let receipt = one(proofs.iter().enumerate().filter_map(|(i, r)| {
        let Fact::Handoff { delivery: to } = r.fact() else {
            return None;
        };
        (r.node() == write.node()
            && same(r)
            && r.domain().witness == write.domain().witness
            && !to.source_side
            && to.read == *store
            && to.mode == Pass::Move
            && to.destination == link.destination
            && r.route() == transfer.route())
        .then_some(i)
    }))?;
    if proofs.iter().filter(|r| r.node() == write.node()).count() != 2 {
        return None;
    }
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
    let mir = &bwf.body;
    let dom = mir.basic_blocks.dominators();
    if ![*start, *used, call, after, read, *store, jump, stop]
        .windows(2)
        .all(|q| q[0] == q[1] || q[0].dominates(q[1], dom))
    {
        return None;
    }
    let at = |p| {
        let span = mir.source_info(p).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let row = tcx.row_of(span).0;
        (tcx.end_row_of(span).0 == row)
            .then(|| rows.get(&row).copied())
            .flatten()
    };
    let (line, y) = at(read)?;
    if y - 5 != d.y
        || ![*start, *used, call, *store]
            .iter()
            .all(|&p| at(p) == Some((line, y)))
    {
        return None;
    }
    let (exit_line, exit_y) = at(jump)?;
    let prior = mv.transfer_before(proofs, tcx, mir, rows, exit_line)?;
    if prior.0 != line || prior.1 != dest.name {
        return None;
    }
    let later = *nodes.get(joint)?;
    let exit = *nodes.get(dead.node())?;
    let arm = facts.entered(edge.0, Some(edge.1))?;
    let (fork, top) = at(edge.0)?;
    let leg = exit_leg(d, exit, later, exit_y, arm)?;
    let hash = d.hash?;
    let h = hash.parse().ok()?;
    let base = d.x.parse::<i64>().ok()?;
    let x = coord(exit, "cx")?;
    let upper = top - 5;
    let first = one(nodes.iter().filter(|n| {
        n.attribute("data-hash") == Some(hash)
            && n.attribute("data-rv-kind") == Some("dot")
            && n.attribute("data-rv-event")
                .is_some_and(|s| s.split_whitespace().any(|v| v == "branch"))
            && n.attribute("data-rv-line").and_then(|v| v.parse().ok()) == Some(fork)
    }))?;
    let join = later.attribute("data-rv-line")?.parse().ok()?;
    if coord(*first, "cx")? != base
        || coord(*first, "cy")? != upper
        || d.y - upper < 20
        || occupied
            .iter()
            .any(|&(u, v)| (u - x).abs() < 12 && v > upper && v < d.y + 12)
        || !missing_lane(nodes, d.body, h, &leg, fork, join)
    {
        return None;
    }
    // The model groups these two effects and the join in one handle.
    // Retain the model handle and all sites on the anchor. Relocate
    // the displayed effects only when they are precisely this release
    // and this move. Neither proof can be taken from the bypass.
    if later.attribute("data-rv-event")? != "static_reacquire move branch_join" {
        return None;
    }
    let id = loan.index?;
    let effects = later.attribute_node("data-rv-effect")?;
    let label = later.attribute_node("data-rv-loan")?;
    if effects.value()
        != format!(
            "BorrowEnd@{call:?}~{after:?}/loan{id} Move@{read:?}/{:?}",
            source.id.local
        )
        || label.value() != id.to_string()
    {
        return None;
    }
    let tags = format!(
        r#"data-rv-effect="{}" data-rv-loan="{id}" "#,
        escape(effects.value())
    );
    let edits = vec![
        (
            later.attribute_node("data-rv-event")?.range(),
            r#"data-rv-event="branch_join""#.to_string(),
        ),
        (effects.range(), String::new()),
        (label.range(), String::new()),
    ];
    let extension = rails(h, base, upper, x, d.y);
    Some(Placement {
        point: (x, d.y),
        tags,
        edits,
        leg,
        extension,
        receipt,
        stored,
        issue,
        end,
        handoff,
        consumed,
        movement,
        scope,
        prior,
    })
}

// The existing exit dot must belong to the exact branch headed by
// this switch. A bare fork and a nearby scope end alone are insufficient.
fn exit_leg(
    d: &Dot<'_>,
    exit: Node<'_, '_>,
    later: Node<'_, '_>,
    exit_y: i64,
    arm: crate::facts::SourceArm,
) -> Option<Leg> {
    let hash = d.hash?;
    let MarkHandle::Dot {
        body, hash: h, leg, ..
    } = MarkHandle::parse(exit.attribute("data-rv-mark")?)?
    else {
        return None;
    };
    let [(key, which)] = leg.0.as_slice() else {
        return None;
    };
    let base = d.x.parse::<i64>().ok()?;
    if body != d.body
        || hash.parse::<u64>().ok()? != h
        || arm.branch.local_id.as_u32() != key.0
        || arm.index != *which
        || arm.branch.owner.def_id.local_def_index.as_u32() != d.body
        || coord(exit, "cy")? != exit_y - 5
        || exit.attribute("data-rv-event")? != "exit_path_scope_end"
        || later.attribute("data-hash")? != hash
        || coord(later, "cx")? != base
        || coord(later, "cy")? <= exit_y - 5
        || (base - coord(exit, "cx")?).abs() < 12
    {
        return None;
    }
    Some(leg)
}

// Only extend the existing fork when the bypass runs all the way to
// the join and there is no paint for this column on the exiting arm.
fn missing_lane(
    nodes: &[Node<'_, '_>],
    owner: u32,
    h: u64,
    exit: &Leg,
    fork: usize,
    join: usize,
) -> bool {
    let mut bypass = false;
    for n in nodes {
        let Some(MarkHandle::Stroke {
            body,
            hash,
            leg,
            row,
            end,
            inactive,
            ..
        }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse)
        else {
            continue;
        };
        if body != owner || hash != h || row >= join || end <= fork {
            continue;
        }
        if leg.0.starts_with(&exit.0) || leg.0.is_empty() {
            return false;
        }
        if let [(id, _)] = leg.0.as_slice() {
            bypass |= *id == exit.0[0].0 && row == fork && end == join && inactive.is_some();
        }
    }
    bypass
}

// Construct the two sides of the existing hollow line. The bend is a
// miter so the rails keep their separation through the turn. End under
// the rim of the consuming dot. There is no active line below that dot.
fn rails(hash: u64, base: i64, top: i64, x: i64, y: i64) -> String {
    let dx = (x - base) as f64;
    let len = dx.hypot(10.);
    let slope = dx / len;
    let rise = 10. / len;
    let mut d = String::new();
    for side in [-1.75, 1.75] {
        let sx = base as f64 + 4.5 * slope + side * rise;
        let sy = top as f64 + 4.5 * rise - side * slope;
        let corner = top as f64 + 10. - side * slope / (1. + rise);
        write!(
            d,
            "M {sx} {sy} L {} {corner} V {} ",
            x as f64 + side,
            y as f64 - 4.5
        )
        .unwrap();
    }
    format!(
        r#"<path class="hollow" data-hash="{hash}" d="{d}" style="pointer-events: none; fill: none; stroke-dasharray: none;"/>"#
    )
}
