//! Direct reference values in MIR storage. A loan in an origin is a
//! borrow-checking restriction. It does not identify the reference in a
//! field when the field and its siblings share that origin.

use super::body::decl_place_ty;
use super::holder_path::HolderPath;
use super::places::place_under;
use super::repoints::{Incoming, IncomingStores};
use super::schema::{EndPlace, HolderEndProof, Occurrence};
use rustc_abi::FieldIdx;
use rustc_middle::mir::{AggregateKind, Body, Location, Place, ProjectionElem, Rvalue, StatementKind};
use rustc_middle::ty::{Ty, TyCtxt, TyKind};
use rustc_data_structures::fx::FxHashMap;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

/// The installed value and the occurrence that installed it. Two writes
/// of the same reference have different occurrences.
pub(super) struct Installation<'tcx> {
    pub place: Place<'tcx>,
    pub occurrence: Occurrence,
    pub complete: bool,
    pub retained: BTreeMap<usize, bool>,
    pub loans: BTreeSet<usize>,
}

#[derive(Default)]
pub(super) struct Origins<'tcx> {
    pub loans: BTreeSet<usize>,
    pub retained: BTreeMap<usize, bool>,
    pub unknown: bool,
    pub through_swap: bool,
    /// At least one path does not initialize this slot.
    may_be_absent: bool,
    /// An actual reference was issued with no pictured lender, such as
    /// a reference made through a raw pointer.
    pub unpictured: bool,
    /// A call can carry loans through its result as far as borrowck is
    /// concerned. Its signature alone does not prove its returned value.
    pub calls: Vec<(Location, Place<'tcx>)>,
}

/// An inserted reborrow can preserve a restriction. When it is lowered
/// through a temporary, the drawn slot can also represent the staged source.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Path {
    Value,
    NamedReborrow,
    StagedReborrow,
}

impl<'tcx> Origins<'tcx> {
    /// A direct reference slot has one value regardless of the incoming path.
    pub fn definite_loan(&self) -> Option<usize> {
        (!self.unknown && !self.may_be_absent && !self.unpictured
            && self.calls.is_empty() && self.loans.len() == 1)
            .then(|| self.loans.first().copied()).flatten()
    }

    pub fn definite_call(&self) -> Option<(Location, Place<'tcx>)> {
        let [call] = self.calls.as_slice() else { return None };
        (!self.unknown && !self.may_be_absent && !self.unpictured && self.loans.is_empty()).then_some(*call)
    }

    fn record(&mut self, id: usize, path: Path) {
        match path {
            Path::Value => {
                self.loans.insert(id);
            }
            Path::NamedReborrow | Path::StagedReborrow => {
                *self.retained.entry(id).or_default() |= path == Path::StagedReborrow;
            }
        }
    }
}

/// `before`, by the slot and the definitions that reach the point.
type Known<'tcx> = FxHashMap<(Place<'tcx>, *const Incoming), (Rc<Incoming>, Rc<Origins<'tcx>>)>;

pub(super) struct DirectHolders<'a, 'tcx> {
    pub stores: &'a IncomingStores<'a, 'tcx>,
    pub paths: &'a HolderPath<'a, 'tcx>,
    pub tracked: usize,
    /// Tracked borrows, untracked borrows/constants, and caller references.
    /// An aggregate can issue several constant loans at one instruction.
    pub issues: BTreeMap<Option<Location>, Vec<(Place<'tcx>, usize)>>,
    /// Per place, `shape`: every row asks for the same.
    pub shapes: std::cell::RefCell<FxHashMap<Place<'tcx>, Rc<(Vec<Place<'tcx>>, bool)>>>,
    pub known: std::cell::RefCell<Known<'tcx>>,
}

pub(super) fn element<'tcx>(tcx: TyCtxt<'tcx>, place: Place<'tcx>, offset: u64, len: u64) -> Place<'tcx> {
    tcx.mk_place_elem(place, ProjectionElem::ConstantIndex { offset, min_length: len, from_end: false })
}

/// The place written by an aggregate operand. A union's active field
/// cannot be treated as one member of a tree of disjoint storage slots.
pub(super) fn operand_place<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    place: Place<'tcx>,
    kind: &AggregateKind<'tcx>,
    f: FieldIdx,
) -> Option<Place<'tcx>> {
    let ty = decl_place_ty(tcx, body, place);
    match (kind, ty.kind()) {
        (AggregateKind::Tuple, TyKind::Tuple(tys)) => Some(tcx.mk_place_field(place, f, *tys.get(f.index())?)),
        (AggregateKind::Adt(_, variant, ..), TyKind::Adt(def, args)) if !def.is_union() => {
            let v = def.variant(*variant);
            let base = if def.is_enum() { tcx.mk_place_downcast(place, *def, *variant) } else { place };
            Some(tcx.mk_place_field(base, f, crate::facts::type_parts::field_ty(tcx, body, v.fields.get(f)?, args)))
        }
        (AggregateKind::Array(_), TyKind::Array(_, len)) => {
            Some(element(tcx, place, f.index() as u64, len.try_to_target_usize(tcx)?))
        }
        _ => None,
    }
}

