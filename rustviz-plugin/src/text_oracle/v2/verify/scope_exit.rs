//! One named binding can have two exits on the same dot. Combine
//! their words only if the switch accounts for both and the effect
//! is identical. Both occurrences keep their original certificates.
use super::*;
mod after_question;
mod condition;
mod first_match;
mod shared_pattern;
pub(super) mod optional;
mod ordinal;
pub(in super::super) use ordinal::Part as InputWords;
pub(in super::super) use condition::{Outcome,Reading};
pub(in super::super) use condition::GuardedMove;
pub(super) use condition::component_parent;
mod hidden;
mod invocation;
pub(in super::super) use invocation::{Expansion, Part as MacroPart};
pub(in super::super) use hidden::Invocation;
mod contents;
mod questions;
pub(super) mod returning;
pub(super) use questions::name_operands;
pub(in super::super) use contents::Contents;
pub(super) use contents::explain;
pub(super) use contents::selected_field;
pub(super) use contents::owned_variant;
pub(super) use contents::{concrete_part,concrete_field};
pub(super) mod returns;
pub(in super::super) use returns::BoundReturns;

pub(super) fn storage_ends(mir: &Body<'_>, local: Local) -> BTreeSet<Location> {
    mir.basic_blocks
        .iter_enumerated()
        .filter(|(_, b)| !b.is_cleanup)
        .flat_map(|(block, b)| {
            b.statements
                .iter()
                .enumerate()
                .filter_map(move |(statement_index, s)| {
                    matches!(s.kind, StatementKind::StorageDead(l) if l == local).then_some(
                        Location {
                            block,
                            statement_index,
                        },
                    )
                })
        })
        .collect()
}

pub(super) fn direct_drops(mir: &Body<'_>, local: Local) -> BTreeSet<Location> {
    mir.basic_blocks
        .iter_enumerated()
        .filter_map(|(bb, data)| {
            if data.is_cleanup {
                return None;
            }
            let TerminatorKind::Drop {
                place,
                replace: false,
                ..
            } = data.terminator().kind
            else {
                return None;
            };
            (place.as_local() == Some(local)).then_some(mir.terminator_loc(bb))
        })
        .collect()
}

fn exit(p: &Proven) -> Option<(&Named, Location, bool)> {
    let end = checked_end(p)?;
    (templates::prefix(p).as_deref() == Some("On this path, ")).then_some(end)
}

fn checked_end(p: &Proven) -> Option<(&Named, Location, bool)> {
    if p.capture.is_some()
        || p.expansion.is_some()
        || p.both.is_some()
        || p.contrast.is_some()
        || p.departure.is_some()
        || p.approach.is_some()
        || p.execution.phrase.is_some()
        || p.execution.poll.is_some()
        || !p.execution.early_exits.is_empty()
        || !p.execution.drop_regions.is_empty()
        || p.execution.moved_string
        || p.execution.binding_case.is_some()
    {
        return None;
    }
    let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
        return None;
    };
    let (place, resource) = match p.fact() {
        Fact::Drop {
            place,
            decision: DropDecision::Direct,
            scope_resource: Some(true),
            temporary: false,
            flag: false,
            exit: None,
            leg: None,
            ..
        } => (place, true),
        Fact::StorageEnd {
            place,
            parameter: false,
            initialized: Some(true),
        } => (place, false),
        _ => return None,
    };
    place
        .id
        .projection
        .is_empty()
        .then_some((place, at, resource))
}

struct Ends<'a> {
    place: &'a Named,
    resource: bool,
    switch: Location,
    points: [Location; 2],
}

impl Ends<'_> {
    // Check the entire set, including any separately proved residual.
    // A resource needs one distinct StorageDead after each direct drop.
    fn complete(&self, mir: &Body<'_>, residual: Option<Location>) -> bool {
        self.complete_many(mir,residual.into_iter())
    }

    fn complete_many(&self,mir:&Body<'_>,mut residuals:impl Iterator<Item=Location>)->bool {
        let local = self.place.id.local;
        let ends = storage_ends(mir, local);
        let mut points = BTreeSet::from(self.points);
        if points.len()!=self.points.len() || residuals.any(|at| !points.insert(at)) {
            return false;
        }
        if !self.resource {
            return ends == points;
        }
        if direct_drops(mir, local) != points || ends.len() != points.len() {
            return false;
        }
        let mut after = BTreeSet::new();
        for at in points {
            let TerminatorKind::Drop { target, .. } = mir[at.block].terminator().kind else {
                return false;
            };
            after.insert(target.start_location());
        }
        after == ends
    }
}

fn shared_switch<'a>(mir: &Body<'_>, p: &'a Proven, q: &Proven) -> Option<Ends<'a>> {
    complementary(mir, p, q, exit)
}

