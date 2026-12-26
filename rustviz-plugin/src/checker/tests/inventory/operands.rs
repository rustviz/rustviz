//! Every MIR instruction in compiler block order, including unreachable
//! blocks. The table provides the point/slot numbers, never the counts.
use super::*;
use mir::visit::{
    MutatingUseContext as W, NonMutatingUseContext as R, NonUseContext as N, PlaceContext as C, Visitor,
};
use mir::ProjectionElem as P;

pub(super) fn place<'tcx>(tcx: TyCtxt<'tcx>, p: Place<'tcx>) -> PlaceId {
    let mut key = PlaceId::root(p.local);
    for e in p.projection {
        key.projection.push(match e {
            P::Deref => Part::Deref,
            P::Field(f, _) => Part::Field(f.index()),
            P::Downcast(_, v) => Part::Downcast(v.index()),
            P::Index(i) => Part::Index(i.index()),
            P::ConstantIndex { offset, min_length, from_end } => {
                Part::ConstantIndex { offset, min_length, from_end }
            }
            P::Subslice { from, to, from_end } => Part::Subslice { from, to, from_end },
            P::OpaqueCast(ty) => {
                Part::OpaqueCast(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(ty))))
            }
            P::UnwrapUnsafeBinder(ty) => {
                Part::UnwrapUnsafeBinder(format!("{:x}", tcx.type_id_hash(tcx.erase_and_anonymize_regions(ty))))
            }
        });
    }
    key
}

fn role(c: C) -> Operation {
    use Operation::*;
    match c {
        C::NonUse(N::StorageDead) => Close,
        C::NonUse(N::StorageLive) => Begin,
        C::NonUse(_) | C::MutatingUse(W::Retag) => Check,
        C::NonMutatingUse(R::Move) => Move,
        C::NonMutatingUse(R::Copy) => Copy,
        C::NonMutatingUse(R::Inspect | R::FakeBorrow) => Inspect,
        C::NonMutatingUse(R::PlaceMention) => Mention,
        C::NonMutatingUse(R::SharedBorrow) | C::MutatingUse(W::Borrow) => Borrow,
        C::NonMutatingUse(R::RawBorrow) | C::MutatingUse(W::RawBorrow) => Address,
        C::NonMutatingUse(R::Projection) | C::MutatingUse(W::Projection) => Read,
        C::MutatingUse(W::Drop) => Drop,
        C::MutatingUse(W::Call | W::Store | W::SetDiscriminant | W::Yield | W::AsmOutput) => Store,
    }
}

#[derive(Default)]
struct Raw<'tcx>(Vec<(Place<'tcx>, Operation)>);

impl<'tcx> Visitor<'tcx> for Raw<'tcx> {
    fn visit_place(&mut self, p: &Place<'tcx>, c: C, _: Location) {
        self.0.push((*p, role(c)));
        // The operand includes the places read to compute its indices.
        // The pointer at its root is already part of the operand.
        for e in p.projection.iter().rev() {
            if let P::Index(i) = e {
                self.0.push((Place::from(i), Operation::Read));
            }
        }
    }
    fn visit_local(&mut self, l: Local, c: C, _: Location) {
        self.0.push((Place::from(l), role(c)));
    }
}

fn fields(t: &Table, touched: BTreeSet<PlaceId>, e: &mut Expected) {
    for (field, v) in t.vars.iter().enumerate() {
        // Route eligibility uses the binding metadata of the extracted
        // place. Test containment against raw operands without using Routes.
        if !matches!(v.storage, Storage::Binding | Storage::Argument)
            || v.written.is_some()
            || v.behind_ref.is_some()
            || !matches!(v.key.projection.last(), Some(Part::Field(_)))
            || !v.key.projection.iter().all(|p| matches!(p, Part::Field(_) | Part::Deref))
            || !touched.iter().any(|p| v.key.contains(p))
        {
            continue;
        }
        for (owner, u) in t.vars.iter().enumerate() {
            if owner != field && u.key.contains(&v.key) {
                e.fields.entry(owner).or_default().insert(field);
            }
        }
    }
}

fn exits(e: &mut Expected, root: Slot, at: Point, parent: StepId) {
    let fields = e.fields.get(&root).cloned().unwrap_or_default();
    e.note("field_scope", fields.len());
    for f in fields {
        e.expect(Scope(at, f));
        assert!(e.parents.insert((at, f), parent).is_none());
    }
}