/// The most reference slots of one value that are followed one by one.
pub(super) const MAX_SLOTS: usize = 512;

/// Whether a type has a reference among its parts. Each distinct type is
/// looked at once, however often it occurs.
#[derive(Default)]
pub(super) struct HoldsReference<'tcx>(HashMap<Ty<'tcx>, bool>);

impl<'tcx> HoldsReference<'tcx> {
    pub(super) fn any(&mut self, tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ty: Ty<'tcx>) -> bool {
        if let Some(&known) = self.0.get(&ty) {
            return known;
        }
        let mut looked = Vec::new();
        let found = super::type_parts::find(ty, |part, parts| {
            looked.push(part);
            match part.kind() {
                _ if part.is_ref() => return Some(true),
                _ if self.0.contains_key(&part) => return self.0.get(&part).copied(),
                TyKind::Tuple(fields) => parts.extend(fields.iter()),
                TyKind::Adt(def, args) if !def.is_union() && !def.is_box() =>
                    parts.extend(def.all_fields().map(|f| super::type_parts::field_ty(tcx, body, f, args))),
                TyKind::Closure(_, args) => parts.extend(args.as_closure().upvar_tys().iter()),
                TyKind::Array(t, _) => parts.push(*t),
                _ => {}
            }
            None
        });
        if !found {
            // (Nothing below `ty` has one either.)
            self.0.extend(looked.into_iter().map(|t| (t, false)));
        }
        self.0.insert(ty, found);
        found
    }
}

/// Visit the reference slots of a value stored as an aggregate. Arrays
/// only need slots constructed or selected in this MIR body. In particular a
/// repeat expression can have a very large length and only one operand.
///
/// A small declaration can name more parts than memory holds
/// (`S32<S32<S32<..>>>`, 32 fields each: 32^n), and rustc keeps every place
/// made. So a part with no reference in its type is skipped whole, and a
/// value with more than `MAX_SLOTS` slots is treated as one: it lists none,
/// like an array whose elements this body never picks out.
pub(super) fn reference_slots<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    place: Place<'tcx>,
    offsets: &BTreeMap<u64, BTreeSet<u64>>,
    out: &mut Vec<Place<'tcx>>,
) {
    fn visit<'tcx>(
        tcx: TyCtxt<'tcx>,
        body: &Body<'tcx>,
        place: Place<'tcx>,
        ty: Ty<'tcx>,
        offsets: &BTreeMap<u64, BTreeSet<u64>>,
        parents: &mut Vec<Ty<'tcx>>,
        holds: &mut HoldsReference<'tcx>,
        out: &mut Vec<Place<'tcx>>,
    ) {
        if out.len() > MAX_SLOTS {
            return;
        }
        if ty.is_ref() {
            out.push(place);
            return;
        }
        if parents.contains(&ty) || !holds.any(tcx, body, ty) {
            return;
        }
        parents.push(ty);
        match ty.kind() {
            TyKind::Tuple(fields) => {
                for (f, ty) in fields.iter().enumerate() {
                    visit(tcx, body, tcx.mk_place_field(place, FieldIdx::from_usize(f), ty), ty, offsets, parents, holds, out);
                }
            }
            TyKind::Adt(def, args) if !def.is_union() && !def.is_box() => {
                for (v, variant) in def.variants().iter_enumerated() {
                    let base = if def.is_enum() { tcx.mk_place_downcast(place, *def, v) } else { place };
                    for (f, field) in variant.fields.iter_enumerated() {
                        let ty = crate::facts::type_parts::field_ty(tcx, body, field, args);
                        visit(tcx, body, tcx.mk_place_field(base, f, ty), ty, offsets, parents, holds, out);
                    }
                }
            }
            TyKind::Array(ty, len) => {
                if let Some(len) = len.try_to_target_usize(tcx) {
                    for &offset in offsets.get(&len).into_iter().flatten() {
                        visit(tcx, body, element(tcx, place, offset, len), *ty, offsets, parents, holds, out);
                    }
                }
            }
            _ => {}
        }
        parents.pop();
    }
    let mut slots = Vec::new();
    visit(tcx, body, place, decl_place_ty(tcx, body, place), offsets, &mut Vec::new(), &mut HoldsReference::default(), &mut slots);
    if slots.len() <= MAX_SLOTS {
        out.append(&mut slots);
    }
}

