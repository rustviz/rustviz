//! The written value is a different question from its source's read.
//! Reconstruct the operand on an already proved store, in particular
//! the struct/tuple slot written by an aggregate assignment.
use super::*;
impl<'tcx> Compiler<'_, 'tcx> {
    fn supplied_value(
        &self,
        at: Location,
        dest: &Named,
        origin: &Option<StoreOrigin>,
    ) -> Option<Stored> {
        let (root, rv) = self.assignment(at)?;
        let (operand, op) = match (rv, origin) {
            (
                Rvalue::Use(op),
                None | Some(StoreOrigin::StringAgain { .. } | StoreOrigin::OwnedString),
            ) if dest.id == PlaceId::new(self.tcx, *root) => (None, op),
            (
                Rvalue::Aggregate(kind, ops),
                Some(StoreOrigin::Member {
                    operand,
                    constant: false,
                    ..
                }),
            ) => {
                let i = *operand;
                if root.as_local() != Some(dest.id.local)
                    || dest.components != [self.component(kind, i, ops.len())?]
                {
                    return None;
                }
                (Some(i), ops.iter().nth(i)?)
            }
            _ => return None,
        };
        self.describe_input(op, at, operand, dest)
    }
    pub(super) fn describe_input(
        &self,
        op: &Operand<'tcx>,
        at: Location,
        operand: Option<usize>,
        dest: &Named,
    ) -> Option<Stored> {
        let p = op.place()?;
        let input = PlaceId::new(self.tcx, p);
        let mode = self.passing(op)?;
        let mut definitions = vec![];
        let source = if let Some(src) = self
            .named(p)
            .filter(|_| !self.question_slots.contains(&p.local))
        {
            if src.id == dest.id || !src.components.is_empty() {
                return None;
            }
            Supply::Binding(src)
        } else if let Some(selected) = self.projected_input(p, at, dest, &mut definitions) {
            selected
        } else {
            let local = p.as_local()?;
            let &[call] = self.definitions.get(&local)?.as_slice() else {
                return None;
            };
            let TerminatorKind::Call {
                func,
                destination,
                target: Some(to),
                ..
            } = self.term(call)?
            else {
                return None;
            };
            if *destination != p
                || self.consumer(call, p) != Some(at)
                || !self.real_edge(call, to.start_location())
            {
                return None;
            }
            let callee = if self.mir.source_info(call).span.from_expansion() {
                match self.store_origin(call)? {
                    StoreOrigin::Formatted { .. } => "format!".to_owned(),
                    StoreOrigin::Vector { .. } => "vec!".to_owned(),
                    _ => return None,
                }
            } else {
                self.callee(call, func)?
            };
            definitions.push(call);
            Supply::Produced {
                callee,
                at: call,
                normal: to.start_location(),
            }
        };
        Some(Stored {
            input,
            source,
            mode,
            operand,
            read: at,
            definitions,
        })
    }
    pub(super) fn supply(
        &self,
        result: &mut Proven,
        deferred: &mut Vec<(Location, Stored)>,
        accept: impl FnOnce(&Supply) -> bool,
    ) {
        let Fact::Store {
            dest,
            origin,
            stored: _,
            iterator: false,
        } = &mut result.fact
        else {
            return;
        };
        let at = match result.domain.witness {
            MarkWitness::Point(Cut::At(at) | Cut::AfterNormal(at)) | MarkWitness::Edge(at, _) => at,
            _ => return,
        };
        let Some(input) = self.supplied_value(at, dest, origin) else {
            return;
        };
        if !accept(&input.source) {
            return;
        }
        // A dedicated field handoff is more specific. Let it be
        // proved first and avoid saying the same thing twice.
        if matches!(input.source,Supply::Payload{part:Some(_),..}){
            deferred.push((at,input));
            return;
        }
        Self::install_input(result,at,input);
    }
    fn install_input(result:&mut Proven, at:Location, input:Stored) {
        let Fact::Store{stored,..}=&mut result.fact else{return};
        result.route = input
            .definitions
            .iter()
            .copied()
            .rev()
            .chain([at])
            .collect();
        result
            .evidence
            .push_str(&format!("; store input {input:?}"));
        *stored = Some(Box::new(input));
    }

    pub(super) fn item_stores(&self, out:&mut [Proven], pending:Vec<(Location,Stored)>){
        for (at,input) in pending{
            let Some((dst,_))=self.assignment(at) else{continue};
            let id=PlaceId::new(self.tcx,*dst);
            if out.iter().any(|p|matches!(&p.fact,Fact::Handoff{delivery:d} if d.read==at &&
                    d.input.as_ref()==Some(&input.input) &&
                    matches!(&d.destination,Recipient::Binding{dest,..} if dest.id==id))){continue}
            if let Some(result)=out.iter_mut().find(|p|
                    matches!(&p.domain.witness,MarkWitness::Point(Cut::At(x)) if *x==at) &&
                    matches!(&p.fact,Fact::Store{dest,stored:None,origin:None|Some(StoreOrigin::OwnedString),..} if dest.id==id)){
                Self::install_input(result,at,input)
            }
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    /// Verify each projection against the enclosing tuple or
    /// reference. Operand and declaration have fresh region variables.
    /// No region or reference lifetime is inferred from this comparison.
    fn item_part(&self, p: Place<'tcx>, at: Location) -> Option<ItemPart> {
        let (_, Rvalue::Use(op)) = self.assignment(at)? else { return None };
        if op.place() != Some(p) || !matches!(self.passing(op), Some(Pass::Copy | Pass::Move)) {
            return None;
        }
        let mut indices = Vec::new();
        for (base, step) in p.iter_projections().skip(2) {
            let ty = base.ty(self.mir, self.tcx).ty;
            match (ty.kind(), step) {
                (ty::Tuple(fields), ProjectionElem::Field(index, field)) if fields.len()==2 => {
                    if self.tcx.erase_and_anonymize_regions(*fields.get(index.index())?) !=
                        self.tcx.erase_and_anonymize_regions(field) {
                        return None;
                    }
                    indices.push(index.index());
                }
                (ty::Ref(_,_,m), ProjectionElem::Deref) if matches!(op, Operand::Copy(_))
                    && base.projection.len()+1 == p.projection.len() => {
                    return match indices.as_slice() {
                        [] => Some(ItemPart::Pointee { mutable: m.is_mut() }),
                        [i] if !m.is_mut() => Some(ItemPart::Pair(*i,true)),
                        _ => None,
                    };
                }
                _ => return None,
            }
        }
        match indices.as_slice() {
            [i] => Some(ItemPart::Pair(*i,false)),
            [i,j] => Some(ItemPart::Nested(*i,*j)),
            _ => None,
        }
    }

    /// Only a read into another fresh binding of a *different*
    /// field can intervene. Test the first distinct tuple index. A
    /// prefix (the pair itself) or a dereference is not a sibling.
    fn sibling_part(&self, selected: ItemPart, p: Place<'tcx>, at: Location) -> bool {
        match (selected, self.item_part(p,at)) {
            (ItemPart::Pair(i,_) | ItemPart::Nested(i,_), Some(ItemPart::Pair(j,false))) => i!=j,
            (ItemPart::Pair(i,_), Some(ItemPart::Nested(j,_))) => i!=j,
            (ItemPart::Nested(i,x), Some(ItemPart::Nested(j,y))) => i!=j || x!=y,
            _ => false,
        }
    }

    // Trace the actual installed value through an intermediate
    // read. For a discriminant the selected field and selected
    // switch leg must belong to the same definition of the enum.
    pub(super) fn projected_input(
        &self,
        mut p: Place<'tcx>,
        at: Location,
        dest: &Named,
        definitions: &mut Vec<Location>,
    ) -> Option<Supply> {
        let mut read = at;
        if let Some(local) = p.as_local() {
            let &[def] = self.definitions.get(&local)?.as_slice() else {
                return None;
            };
            let (slot, rv) = self.assignment(def)?;
            if *slot != p
                || (self.consumer(def, p) != Some(at)
                    && !(self.straight(def, at) == Some(1) && self.question_slots.contains(&local)))
            {
                return None;
            }
            if let Rvalue::Ref(_, BorrowKind::Shared, q) = rv {
                if q.projection[..] != [ProjectionElem::Deref] || dest.ty != Category::SharedRef {
                    return None;
                }
                let through = self.named(Place::from(q.local))?;
                if through.ty != Category::SharedRef {
                    return None;
                }
                definitions.push(def);
                return Some(Supply::Shared { through });
            }
            let Rvalue::Use(op) = rv else { return None };
            self.passing(op)?;
            p = op.place()?;
            read = def;
        }
        let &[call] = self.definitions.get(&p.local)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(target),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let start = target.start_location();
        if destination.as_local() != Some(p.local)
            || p.local.index() <= self.mir.arg_count
            || self.mir.local_decls[p.local].is_user_variable()
            || !self.real_edge(call, start)
        {
            return None;
        }
        if p.projection[..] == [ProjectionElem::Deref] {
            let arg = args.first()?.node.place()?.as_local()?;
            let &[issue] = self.definitions.get(&arg)?.as_slice() else {
                return None;
            };
            let (proof, recipient, _) = self.operator(issue)?;
            if proof.call != call
                || proof.store != at
                || proof.reborrow
                || proof.selected != PlaceId::new(self.tcx, p)
                || recipient.id != dest.id
                || read != at
            {
                return None;
            }
            definitions.push(call);
            return Some(Supply::Selection(Box::new(proof)));
        }
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(field, _), rest @ ..] = &p.projection[..]
        else {
            return None;
        };
        let outer = Place {
            local: p.local,
            projection: self.tcx.mk_place_elems(&p.projection[..2]),
        };
        let part = if rest.is_empty() {
            None
        } else if read == at {
            Some(self.item_part(p, at)?)
        } else {
            return None;
        };
        let ty = self.mir.local_decls[p.local].ty;
        let adt = ty.ty_adt_def()?;
        if !adt.is_enum()
            || adt.variant(*v).fields.len() != 1
            || field.index() != 0
            || self.exposed.contains(&p.local)
        {
            return None;
        }
        let (split, leg) = self.branch(read)?;
        self.run(leg, read)?;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let tag = discr.place()?.as_local()?;
        let &[test] = self.definitions.get(&tag)?.as_slice() else {
            return None;
        };
        let (_, Rvalue::Discriminant(q)) = self.assignment(test)? else {
            return None;
        };
        if q != destination
            || targets.target_for_value(adt.discriminant_for_variant(self.tcx, *v).val) != leg.block
        {
            return None;
        }
        self.run(start, test)?;
        self.run(test, split)?;
        // An earlier assignment to a field (or taking its address)
        // would invalidate the snapshot even with a single root def.
        let mut cursor = start;
        while cursor != read {
            if cursor == split {
                cursor = leg;
                continue;
            }
            if let Some(s) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                match &s.kind {
                    StatementKind::Assign(_) if cursor == test => (),
                    // Moving or copying the other field of this same
                    // tuple into a fresh binding leaves the selected
                    // field intact. No dereferences or whole-item reads.
                    StatementKind::Assign(a) if part.is_some() && a.0.as_local().is_some_and(|l|
                        l!=p.local && l!=tag && self.mir.local_decls[l].is_user_variable()
                        && !self.exposed.contains(&l) && self.definitions.get(&l).is_some_and(|ds|ds.as_slice()==[cursor]))
                        && matches!(a.1,Rvalue::Use(Operand::Copy(q)|Operand::Move(q)) if q.local==p.local &&
                            matches!(q.projection[..], [ProjectionElem::Downcast(_,tag),ProjectionElem::Field(x,_), ..]
                                if tag==*v && x==*field) &&
                            part.is_some_and(|selected| self.sibling_part(selected,q,cursor))) => (),
                    StatementKind::Nop
                    | StatementKind::PlaceMention(_)
                    | StatementKind::FakeRead(..) => (),
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l)
                        if *l != p.local =>
                    {
                        ()
                    }
                    _ => return None,
                }
            } else if !matches!(
                self.term(cursor),
                Some(TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. })
            ) {
                return None;
            }
            cursor = self.next[&cursor]
                .iter()
                .copied()
                .find(|&to| self.real_edge(cursor, to))?;
        }
        let question = self
            .tcx
            .is_lang_item(func.const_fn_def()?.0, rustc_hir::LangItem::TryTraitBranch)
            && self
                .mir
                .source_info(call)
                .span
                .is_desugaring(rustc_span::DesugaringKind::QuestionMark)
            && matches!(
                self.cue(split, leg),
                Some(Cue::Enum {
                    choice: Choice::Continue,
                    ..
                })
            );
        let iterator = self.item(read, outer).is_some();
        if part.is_some() && (!iterator || question){return None}
        if !question && !iterator && self.mir.source_info(call).span.from_expansion() {
            return None;
        }
        let callee = self.callee(call, func)?;
        let selected = PlaceId::new(self.tcx, p);
        let variant = adt.variant(*v).name.to_string();
        if read != at {
            definitions.push(read)
        }
        definitions.push(call);
        Some(Supply::Payload {
            selected,
            part,
            variant,
            callee,
            question,
            iterator,
            call,
            split,
            leg,
        })
    }
}