fn incoming<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, slots: &BTreeMap<PlaceId, Slot>, e: &mut Expected) {
    for arg in b.args_iter() {
        let slot = slots[&PlaceId::root(arg)];
        assert_eq!(slot, arg.index());
        e.note("argument", 1);
        e.expect(Entry(slot));
        let fields = e.fields.get(&slot).cloned().unwrap_or_default();
        e.note("argument_field", fields.len());
        for f in fields {
            e.expect(Entry(f));
        }
    }
    // Captured names are projected debug places of the environment.
    let mut captures = BTreeSet::new();
    if tcx.is_closure_like(b.source.def_id()) {
        for info in &b.var_debug_info {
            if let mir::VarDebugInfoContents::Place(p) = info.value {
                if p.local.index() == 1 && !p.projection.is_empty() {
                    captures.insert(slots[&place(tcx, p)]);
                }
            }
        }
    }
    e.note("capture", captures.len());
    for slot in captures {
        e.expect(Entry(slot));
    }

    // Repeated uses of an item have different address temporaries.
    let mut statics = BTreeMap::<(u32, u32), Slot>::new();
    for (local, decl) in b.local_decls.iter_enumerated() {
        if let mir::LocalInfo::StaticRef { def_id, .. } = *decl.local_info() {
            let item = PlaceId { local, projection: vec![Part::Deref] };
            if let Some(&s) = slots.get(&item) {
                statics
                    .entry((def_id.krate.as_u32(), def_id.index.as_u32()))
                    .and_modify(|i| *i = (*i).min(s))
                    .or_insert(s);
            }
        }
    }
    e.note("static", statics.len());
    for s in statics.into_values() {
        e.expect(Entry(s));
    }
}

pub(super) fn read_mir<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>, t: &Table, e: &mut Expected) {
    let slots: BTreeMap<_, _> = t.vars.iter().enumerate().map(|(i, v)| (v.key.clone(), i)).collect();
    assert_eq!(slots.len(), t.vars.len());
    let off: BTreeMap<_, _> = t.detached.iter().enumerate().map(|(i, d)| (d.at, i)).collect();
    assert_eq!(off.len(), t.detached.len());
    let mut points = BTreeSet::new();
    let mut touched = BTreeSet::new();
    let mut written = BTreeSet::new();
    let mut closed = Vec::new();
    let mut returns = BTreeSet::new();
    let mut locations = 0;
    for (block, data) in b.basic_blocks.iter_enumerated() {
        for statement_index in 0..=data.statements.len() {
            let loc = Location { block, statement_index };
            locations += 1;
            let mut raw = Raw::default();
            let mut writes = true;
            if let Some(stmt) = data.statements.get(statement_index) {
                raw.visit_statement(stmt, loc);
                if let Stmt::Assign(a) = &stmt.kind {
                    writes = !matches!(a.1, Rvalue::RawPtr(mir::RawPtrKind::FakeForPtrMetadata, _));
                }
            } else {
                raw.visit_terminator(data.terminator(), loc);
                writes = !matches!(data.terminator().kind, Term::Call { target: None, .. });
            }

            let at = t.graph.id(loc);
            let uses = if let Some(n) = at {
                assert!(!data.is_cleanup);
                assert!(points.insert(n) && !off.contains_key(&loc));
                assert_eq!(loc, t.graph.at(n));
                if statement_index == data.statements.len() {
                    match data.terminator().kind {
                        Term::Return | Term::TailCall { .. } => {
                            returns.insert(n);
                        }
                        Term::Drop { place: p, replace, .. } => {
                            let d = &t.destruction[&n];
                            assert_eq!(d.replaced, replace);
                            assert_eq!(t.vars[d.place].key, place(tcx, p));
                            e.expect(Drop(n));
                            e.drops.insert(n);
                        }
                        _ => {}
                    }
                }
                &t.steps[n].uses
            } else {
                let d = &t.detached[off[&loc]];
                assert_eq!(d.cleanup, data.is_cleanup);
                &d.step.uses
            };
            assert_eq!(uses.len(), raw.0.len(), "arity at {loc:?} in {}", t.name);
            for (index, (p, op)) in raw.0.into_iter().enumerate() {
                let key = place(tcx, p);
                let slot = slots[&key];
                assert_eq!((uses[index].slot, uses[index].op), (slot, op), "operand {index} at {loc:?}");
                if let Some(at) = at {
                    let id = Access(Input { at, index });
                    e.expect(id);
                    if matches!(
                        op,
                        Operation::Store
                            | Operation::Move
                            | Operation::Copy
                            | Operation::Read
                            | Operation::Borrow
                            | Operation::Inspect
                    ) {
                        touched.insert(key);
                    }
                    match op {
                        Operation::Store if writes => {
                            written.insert((at, slot));
                        }
                        Operation::Close => {
                            closed.push((at, slot, id));
                        }
                        Operation::Begin => e.note("begin", 1),
                        _ => {}
                    }
                } else {
                    e.expect(OffGraph(off[&loc], index));
                    if data.is_cleanup {
                        e.note("unwind_operand", 1);
                    }
                }
            }
        }
    }
    assert_eq!(t.steps.len(), points.len());
    assert_eq!(points.len() + off.len(), locations);
    assert_eq!(e.drops.len(), t.destruction.len());
    e.note("locations", locations);
    e.note("detached_locations", off.len());
    fields(t, touched, e);
    incoming(tcx, b, &slots, e);
    for (at, slot) in written {
        for f in e.fields.get(&slot).cloned().unwrap_or_default() {
            e.expect(Field(at, f));
        }
    }
    e.note("close", closed.len());
    for (at, s, id) in closed {
        exits(e, s, at, id);
    }
    let fixed = rustc_mir_dataflow::impls::always_storage_live_locals(b);
    e.note("returns", returns.len());
    for at in returns {
        for s in fixed.iter().filter(|&l| l != mir::RETURN_PLACE) {
            let key = Scope(at, s.index());
            e.expect(key);
            e.note("implicit_root", 1);
            exits(e, s.index(), at, key);
        }
    }
}