impl<'tcx> DirectHolders<'_, 'tcx> {
    fn issue(&self, at: Option<Location>, slot: Place<'tcx>) -> Option<usize> {
        self.issues
            .get(&at)?
            .iter()
            .find_map(|&(p, id)| (p.projection.len() == slot.projection.len() && place_under(slot, p)).then_some(id))
    }

    /// Read the reference immediately before an instruction. Follow
    /// each reaching value through copies/moves, including operands of
    /// whole-aggregate stores. Stop at calls and indirect writes.
    pub fn before(&self, at: Location, place: Place<'tcx>) -> Rc<Origins<'tcx>> {
        let resolve = || Rc::new(self.resolve(vec![(at, place, None, Path::Value)]));
        let Some(slot) = self.stores.slot_before(at, place) else { return resolve() };
        // It is the same wherever the same definitions reach. (Those are one
        // value then, kept here so that no other takes its address.)
        let definitions = self.stores.definitions(at, slot);
        let known = self.known.borrow().get(&(slot, Rc::as_ptr(&definitions))).map(|k| k.1.clone());
        known.unwrap_or_else(|| {
            let origins = resolve();
            // (One made for this answer has no neighbours.)
            if Rc::strong_count(&definitions) == 1 { return origins; }
            self.known.borrow_mut().insert((slot, Rc::as_ptr(&definitions)), (definitions, origins.clone()));
            origins
        })
    }

    pub fn installed(&self, at: Location, place: Place<'tcx>) -> Origins<'tcx> {
        self.resolve(vec![(at, place, Some(Occurrence { at, exit: None, successor: None }), Path::Value)])
    }

    pub fn reaching(&self, sites: &[Occurrence], place: Place<'tcx>) -> Origins<'tcx> {
        self.resolve(sites.iter().map(|&site| (site.at, place, Some(site), Path::Value)).collect())
    }

    /// Whole-referent reborrows in aggregate contents may name a reference
    /// local whose scope has already ended. Follow that exact MIR operand to
    /// its reaching values, without treating region ancestors as provenance.
    fn content_origins(&self, ids: &BTreeSet<usize>, active: &mut BTreeSet<usize>) -> Option<BTreeSet<usize>> {
        let mut out = BTreeSet::new();
        for &id in ids {
            if !active.insert(id) { return None; }
            let issue = self.issues.iter().find_map(|(at, loans)| loans.iter().any(|(_, loan)| *loan == id).then_some(*at)).flatten();
            let borrowed = issue.and_then(|at| self.stores.body[at.block].statements.get(at.statement_index))
                .and_then(|statement| match &statement.kind {
                    StatementKind::Assign(pair) => match pair.1 { Rvalue::Ref(_, _, place) => Some(place), _ => None },
                    _ => None,
                });
            let base = borrowed.filter(|p| p.projection.last() == Some(&ProjectionElem::Deref))
                .map(|p| Place { local: p.local, projection: self.stores.tcx.mk_place_elems(&p.projection[..p.projection.len() - 1]) })
                .filter(|p| p.ty(self.stores.body, self.stores.tcx).ty.is_ref());
            if let Some((at, base)) = issue.zip(base) {
                let source = self.before(at, base);
                if source.unknown || source.unpictured || source.may_be_absent || !source.calls.is_empty() || source.loans.is_empty() {
                    return None;
                }
                out.extend(self.content_origins(&source.loans, active)?);
            } else { out.insert(id); }
            active.remove(&id);
        }
        Some(out)
    }

    /// The reference slots of a place, and whether its type shows them all.
    fn shape(&self, place: Place<'tcx>, offsets: &BTreeMap<u64, BTreeSet<u64>>) -> (Vec<Place<'tcx>>, bool) {
        let mut slots = Vec::new();
        reference_slots(self.stores.tcx, self.stores.body, place, offsets, &mut slots);
        fn transparent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ty: Ty<'tcx>, seen: &mut Vec<Ty<'tcx>>, passed: &mut HashSet<Ty<'tcx>>) -> bool {
            // (The first part that isn't ends the walk: a type looked at before passed.)
            if passed.contains(&ty) { return true; }
            if seen.contains(&ty) { return false; }
            seen.push(ty);
            let result = match ty.kind() {
                TyKind::Ref(..) => true,
                TyKind::Tuple(fields) => fields.iter().all(|t| transparent(tcx, body, t, seen, passed)),
                TyKind::Array(t, _) => transparent(tcx, body, *t, seen, passed),
                TyKind::Adt(def, args) if !def.is_union() && !def.is_box() =>
                    def.all_fields().all(|f| transparent(tcx, body, super::type_parts::field_ty(tcx, body, f, args), seen, passed)),
                TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) => true,
                _ => false,
            };
            seen.pop();
            if result { passed.insert(ty); }
            result
        }
        let seen = !slots.is_empty()
            && transparent(self.stores.tcx, self.stores.body, place.ty(self.stores.body, self.stores.tcx).ty, &mut Vec::new(), &mut HashSet::new());
        (slots, seen)
    }

    /// Contents at the same MIR boundaries used for the row state. Every
    /// reference slot must be explained; opaque calls retain only constraints.
    pub(super) fn occupancy(&self, boundaries: &[(Location, bool)], place: Place<'tcx>,
        offsets: &BTreeMap<u64, BTreeSet<u64>>, restrictions: BTreeSet<usize>) -> super::semantics::Occupancy {
        use super::semantics::Occupancy;
        let known = self.shapes.borrow().get(&place).cloned();
        let shape = known.unwrap_or_else(|| {
            let shape = Rc::new(self.shape(place, offsets));
            self.shapes.borrow_mut().insert(place, shape.clone());
            shape
        });
        let (slots, transparent) = &*shape;
        let mut complete = !slots.is_empty() && !boundaries.is_empty() && *transparent;
        let mut definite = complete;
        let mut loans = BTreeSet::new();
        for &slot in slots {
            let mut same = None;
            for &(at, after) in boundaries {
                // A completed terminator is observed on its normal successor.
                let next = if after && at == self.stores.body.terminator_loc(at.block) {
                    match self.stores.body[at.block].terminator().kind {
                        rustc_middle::mir::TerminatorKind::Call { target: Some(bb), .. } => bb.start_location(),
                        _ => at,
                    }
                } else { Location { statement_index: at.statement_index + usize::from(after), ..at } };
                let origins = self.before(next, slot);
                complete &= !origins.unknown && !origins.unpictured && origins.calls.is_empty();
                let one = origins.definite_loan();
                definite &= one.is_some() && same.is_none_or(|old| Some(old) == one);
                same = one;
                loans.extend(origins.loans.iter().copied());
            }
        }
        if complete && !place.ty(self.stores.body, self.stores.tcx).ty.is_ref() {
            let mut contents = BTreeSet::new();
            for id in &loans {
                match self.content_origins(&BTreeSet::from([*id]), &mut BTreeSet::new()) {
                    Some(origins) => {
                        // One stored reference can reach more than one lender.
                        // Those are alternatives, not simultaneous contents.
                        definite &= origins.len() == 1;
                        contents.extend(origins);
                    }
                    None => complete = false,
                }
            }
            if complete { loans = contents; }
        }
        if complete && loans.is_empty() { Occupancy::Empty }
        else if complete && definite { Occupancy::Definite(loans) }
        else if complete { Occupancy::Alternatives(loans) }
        else if !restrictions.is_empty() { Occupancy::RegionRestrictionOnly(restrictions) }
        else { Occupancy::Unknown }
    }

    pub(super) fn end_proofs(&self, input: Location, slot: Place<'tcx>, name: &str, loan: usize,
        proofs: &mut BTreeSet<HolderEndProof>) {
        let tcx = self.stores.tcx;
        let Some(slot) = self.stores.slot_before(input, slot) else { return };
        if !decl_place_ty(tcx, self.stores.body, slot).is_ref() { return; }
        let definitions = self.stores.definitions(input, slot);
        let place = EndPlace::new(tcx, slot, name.to_owned());
        if definitions.argument && self.issue(None, slot) == Some(loan) {
            proofs.insert(HolderEndProof { slot: place.clone(), input, definition: None, retains: false });
        }
        for &definition in &definitions.sites {
            let origin = self.reaching(&[definition], slot);
            let holds = origin.definite_loan() == Some(loan);
            let retains = origin.retained.contains_key(&loan);
            if holds || retains {
                proofs.insert(HolderEndProof { slot: place.clone(), input, definition: Some(definition), retains: !holds });
            }
        }
    }

    fn resolve(&self, mut work: Vec<(Location, Place<'tcx>, Option<Occurrence>, Path)>) -> Origins<'tcx> {
        let IncomingStores { tcx, body, .. } = *self.stores;
        let mut out = Origins::default();
        let mut seen = HashSet::new();
        while let Some((at, slot, site, path)) = work.pop() {
            crate::work::work(crate::work::Work::Origin, 1);
            let value_path = path == Path::Value;
            let Some(slot) = self.stores.slot_before(at, slot) else {
                out.unknown |= value_path;
                continue;
            };
            if !seen.insert((at, slot, site, path)) {
                continue;
            }
            let Some(site) = site else {
                let incoming = self.stores.definitions(at, slot);
                out.unknown |= incoming.unknown && value_path;
                out.may_be_absent |= incoming.uninitialized && value_path;
                if incoming.argument {
                    if let Some(id) = self.issue(None, slot) {
                        out.record(id, path);
                    } else {
                        out.unknown |= value_path;
                    }
                }
                work.extend(incoming.sites.iter().map(|&site| (site.at, slot, Some(site), path)));
                continue;
            };
            if let Some(next) = site.successor {
                if let Some(source) = self.stores.write_source(at, slot) {
                    // (A swap's or a replace's store: the other slot's value
                    // before the call, or the argument.)
                    out.through_swap = true;
                    match source {
                        Some(source) => work.push((at, source, None, path)),
                        None => out.unknown |= value_path,
                    }
                    continue;
                }
                if !value_path {
                    continue;
                }
                // (lfS: a std deref coercion's result, `Two { a: &s1 }`
                // with a `&str` field: it holds what its argument holds.)
                if slot.projection.is_empty() {
                    if let Some(source) = std_deref_argument(tcx, body, at) {
                        work.push((at, source, None, path));
                        continue;
                    }
                }
                // For variant results, keep the borrowck candidates used
                // by the call/variant renderer. They do not prove a lender.
                if slot.projection.is_empty()
                    || slot.projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..)))
                {
                    out.calls.push((next, slot));
                } else {
                    out.unknown = true;
                }
                continue;
            }
            let StatementKind::Assign(pair) = &body[at.block].statements[at.statement_index].kind else { continue };
            let (dst, value) = &**pair;
            // (A store through a reference into this slot, `*p = value`:
            // the slot it definitely points to is the one written.)
            let written = self.stores.write_of(at, slot).map_or(dst.projection.len(), |w| w.slot.projection.len());
            let suffix = &slot.projection[written..];
            let reborrow = match value {
                Rvalue::Ref(_, _, borrowed) if suffix.is_empty() => {
                    borrowed.projection.iter().position(|p| p == ProjectionElem::Deref).and_then(|n| {
                        let source =
                            Place { local: borrowed.local, projection: tcx.mk_place_elems(&borrowed.projection[..n]) };
                        // (lfT, D75.1: `&**r` with `r: &Box<T>`, the coercion
                        // of `&b` to `&T`, reborrows the whole referent: the
                        // Box's contents belong to it.)
                        let whole = borrowed.iter_projections().skip(n + 1)
                            .all(|(base, elem)| elem == ProjectionElem::Deref && base.ty(body, tcx).ty.is_box());
                        decl_place_ty(tcx, body, source).is_ref().then_some((source, whole))
                    })
                }
                _ => None,
            };
            let retained = |source: Place<'tcx>| {
                if path == Path::StagedReborrow || !body.local_decls[source.local].is_user_variable() {
                    Path::StagedReborrow
                } else {
                    Path::NamedReborrow
                }
            };
            if let Some(id) = self.issue(Some(at), slot) {
                out.record(id, path);
                if id >= self.tracked {
                    work.extend(reborrow.map(|(p, _)| (at, p, None, retained(p))));
                }
            } else if let Some((p, whole)) = reborrow {
                // Borrowck can omit a reborrow of the whole pointee of a
                // staged reference. A projection can only retain its loan.
                out.unpictured |= value_path && !whole;
                work.push((at, p, None, if whole { path } else { retained(p) }));
            } else if let Some(src) = self.paths.direct_source(value, suffix) {
                work.push((at, src, None, path));
            } else {
                if matches!(value, Rvalue::Ref(..)) && suffix.is_empty() {
                    out.unpictured |= value_path;
                    continue;
                }
                let different_variant = matches!((value, suffix.first()),
                    (Rvalue::Aggregate(kind, _), Some(ProjectionElem::Downcast(_, selected)))
                        if matches!(&**kind, AggregateKind::Adt(_, variant, ..) if selected != variant));
                out.unknown |= value_path && !different_variant;
                out.may_be_absent |= value_path && different_variant;
            }
        }
        out
    }
}

