//! Where each loan ends, and which column used it there last: from the borrow
//! checker alone. A loan ends behind the last instruction it is live at. A
//! column holds it if the reference went there (`carried`), and used it last if
//! something on that row does something to it.
//! (`println!("{r}")` reads `r` a few instructions before it prints.)
use super::carried::{touches, Carried};
use super::barred::{flows, live_ends, reached};
use super::states::Access;
use crate::facts::left::is_part;
use crate::facts::schema::PlaceId;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{BasicBlock, BorrowKind, Location, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

/// The end of one loan at a column that holds it. (`by`: the holder's last
/// use. `made`: where the loan starts. `held`: every column that can hold it.)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct End { pub made: Location, pub mutable: bool, pub at: Location, pub by: Location, pub holder: PlaceId, pub lender: PlaceId, pub loan: usize, pub held: BTreeSet<PlaceId> }

/// Whether one path goes from one instruction to another, without another
/// round of a loop. (`onward`: from each block to the next ones but for those.)
pub(crate) fn leads(onward: &BTreeMap<BasicBlock, Vec<BasicBlock>>, from: Location, to: Location) -> bool {
    if from.block == to.block { return from.statement_index <= to.statement_index; }
    let (mut met, mut open) = (BTreeSet::from([from.block]), vec![from.block]);
    while let Some(b) = open.pop() {
        if b == to.block { return true; }
        open.extend(onward.get(&b).into_iter().flatten().filter(|b| met.insert(**b)));
    }
    false
}

/// `column`: the column a place is in.
pub(super) fn ends<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, onward: &BTreeMap<BasicBlock, Vec<BasicBlock>>, accesses: &[Access], column: &dyn Fn(&PlaceId) -> Option<PlaceId>, row: &dyn Fn(Location) -> Option<usize>) -> Vec<End> {
    // (A guard is used last where it is dropped.)
    let drops = bwf.body.basic_blocks.iter_enumerated().filter_map(|(block, data)| match &data.terminator().kind {
        TerminatorKind::Drop { place, .. } => Some((PlaceId::new(tcx, *place), Location { block, statement_index: data.statements.len() })),
        _ => None,
    });
    let mut used: BTreeMap<usize, Vec<(PlaceId, Location)>> = BTreeMap::new();
    for (p, at) in accesses.iter().map(|a| (a.place.clone(), a.at)).chain(drops) { if let Some(r) = row(at) { used.entry(r).or_default().push((p, at)); } }
    let carried = Carried::new(tcx, &bwf.body);
    let flows = flows(bwf);
    let mut out = BTreeSet::new();
    for (loan, points) in live_ends(tcx, bwf) {
        let borrow = &bwf.borrow_set.location_map()[loan];
        let Some(lender) = column(&PlaceId::new(tcx, borrow.borrowed_place())) else { continue };
        let into = reached(&flows, borrow.region().as_usize());
        let got = carried.from(PlaceId::new(tcx, borrow.assigned_place()), &into);
        // (`timer.left` is a number: what is borrowed, `timer` holds.)
        let holder = |used: &PlaceId| (0..=used.projection.len()).rev().map(|n| PlaceId { local: used.local, projection: used.projection[..n].to_vec() })
            .find(|p| touches(&got, p) && carried.can_hold(p, &into));
        let all: BTreeSet<PlaceId> = used.values().flatten().map(|(p, _)| p).collect::<BTreeSet<_>>().into_iter().filter_map(|p| column(&holder(p)?)).filter(|h| !is_part(h, &lender) && !is_part(&lender, h)).collect();
        for at in points.into_iter().map(|p| p.0) {
            let on_row = row(at).and_then(|r| used.get(&r)).into_iter().flatten().filter(|(_, by)| *by == at || leads(onward, *by, at));
            let holders: Vec<(PlaceId, Location)> = on_row.filter_map(|(place, by)| Some((column(&holder(place)?)?, *by))).filter(|(h, _)| !is_part(h, &lender) && !is_part(&lender, h)).collect();
            for (holder, by) in &holders {
                // (The part gives it back, not the whole as well.)
                if holders.iter().any(|(part, _)| part != holder && is_part(part, holder)) { continue; }
                out.insert(End { made: borrow.reserve_location(), mutable: matches!(borrow.kind(), BorrowKind::Mut { .. }), at, by: *by, holder: holder.clone(), lender: lender.clone(), loan, held: all.clone() });
            }
        }
    }
    out.into_iter().collect()
}
