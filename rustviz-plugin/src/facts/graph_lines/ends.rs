//! Where each loan ends, and which column used it there last: from the borrow
//! checker alone. A loan ends behind the last instruction it is live at. A
//! column holds it if the loan can flow into its place's type (rustc's
//! `subset`), and used it last if something on that row does something to it.
//! (`println!("{r}")` reads `r` a few instructions before it prints.)
use super::barred::{flows, live_ends, reached};
use super::states::Access;
use crate::facts::graph::View;
use crate::facts::left::is_part;
use crate::facts::schema::PlaceId;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::visit::{PlaceContext, Visitor};
use rustc_middle::mir::{Body, Location, Place, PlaceElem};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

/// The end of one loan at a column that holds it. (`by`: the holder's last use.)
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct End { pub at: Location, pub by: Location, pub holder: PlaceId, pub lender: PlaceId, pub loan: usize }

/// Whether one instruction comes before another within a few blocks.
fn leads(bwf: &BodyWithBorrowckFacts<'_>, from: Location, to: Location) -> bool {
    if from.block == to.block { return from.statement_index <= to.statement_index; }
    let (mut met, mut open) = (BTreeSet::from([from.block]), vec![(from.block, 0)]);
    while let Some((b, n)) = open.pop() {
        if b == to.block { return true; }
        if n < 8 { open.extend(View::CheckedNormal.successors(&bwf.body, b).into_iter().filter(|b| met.insert(*b)).map(|b| (b, n + 1))); }
    }
    false
}

/// The origins in the type of each place the body names, and of what it is in.
struct Held<'a, 'tcx> { tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, held: BTreeMap<PlaceId, BTreeSet<usize>> }

impl<'tcx> Visitor<'tcx> for Held<'_, 'tcx> {
    fn visit_place(&mut self, place: &Place<'tcx>, _: PlaceContext, _: Location) {
        for (p, _) in place.as_ref().iter_projections().chain([(place.as_ref(), PlaceElem::Deref)]) {
            let origins = self.held.entry(PlaceId::new(self.tcx, p.to_place(self.tcx))).or_default();
            self.tcx.for_each_free_region(&p.ty(self.body, self.tcx).ty, |r| if r.is_var() { origins.insert(r.as_var().as_usize()); });
        }
    }
}

/// `column`: the column a place is in.
pub(super) fn ends<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, accesses: &[Access], column: &dyn Fn(&PlaceId) -> Option<PlaceId>, row: &dyn Fn(Location) -> Option<usize>) -> Vec<End> {
    let used: BTreeMap<usize, Vec<&Access>> = accesses.iter().fold(BTreeMap::new(), |mut all, a| { if let Some(r) = row(a.at) { all.entry(r).or_insert_with(Vec::new).push(a); } all });
    let mut held = Held { tcx, body: &bwf.body, held: BTreeMap::new() };
    held.visit_body(&bwf.body);
    // (`timer.left` is a number: what is borrowed, `timer` holds.)
    let holder = |used: &PlaceId, into: &BTreeSet<usize>| (0..=used.projection.len()).rev()
        .map(|n| PlaceId { local: used.local, projection: used.projection[..n].to_vec() })
        .find(|p| held.held.get(p).is_some_and(|o| !o.is_disjoint(into)));
    let flows = flows(bwf);
    let mut out = BTreeSet::new();
    for (loan, points) in live_ends(tcx, bwf) {
        let borrow = &bwf.borrow_set.location_map()[loan];
        let Some(lender) = column(&PlaceId::new(tcx, borrow.borrowed_place())) else { continue };
        let into = reached(&flows, borrow.region().as_usize());
        for at in points.into_iter().map(|p| p.0) {
            let on_row = row(at).and_then(|r| used.get(&r)).into_iter().flatten().filter(|a| a.at == at || leads(bwf, a.at, at));
            for a in on_row {
                let Some(holder) = holder(&a.place, &into).and_then(|p| column(&p)) else { continue };
                if !is_part(&holder, &lender) && !is_part(&lender, &holder) { out.insert(End { at, by: a.at, holder, lender: lender.clone(), loan }); }
            }
        }
    }
    out.into_iter().collect()
}