/// The reference argument of a call to std's `Deref::deref` /
/// `DerefMut::deref_mut` for a `String`, `Vec` or `Box` (a deref
/// coercion, `&s` passed as a `&str`). `fn deref(&self) -> &Target` ties
/// the result to its one argument, and these impls return a reference
/// into what the argument points to: the result is a reborrow of the
/// argument's referent, so it holds the argument's loan as `&*r` would.
/// (As `flow::reference_targets` reads the same calls.)
pub(super) fn std_deref_argument<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<Place<'tcx>> {
    use rustc_middle::mir::{Operand, TerminatorKind};
    if at.statement_index != body[at.block].statements.len() { return None; }
    let TerminatorKind::Call { func, args, destination, .. } = &body[at.block].terminator().kind else { return None };
    if super::draw_model::call_protocol(tcx, func) != Some("deref") || !destination.projection.is_empty() { return None; }
    let (def, generics) = func.const_fn_def()?;
    let instance = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def,
        tcx.erase_and_anonymize_regions(generics)).ok().flatten()?;
    let id = instance.def_id();
    if id.is_local() || !matches!(tcx.crate_name(id.krate).as_str(), "core" | "alloc" | "std") { return None; }
    let [arg] = &**args else { return None };
    let (Operand::Copy(p) | Operand::Move(p)) = &arg.node else { return None };
    let pointee = decl_place_ty(tcx, body, *p).builtin_deref(true)?;
    let known = pointee.is_box() || pointee.ty_adt_def().is_some_and(|d|
        tcx.is_lang_item(d.did(), rustc_hir::LangItem::String) || tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()));
    known.then_some(*p)
}