fn complementary<'a>(
    mir: &Body<'_>,
    p: &'a Proven,
    q: &Proven,
    point: fn(&Proven) -> Option<(&Named, Location, bool)>,
) -> Option<Ends<'a>> {
    let (l, a, left) = point(p)?;
    let (r, b, right) = point(q)?;
    let (switch, x) = p.arm()?;
    let (other, y) = q.arm()?;
    if l != r
        || left != right
        || a == b
        || switch != other
        || x == y
        || x != x.block.start_location()
        || y != y.block.start_location()
        || mir.terminator_loc(switch.block) != switch
        || mir[switch.block].is_cleanup
        || mir[x.block].is_cleanup
        || mir[y.block].is_cleanup
    {
        return None;
    }
    let TerminatorKind::SwitchInt { targets, .. } = &mir[switch.block].terminator().kind else {
        return None;
    };
    let span = mir.source_info(a).span;
    if targets.all_targets().len() != 2
        || ![x, y]
            .iter()
            .all(|leg| targets.all_targets().contains(&leg.block))
        || span.is_dummy()
        || span.from_expansion()
        || !span.source_equal(mir.source_info(b).span)
        || !recheck::must_visit(mir, x.block, a.block)
        || !recheck::must_visit(mir, y.block, b.block)
    {
        return None;
    }
    Some(Ends {
        place: l,
        resource: left,
        switch,
        points: [a, b],
    })
}

// Preserve a stronger joint result when choosing short local
// conditions. Printing the one shared sentence still requires
// the physical pair and the same full proof after placement.
pub(super) fn joint_ends(mir: &Body<'_>, proofs: &[Proven]) -> BTreeSet<usize> {
    let mut candidates = BTreeMap::new();
    let mut paired = BTreeSet::new();
    for (i,p) in proofs.iter().enumerate() {
        if !matches!(p.fact(), Fact::StorageEnd{..} | Fact::Drop{..}) {continue}
        let Some((place,_,drop))=exit(p) else {continue};
        let Some((split,_))=p.arm() else {continue};
        if let Some(j)=candidates.insert((place.id.local,drop,split),i) {
            if shared_switch(mir,&proofs[j],p).is_some_and(|ends| ends.complete(mir, None)) {
                paired.extend([j,i]);
            }
        }
    }
    paired
}

pub(in super::super) fn pair(
    tcx: TyCtxt<'_>,
    owners: &BTreeMap<u32, rustc_hir::def_id::LocalDefId>,
    printed: &mut Vec<Proven>,
    first: usize,
) {
    let proofs=&mut printed[first..];
    let mut last = BTreeMap::new();
    for j in 0..proofs.len() {
        returns::separate(tcx, owners, &mut proofs[j]);
        let right = &proofs[j];
        let Some(i) = last.insert(right.node, j) else {
            continue;
        };
        let left = &proofs[i];
        if let Some(phrase) = returning::share_argument_boundary(left, right) {
            proofs[j].execution.phrase = Some(phrase);
            continue;
        }
        if left.domain.body != right.domain.body {
            continue;
        }
        let chain=matches!(left.cue(),Some(Cue::All(_))) && right.cue().is_none()
            && matches!((left.fact(),right.fact()),(Fact::StorageEnd{..},Fact::StorageEnd{..}));
        let ordinary=exit(left).is_some() && exit(right).is_some();
        let repeated = shared_pattern::candidate(left, right);
        if !(ordinary || chain || repeated) {continue}
        let Some(&id) = owners.get(&left.domain.body.def_index()) else {
            continue;
        };
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        if repeated {
            if let Some(phrase) = shared_pattern::pair(tcx, mir, left, right, proofs) {
                proofs[i].execution.phrase = Some(phrase);
                proofs[j].execution.phrase = Some(templates::Phrase::FirstMatchEnd);
                continue;
            }
        }
        if chain {
            if let Some(phrase)=first_match::pair(tcx,mir,left,right,proofs) {
                proofs[i].execution.phrase=Some(phrase);
                proofs[j].execution.phrase=Some(templates::Phrase::FirstMatchEnd);
                continue
            }
        }
        if !ordinary {continue}
        let Some(ends) = shared_switch(mir, left, right) else {
            continue;
        };
        let (phrase,extra) = if ends.complete(mir, None) {
            (templates::Phrase::EitherScope,Vec::new())
        } else {
            // The earlier return has its own words. Under a qualified
            // heading keep any variant detail identical on both sides.
            if left.execution.scope_contents != right.execution.scope_contents {
                continue;
            }
            let Some(phrase) = after_question::phrase(tcx, mir, &ends, left, proofs) else {
                continue;
            };
            phrase
        };
        // One sentence for two paths cannot identify only one variant.
        if left.execution.scope_contents != right.execution.scope_contents {
            proofs[j].execution.scope_contents = Some(Box::new(Contents::Unknown));
        }
        for (index,text) in extra {
            proofs[index].execution.phrase=Some(text);
        }
        proofs[i].execution.phrase = Some(phrase);
        proofs[j].execution.phrase = Some(templates::Phrase::EitherOutcome);
    }
    condition::qualify(tcx, owners, proofs);
    invocation::qualify(tcx, owners, proofs);
    ordinal::arrange(tcx,owners,printed,first);
}
