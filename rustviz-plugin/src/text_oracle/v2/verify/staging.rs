//! Recover the value of an anonymous product after discriminant tests.
//! The identity of a component is its path inside the assignment, not
//! a field name or the order in which columns happened to be drawn.
use super::*;
use rustc_middle::mir::visit::{NonMutatingUseContext as Read, PlaceContext, Visitor};

struct Writes<'tcx> {
    disjoint_fields: bool,
    pointer_only: bool,
    target: Place<'tcx>,
    conflict: bool,
}
impl<'tcx> Visitor<'tcx> for Writes<'tcx> {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, _: Location) {
        if self.conflict || p.local != self.target.local {
            return;
        }
        if matches!(cx, PlaceContext::NonMutatingUse(Read::Copy | Read::Inspect)) {
            return;
        }
        // Borrowing the referent cannot change the pointer held
        // in a different, unexposed storage slot.
        if self.pointer_only
            && matches!(p.projection.first(), Some(ProjectionElem::Deref))
            && matches!(cx, PlaceContext::NonMutatingUse(Read::SharedBorrow))
        {
            return;
        }
        if self.pointer_only && p.projection.len()>self.target.projection.len() &&
            p.projection.iter().zip(self.target.projection.iter()).all(|(a,b)|a==b ||
                matches!((a,b),(ProjectionElem::Field(i,_),ProjectionElem::Field(j,_)) if i==j)) &&
            p.projection[self.target.projection.len()]==ProjectionElem::Deref &&
            matches!(cx,PlaceContext::NonMutatingUse(Read::SharedBorrow)|
                PlaceContext::MutatingUse(rustc_middle::mir::visit::MutatingUseContext::Borrow)){return}
        // Product fields with different indices do not overlap.
        for (l, r) in self.target.projection.iter().zip(p.projection.iter()) {
            if let (ProjectionElem::Field(a, _), ProjectionElem::Field(b, _)) = (l, r) {
                if self.disjoint_fields && a != b {
                    return;
                }
            }
            // A forward constant offset denotes the same slot
            // irrespective of the array length. A move from one
            // fixed element preserves every other fixed element.
            if matches!((l,r),(ProjectionElem::ConstantIndex{offset:a,from_end:false,..},
                ProjectionElem::ConstantIndex{offset:b,from_end:false,..}) if a!=b)
            {
                return;
            }
            if l != r {
                break;
            }
        }
        self.conflict = true
    }
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        if matches!(
            s.kind,
            StatementKind::PlaceMention(_)
                | StatementKind::FakeRead(_)
                | StatementKind::AscribeUserType(..)
        ) {
            return;
        }
        if matches!(s.kind,StatementKind::StorageDead(l)|StatementKind::StorageLive(l) if l==self.target.local)
        {
            self.conflict = true
        }
        self.super_statement(s, at)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn writes(&self, target: Place<'tcx>, pointer_only: bool) -> Writes<'tcx> {
        let disjoint_fields = target.iter_projections().all(|(base, _)| {
            !base
                .ty(self.mir, self.tcx)
                .ty
                .ty_adt_def()
                .is_some_and(|a| a.is_union())
        });
        Writes {
            target,
            pointer_only,
            disjoint_fields,
            conflict: false,
        }
    }

    // Every incoming real path must see this definition, with no
    // competing root or component write, intervening move, invalidation
    // of storage or escape. Back edges cannot manufacture a definition.
    pub(super) fn prior(&self, place: Place<'tcx>, at: Location) -> Option<Location> {
        self.prior_value(place, at, false)
    }
    pub(super) fn prior_value(
        &self,
        place: Place<'tcx>,
        at: Location,
        pointer_only: bool,
    ) -> Option<Location> {
        self.reaching_definition(place, at, pointer_only, false)
    }
    fn reaching_definition(
        &self,
        place: Place<'tcx>,
        at: Location,
        pointer_only: bool,
        guard: bool,
    ) -> Option<Location> {
        if pointer_only
            && !(place.as_local().is_some()
                || matches!(
                    &place.projection[..],
                    [ProjectionElem::Downcast(..), ProjectionElem::Field(..)]
                ))
        {
            return None;
        }
        if pointer_only && !place.ty(self.mir, self.tcx).ty.is_ref() {
            return None;
        }
        let l = place.local;
        let dbg = guard
            && self.definitions.get(&l).is_some_and(|v| {
                v.len() == 1
                    && self
                        .mir
                        .source_info(v[0])
                        .span
                        .macro_backtrace()
                        .filter_map(|e| e.macro_def_id)
                        .any(|id| {
                            self.tcx
                                .is_diagnostic_item(rustc_span::Symbol::intern("dbg_macro"), id)
                        })
            });
        if l.index() <= self.mir.arg_count
            || self.exposed.contains(&l)
            || !dbg
                && (self.mir.local_decls[l].is_user_variable()
                    || self.raw.mir.names.contains_key(&l.as_u32()))
            || place.is_indirect()
            || place.projection.iter().any(|e| {
                matches!(
                    e,
                    ProjectionElem::Index(..) | ProjectionElem::OpaqueCast(..)
                )
            })
        {
            return None;
        }
        let &[def] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        if !self.reachable.contains(&def) || def == at {
            return None;
        }
        let mut check = self.writes(place, pointer_only);
        let mut reached = false;
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        while let Some(cursor) = work.pop() {
            if !seen.insert(cursor) {
                continue;
            }
            if cursor == START_BLOCK.start_location() {
                return None;
            }
            let mut incoming = false;
            for &p in self.prev.get(&cursor)? {
                if !self.real_edge(p, cursor) {
                    continue;
                }
                incoming = true;
                if p == def {
                    if let Some(TerminatorKind::Call {
                        destination,
                        target: Some(to),
                        ..
                    }) = self.term(p)
                    {
                        if destination.as_local() != Some(l) || to.start_location() != cursor {
                            return None;
                        }
                    } else if self.assignment(p)?.0.as_local() != Some(l) {
                        return None;
                    }
                    reached = true;
                    continue;
                }
                if let Some(s) = self.mir[p.block].statements.get(p.statement_index) {
                    // On the guarded extraction path a shared view
                    // of a frozen product cannot replace its payload.
                    // Require a fresh, distinct destination for that
                    // view. A mutable/raw address still vetoes it.
                    let observation = guard
                        && matches!(&s.kind,StatementKind::Assign(a) if
                        a.0.as_local().is_some_and(|x|x!=l) && matches!(a.1,Rvalue::Ref(_,BorrowKind::Shared|BorrowKind::Fake(_),q)
                            if q.local==l && !q.is_indirect()));
                    if !observation {
                        check.visit_statement(s, p)
                    }
                } else {
                    check.visit_terminator(self.mir[p.block].terminator(), p)
                }
                if check.conflict {
                    return None;
                }
                work.push(p);
            }
            if !incoming {
                return None;
            }
        }
        reached.then_some(def)
    }

    // The binding unpacked by the standard assertion is shared
    // by the comparison and its failure report. Account for every
    // intervening occurrence, including the comparison call itself.
    pub(super) fn independent_slot(&self, l: Local) -> bool {
        !self.exposed.contains(&l) || l.index()>self.mir.arg_count &&
            !self.mir.basic_blocks.iter().any(|b|b.statements.iter().any(|s|
                matches!(&s.kind,StatementKind::Assign(a) if matches!(a.1,Rvalue::Ref(_,_,q)|Rvalue::RawPtr(_,q)
                    if q.local==l && !q.is_indirect()))))
    }

    // Can the value used in a loop header still be compared with
    // the very same binding at a later test on this pass?
    pub(super) fn same_scalar(
        &self,
        start: Location,
        stop: Location,
        slot: &PlaceId,
    ) -> bool {
        if !slot.projection.is_empty() || !self.independent_slot(slot.local) {
            return false;
        }
        let mut check = self.writes(Place::from(slot.local), false);
        let mut seen = BTreeSet::new();
        let mut todo = vec![start];
        while let Some(p) = todo.pop() {
            if !seen.insert(p) || p == stop {
                continue;
            }
            if let Some(s) = self.mir[p.block].statements.get(p.statement_index) {
                check.visit_statement(s, p)
            } else {
                check.visit_terminator(self.mir[p.block].terminator(), p)
            }
            if check.conflict {
                return false;
            }
            todo.extend(self.next.get(&p).into_iter().flatten().copied().filter(|&q| {
                self.real_edge(p, q) && !self.mir[q.block].is_cleanup && !self.invalid_choice(q)
            }));
        }
        seen.contains(&stop)
    }

    pub(super) fn assertion_binding(&self, l: Local, def: Location, at: Location) -> Option<()> {
        if l.index() <= self.mir.arg_count
            || !self.independent_slot(l)
            || self.definitions.get(&l)?.as_slice() != [def]
            || !self.mir.local_decls[l].ty.is_ref()
        {
            return None;
        }
        let mut check = self.writes(Place::from(l), true);
        let mut cursor = at;
        for _ in 0..self.next.len() {
            let mut incoming = self
                .prev
                .get(&cursor)?
                .iter()
                .copied()
                .filter(|&x| self.real_edge(x, cursor));
            let prev = incoming.next()?;
            if incoming.next().is_some() || prev == at {
                return None;
            }
            if prev == def {
                return Some(());
            }
            if let Some(s) = self.mir[prev.block].statements.get(prev.statement_index) {
                check.visit_statement(s, prev)
            } else {
                check.visit_terminator(self.mir[prev.block].terminator(), prev)
            }
            if check.conflict {
                return None;
            }
            cursor = prev;
        }
        None
    }

    // Exposure propagates through values. For built-in
    // formatting, prove disjointness of the tuple's own storage
    // from every address, including on a previous iteration.
    pub(super) fn isolated_tuple(&self, l: Local, def: Location, read: Location) -> Option<()> {
        if l.index()<=self.mir.arg_count || self.definitions.get(&l)?.as_slice()!=[def]
            || self.run(def,read)?==0 || self.mir.basic_blocks.iter().any(|b|b.statements.iter().any(|s|{
                matches!(&s.kind,StatementKind::Assign(a) if matches!(a.1,Rvalue::Ref(_,_,q)|Rvalue::RawPtr(_,q)
                    if q.local==l && !q.is_indirect()))
            })){return None}
        let mut check = self.writes(Place::from(l), false);
        let mut at = def;
        for _ in 0..self.next.len() {
            at = *self
                .next
                .get(&at)?
                .iter()
                .find(|&&n| self.real_edge(at, n))?;
            if at == read {
                return Some(());
            }
            if let Some(s) = self.mir[at.block].statements.get(at.statement_index) {
                if matches!(&s.kind,StatementKind::Assign(a) if a.0.as_local().is_some_and(|x|x!=l)
                    && matches!(a.1,Rvalue::Ref(_,BorrowKind::Shared,q) if q.local==l &&
                        matches!(&q.projection[..],[ProjectionElem::Field(..),ProjectionElem::Deref])))
                {
                    continue;
                }
                check.visit_statement(s, at)
            } else {
                check.visit_terminator(self.mir[at.block].terminator(), at)
            }
            if check.conflict {
                return None;
            }
        }
        None
    }

    // A reference can come from exposed storage without the new
    // slot ever having its own address taken. Also, assignment
    // patterns introduce unnameable compiler bindings. For these two
    // cases prove just a local handoff. Require a unique straight
    // trace from a whole-slot definition and prohibit all addresses,
    // moves and overlapping writes on that trace. No facts about the
    // value behind the reference follow from this test.
    pub(super) fn relay_def(&self, p: Place<'tcx>, use_at: Location) -> Option<Location> {
        if let Some(def) = self.prior(p, use_at) {
            return Some(def);
        }
        let l = p.local;
        if (p.as_local().is_some()
            || matches!(
                p.projection.first(),
                Some(ProjectionElem::Downcast(..) | ProjectionElem::Field(..))
            ))
            && self
                .tcx
                .erase_and_anonymize_regions(self.mir.local_decls[l].ty)
                .is_freeze(self.tcx, self.mir.typing_env(self.tcx))
        {
            if let Some(def) = self.reaching_definition(p, use_at, false, true) {
                return Some(def);
            }
        }
        if !(self.exposed.contains(&l) || self.mir.local_decls[l].is_user_variable())
            || l.index() <= self.mir.arg_count
            || p.is_indirect()
            || p.projection
                .iter()
                .any(|q| !matches!(q, ProjectionElem::Field(..) | ProjectionElem::Downcast(..)))
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self.names.contains_key(&l)
            || self
                .mir
                .var_debug_info
                .iter()
                .any(|v| matches!(v.value,VarDebugInfoContents::Place(q) if q.local==l))
        {
            return None;
        }
        let &[def] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        if self.run(def, use_at)? == 0 {
            return None;
        }
        let mut check = self.writes(p, false);
        if let Some(TerminatorKind::Call {
            destination,
            target: Some(normal),
            ..
        }) = self.term(def)
        {
            if destination.as_local() != Some(l) || !self.real_edge(def, normal.start_location()) {
                return None;
            }
        } else if self.assignment(def)?.0.as_local() != Some(l) {
            return None;
        }
        // Even an alias formed on a previous iteration must not
        // be able to change this slot during a call on the route.
        if self.mir.basic_blocks.iter().any(|b|b.statements.iter().any(|s|{
            matches!(&s.kind,StatementKind::Assign(a) if matches!(a.1,Rvalue::Ref(_,_,q)|Rvalue::RawPtr(_,q)
                if q.local==l && !q.is_indirect()))
        })){return None}
        let mut cursor = def;
        for _ in 0..self.next.len() {
            cursor = *self
                .next
                .get(&cursor)?
                .iter()
                .find(|&&n| self.real_edge(cursor, n))?;
            if cursor == use_at {
                return Some(def);
            }
            if let Some(s) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                check.visit_statement(s, cursor)
            } else {
                check.visit_terminator(self.mir[cursor.block].terminator(), cursor)
            }
            if check.conflict {
                return None;
            }
        }
        None
    }

    // A selected definition may feed a store after a merge, on its
    // own leg only. Certify the entire normal suffix *from that leg*,
    // using the first real operand, and reject kills including writes
    // through a component or storage markers before it.
    pub(super) fn first_after(&self, start: Location, place: Place<'tcx>) -> Option<Location> {
        let l = place.as_local()?;
        if !self.reachable.contains(&start)
            || l.index() <= self.mir.arg_count
            || self.exposed.contains(&l)
            || self.mir.local_decls[l].is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || !self.definitions.get(&l)?.contains(&start)
        {
            return None;
        }
        if let Some(TerminatorKind::Call {
            destination,
            target: Some(_),
            ..
        }) = self.term(start)
        {
            if *destination != place {
                return None;
            }
        } else if self.assignment(start)?.0 != place {
            return None;
        }
        let mut check = self.writes(place, false);
        let mut cursor = start;
        for _ in 0..self.next.len() {
            cursor = *self
                .next
                .get(&cursor)?
                .iter()
                .find(|&&n| self.real_edge(cursor, n) && self.only_return(cursor, n))?;
            if cursor == start {
                return None;
            }
            let s = &self.raw.mir.steps[&loc(cursor)];
            if s.operands.iter().any(|o| o.0 == l.as_u32()) {
                return (s.operands.iter().filter(|o| o.0 == l.as_u32()).count() == 1
                    && s.inputs
                        .iter()
                        .filter(|i| {
                            i.local == l.as_u32()
                                && i.path == "_"
                                && matches!(i.mode.as_str(), "move" | "copy")
                        })
                        .count()
                        == 1)
                    .then_some(cursor);
            }
            if let Some(st) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                check.visit_statement(st, cursor)
            } else {
                check.visit_terminator(self.mir[cursor.block].terminator(), cursor)
            }
            if check.conflict {
                return None;
            }
        }
        None
    }

    // A later component expression can have an independent
    // branch. From this specific selected definition, every
    // normal successor must reach the use without a write, move,
    // escape or cycle. Postorder also rejects an infinite detour.
    pub(super) fn crosses_choice(&self, def: Location, p: Place<'tcx>, at: Location) -> Option<()> {
        let l = p.as_local()?;
        if !self.reachable.contains(&def)
            || self.exposed.contains(&l)
            || self.names.contains_key(&l)
            || l.index() <= self.mir.arg_count
            || self.raw.mir.names.contains_key(&l.as_u32())
            || self.mir.local_decls[l].is_user_variable()
            || self.assignment(def)?.0 != p
        {
            return None;
        }
        let mut visit = vec![(def, false)];
        let mut active = BTreeSet::new();
        let mut done = BTreeSet::from([at]);
        let mut check = self.writes(p, false);
        while let Some((here, post)) = visit.pop() {
            if done.contains(&here) {
                continue;
            }
            if post {
                active.remove(&here);
                done.insert(here);
                continue;
            }
            if !active.insert(here) {
                return None;
            }
            if here != def {
                if let Some(s) = self.mir[here.block].statements.get(here.statement_index) {
                    check.visit_statement(s, here)
                } else {
                    check.visit_terminator(self.mir[here.block].terminator(), here)
                }
                if check.conflict {
                    return None;
                }
            }
            visit.push((here, true));
            let n = visit.len();
            visit.extend(
                self.next
                    .get(&here)?
                    .iter()
                    .copied()
                    .filter(|&x| self.real_edge(here, x))
                    .map(|x| (x, false)),
            );
            if n == visit.len() {
                return None;
            }
        }
        (def != at && done.contains(&def)).then_some(())
    }

    // One selected definition may feed several reads of independent
    // components after a merge. Follow this arm up to a particular
    // operand. A read from the other field must not invalidate this
    // one. The caller checks the actual read at the terminal cut.
    fn selected_tag(&self, def: Location, at: Location) -> Option<Location> {
        let (place, Rvalue::Aggregate(k, _)) = self.assignment(def)? else {
            return None;
        };
        let AggregateKind::Adt(id, variant, ..) = **k else {
            return None;
        };
        let adt = self.tcx.adt_def(id);
        if !adt.is_enum() {
            return None;
        }
        let TerminatorKind::SwitchInt { discr, targets } = self.term(at)? else {
            return None;
        };
        let tag = discr.place()?;
        let test = self.prior(tag, at)?;
        let (_, Rvalue::Discriminant(input)) = self.assignment(test)? else {
            return None;
        };
        if place != input || self.run(test, at)? != 1 {
            return None;
        }
        let edge = targets
            .target_for_value(adt.discriminant_for_variant(self.tcx, variant).val)
            .start_location();
        self.real_edge(at, edge).then_some(edge)
    }

    pub(super) fn along_arm(&self, def: Location, p: Place<'tcx>, at: Location) -> Option<()> {
        let l = p.local;
        if !self.reachable.contains(&def)
            || self.exposed.contains(&l)
            || l.index() <= self.mir.arg_count
            || self.mir.local_decls[l].is_user_variable()
            || self.raw.mir.names.contains_key(&l.as_u32())
            || p.is_indirect()
            || p.projection.iter().any(|e| {
                !matches!(
                    e,
                    ProjectionElem::Field(..)
                        | ProjectionElem::Downcast(..)
                        | ProjectionElem::ConstantIndex {
                            from_end: false,
                            ..
                        }
                )
            })
        {
            return None;
        }
        if let Some(TerminatorKind::Call {
            destination,
            target: Some(_),
            ..
        }) = self.term(def)
        {
            if destination.as_local() != Some(l) {
                return None;
            }
        } else if self.assignment(def)?.0.as_local() != Some(l) {
            return None;
        }
        let mut check = self.writes(p, false);
        let mut cursor = def;
        for _ in 0..self.next.len() {
            cursor = self
                .next
                .get(&cursor)?
                .iter()
                .copied()
                .find(|&n| self.real_edge(cursor, n) && self.only_return(cursor, n))
                .or_else(|| self.selected_tag(def, cursor))?;
            if cursor == def {
                return None;
            }
            if cursor == at {
                return Some(());
            }
            if let Some(s) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                check.visit_statement(s, cursor);
            } else {
                check.visit_terminator(self.mir[cursor.block].terminator(), cursor)
            }
            if check.conflict {
                return None;
            }
        }
        None
    }

    // For a projected read out of an aggregate, select the operand
    // that initialized that particular variant and field. Require a
    // complete typed prefix. A differently numbered field of the
    // same type cannot substitute for it.
    pub(super) fn unpack(&self, p: Place<'tcx>, at: Location) -> Option<(Place<'tcx>, Pass)> {
        let (dest, rv) = self.assignment(at)?;
        if dest.as_local() != Some(p.local) {
            return None;
        }
        let (op, strip) = match rv {
            Rvalue::Use(op) => (op, 0),
            Rvalue::Aggregate(k, ops) => {
                let i = match p.projection.first()? {
                    ProjectionElem::Field(i, _) => i.index(),
                    ProjectionElem::Downcast(_, _) => {
                        let ProjectionElem::Field(f, _) = p.projection.get(1)? else {
                            return None;
                        };
                        f.index()
                    }
                    ProjectionElem::ConstantIndex {
                        offset,
                        from_end: false,
                        ..
                    } => *offset as usize,
                    _ => return None,
                };
                let component = self.component(k, i, ops.len())?;
                let mut expected = PlaceId::local(p.local);
                component.project(&mut expected, &mut String::new());
                if !expected.contains(&PlaceId::new(self.tcx, p)) {
                    return None;
                }
                (ops.iter().nth(i)?, expected.projection.len())
            }
            _ => return None,
        };
        let base = op.place()?;
        let suffix = &p.projection[strip..];
        if !suffix.is_empty() {
            let before = Place {
                local: p.local,
                projection: self.tcx.mk_place_elems(&p.projection[..strip]),
            };
            if self
                .tcx
                .erase_and_anonymize_regions(before.ty(self.mir, self.tcx).ty)
                != self
                    .tcx
                    .erase_and_anonymize_regions(base.ty(self.mir, self.tcx).ty)
            {
                return None;
            }
        }
        let source = base.project_deeper(suffix, self.tcx);
        if self
            .tcx
            .erase_and_anonymize_regions(source.ty(self.mir, self.tcx).ty)
            != self
                .tcx
                .erase_and_anonymize_regions(p.ty(self.mir, self.tcx).ty)
        {
            return None;
        }
        let mode = self.passing(op)?;
        // A projected read from a moved or copied *parent* does not
        // imply a move or copy of the component itself.
        Some((
            source,
            if suffix.is_empty() {
                mode
            } else {
                Pass::ByValue
            },
        ))
    }
}