/// Positions exposed by constructors and by the MIR's own uses of places.
pub(super) fn array_offsets<'tcx>(stores: &IncomingStores<'_, 'tcx>) -> BTreeMap<u64, BTreeSet<u64>> {
    use rustc_middle::mir::visit::{PlaceContext, Visitor};

    struct Arrays<'a, 'tcx> {
        stores: &'a IncomingStores<'a, 'tcx>,
        offsets: BTreeMap<u64, BTreeSet<u64>>,
    }
    impl<'tcx> Visitor<'tcx> for Arrays<'_, 'tcx> {
        fn visit_place(&mut self, place: &Place<'tcx>, _: PlaceContext, at: Location) {
            if !place
                .projection
                .iter()
                .any(|p| matches!(p, ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. }))
            {
                return;
            }
            let Some(place) = self.stores.slot_before(at, *place) else { return };
            for (_, step) in place.iter_projections() {
                if let ProjectionElem::ConstantIndex { offset, min_length, .. } = step {
                    self.offsets.entry(min_length).or_default().insert(offset);
                }
            }
        }

        fn visit_assign(&mut self, place: &Place<'tcx>, value: &Rvalue<'tcx>, at: Location) {
            let count = match value {
                Rvalue::Aggregate(kind, ops) if matches!(**kind, AggregateKind::Array(_)) => ops.len() as u64,
                Rvalue::Repeat(..) => 1,
                _ => 0,
            };
            if count != 0 {
                let ty = decl_place_ty(self.stores.tcx, self.stores.body, *place);
                if let TyKind::Array(_, len) = ty.kind() {
                    if let Some(len) = len.try_to_target_usize(self.stores.tcx) {
                        self.offsets.entry(len).or_default().extend(0..len.min(count));
                    }
                }
            }
            self.super_assign(place, value, at);
        }
    }
    let mut arrays = Arrays { stores, offsets: BTreeMap::new() };
    arrays.visit_body(stores.body);
    arrays.offsets
}
